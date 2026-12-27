//! New versions of the app itself. Each step waits for the reader: look, download, open the installer.
use crate::{quiet, State};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tauri::{ipc::Channel, AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Default)]
pub struct Found {
    update: Mutex<Option<Update>>,
    installer: Mutex<Option<Vec<u8>>>,
}

/// The installer puts its uninstaller beside the app. A copy from the zip file has none.
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").is_file())
}

#[tauri::command]
pub fn app_version(app: AppHandle) -> Value {
    json!({"version": app.package_info().version.to_string(), "installed": installed()})
}

#[tauri::command]
pub async fn app_look(app: AppHandle) -> Result<Value, String> {
    const FAILED: &str = "Could not look for a new version. Try again later.";
    let found = app
        .updater_builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|_| FAILED)?
        .check()
        .await;
    let update = match found {
        Ok(update) => update,
        Err(_) => return Err(FAILED.into()),
    };
    let store = app.state::<Found>();
    *store.installer.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let answer = match &update {
        None => json!({"state":"current"}),
        Some(it) => json!({
            "state": "new",
            "version": it.version,
            "notes": it.body.as_deref().unwrap_or("").chars().take(4000).collect::<String>(),
            "bytes": it.raw_json["bytes"].as_u64().unwrap_or(0),
        }),
    };
    *store.update.lock().unwrap_or_else(|e| e.into_inner()) = update;
    Ok(answer)
}

/// Fetches the installer and checks its signature. Nothing runs yet.
#[tauri::command]
pub async fn app_download(app: AppHandle, progress: Channel<Value>) -> Result<(), String> {
    let store = app.state::<Found>();
    let update = store
        .update
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or("Could not look for a new version. Try again later.")?;
    let mut here = 0u64;
    let mut told = 0u64;
    let data = update
        .download(
            |part, total| {
                here += part as u64;
                if here >= told + (1 << 18) {
                    told = here;
                    let _ = progress.send(json!({"done":here,"total":total}));
                }
            },
            || {},
        )
        .await
        .map_err(|e| match e {
            tauri_plugin_updater::Error::Minisign(_)
            | tauri_plugin_updater::Error::Base64(_)
            | tauri_plugin_updater::Error::SignatureUtf8(_) => {
                "The download is not the one that was published, so it was deleted."
            }
            _ => "The source could not be reached, try again when you are online.",
        })?;
    *store.installer.lock().unwrap_or_else(|e| e.into_inner()) = Some(data);
    Ok(())
}

/// Opens the installer in its own window and ends the app, once nothing writes to the library.
#[tauri::command]
pub async fn app_install(app: AppHandle) -> Result<(), String> {
    const FAILED: &str = "The installer could not be opened. Try again.";
    let store = app.state::<Found>();
    let update = store
        .update
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let data = store
        .installer
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let (Some(update), Some(data)) = (update, data) else {
        return Err(FAILED.into());
    };
    let state = app.state::<Arc<State>>().inner().clone();
    let waiting = state.clone();
    tauri::async_runtime::spawn_blocking(move || quiet(&waiting))
        .await
        .map_err(|_| FAILED)?;
    let done = update.install(&data).map_err(|_| FAILED.to_owned());
    if done.is_err() {
        // The app goes on as before.
        *store.installer.lock().unwrap_or_else(|e| e.into_inner()) = Some(data);
        state
            .lifecycle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .quitting = false;
    }
    done
}

/// The page of the newest version, for a copy that was not installed.
#[tauri::command]
pub fn app_page() -> Result<(), String> {
    open::that("https://github.com/coniectus/vision-engine-docs/releases/latest")
        .map_err(|_| "Check the default browser and try again.".into())
}
#[tauri::command]
pub fn app_license() -> Result<(), String> {
    open::that("https://polyformproject.org/licenses/noncommercial/1.0.0")
        .map_err(|_| "Check the default browser and try again.".into())
}
