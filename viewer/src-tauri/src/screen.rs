//! Takes a picture of a part of the screen when the person draws a box around it, and at no other time.
//! It is off until it is turned on. The picture stays in memory until the window of the app has taken it over.
use crate::{
    hud::{rgb, wide},
    State,
};
use serde_json::Value;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicIsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const KEY: i32 = 2;
const SET: u32 = WM_APP + 1;
const PICK: u32 = WM_APP + 2;
/// A smaller box is a slip of the hand.
const LEAST: i32 = 8;
const EDGE: i32 = 2;
/// The line above, which the interface translates.
const HINT: &str = "Draw a box around the text. Press Esc to stop.";

static WINDOW: AtomicIsize = AtomicIsize::new(0);

struct Look {
    on: bool,
    keys: String,
}
struct Ui {
    app: AppHandle,
    /// Darkens the screen and hears the mouse.
    shade: HWND,
    frame: HWND,
    strip: HWND,
    before: Cell<HWND>,
    /// The app itself asked, so it comes back when nothing was drawn.
    ours: Cell<bool>,
    from: Cell<Option<POINT>>,
    open: Cell<bool>,
    held: Cell<bool>,
    on: Cell<bool>,
    font: Cell<HFONT>,
    words: Cell<Option<(i32, i32)>>,
}
thread_local! { static UI: Cell<Option<&'static Ui>> = const { Cell::new(None) }; }

pub fn start(app: &AppHandle) {
    let app = app.clone();
    // SAFETY: everything below runs on this thread, which owns the windows.
    let _ = std::thread::Builder::new()
        .name("screen".into())
        .spawn(move || unsafe { run(app) });
}
/// Hands over the settings. True when the key is held.
pub fn apply(settings: &Value) -> bool {
    let window = WINDOW.load(Ordering::Acquire) as HWND;
    if window.is_null() {
        return false;
    }
    let look = Look {
        on: settings["screen"] == true,
        keys: settings["screenKeys"].as_str().unwrap_or_default().into(),
    };
    let look = Box::into_raw(Box::new(look));
    // SAFETY: the window takes the box over. The call ends when it did.
    unsafe { SendMessageW(window, SET, 0, look as LPARAM) == 1 }
}
/// Starts without the key. It does nothing while the setting is off.
pub fn pick() {
    let window = WINDOW.load(Ordering::Acquire) as HWND;
    if !window.is_null() {
        // SAFETY: a message without a pointer.
        unsafe { PostMessageW(window, PICK, 0, 0) };
    }
}

unsafe fn run(app: AppHandle) {
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let module = GetModuleHandleW(null());
    let class = wide("VisionDocsScreen");
    let kind = WNDCLASSW {
        lpfnWndProc: Some(hear),
        hInstance: module,
        hCursor: LoadCursorW(null_mut(), IDC_CROSS),
        lpszClassName: class.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&kind);
    let name = wide("Vision Engine Docs");
    let make = |extra: u32| {
        let extra = extra | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        CreateWindowExW(
            extra,
            class.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            module,
            null(),
        )
    };
    let through = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
    let (shade, frame, strip) = (make(WS_EX_LAYERED), make(through), make(through));
    if shade.is_null() || frame.is_null() || strip.is_null() {
        return;
    }
    SetLayeredWindowAttributes(shade, 0, 120, LWA_ALPHA);
    SetLayeredWindowAttributes(frame, 0, 255, LWA_ALPHA);
    SetLayeredWindowAttributes(strip, 0, 255, LWA_ALPHA);
    let ui = Ui {
        app: app.clone(),
        shade,
        frame,
        strip,
        before: Cell::new(null_mut()),
        ours: Cell::default(),
        from: Cell::default(),
        open: Cell::default(),
        held: Cell::default(),
        on: Cell::default(),
        font: Cell::new(null_mut()),
        words: Cell::default(),
    };
    UI.set(Some(Box::leak(Box::new(ui))));
    WINDOW.store(shade as isize, Ordering::Release);
    // The interface may have asked for the settings before this window was there.
    std::thread::spawn(move || {
        let state = app.state::<Arc<State>>().inner().clone();
        let settings = crate::InFlight::new(&state).and_then(|_guard| {
            state
                .api()?
                .call("settings.get", serde_json::json!({}), |_| {})
        });
        if let Ok(settings) = settings {
            state.screen.store(apply(&settings), Ordering::Release);
        }
    });
    let mut m = std::mem::zeroed();
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        DispatchMessageW(&m);
    }
}

