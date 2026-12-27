//! New versions of the app itself. Each step waits for the reader: look, download, open the installer.
use crate::{quiet, State};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tauri::{ipc::Channel, utils::config::BundleType, AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Default)]
pub struct Found {
    update: Mutex<Option<Update>>,
    installer: Mutex<Option<Vec<u8>>>,
}

const MANUAL: &str = "Download the new .deb file and install it with your package manager.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Installed,
    Portable,
    AppImage,
    Manual,
}

fn update_mode(linux: bool, bundle: Option<BundleType>, image: bool, uninstaller: bool) -> Mode {
    if linux {
        if matches!(bundle, Some(BundleType::AppImage)) && image {
            Mode::AppImage
        } else {
            Mode::Manual
        }
    } else if uninstaller {
        Mode::Installed
    } else {
        Mode::Portable
    }
}

fn mode(_app: &AppHandle) -> Mode {
    #[cfg(target_os = "linux")]
    {
        let env = _app.env();
        let image = env.appimage.as_deref().map(std::path::Path::new);
        let valid = image.is_some_and(|p| p.is_absolute() && p.is_file());
        update_mode(true, tauri::utils::platform::bundle_type(), valid, false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let installed =
            std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").is_file());
        update_mode(false, None, false, installed)
    }
}

fn download_size(mode: Mode, manifest: &Value) -> u64 {
    let bytes = if mode == Mode::AppImage {
        &manifest["platforms"]["linux-x86_64"]["bytes"]
    } else {
        &manifest["bytes"]
    };
    bytes.as_u64().unwrap_or(0)
}

#[tauri::command]
pub fn app_version(app: AppHandle) -> Value {
    let mode = mode(&app);
    json!({
        "version": app.package_info().version.to_string(),
        "installed": matches!(mode, Mode::Installed | Mode::AppImage),
        "manual": mode == Mode::Manual,
    })
}

#[tauri::command]
pub async fn app_look(app: AppHandle) -> Result<Value, String> {
    const FAILED: &str = "Could not look for a new version. Try again later.";
    let mode = mode(&app);
    if mode == Mode::Manual {
        return Ok(json!({"state": "manual"}));
    }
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
            "bytes": download_size(mode, &it.raw_json),
        }),
    };
    *store.update.lock().unwrap_or_else(|e| e.into_inner()) = update;
    Ok(answer)
}

/// Fetches the installer and checks its signature. Nothing runs yet.
#[tauri::command]
pub async fn app_download(app: AppHandle, progress: Channel<Value>) -> Result<(), String> {
    if mode(&app) == Mode::Manual {
        return Err(MANUAL.into());
    }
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

/// Waits for library writes before starting NSIS or replacing the AppImage.
#[tauri::command]
pub async fn app_install(app: AppHandle) -> Result<(), String> {
    let failed = if mode(&app) == Mode::AppImage {
        "Could not update the AppImage. Check folder permissions and try again."
    } else {
        "The installer could not be opened. Try again."
    };
    if mode(&app) == Mode::Manual {
        return Err(MANUAL.into());
    }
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
        return Err(failed.into());
    };
    let state = app.state::<Arc<State>>().inner().clone();
    let waiting = state.clone();
    tauri::async_runtime::spawn_blocking(move || quiet(&waiting))
        .await
        .map_err(|_| failed)?;
    let done = update.install(&data).map_err(|_| failed.to_owned());
    if done.is_ok() && cfg!(target_os = "linux") {
        app.request_restart();
    } else if done.is_err() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_updates_require_both_the_bundle_marker_and_the_image() {
        use BundleType::{AppImage, Deb};
        assert_eq!(
            update_mode(true, Some(AppImage), true, false),
            Mode::AppImage
        );
        assert_eq!(
            update_mode(true, Some(AppImage), false, false),
            Mode::Manual
        );
        for bundle in [None, Some(Deb)] {
            assert_eq!(update_mode(true, bundle.clone(), true, true), Mode::Manual);
            assert_eq!(update_mode(true, bundle, false, false), Mode::Manual);
        }
        assert_eq!(update_mode(false, None, true, false), Mode::Portable);
        assert_eq!(update_mode(false, None, false, true), Mode::Installed);
    }

    #[test]
    fn linux_size_never_uses_the_windows_download() {
        let manifest = json!({"bytes": 10, "platforms": {"linux-x86_64": {"bytes": 20}}});
        assert_eq!(download_size(Mode::Installed, &manifest), 10);
        assert_eq!(download_size(Mode::AppImage, &manifest), 20);
        assert_eq!(download_size(Mode::AppImage, &json!({"bytes": 10})), 0);
    }
}
