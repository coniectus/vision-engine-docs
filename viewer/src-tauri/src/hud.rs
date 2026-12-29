//! A small search box over any program. It is a native window that waits hidden, so that it opens at once.
//! It holds one key and nothing else: no hook, no look at other windows and no keys pressed in them.
use crate::{InFlight, State};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicIsize, AtomicU64, Ordering},
        mpsc::{channel, Sender},
        Arc,
    },
};
use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const KEY: i32 = 1;
const SET: u32 = WM_APP + 1;
const FOUND: u32 = WM_APP + 2;
const SHOW: u32 = WM_APP + 3;
const ROWS: usize = 6;
/// Sizes in points at 96 dots per inch.
const WIDTH: i32 = 440;
const PAD: i32 = 8;
const FIELD: i32 = 40;
const ROW: i32 = 46;
const FOOT: i32 = 30;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static TURN: AtomicU64 = AtomicU64::new(0);

/// What the settings say.
#[derive(Clone, PartialEq)]
struct Look {
    on: bool,
    keys: String,
    light: bool,
    scale: f64,
    hidden: bool,
}
impl Look {
    fn of(s: &Value) -> Self {
        Self {
            on: s["hud"] == true,
            keys: s["hudKeys"].as_str().unwrap_or_default().into(),
            light: s["theme"] == "light",
            scale: s["textScale"].as_f64().unwrap_or(1.0).clamp(1.0, 2.0),
            hidden: s["showHidden"] == true,
        }
    }
}
struct Hit {
    whole: Value,
    name: String,
    about: String,
}
struct Answer {
    turn: u64,
    hits: Vec<Hit>,
}
struct Colors {
    back: COLORREF,
    field: COLORREF,
    line: COLORREF,
    text: COLORREF,
    soft: COLORREF,
    accent: COLORREF,
    chosen: COLORREF,
}
pub const fn rgb(hex: u32) -> COLORREF {
    (hex & 0xff) << 16 | hex & 0xff00 | hex >> 16
}
const DARK: Colors = Colors {
    back: rgb(0x192231),
    field: rgb(0x080b0f),
    line: rgb(0x324055),
    text: rgb(0xe9edf4),
    soft: rgb(0xb7bfcd),
    accent: rgb(0x2fd6e3),
    chosen: rgb(0x0e393c),
};
const LIGHT: Colors = Colors {
    back: rgb(0xffffff),
    field: rgb(0xf1f4f9),
    line: rgb(0xbfcad9),
    text: rgb(0x141c28),
    soft: rgb(0x3c495c),
    accent: rgb(0x07707b),
    chosen: rgb(0xd3eff1),
};

struct Ui {
    app: AppHandle,
    window: HWND,
    field: HWND,
    list: HWND,
    asks: Sender<(u64, String, bool)>,
    look: RefCell<Look>,
    hits: RefCell<Vec<Hit>>,
    /// The program that was in front.
    before: Cell<HWND>,
    /// Where the person moved it to, until the app closes.
    place: Cell<Option<(i32, i32)>>,
    /// Dots for each inch with the text size of the app, and the fonts for it.
    zoom: Cell<f64>,
    fonts: Cell<[HFONT; 3]>,
    brushes: Cell<[HBRUSH; 3]>,
    /// Enter came before the answer.
    eager: Cell<bool>,
    /// The words that were answered.
    answered: Cell<u64>,
    held: Cell<bool>,
    closing: Cell<bool>,
}
thread_local! { static UI: Cell<Option<&'static Ui>> = const { Cell::new(None) }; }

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn text_of(window: HWND) -> String {
    let mut buffer = [0u16; 400];
    // SAFETY: the length is the one of the buffer.
    let n = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize])
}