unsafe extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let other = || DefWindowProcW(window, message, w, l);
    let Some(ui) = UI.get() else { return other() };
    if message == WM_PAINT {
        ui.paint(window);
        return 0;
    }
    if window != ui.shade {
        return other();
    }
    match message {
        SET => return ui.set(*Box::from_raw(l as *mut Look)) as LRESULT,
        PICK => ui.start(true),
        WM_HOTKEY if ui.open.get() => ui.stop(),
        WM_HOTKEY => ui.start(false),
        WM_LBUTTONDOWN => {
            ui.from.set(Some(point(l)));
            SetCapture(window);
        }
        WM_MOUSEMOVE => ui.draw(point(l)),
        WM_LBUTTONUP => ui.finish(point(l)),
        WM_KEYDOWN if w as VIRTUAL_KEY == VK_ESCAPE => ui.stop(),
        WM_RBUTTONUP | WM_CLOSE | WM_DISPLAYCHANGE => ui.stop(),
        WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => ui.stop(),
        // One window lies over displays of different scales, and its size is already right.
        WM_DPICHANGED => {}
        _ => return other(),
    }
    0
}
/// Where a message of the mouse happened. The dark window starts at the first corner of the whole screen.
unsafe fn point(l: LPARAM) -> POINT {
    let all = screen();
    POINT {
        x: all.left + i32::from(l as i16),
        y: all.top + i32::from((l >> 16) as i16),
    }
}
unsafe fn cursor() -> POINT {
    let mut p = std::mem::zeroed();
    GetCursorPos(&mut p);
    p
}
/// The corners in order, whichever way the box was drawn.
fn between(a: POINT, b: POINT) -> RECT {
    RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x),
        bottom: a.y.max(b.y),
    }
}
/// A box in the screen, or nothing when it is too small to be meant.
fn meant(r: RECT, screen: RECT) -> Option<RECT> {
    let r = RECT {
        left: r.left.max(screen.left),
        top: r.top.max(screen.top),
        right: r.right.min(screen.right),
        bottom: r.bottom.min(screen.bottom),
    };
    (r.right - r.left > LEAST && r.bottom - r.top > LEAST).then_some(r)
}
unsafe fn screen() -> RECT {
    let at = |what| GetSystemMetrics(what);
    let (left, top) = (at(SM_XVIRTUALSCREEN), at(SM_YVIRTUALSCREEN));
    RECT {
        left,
        top,
        right: left + at(SM_CXVIRTUALSCREEN),
        bottom: top + at(SM_CYVIRTUALSCREEN),
    }
}

