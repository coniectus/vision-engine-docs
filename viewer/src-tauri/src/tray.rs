/// An indicator may be created even when no desktop panel displays its menu.
#[cfg(any(test, target_os = "linux"))]
fn registered(host: bool, items: &[String], connection: &str) -> bool {
    host && !connection.is_empty()
        && items
            .iter()
            .any(|item| item.split('/').next() == Some(connection))
}

#[cfg(target_os = "linux")]
fn watcher() -> Option<(bool, Vec<String>, String)> {
    use gio::glib::{variant::ToVariant, Variant};
    use std::collections::HashMap;

    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
    let reply = bus
        .call_sync(
            Some(WATCHER),
            "/StatusNotifierWatcher",
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(WATCHER,).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            500,
            None::<&gio::Cancellable>,
        )
        .ok()?;
    let (properties,) = reply.get::<(HashMap<String, Variant>,)>()?;
    Some((
        properties.get("IsStatusNotifierHostRegistered")?.get()?,
        properties.get("RegisteredStatusNotifierItems")?.get()?,
        bus.unique_name()?.to_string(),
    ))
}

#[cfg(target_os = "linux")]
pub fn supported() -> bool {
    // The indicator binding panics on first access if both runtime libraries are missing.
    watcher().is_some_and(|(host, _, _)| host)
        && std::panic::catch_unwind(|| std::sync::LazyLock::force(&libappindicator_sys::LIB))
            .is_ok()
}

#[cfg(target_os = "linux")]
pub fn reachable() -> bool {
    // AppIndicator registers the object path with the shared GIO session connection.
    watcher().is_some_and(|(host, items, name)| registered(host, &items, &name))
}

#[cfg(not(target_os = "linux"))]
pub fn reachable() -> bool {
    true
}

#[cfg(target_os = "linux")]
pub fn watch_hidden(window: tauri::WebviewWindow) {
    use tauri::Manager;
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(3));
        if window.is_visible().unwrap_or(true) {
            return;
        }
        if !reachable() {
            if window.show().is_ok() {
                super::dispatch(window.app_handle(), "show");
            } else {
                super::quit(window.app_handle().clone());
            }
            return;
        }
    });
}

#[cfg(test)]
#[test]
fn linux_tray_needs_a_host_and_our_registered_item() {
    let items = [":1.432/org/ayatana/NotificationItem/docs".to_owned()];
    assert!(registered(true, &items, ":1.432"));
    assert!(!registered(false, &items, ":1.432"));
    assert!(!registered(true, &items, ":1.43"));
    assert!(!registered(true, &[], ":1.432"));
}