/// Starts the thread of the box. The settings turn its key on.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    let made = std::thread::Builder::new().name("hud".into());
    let _ = made.spawn(move || {
        // SAFETY: everything below runs on this thread, which owns the windows.
        unsafe { run(app) }
    });
}
/// Hands over the settings. True when the key is held, false when another program has it or it is off.
pub fn apply(settings: &Value) -> bool {
    let window = WINDOW.load(Ordering::Acquire) as HWND;
    if window.is_null() {
        return false;
    }
    let look = Box::into_raw(Box::new(Look::of(settings)));
    // SAFETY: the window takes the box over. The call ends when it did.
    unsafe { SendMessageW(window, SET, 0, look as LPARAM) == 1 }
}
/// Opens it without the key.
pub fn show() {
    let window = WINDOW.load(Ordering::Acquire) as HWND;
    if !window.is_null() {
        // SAFETY: a message without a pointer.
        unsafe { PostMessageW(window, SHOW, 0, 0) };
    }
}

/// Answers the newest words and leaves out those that were typed over.
fn answer(app: AppHandle, window: isize, asks: std::sync::mpsc::Receiver<(u64, String, bool)>) {
    let state = app.state::<Arc<State>>().inner().clone();
    while let Ok(mut ask) = asks.recv() {
        while let Ok(newer) = asks.try_recv() {
            ask = newer
        }
        let (turn, words, hidden) = ask;
        let found = InFlight::new(&state).and_then(|_guard| {
            let args = json!({"q": words, "hidden": hidden, "limit": ROWS});
            state.api()?.call("search", args, |_| {})
        });
        let hits = found
            .ok()
            .and_then(|mut v| v["hits"].as_array_mut().map(std::mem::take))
            .unwrap_or_default();
        let hits = hits.into_iter().map(|whole| {
            let text = |k: &str| whole[k].as_str().unwrap_or_default();
            let owner = match text("owner") {
                "" => String::new(),
                _ if whole["ownerKind"] == "global" => String::new(),
                owner => format!("{owner}."),
            };
            let name = format!("{owner}{}", text("name"));
            // One font has no other look for code, so its marks go too.
            let about = vw_docs_core::text::line(text("summary")).replace('`', "");
            Hit { name, about, whole }
        });
        let answer = Answer {
            turn,
            hits: hits.collect(),
        };
        let given = Box::into_raw(Box::new(answer));
        // SAFETY: the window takes the box over, and it comes back when the window is gone.
        unsafe {
            if PostMessageW(window as HWND, FOUND, 0, given as LPARAM) == 0 {
                drop(Box::from_raw(given))
            }
        }
    }
}

unsafe fn run(app: AppHandle) {
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let module = GetModuleHandleW(null());
    let class = wide("VisionDocsBox");
    let kind = WNDCLASSW {
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(hear),
        hInstance: module,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&kind);
    let make = |class: &str, name: &str, extra: u32, style: u32, parent: HWND| {
        CreateWindowExW(
            extra,
            wide(class).as_ptr(),
            wide(name).as_ptr(),
            style,
            0,
            0,
            10,
            10,
            parent,
            null_mut(),
            module,
            null(),
        )
    };
    let over = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    let popup = WS_POPUP | WS_CLIPCHILDREN;
    let window = make(
        "VisionDocsBox",
        "Vision Engine Docs",
        over,
        popup,
        null_mut(),
    );
    if window.is_null() {
        return;
    }
    let inside = WS_CHILD | WS_VISIBLE;
    let field = make("EDIT", "", 0, inside | ES_AUTOHSCROLL as u32, window);
    let rows = LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT;
    let list = make("LISTBOX", "", 0, inside | rows as u32, window);
    SendMessageW(field, EM_SETLIMITTEXT, 300, 0);
    let round = DWMWCP_ROUND;
    let attribute = DWMWA_WINDOW_CORNER_PREFERENCE as u32;
    DwmSetWindowAttribute(window, attribute, (&raw const round).cast(), 4);
    let (asks, heard) = channel();
    let ui = Ui {
        app: app.clone(),
        window,
        field,
        list,
        asks,
        look: RefCell::new(Look::of(&json!({}))),
        hits: RefCell::default(),
        before: Cell::new(null_mut()),
        place: Cell::default(),
        zoom: Cell::new(0.0),
        fonts: Cell::new([null_mut(); 3]),
        brushes: Cell::new([null_mut(); 3]),
        eager: Cell::default(),
        answered: Cell::default(),
        held: Cell::default(),
        closing: Cell::default(),
    };
    UI.set(Some(Box::leak(Box::new(ui))));
    let at = window as isize;
    let worker = app.clone();
    std::thread::spawn(move || answer(worker, at, heard));
    WINDOW.store(at, Ordering::Release);
    // The interface may have asked for the settings before this window was there.
    std::thread::spawn(move || {
        let state = app.state::<Arc<State>>().inner().clone();
        let settings = InFlight::new(&state)
            .and_then(|_guard| state.api()?.call("settings.get", json!({}), |_| {}));
        if let Ok(settings) = settings {
            apply(&settings);
        }
    });
    let mut m = std::mem::zeroed();
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        if m.message == WM_KEYDOWN && UI.get().is_some_and(|ui| ui.key(m.wParam as VIRTUAL_KEY)) {
            continue;
        }
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}