impl Ui {
    unsafe fn set(&self, new: Look) -> bool {
        if self.held.replace(false) {
            UnregisterHotKey(self.shade, KEY);
        }
        self.on.set(new.on);
        if !new.on {
            self.stop();
            // Nothing that was read before stays either.
            *self
                .app
                .state::<Arc<State>>()
                .shot
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
        }
        if let Some(k) = vw_docs_core::keys::parse(&new.keys).filter(|_| new.on) {
            self.held
                .set(RegisterHotKey(self.shade, KEY, k.held | MOD_NOREPEAT, k.key) != 0)
        }
        self.held.get()
    }
    unsafe fn start(&self, ours: bool) {
        if !self.on.get() || self.open.replace(true) {
            return;
        }
        self.before.set(GetForegroundWindow());
        self.ours.set(ours);
        self.from.set(None);
        self.words.set(None);
        SetWindowRgn(self.shade, null_mut(), 0);
        let r = screen();
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        SetWindowPos(
            self.shade,
            HWND_TOPMOST,
            r.left,
            r.top,
            wide,
            high,
            SWP_SHOWWINDOW,
        );
        SetForegroundWindow(self.shade);
        SetFocus(self.shade);
        self.place_strip();
        if ours {
            // The usual way of making it small brings another program to the front, and that would end this.
            if let Some(Ok(window)) = self.app.get_webview_window("main").map(|w| w.hwnd()) {
                ShowWindow(window.0 as HWND, SW_SHOWMINNOACTIVE);
            }
        }
    }
    /// The line stands at the top of the display with the pointer.
    unsafe fn place_strip(&self) {
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        GetMonitorInfoW(MonitorFromPoint(cursor(), MONITOR_DEFAULTTONEAREST), &mut m);
        let r = m.rcWork;
        // On its display first, so that its scale is known.
        SetWindowPos(
            self.strip,
            HWND_TOPMOST,
            r.left + 1,
            r.top + 1,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let zoom = f64::from(GetDpiForWindow(self.strip)) / 96.0;
        let dots = |n: f64| (n * zoom).round() as i32;
        let clear = CLEARTYPE_QUALITY as u32;
        let font = CreateFontW(
            -dots(15.0),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            clear,
            0,
            wide("Segoe UI").as_ptr(),
        );
        DeleteObject(self.font.replace(font));
        let dc = GetDC(self.strip);
        let old = SelectObject(dc, font);
        let text: Vec<u16> = self.hint().encode_utf16().collect();
        let mut size = std::mem::zeroed();
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
        SelectObject(dc, old);
        ReleaseDC(self.strip, dc);
        let (across, high) = (size.cx + dots(32.0), dots(40.0));
        let x = r.left + (r.right - r.left - across) / 2;
        SetWindowPos(
            self.strip,
            HWND_TOPMOST,
            x,
            r.top + dots(24.0),
            across,
            high,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(self.strip, null(), 0);
    }
    fn hint(&self) -> String {
        self.app.state::<Arc<State>>().say(HINT)
    }
    /// The box is clear while everything around it is dark.
    unsafe fn draw(&self, to: POINT) {
        let Some(from) = self.from.get() else { return };
        let (all, r) = (screen(), between(from, to));
        let (x, y) = (r.left - all.left, r.top - all.top);
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        let around = CreateRectRgn(0, 0, all.right - all.left, all.bottom - all.top);
        let hole = CreateRectRgn(x, y, x + wide, y + high);
        CombineRgn(around, around, hole, RGN_DIFF);
        DeleteObject(hole);
        // The window owns the region from here on.
        SetWindowRgn(self.shade, around, 1);
        let ring = CreateRectRgn(0, 0, wide + EDGE * 2, high + EDGE * 2);
        let inner = CreateRectRgn(EDGE, EDGE, wide + EDGE, high + EDGE);
        CombineRgn(ring, ring, inner, RGN_DIFF);
        DeleteObject(inner);
        SetWindowRgn(self.frame, ring, 1);
        let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        SetWindowPos(
            self.frame,
            HWND_TOPMOST,
            r.left - EDGE,
            r.top - EDGE,
            wide + EDGE * 2,
            high + EDGE * 2,
            how,
        );
        self.words.set(Some((wide, high)));
        InvalidateRect(self.strip, null(), 0);
    }
    unsafe fn hide(&self) {
        self.open.set(false);
        self.from.set(None);
        ReleaseCapture();
        for window in [self.strip, self.frame, self.shade] {
            ShowWindow(window, SW_HIDE);
        }
    }
    unsafe fn stop(&self) {
        if !self.open.get() {
            return;
        }
        let before = self.before.replace(null_mut());
        let front = GetForegroundWindow() == self.shade;
        self.hide();
        if self.ours.get() {
            crate::reveal(&self.app, "show")
        } else if front && !before.is_null() && IsWindow(before) != 0 {
            SetForegroundWindow(before);
        }
    }
    unsafe fn finish(&self, to: POINT) {
        let Some(from) = self.from.take() else { return };
        let Some(r) = meant(between(from, to), screen()) else {
            ReleaseCapture();
            SetWindowRgn(self.shade, null_mut(), 1);
            ShowWindow(self.frame, SW_HIDE);
            self.words.set(None);
            InvalidateRect(self.strip, null(), 0);
            return;
        };
        self.hide();
        // The dark windows are gone from the screen after the next picture of it.
        let until = Instant::now() + Duration::from_millis(60);
        while Instant::now() < until {
            if DwmFlush() != 0 {
                std::thread::sleep(Duration::from_millis(15))
            }
        }
        let shot = capture(r);
        *self
            .app
            .state::<Arc<State>>()
            .shot
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = shot;
        // An empty hand tells the window that it did not work.
        crate::reveal(&self.app, "show");
        let _ = self.app.emit("viewer-screen", ());
    }
    unsafe fn paint(&self, window: HWND) {
        let mut p = std::mem::zeroed();
        let dc = BeginPaint(window, &mut p);
        let mut r = std::mem::zeroed();
        GetClientRect(window, &mut r);
        let color = if window == self.frame {
            rgb(0x2fd6e3)
        } else if window == self.strip {
            rgb(0x192231)
        } else {
            0
        };
        let brush = CreateSolidBrush(color);
        FillRect(dc, &r, brush);
        DeleteObject(brush);
        if window == self.strip {
            let old = SelectObject(dc, self.font.get());
            SetTextColor(dc, rgb(0xe9edf4));
            SetBkMode(dc, TRANSPARENT as i32);
            let text = match self.words.get() {
                Some((wide, high)) => format!("{wide} × {high}"),
                None => self.hint(),
            };
            let mut text: Vec<u16> = text.encode_utf16().collect();
            let how = DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX;
            DrawTextW(dc, text.as_mut_ptr(), text.len() as i32, &mut r, how);
            SelectObject(dc, old);
        }
        EndPaint(window, &p);
    }
}

/// Reads the pixels of the box and of nothing else: its width, its height, and four bytes for each pixel.
unsafe fn capture(r: RECT) -> Option<Vec<u8>> {
    let (wide, high) = (r.right - r.left, r.bottom - r.top);
    let from = GetDC(null_mut());
    let dc = CreateCompatibleDC(from);
    let mut kind: BITMAPINFO = std::mem::zeroed();
    kind.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: wide,
        // Negative, so that the first line is the top one.
        biHeight: -high,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..std::mem::zeroed()
    };
    let mut bits = null_mut();
    let picture = CreateDIBSection(from, &kind, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let mut out = None;
    if !picture.is_null() && !bits.is_null() {
        let old = SelectObject(dc, picture);
        let done = BitBlt(
            dc,
            0,
            0,
            wide,
            high,
            from,
            r.left,
            r.top,
            SRCCOPY | CAPTUREBLT,
        );
        GdiFlush();
        let size = wide as usize * high as usize * 4;
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), size);
        if done != 0 {
            let mut bytes = Vec::with_capacity(size + 8);
            bytes.extend((wide as u32).to_le_bytes());
            bytes.extend((high as u32).to_le_bytes());
            for p in pixels.as_chunks::<4>().0 {
                bytes.extend([p[2], p[1], p[0], 255])
            }
            out = Some(bytes)
        }
        pixels.fill(0);
        SelectObject(dc, old);
    }
    DeleteObject(picture);
    DeleteDC(dc);
    ReleaseDC(null_mut(), from);
    out
}

