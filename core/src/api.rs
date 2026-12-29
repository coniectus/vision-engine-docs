use crate::{catalog::Catalog, export, language, update, Store};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    env, fmt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
};

#[derive(Debug, Clone, Serialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}
impl ApiError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            hint: None,
        }
    }
    pub(crate) fn invalid() -> Self {
        Self::new(
            "invalid",
            "Check the request name and fields and try again.",
        )
    }
}
impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message.fmt(f)
    }
}
impl std::error::Error for ApiError {}
impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        if let Some(err) = e.downcast_ref::<ApiError>() {
            return err.clone();
        }
        if let Some(rusqlite::Error::SqliteFailure(sql, _)) = e.downcast_ref::<rusqlite::Error>() {
            return match sql.code{
                rusqlite::ErrorCode::DiskFull=>Self::new("full","The disk is full, free space and try again."),
                rusqlite::ErrorCode::DatabaseBusy|rusqlite::ErrorCode::DatabaseLocked=>Self::new("busy","The library is busy, try again in a moment."),
                _=>Self::new("storage",format!("The library could not be opened or saved (SQLite {}), check the data folder and try again.",sql.extended_code))
            };
        }
        Self::new(
            "storage",
            "The library could not be read or saved, check the data folder and try again.",
        )
    }
}
impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        Self::from(anyhow::Error::from(e))
    }
}
pub fn db_path() -> PathBuf {
    if let Some(path) = env::var_os("VW_DOCS_DB").filter(|v| !v.is_empty()) {
        return path.into();
    }
    if cfg!(target_os = "linux") {
        return linux_library(
            env::var_os("XDG_DATA_HOME").map(PathBuf::from),
            env::home_dir,
        );
    }
    if let Ok(exe) = env::current_exe() {
        for p in exe.ancestors().skip(1) {
            let f = p.join("vw-docs.sqlite");
            if f.is_file() {
                return f;
            }
        }
    }
    env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/share")
        })
        .join("Vision/Engine Docs/vw-docs.sqlite")
}
/// Installed packages and AppImages share one writable library, independent of the mount point.
fn linux_library(data: Option<PathBuf>, home: impl FnOnce() -> Option<PathBuf>) -> PathBuf {
    data.filter(|path| path.as_os_str().as_encoded_bytes().starts_with(b"/"))
        .unwrap_or_else(|| home().unwrap_or_default().join(".local/share"))
        .join("Vision/Engine Docs/vw-docs.sqlite")
}

pub fn should_update_on_open(enabled: bool, last_complete: Option<i64>, now: i64) -> bool {
    enabled && last_complete.is_none_or(|at| !(0..3600).contains(&now.saturating_sub(at)))
}