unsafe extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let other = || DefWindowProcW(window, message, w, l);
    let Some(ui) = UI.get() else { return other() };
    match message {
        SET => return ui.set(*Box::from_raw(l as *mut Look)) as LRESULT,
        FOUND => ui.found(*Box::from_raw(l as *mut Answer)),
        SHOW => ui.open(),
        WM_HOTKEY if IsWindowVisible(window) != 0 => ui.close(true),
        WM_HOTKEY => ui.open(),
        WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => ui.close(false),
        WM_CLOSE => ui.close(true),
        WM_SETFOCUS => {
            SetFocus(ui.field);
        }
        // Everything that is not the field or a row moves the box.
        WM_NCHITTEST => return HTCAPTION as LRESULT,
        WM_EXITSIZEMOVE => {
            let mut r = std::mem::zeroed();
            GetWindowRect(window, &mut r);
            ui.place.set(Some((r.left, r.top)));
            SetFocus(ui.field);
        }
        WM_DPICHANGED => ui.arrange(),
        WM_COMMAND => {
            let (from, what) = (l as HWND, (w >> 16) as u32);
            if from == ui.field && what == EN_CHANGE {
                ui.ask()
            } else if from == ui.list && what == LBN_SELCHANGE {
                ui.choose()
            }
        }
        WM_CTLCOLOREDIT => {
            let c = ui.colors();
            SetTextColor(w as HDC, c.text);
            SetBkColor(w as HDC, c.field);
            return ui.brushes.get()[1] as LRESULT;
        }
        WM_CTLCOLORLISTBOX => return ui.brushes.get()[0] as LRESULT,
        WM_ERASEBKGND => return 1,
        WM_PAINT => ui.paint(),
        WM_DRAWITEM => {
            ui.row_at_once(&*(l as *const DRAWITEMSTRUCT));
            return 1;
        }
        _ => return other(),
    }
    0
}

