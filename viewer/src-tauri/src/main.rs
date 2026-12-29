#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod hud;
#[cfg(target_os = "linux")]
mod pasted;
#[cfg(windows)]
mod screen;
mod tray;
mod updates;

use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{
    ipc::Channel,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};
use vw_docs_core::api::{db_path, Api, ApiError};

#[derive(Default)]
struct State {
    api: Mutex<Option<Arc<Api>>>,
    lifecycle: Mutex<Lifecycle>,
    painted: AtomicBool,
    keep: AtomicBool,
    notifications: AtomicBool,
    seen: AtomicBool,
    /// Whether the key of the small box is held.
    #[cfg(windows)]
    hud: AtomicBool,
    /// Whether the key that reads from the screen is held, and the picture until the window takes it.
    #[cfg(windows)]
    screen: AtomicBool,
    #[cfg(windows)]
    shot: Mutex<Option<Vec<u8>>>,
    texts: Mutex<HashMap<String, String>>,
}
#[derive(Default)]
struct Lifecycle {
    calls: usize,
    quitting: bool,
}
/// The entries of the tray menu with their English texts.
struct Items(Vec<(&'static str, MenuItem<tauri::Wry>)>);
const UPDATE: &str = "Update now";
const STILL_HERE: &str = "Still running in the tray. You can change that in Settings.";

impl State {
    /// A text of the window side in the language of the interface.
    fn say(&self, text: &str) -> String {
        let texts = self.texts.lock().unwrap_or_else(|e| e.into_inner());
        texts.get(text).cloned().unwrap_or_else(|| text.to_owned())
    }
    fn api(&self) -> Result<Arc<Api>, ApiError> {
        let mut slot = self.api.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(api) = slot.as_ref() {
            return Ok(api.clone());
        }
        let api = Arc::new(Api::open(db_path())?);
        *slot = Some(api.clone());
        let early = api.clone();
        std::thread::spawn(move || early.warm());
        Ok(api)
    }
    fn preferences(&self, settings: &Value) {
        self.keep
            .store(settings["keepInTray"] == true, Ordering::Release);
        self.notifications
            .store(settings["notifications"] == true, Ordering::Release);
        if settings["seen"]["tray"] == true {
            self.seen.store(true, Ordering::Release)
        }
        #[cfg(windows)]
        {
            self.hud.store(hud::apply(settings), Ordering::Release);
            self.screen
                .store(screen::apply(settings), Ordering::Release)
        }
    }
}
struct InFlight(Arc<State>);
impl InFlight {
    fn new(state: &Arc<State>) -> Result<Self, ApiError> {
        let mut lifecycle = state.lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        if lifecycle.quitting {
            return Err(ApiError::new("quit", "The library is closing."));
        }
        lifecycle.calls += 1;
        Ok(Self(state.clone()))
    }
}
impl Drop for InFlight {
    fn drop(&mut self) {
        self.0
            .lifecycle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .calls -= 1;
    }
}
#[tauri::command]
async fn call(
    state: tauri::State<'_, Arc<State>>,
    name: String,
    args: Value,
    progress: Channel<Value>,
) -> Result<Value, ApiError> {
    let state = state.inner().clone();
    let guard = InFlight::new(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let api = state.api()?;
        let value = api.call(&name, args, |v| {
            let _ = progress.send(v);
        })?;
        if matches!(name.as_str(), "settings.get" | "settings.set") {
            state.preferences(&value)
        }
        Ok(value)
    })
    .await
    .map_err(|_| {
        ApiError::new(
            "worker",
            "The library stopped. Reopen the app and try again.",
        )
    })?
}
/// Whether the key of the small box works. Another program may have it.
#[tauri::command]
fn hud_ready(state: tauri::State<'_, Arc<State>>) -> bool {
    #[cfg(windows)]
    return state.hud.load(Ordering::Acquire);
    #[cfg(not(windows))]
    {
        let _ = state;
        false
    }
}
#[tauri::command]
fn hud_show() {
    #[cfg(windows)]
    hud::show()
}
/// Whether the key that reads from the screen works.
#[tauri::command]
fn screen_ready(state: tauri::State<'_, Arc<State>>) -> bool {
    #[cfg(windows)]
    return state.screen.load(Ordering::Acquire);
    #[cfg(not(windows))]
    {
        let _ = state;
        false
    }
}
#[tauri::command]
fn screen_pick() {
    #[cfg(windows)]
    screen::pick()
}
/// Gives the picture away, so that it is only once in memory. Empty when there is none.
#[tauri::command]
fn screen_take(state: tauri::State<'_, Arc<State>>) -> tauri::ipc::Response {
    #[cfg(windows)]
    let shot = state.shot.lock().unwrap_or_else(|e| e.into_inner()).take();
    #[cfg(not(windows))]
    let shot = {
        let _ = state;
        None::<Vec<u8>>
    };
    tauri::ipc::Response::new(shot.unwrap_or_default())
}
/// The picture that was just pasted, where the web view keeps it to itself. Only asked for when the user pastes.
#[tauri::command]
fn pasted_picture() -> tauri::ipc::Response {
    #[cfg(target_os = "linux")]
    return tauri::ipc::Response::new(pasted::picture().unwrap_or_default());
    #[cfg(not(target_os = "linux"))]
    tauri::ipc::Response::new(Vec::new())
}
/// False when it could not be copied.
#[tauri::command]
fn screen_copy(text: String) -> bool {
    #[cfg(windows)]
    return screen::copy(&text);
    #[cfg(not(windows))]
    {
        let _ = text;
        false
    }
}
#[tauri::command]
fn data_path() -> PathBuf {
    let path = db_path();
    #[cfg(target_os = "linux")]
    if let Ok(full) = std::path::absolute(&path) {
        return full;
    }
    path
}
#[tauri::command]
async fn pick_folder() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .pick_folder()
        .await
        .map(|f| f.path().to_owned())
}
#[tauri::command]
fn open_folder(path: PathBuf) -> Result<(), String> {
    if !path.is_absolute() || !path.is_dir() {
        return Err("Choose an existing folder.".into());
    }
    open::that(path).map_err(|_| "Could not open the folder. Check its permissions.".into())
}
fn allowed(url: &tauri::Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (url.host_str() == Some("create.roblox.com")
            || (url.host_str() == Some("github.com") && url.path().starts_with("/Roblox/"))
            || (url.host_str() == Some("prod.docsiteassets.roblox.com")
                && url.path().starts_with("/assets/"))
            || (url.host_str() == Some("www.youtube.com") && url.path() == "/watch"))
}
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    let link = tauri::Url::parse(&url).map_err(|_| "Invalid link.")?;
    if !allowed(&link) {
        return Err("Only Roblox documentation links can open here.".into());
    }
    open::that(link.as_str()).map_err(|_| "Check the default browser and try again.".into())
}
fn dispatch(app: &AppHandle, action: &str) {
    let _ = app.emit("viewer-action", action);
}
fn reveal(app: &AppHandle, action: &str) {
    if !app.state::<Arc<State>>().painted.load(Ordering::Acquire) {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        // Linux desktops leave a minimized window in the taskbar when a background app asks for it. A hidden one opens.
        #[cfg(target_os = "linux")]
        if window.is_minimized().unwrap_or(false) {
            let _ = window.hide();
        }
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        dispatch(app, action);
    }
}
#[tauri::command]
fn painted(app: AppHandle) {
    app.state::<Arc<State>>()
        .painted
        .store(true, Ordering::Release);
    reveal(&app, "show");
}
#[tauri::command]
fn tray_status(app: AppHandle, state: String, busy: bool) -> Result<(), String> {
    let tray = app.tray_by_id("docs").ok_or("Tray icon unavailable.")?;
    let text = state.chars().take(100).collect::<String>();
    tray.set_tooltip(Some(&text)).map_err(|e| e.to_string())?;
    let label = if busy {
        text
    } else {
        app.state::<Arc<State>>().say(UPDATE)
    };
    let Some(items) = app.try_state::<Items>() else {
        return Ok(());
    };
    for (name, item) in &items.0 {
        if *name == UPDATE {
            item.set_text(&label)
                .and_then(|_| item.set_enabled(!busy))
                .map_err(|e| e.to_string())?
        }
    }
    Ok(())
}
/// The interface knows the languages, so it hands over what the tray and the notifications say.
#[tauri::command]
fn texts(app: AppHandle, texts: HashMap<String, String>) -> Result<(), String> {
    let state = app.state::<Arc<State>>();
    *state.texts.lock().unwrap_or_else(|e| e.into_inner()) = texts;
    let Some(items) = app.try_state::<Items>() else {
        return Ok(());
    };
    for (name, item) in &items.0 {
        item.set_text(state.say(name)).map_err(|e| e.to_string())?
    }
    Ok(())
}
/// Windows drops notifications of an identifier it does not know, which is any copy that was not installed.
#[cfg(windows)]
fn register(identifier: &str) {
    let path = format!("Software\\Classes\\AppUserModelId\\{identifier}");
    let _ = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey(path)
        .and_then(|(key, _)| key.set_value("DisplayName", &"Vision Engine Docs"));
}
#[cfg(windows)]
fn notification(app: &AppHandle, body: &str, action: &str) -> Result<(), String> {
    use tauri_winrt_notification::Toast;
    let target = action.to_owned();
    let handle = app.clone();
    Toast::new(&app.config().identifier)
        .title("Vision Engine Docs")
        .text1(body)
        .on_activated(move |_| {
            reveal(&handle, &target);
            Ok(())
        })
        .show()
        .map_err(|e| e.to_string())
}
#[cfg(not(windows))]
fn notification(app: &AppHandle, body: &str, _action: &str) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    app.notification()
        .builder()
        .title("Vision Engine Docs")
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn notify(app: AppHandle, body: String, action: String) -> Result<(), String> {
    if !app
        .state::<Arc<State>>()
        .notifications
        .load(Ordering::Acquire)
    {
        return Ok(());
    }
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(true) && w.is_focused().unwrap_or(true) {
            return Ok(());
        }
    }
    if !matches!(action.as_str(), "news" | "panel" | "app") {
        return Err("Unsupported notification target.".into());
    }
    notification(&app, &body, &action)
}
fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.hide().is_err() {
            return;
        }
        dispatch(app, "hide");
        #[cfg(target_os = "linux")]
        tray::watch_hidden(window);
        let state = app.state::<Arc<State>>();
        if state.notifications.load(Ordering::Acquire) && !state.seen.swap(true, Ordering::AcqRel) {
            if notification(app, &state.say(STILL_HERE), "tray").is_ok() {
                dispatch(app, "seen-tray");
            } else {
                state.seen.store(false, Ordering::Release)
            }
        }
    }
}
/// Takes no more calls, stops what is on its way and waits until nothing uses the library.
fn quiet(state: &State) {
    state
        .lifecycle
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .quitting = true;
    // A queued worker can enter update.run after the first cancellation request.
    while state
        .lifecycle
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .calls
        != 0
    {
        if let Some(api) = state.api.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = api.call("update.cancel", json!({}), |_| {});
            let _ = api.call("language.stop", json!({}), |_| {});
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
#[tauri::command]
fn quit(app: AppHandle) {
    let state = app.state::<Arc<State>>().inner().clone();
    if state
        .lifecycle
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .quitting
    {
        return;
    }
    std::thread::spawn(move || {
        quiet(&state);
        app.exit(0)
    });
}
fn create_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let items = vec![
        ("Open", item("open", "Open")?),
        ("Search", item("search", "Search")?),
        (UPDATE, item("update", UPDATE)?),
        ("What's new", item("news", "What's new")?),
        ("Quit", item("quit", "Quit")?),
    ];
    let entries: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> =
        items.iter().map(|(_, it)| it as _).collect();
    let menu = Menu::with_items(app, &entries)?;
    let icon = app
        .default_window_icon()
        .ok_or("Missing application icon")?
        .clone();
    TrayIconBuilder::with_id("docs")
        .icon(icon)
        .tooltip("Vision Engine Docs")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "linux"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            "quit" => quit(app.clone()),
            "update" => dispatch(app, "update"),
            "news" => reveal(app, "news"),
            "search" => reveal(app, "search"),
            _ => reveal(app, "show"),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if app.get_webview_window("main").is_some_and(|w| {
                    w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
                }) {
                    hide(app)
                } else {
                    reveal(app, "show")
                }
            }
        })
        .build(app)?;
    app.manage(Items(items));
    Ok(())
}