/// Copies a text that came from the screen. It stays out of the clipboard history and off other devices.
pub fn copy(text: &str) -> bool {
    let text = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
    // SAFETY: each memory block is written within its size, and the clipboard owns it once it took it.
    unsafe {
        let give = |format: u32, bytes: *const u8, size: usize| {
            let memory = GlobalAlloc(GMEM_MOVEABLE, size);
            let to = if memory.is_null() {
                null_mut()
            } else {
                GlobalLock(memory)
            };
            if to.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes, to.cast(), size);
            GlobalUnlock(memory);
            let taken = !SetClipboardData(format, memory).is_null();
            if !taken {
                GlobalFree(memory);
            }
            taken
        };
        // Another program may hold it for a moment.
        let window = WINDOW.load(Ordering::Acquire) as HWND;
        let opened = (0..10).any(|_| {
            OpenClipboard(window) != 0 || {
                std::thread::sleep(Duration::from_millis(20));
                false
            }
        });
        if !opened {
            return false;
        }
        EmptyClipboard();
        let no = 0u32;
        // The refusals go first, so that the text is never there without them.
        let refused = [
            "ExcludeClipboardContentFromMonitorProcessing",
            "CanIncludeInClipboardHistory",
            "CanUploadToCloudClipboard",
        ]
        .iter()
        .all(|name| {
            give(
                RegisterClipboardFormatW(wide(name).as_ptr()),
                (&raw const no).cast(),
                4,
            )
        });
        // 13 is text in UTF-16.
        let done = refused && give(13, text.as_ptr().cast(), text.len() * 2);
        CloseClipboard();
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_box_in_any_direction_and_never_a_slip() {
        let at = |x, y| POINT { x, y };
        let sides = |r: RECT| (r.left, r.top, r.right, r.bottom);
        let screen = between(at(-1920, 0), at(2560, 1440));
        for (a, b) in [
            ((10, 20), (110, 220)),
            ((110, 220), (10, 20)),
            ((110, 20), (10, 220)),
        ] {
            let r = meant(between(at(a.0, a.1), at(b.0, b.1)), screen).unwrap();
            assert_eq!(sides(r), (10, 20, 110, 220))
        }
        for (x, y) in [(10, 20), (18, 28), (500, 24), (14, 500)] {
            assert!(meant(between(at(10, 20), at(x, y)), screen).is_none())
        }
        let over = meant(between(at(-3000, -50), at(-1800, 90)), screen).unwrap();
        assert_eq!(sides(over), (-1920, 0, -1800, 90))
    }
}