pub struct Api {
    path: PathBuf,
    catalog: Mutex<Option<(i64, Arc<Catalog>)>>,
    /// One load at a time. A search during the first load waits for it instead of loading again.
    loading: Mutex<()>,
    running: AtomicU8,
    network: Arc<dyn update::Network>,
    /// One sound at a time, so many at once do not fill the memory.
    sound: Mutex<()>,
    /// One language at a time, so two requests do not write the same file.
    language: Mutex<()>,
    /// 1 while languages may arrive, 2 when the app is about to end.
    arriving: AtomicU8,
    page_limit: Option<u32>,
    disturb: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
}
struct Running<'a>(&'a AtomicU8);
impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.store(0, Ordering::Release)
    }
}
impl Api {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ApiError> {
        Self::with_network(path, Arc::new(crate::fetch::Http::default()))
    }
    pub fn with_network(
        path: impl AsRef<Path>,
        network: Arc<dyn update::Network>,
    ) -> Result<Self, ApiError> {
        let path = path.as_ref().to_owned();
        Store::open(&path)?;
        let api = Self {
            path,
            catalog: Mutex::new(None),
            loading: Mutex::new(()),
            running: AtomicU8::new(0),
            network,
            sound: Mutex::new(()),
            language: Mutex::new(()),
            arriving: AtomicU8::new(1),
            page_limit: None,
            disturb: None,
        };
        Ok(api)
    }
    /// Loads the library before anyone asks for it. An error is told by the call that needs it.
    pub fn warm(&self) {
        let _ = self.follow();
    }
    fn catalog(&self, s: &Store) -> Result<Arc<Catalog>, ApiError> {
        let revision = s.state("revision")?.as_i64().unwrap_or(0);
        let cached = self
            .catalog
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some((v, c)) = cached {
            // While an update runs, it renews the catalog itself and readers never wait for that.
            if v == revision || self.running.load(Ordering::Acquire) != 0 {
                return Ok(c);
            }
        }
        self.renew(s, revision)
    }
    fn renew(&self, s: &Store, revision: i64) -> Result<Arc<Catalog>, ApiError> {
        let _one = self.loading.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((v, c)) = &*self.catalog.lock().unwrap_or_else(|p| p.into_inner()) {
            if *v == revision {
                return Ok(c.clone());
            }
        }
        let c = Arc::new(Catalog::load(s)?);
        *self.catalog.lock().unwrap_or_else(|p| p.into_inner()) = Some((revision, c.clone()));
        Ok(c)
    }
    /// Loads what an update just saved, before anyone is told that it is there.
    fn follow(&self) -> Result<(), ApiError> {
        let store = self.connect()?;
        store.conn.execute_batch("BEGIN")?;
        let revision = store.state("revision")?.as_i64().unwrap_or(0);
        let known = self
            .catalog
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .map(|c| c.0);
        if known != Some(revision) {
            self.renew(&store, revision)?;
        }
        Ok(())
    }
    fn connect(&self) -> Result<Store, ApiError> {
        let store = Store::connect(&self.path)?;
        if let Some(pages) = self.page_limit {
            store.conn.pragma_update(None, "max_page_count", pages)?;
        }
        Ok(store)
    }
    /// Lets writing fail as on a full disk once the library has this many pages.
    #[doc(hidden)]
    pub fn limit_pages(&mut self, pages: Option<u32>) {
        self.page_limit = pages
    }
    /// Asks this again and again while an update works on the library. True breaks the current step.
    #[doc(hidden)]
    pub fn disturb(&mut self, ask: impl Fn() -> bool + Send + Sync + 'static) {
        self.disturb = Some(Arc::new(ask))
    }
    /// The bytes of one sound of a page. Nothing of it is kept.
    fn sound(&self, url: &str, chosen: &Value) -> Result<Value, ApiError> {
        use crate::text::{media_address, media_format, media_kind, MediaKind};
        use base64::Engine;
        if chosen["show"] != true || chosen["sounds"] != true {
            return Err(ApiError::new(
                "off",
                "Sounds are off. Turn them on in the settings first.",
            ));
        }
        if media_address(url, "").as_deref() != Some(url)
            || media_kind(url) != Some(MediaKind::Sound)
        {
            return Err(ApiError::new(
                "source",
                "This is not the address of a sound of the documentation, so it was not opened.",
            ));
        }
        let _one = self.sound.lock().unwrap_or_else(|p| p.into_inner());
        let data = self.network.get_sound(url, &AtomicU8::new(1))?;
        if data.len() > crate::fetch::SOUND_LIMIT {
            return Err(ApiError::new("size", "The sound is larger than 20 MB."));
        }
        let kind = match media_format(&data) {
            Some((MediaKind::Sound, kind)) => kind,
            // Many sounds have the general mark of this container.
            Some((_, "video/mp4")) => "audio/mp4",
            _ => {
                return Err(ApiError::new(
                    "type",
                    "The file is not a sound, so it was not used.",
                ))
            }
        };
        Ok(
            json!({"type":kind,"bytes":data.len(),"data":base64::engine::general_purpose::STANDARD.encode(&data)}),
        )
    }
    pub fn call(
        &self,
        name: &str,
        args: Value,
        mut progress: impl FnMut(Value),
    ) -> Result<Value, ApiError> {
        if !args.is_object() {
            return Err(ApiError::invalid());
        }
        if name == "language.stop" {
            self.arriving.store(2, Ordering::Release);
            return Ok(json!({"stopped":true}));
        }
        if name == "update.cancel" {
            return Ok(
                json!({"cancelled":self.running.compare_exchange(1,2,Ordering::AcqRel,Ordering::Acquire).is_ok()}),
            );
        }
        let store = self.connect()?;
        let field = |k: &str| args[k].as_str().ok_or_else(ApiError::invalid);
        match name {
            "update.run" | "update.check" | "update.undo" => {
                self.running
                    .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                    .map_err(|_| {
                        ApiError::new(
                            "busy",
                            "An update is running, wait for it to finish or stop it.",
                        )
                    })?;
                let _guard = Running(&self.running);
                if name == "update.undo" {
                    update::undo(&store, field("id")?)?;
                    self.follow()?;
                    return Ok(store.status(&self.path)?);
                }
                if let Some(ask) = self.disturb.clone() {
                    store.conn.progress_handler(200, Some(move || ask()));
                }
                update::run(
                    &store,
                    self.network.as_ref(),
                    &self.running,
                    name == "update.check",
                    &args,
                    &mut |step: Value| {
                        if step["step"] == "done" {
                            // A failure here only means that the next reader loads it.
                            let _ = self.follow();
                        }
                        progress(step)
                    },
                )
            }
            "media.sound" => {
                let chosen = settings(&store, None)?["media"].take();
                drop(store);
                self.sound(field("url")?, &chosen)
            }
            "language.list" => Ok(language::list(&self.path)),
            "language.load" => {
                drop(store);
                let _one = self.language.lock().unwrap_or_else(|p| p.into_inner());
                self.arriving.store(1, Ordering::Release);
                language::load(
                    &self.path,
                    self.network.as_ref(),
                    field("code")?,
                    &self.arriving,
                    &mut progress,
                )
            }
            "language.file" => language::file(&self.path, field("code")?, field("part")?),
            "language.remove" => {
                drop(store);
                let _one = self.language.lock().unwrap_or_else(|p| p.into_inner());
                language::remove(&self.path, field("code")?)
            }
            "settings.set" => settings(&store, Some(&args["changes"])),
            _ => {
                store.conn.execute_batch("BEGIN")?;
                match name {
                    "status" => Ok(store.status(&self.path)?),
                    "settings.get" => settings(&store, None),
                    "update.history" => Ok(update::history(&store)?),
                    "releases" => Ok(update::releases(&store)?),
                    "release" => Ok(update::release(
                        &store,
                        args["release"]
                            .as_u64()
                            .and_then(|n| u32::try_from(n).ok())
                            .ok_or_else(ApiError::invalid)?,
                        |r| {
                            let catalog = self.catalog(&store);
                            catalog.is_ok_and(|c| c.restricted(r))
                        },
                    )?),
                    "search" => self.catalog(&store)?.search(&args),
                    "browse" => self
                        .catalog(&store)?
                        .browse(field("kind")?, args["hidden"] == true),
                    "entry" => Ok(self.catalog(&store)?.entry(field("kind")?, field("name")?)),
                    "web.list" => crate::web::list(&store),
                    "web.entry" => crate::web::entry(&store, field("id")?),
                    "example" => Ok(self
                        .catalog(&store)?
                        .example(field("name")?, args["member"].as_str().unwrap_or_default())),
                    "examples" => Ok(self.catalog(&store)?.examples(
                        args["q"].as_str().unwrap_or_default(),
                        args["limit"].as_u64().unwrap_or(30).min(5000) as usize,
                    )),
                    "explain" => self
                        .catalog(&store)?
                        .explain(field("text")?, args["side"].as_str().unwrap_or_default()),
                    "map" => Ok(self.catalog(&store)?.map(field("name")?)),
                    n if n.starts_with("export.") => export::call(&store, name, &args),
                    _ => Err(ApiError::invalid()),
                }
            }
        }
    }
}
/// Which media a page shows. Anything unknown or missing is as it comes with the app.
fn media(saved: &Value) -> Value {
    let mut out = json!({"show":false,"pictures":true,"animations":true,"videos":true,"sounds":true,"youtube":false});
    for (key, value) in out.as_object_mut().into_iter().flatten() {
        if let Some(chosen) = saved[key.as_str()].as_bool() {
            *value = json!(chosen)
        }
    }
    out
}
fn settings(s: &Store, changes: Option<&Value>) -> Result<Value, ApiError> {
    let mut value = json!({"updateOnOpen":true,"dailyInTray":false,"keepInTray":true,"notifications":true,"theme":"dark","language":"","textScale":1.0,"showHidden":false,"hud":true,"hudKeys":"Ctrl+Shift+F8","screen":false,"screenKeys":"Ctrl+Shift+F9","recent":[],"pinned":[],"seen":{}});
    if changes.is_some() {
        s.conn.execute_batch("BEGIN IMMEDIATE")?
    }
    if let Some(saved) = s.state("settings")?.as_object() {
        for (k, v) in saved {
            value[k] = v.clone()
        }
    }
    value["media"] = media(&value["media"]);
    let before_media = value["media"].clone();
    if let Some(changes) = changes {
        for (k, v) in changes.as_object().ok_or_else(ApiError::invalid)? {
            let valid = match k.as_str() {
                "updateOnOpen" | "dailyInTray" | "keepInTray" | "notifications" | "showHidden"
                | "hud" | "screen" => v.is_boolean(),
                "theme" | "language" => v.is_string(),
                "hudKeys" | "screenKeys" => v.as_str().and_then(crate::keys::parse).is_some(),
                "textScale" => v.as_f64().is_some_and(|f| f > 0.0),
                "recent" | "pinned" => v.is_array(),
                "media" => v.is_object(),
                "seen" => true,
                _ => false,
            };
            if !valid {
                return Err(ApiError::invalid());
            }
            value[k] = v.clone();
            if k == "media" {
                // A change may name only one of them.
                let mut all = before_media.clone();
                for (k, v) in v.as_object().into_iter().flatten() {
                    all[k] = v.clone()
                }
                value[k] = media(&all)
            }
        }
        s.set("settings", &value)?;
        s.conn.execute_batch("COMMIT")?;
    }
    Ok(value)
}

#[cfg(test)]
#[test]
fn linux_library_uses_absolute_xdg_paths_only() {
    let home = || Some(PathBuf::from("/accounts/test"));
    for data in [None, Some(""), Some("relative"), Some("C:/data")] {
        assert_eq!(
            linux_library(data.map(PathBuf::from), home),
            PathBuf::from("/accounts/test/.local/share/Vision/Engine Docs/vw-docs.sqlite")
        );
    }
    assert_eq!(
        linux_library(Some("/data".into()), || panic!("no home needed")),
        PathBuf::from("/data/Vision/Engine Docs/vw-docs.sqlite")
    );
}