#[tauri::command]
fn tray_available(app: AppHandle) -> bool {
    app.tray_by_id("docs").is_some() && tray::reachable()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The direct graphics path of WebKitGTK stops redrawing the window on some graphics drivers and virtual machines.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    let builder = tauri::Builder::default();
    #[cfg(target_os = "linux")]
    let builder = builder.append_invoke_initialization_script(";window.__DOCS_LINUX__ = true;");
    builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            reveal(app, "show")
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Found::default())
        .manage(Arc::new(State::default()))
        .setup(|app| {
            #[cfg(target_os = "linux")]
            if tray::supported() {
                if let Err(error) = create_tray(app) {
                    eprintln!("Tray icon unavailable: {error}");
                }
            }
            #[cfg(not(target_os = "linux"))]
            create_tray(app)?;
            #[cfg(windows)]
            {
                register(&app.config().identifier);
                hud::start(app.handle());
                screen::start(app.handle())
            }
            // The window waits for its first picture. If none comes, an empty window still says more than no window.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                if !handle.state::<Arc<State>>().painted.load(Ordering::Acquire) {
                    painted(handle)
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let app = window.app_handle();
                if app.state::<Arc<State>>().keep.load(Ordering::Acquire)
                    && (!cfg!(target_os = "linux") || tray_available(app.clone()))
                {
                    hide(app)
                } else {
                    quit(app.clone())
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            call,
            painted,
            hud_ready,
            hud_show,
            screen_ready,
            screen_pick,
            screen_take,
            pasted_picture,
            screen_copy,
            data_path,
            pick_folder,
            open_folder,
            open_link,
            tray_status,
            tray_available,
            texts,
            notify,
            updates::app_version,
            updates::app_look,
            updates::app_download,
            updates::app_install,
            updates::app_page,
            updates::app_license,
            quit
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::allowed;
    #[test]
    fn only_documentation_links() {
        for (url, ok) in [
            ("https://create.roblox.com/docs", true),
            ("https://github.com/Roblox/creator-docs", true),
            ("http://create.roblox.com/docs", false),
            ("https://github.com/RobloxX/docs", false),
            ("https://create.roblox.com.evil.test/docs", false),
            ("https://x@create.roblox.com/docs", false),
            ("https://github.com/Roblox/../other", false),
            ("file:///tmp", false),
            ("https://prod.docsiteassets.roblox.com/assets/a.png", true),
            ("https://prod.docsiteassets.roblox.com/other", false),
            ("https://www.youtube.com/watch?v=-HYByqvW2uc", true),
            ("https://www.youtube.com/redirect?q=https://a.test", false),
        ] {
            assert_eq!(tauri::Url::parse(url).is_ok_and(|u| allowed(&u)), ok)
        }
    }
}