impl Ui {
    fn colors(&self) -> &'static Colors {
        if self.look.borrow().light {
            &LIGHT
        } else {
            &DARK
        }
    }
    fn dots(&self, points: i32) -> i32 {
        (f64::from(points) * self.zoom.get()).round() as i32
    }
    fn say(&self, text: &str) -> String {
        self.app.state::<Arc<State>>().say(text)
    }
    unsafe fn set(&self, new: Look) -> bool {
        let old = self.look.replace(new.clone());
        if old.keys != new.keys || old.on != new.on || !self.held.get() {
            if self.held.replace(false) {
                UnregisterHotKey(self.window, KEY);
            }
            if let Some(k) = vw_docs_core::keys::parse(&new.keys).filter(|_| new.on) {
                let held = RegisterHotKey(self.window, KEY, k.held | MOD_NOREPEAT, k.key);
                self.held.set(held != 0)
            }
        }
        if self.brushes.get()[0].is_null() || old.light != new.light {
            let c = self.colors();
            let fresh = [c.back, c.field, c.chosen].map(|c| CreateSolidBrush(c));
            for brush in self.brushes.replace(fresh) {
                DeleteObject(brush);
            }
            let line = c.line;
            let attribute = DWMWA_BORDER_COLOR as u32;
            DwmSetWindowAttribute(self.window, attribute, (&raw const line).cast(), 4);
        }
        if IsWindowVisible(self.window) != 0 {
            self.arrange()
        }
        self.held.get()
    }
    unsafe fn open(&self) {
        let front = GetForegroundWindow();
        if front != self.window {
            self.before.set(front)
        }
        self.hits.borrow_mut().clear();
        SetWindowTextW(self.field, wide("").as_ptr());
        self.eager.set(false);
        self.fill();
        // The display of the program in front, near its top.
        let on = MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST);
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        GetMonitorInfoW(on, &mut m);
        let r = m.rcWork;
        let stay = SWP_NOSIZE | SWP_NOACTIVATE;
        let moved = self.place.get().filter(|(x, y)| {
            let point = POINT { x: *x, y: *y };
            MonitorFromPoint(point, MONITOR_DEFAULTTONULL) == on
        });
        // Its size depends on the display it is on, so it goes there first.
        SetWindowPos(self.window, HWND_TOPMOST, r.left + 1, r.top + 1, 0, 0, stay);
        self.arrange();
        let wide = self.dots(WIDTH);
        let (x, y) = moved.unwrap_or((
            r.left + (r.right - r.left - wide) / 2,
            r.top + (r.bottom - r.top) / 5,
        ));
        let most = self.dots(PAD * 2 + FIELD + ROW * ROWS as i32 + FOOT);
        let x = x.min(r.right - wide).max(r.left);
        let y = y.min(r.bottom - most).max(r.top);
        SetWindowPos(self.window, HWND_TOPMOST, x, y, 0, 0, stay);
        ShowWindow(self.window, SW_SHOW);
        SetForegroundWindow(self.window);
        SetFocus(self.field);
        let now = RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW;
        RedrawWindow(self.window, null(), null_mut(), now);
    }
    /// `back` gives the program that was in front its place again.
    unsafe fn close(&self, back: bool) {
        if IsWindowVisible(self.window) == 0 || self.closing.replace(true) {
            return;
        }
        let before = self.before.replace(null_mut());
        if back && !before.is_null() && IsWindow(before) != 0 {
            SetForegroundWindow(before);
        }
        ShowWindow(self.window, SW_HIDE);
        // Nothing of what was typed stays.
        SetWindowTextW(self.field, wide("").as_ptr());
        self.hits.borrow_mut().clear();
        self.closing.set(false)
    }
    /// Fonts, places and the height for what was found.
    unsafe fn arrange(&self) {
        let zoom = f64::from(GetDpiForWindow(self.window)) / 96.0 * self.look.borrow().scale;
        if zoom != self.zoom.replace(zoom) {
            let font = |size: i32, weight: i32, name: &str| {
                let clear = CLEARTYPE_QUALITY as u32;
                let high = -self.dots(size);
                CreateFontW(
                    high,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    clear,
                    0,
                    wide(name).as_ptr(),
                )
            };
            let fresh = [
                font(16, 400, "Segoe UI"),
                font(13, 600, "Consolas"),
                font(12, 400, "Segoe UI"),
            ];
            for old in self.fonts.replace(fresh) {
                DeleteObject(old);
            }
            SendMessageW(self.field, WM_SETFONT, fresh[0] as WPARAM, 1);
            SendMessageW(self.list, LB_SETITEMHEIGHT, 0, self.dots(ROW) as LPARAM);
        }
        let rows = self.hits.borrow().len() as i32;
        let (wide, pad, field) = (self.dots(WIDTH), self.dots(PAD), self.dots(FIELD));
        let high = self.dots(ROW) * rows;
        let gap = if rows > 0 { self.dots(4) } else { 0 };
        let line = self.dots(23);
        let still = SWP_NOZORDER | SWP_NOACTIVATE;
        let place = |w, x, y, wide, high| {
            SetWindowPos(w, null_mut(), x, y, wide, high, still);
        };
        let side = pad + self.dots(12);
        place(
            self.field,
            side,
            pad + (field - line) / 2,
            wide - side * 2,
            line,
        );
        place(self.list, pad, pad + field + gap, wide - pad * 2, high);
        let tall = pad + field + gap + high + self.dots(FOOT);
        let size = SWP_NOMOVE | still;
        SetWindowPos(self.window, null_mut(), 0, 0, wide, tall, size);
        InvalidateRect(self.window, null(), 0);
    }
    unsafe fn ask(&self) {
        if self.closing.get() || IsWindowVisible(self.window) == 0 {
            return;
        }
        let words = text_of(self.field);
        let turn = TURN.fetch_add(1, Ordering::Relaxed) + 1;
        self.eager.set(false);
        if words.trim().is_empty() {
            self.answered.set(turn);
            self.hits.borrow_mut().clear();
            return self.fill();
        }
        let hidden = self.look.borrow().hidden;
        let _ = self.asks.send((turn, words, hidden));
    }
    unsafe fn found(&self, answer: Answer) {
        if answer.turn != TURN.load(Ordering::Relaxed) || IsWindowVisible(self.window) == 0 {
            return;
        }
        self.answered.set(answer.turn);
        *self.hits.borrow_mut() = answer.hits;
        self.fill();
        if self.eager.replace(false) {
            self.choose()
        }
    }
    /// Shows the found rows with the first one chosen.
    unsafe fn fill(&self) {
        SendMessageW(self.list, WM_SETREDRAW, 0, 0);
        SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
        for hit in self.hits.borrow().iter() {
            let read = wide(&format!("{}. {}", hit.name, hit.about));
            SendMessageW(self.list, LB_ADDSTRING, 0, read.as_ptr() as LPARAM);
        }
        SendMessageW(self.list, LB_SETCURSEL, 0, 0);
        SendMessageW(self.list, WM_SETREDRAW, 1, 0);
        self.arrange();
        InvalidateRect(self.list, null(), 0);
    }
    /// Keys of the box itself. All others belong to the field.
    unsafe fn key(&self, key: VIRTUAL_KEY) -> bool {
        let rows = self.hits.borrow().len() as isize;
        let step = match key {
            VK_ESCAPE => {
                self.close(true);
                return true;
            }
            VK_RETURN => {
                if self.answered.get() == TURN.load(Ordering::Relaxed) {
                    self.choose()
                } else {
                    self.eager.set(true)
                }
                return true;
            }
            VK_TAB => return true,
            VK_DOWN => 1,
            VK_UP => -1,
            _ => return false,
        };
        if rows > 0 {
            let at = SendMessageW(self.list, LB_GETCURSEL, 0, 0) + step;
            SendMessageW(self.list, LB_SETCURSEL, at.clamp(0, rows - 1) as WPARAM, 0);
        }
        true
    }
    unsafe fn choose(&self) {
        let at = SendMessageW(self.list, LB_GETCURSEL, 0, 0);
        let hit = self
            .hits
            .borrow()
            .get(at.max(0) as usize)
            .map(|h| h.whole.clone());
        if let Some(hit) = hit {
            // The window of the app comes to the front while this one may still hand that over.
            let _ = self.app.emit("viewer-open", hit);
            crate::reveal(&self.app, "show");
            self.close(false)
        }
    }
    unsafe fn write(&self, dc: HDC, font: usize, color: COLORREF, text: &str, mut r: RECT) {
        SelectObject(dc, self.fonts.get()[font]);
        SetTextColor(dc, color);
        SetBkMode(dc, TRANSPARENT as i32);
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let how = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
        DrawTextW(dc, text.as_mut_ptr(), text.len() as i32, &mut r, how);
    }
    unsafe fn paint(&self) {
        let mut p = std::mem::zeroed();
        let dc = BeginPaint(self.window, &mut p);
        let mut r = std::mem::zeroed();
        GetClientRect(self.window, &mut r);
        let (c, [back, field, _]) = (self.colors(), self.brushes.get());
        FillRect(dc, &r, back);
        let pad = self.dots(PAD);
        let old = SelectObject(dc, field);
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let (right, bottom) = (r.right - pad + 1, pad + self.dots(FIELD) + 1);
        RoundRect(dc, pad, pad, right, bottom, self.dots(12), self.dots(12));
        SelectObject(dc, pen);
        SelectObject(dc, old);
        let words = GetWindowTextLengthW(self.field) > 0;
        let done = self.answered.get() == TURN.load(Ordering::Relaxed);
        let foot = if !self.hits.borrow().is_empty() {
            HINTS[0]
        } else if words && done {
            HINTS[1]
        } else {
            HINTS[2]
        };
        let line = RECT {
            left: pad + self.dots(12),
            top: r.bottom - self.dots(FOOT),
            right: r.right - pad,
            bottom: r.bottom - self.dots(2),
        };
        self.write(dc, 2, c.soft, &self.say(foot), line);
        EndPaint(self.window, &p);
    }
    /// Draws a row beside the screen and shows it whole, so that it never flickers.
    unsafe fn row_at_once(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        let dc = CreateCompatibleDC(d.hDC);
        let picture = CreateCompatibleBitmap(d.hDC, wide, high);
        let old = SelectObject(dc, picture);
        let font = GetCurrentObject(dc, OBJ_FONT as u32);
        let here = RECT {
            left: 0,
            top: 0,
            right: wide,
            bottom: high,
        };
        self.row(&DRAWITEMSTRUCT {
            hDC: dc,
            rcItem: here,
            ..*d
        });
        BitBlt(d.hDC, r.left, r.top, wide, high, dc, 0, 0, SRCCOPY);
        SelectObject(dc, font);
        SelectObject(dc, old);
        DeleteObject(picture);
        DeleteDC(dc);
    }
    unsafe fn row(&self, d: &DRAWITEMSTRUCT) {
        let (c, [back, _, chosen]) = (self.colors(), self.brushes.get());
        let r = d.rcItem;
        FillRect(d.hDC, &r, back);
        let on = d.itemState & ODS_SELECTED != 0;
        if on {
            let old = SelectObject(d.hDC, chosen);
            let pen = SelectObject(d.hDC, GetStockObject(NULL_PEN));
            let (right, bottom) = (r.right + 1, r.bottom + 1);
            RoundRect(
                d.hDC,
                r.left,
                r.top,
                right,
                bottom,
                self.dots(8),
                self.dots(8),
            );
            SelectObject(d.hDC, pen);
            SelectObject(d.hDC, old);
        }
        let hits = self.hits.borrow();
        let Some(hit) = hits.get(d.itemID as usize) else {
            return;
        };
        let half = |top: i32, high: i32| RECT {
            left: r.left + self.dots(12),
            top: r.top + self.dots(top),
            right: r.right - self.dots(12),
            bottom: r.top + self.dots(top + high),
        };
        let name = if on { c.accent } else { c.text };
        self.write(d.hDC, 1, name, &hit.name, half(4, 19));
        self.write(d.hDC, 2, c.soft, &hit.about, half(23, 18));
    }
}
/// The line below, which the interface translates.
const HINTS: [&str; 3] = [
    "Enter opens it. Esc goes back.",
    "Nothing found. Try another word.",
    "Type a name or a question. Esc goes back.",
];
