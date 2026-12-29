use crate::model::*;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS classes (
    name            TEXT PRIMARY KEY,
    superclass      TEXT,
    memory_category TEXT,
    flags           TEXT NOT NULL DEFAULT '',
    thread_safety   TEXT,
    preferred_name  TEXT
);
CREATE TABLE IF NOT EXISTS members (
    id             INTEGER PRIMARY KEY,
    class_name     TEXT NOT NULL,
    kind           TEXT NOT NULL,
    name           TEXT NOT NULL,
    signature      TEXT NOT NULL DEFAULT '',
    category       TEXT,
    default_value  TEXT,
    security       TEXT NOT NULL DEFAULT '',
    capabilities   TEXT NOT NULL DEFAULT '',
    flags          TEXT NOT NULL DEFAULT '',
    thread_safety  TEXT,
    preferred_name TEXT
);
CREATE INDEX IF NOT EXISTS members_class ON members (class_name);
CREATE INDEX IF NOT EXISTS members_name ON members (name COLLATE NOCASE);
CREATE TABLE IF NOT EXISTS enums (
    name  TEXT PRIMARY KEY,
    flags TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS enum_items (
    id           INTEGER PRIMARY KEY,
    enum_name    TEXT NOT NULL,
    name         TEXT NOT NULL,
    value        INTEGER NOT NULL,
    flags        TEXT NOT NULL DEFAULT '',
    legacy_names TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS enum_items_enum ON enum_items (enum_name);
CREATE TABLE IF NOT EXISTS doc_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS doc_entries (
    id                  INTEGER PRIMARY KEY,
    kind                TEXT NOT NULL,
    name                TEXT NOT NULL,
    summary             TEXT NOT NULL DEFAULT '',
    description         TEXT NOT NULL DEFAULT '',
    code_samples        TEXT NOT NULL DEFAULT '[]',
    tags                TEXT NOT NULL DEFAULT '',
    deprecation_message TEXT NOT NULL DEFAULT '',
    memory_category     TEXT,
    inherits            TEXT NOT NULL DEFAULT '',
    UNIQUE(kind, name)
);
CREATE INDEX IF NOT EXISTS doc_entries_kind_name ON doc_entries (kind, name COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS doc_entries_name ON doc_entries (name COLLATE NOCASE);
CREATE TABLE IF NOT EXISTS doc_members (
    id                  INTEGER PRIMARY KEY,
    owner_kind          TEXT NOT NULL,
    owner_name          TEXT NOT NULL,
    member_name         TEXT NOT NULL,
    raw_name            TEXT NOT NULL DEFAULT '',
    member_kind         TEXT NOT NULL DEFAULT '',
    summary             TEXT NOT NULL DEFAULT '',
    description         TEXT NOT NULL DEFAULT '',
    code_samples        TEXT NOT NULL DEFAULT '[]',
    tags                TEXT NOT NULL DEFAULT '',
    deprecation_message TEXT NOT NULL DEFAULT '',
    member_type         TEXT
);
CREATE INDEX IF NOT EXISTS doc_members_owner ON doc_members (owner_name COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS doc_members_lookup ON doc_members (owner_name COLLATE NOCASE, member_name COLLATE NOCASE);
CREATE TABLE IF NOT EXISTS release_pages (
    release        INTEGER PRIMARY KEY,
    url            TEXT NOT NULL,
    title          TEXT NOT NULL,
    previous       TEXT,
    last_updated   TEXT,
    content_sha256 TEXT NOT NULL,
    note_count     INTEGER NOT NULL,
    content_json   TEXT NOT NULL,
    fetched_at     INTEGER NOT NULL,
    mark           TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS doc_signatures(id INTEGER PRIMARY KEY,parameters TEXT NOT NULL,returns TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS doc_paths(id INTEGER PRIMARY KEY,path TEXT NOT NULL,fingerprint TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS web_actions(id TEXT PRIMARY KEY,data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS progress(key TEXT PRIMARY KEY,value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS changes(release INTEGER PRIMARY KEY,data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS jobs(id INTEGER PRIMARY KEY AUTOINCREMENT,at INTEGER NOT NULL,parts TEXT NOT NULL,summary TEXT NOT NULL,can_undo INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS staged_pages(release INTEGER PRIMARY KEY,data TEXT NOT NULL,at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS sample_pages(path TEXT PRIMARY KEY,fingerprint TEXT NOT NULL,data TEXT NOT NULL,at INTEGER NOT NULL,missing INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS history_dumps (
    version        TEXT PRIMARY KEY,
    commit_sha     TEXT NOT NULL,
    committed_at   TEXT NOT NULL,
    fetched_at     INTEGER NOT NULL,
    content_sha256 TEXT NOT NULL,
    bytes          INTEGER NOT NULL,
    gzipped_data   BLOB NOT NULL
);
";
#[derive(Debug, Clone, Copy)]
pub struct Counts {
    pub classes: i64,
    pub members: i64,
    pub enums: i64,
    pub enum_items: i64,
}
pub struct Store {
    pub(crate) conn: Connection,
}
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum RawStoredSample {
    Structured(crate::creator_docs::DocCodeSample),
    String(String),
}

fn parse_stored_samples(
    json_str: &str,
) -> rusqlite::Result<(Vec<String>, Vec<crate::creator_docs::DocCodeSample>)> {
    let raw: Vec<RawStoredSample> = serde_json::from_str(json_str).map_err(bad_json)?;
    let mut code_samples = Vec::new();
    let mut samples = Vec::new();
    for item in raw {
        match item {
            RawStoredSample::Structured(s) => {
                if s.resolved
                    && !s.code.trim().is_empty()
                    && !crate::creator_docs::is_bare_id(&s.code)
                {
                    code_samples.push(s.code.clone());
                }
                samples.push(s);
            }
            RawStoredSample::String(code) => {
                if crate::creator_docs::is_bare_id(&code) {
                    samples.push(crate::creator_docs::DocCodeSample {
                        id: code.clone(),
                        title: crate::creator_docs::humanize_id(&code),
                        code: String::new(),
                        resolved: false,
                        description: String::new(),
                    });
                } else {
                    code_samples.push(code.clone());
                    samples.push(crate::creator_docs::DocCodeSample {
                        id: String::new(),
                        title: "Example".to_string(),
                        code,
                        resolved: true,
                        description: String::new(),
                    });
                }
            }
        }
    }
    Ok((code_samples, samples))
}

fn caveats(flags: &str, thread_safety: Option<String>, preferred_name: Option<String>) -> Caveats {
    Caveats {
        flags: split_list(flags),
        thread_safety,
        preferred_name,
    }
}

fn split_list(s: &str) -> Vec<String> {
    s.split(',')
        .filter(|x| !x.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether programs that are no debug build are refused as well.
static STRICT: AtomicBool = AtomicBool::new(cfg!(debug_assertions));
static ALLOWED: AtomicBool = AtomicBool::new(false);

/// Refuses to write to a library in a source folder from now on, as debug builds always do.
pub fn protect_original() {
    STRICT.store(true, Ordering::Relaxed)
}
/// Allows that for this process. `VW_DOCS_ALLOW_ORIGINAL=1` does the same.
pub fn allow_original() {
    ALLOWED.store(true, Ordering::Relaxed)
}
/// A library directly in the folder of this source code.
fn is_original(path: &Path) -> bool {
    let full = path.canonicalize().or_else(|_| std::path::absolute(path));
    let full = full.unwrap_or_else(|_| path.to_owned());
    full.parent().is_some_and(|dir| {
        dir.join("Cargo.toml").is_file() && dir.join("core/src/store.rs").is_file()
    })
}
fn ensure_not_original(path: &Path) -> Result<()> {
    let allowed = ALLOWED.load(Ordering::Relaxed)
        || !STRICT.load(Ordering::Relaxed)
        || std::env::var_os("VW_DOCS_ALLOW_ORIGINAL").is_some_and(|v| v == "1");
    if allowed || !is_original(path) {
        return Ok(());
    }
    let text = format!("{} is the original library in the source folder, so it was not opened for writing. Name a copy with --db or VW_DOCS_DB. To write to the original, add --allow-original or set VW_DOCS_ALLOW_ORIGINAL=1.", path.display());
    Err(crate::api::ApiError::new("original", text).into())
}

impl Store {
    /// Opens or creates the library. A file from before the rebuild is copied beside itself first, a file
    /// that is no library is moved aside. Neither is lost.
    pub fn open(path: &Path) -> Result<Self> {
        ensure_not_original(path)?;
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        match Self::prepare(path) {
            Err(e) if unreadable(&e) => {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let aside = beside(path, &format!("unreadable-{stamp}"));
                std::fs::rename(path, &aside)?;
                // The journal belongs to the old file and would damage a new one.
                for end in ["-wal", "-shm"] {
                    let name = |p: &Path| std::path::PathBuf::from(format!("{}{end}", p.display()));
                    if name(path).exists() {
                        std::fs::rename(name(path), name(&aside))?;
                    }
                }
                Self::prepare(path)
            }
            other => other,
        }
    }
    fn prepare(path: &Path) -> Result<Self> {
        let store = Self::connect(path)?;
        let has = |table: &str| -> rusqlite::Result<bool> {
            store.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?)",
                [table],
                |r| r.get(0),
            )
        };
        if has("classes")? && !has("progress")? {
            let copy = beside(path, "before-rebuild");
            if !copy.exists() {
                let part = beside(path, "before-rebuild-part");
                if part.exists() {
                    std::fs::remove_file(&part)?;
                }
                store
                    .conn
                    .execute("VACUUM INTO ?", [part.to_string_lossy()])?;
                std::fs::rename(&part, &copy)?;
            }
        }
        store.conn.pragma_update(None, "journal_mode", "WAL")?;
        // One step, so a process that ends in between leaves the old layout as it was.
        store
            .conn
            .execute_batch(&format!("BEGIN IMMEDIATE;{SCHEMA}COMMIT;"))?;
        Ok(store)
    }
    pub(crate) fn connect(path: &Path) -> Result<Self> {
        ensure_not_original(path)?;
        // Without addresses like `file:`, which would hide the folder.
        let flags = rusqlite::OpenFlags::default() - rusqlite::OpenFlags::SQLITE_OPEN_URI;
        let conn = Connection::open_with_flags(path, flags)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Ok(Self { conn })
    }
    pub fn open_read_only(path: &Path) -> Result<Self> {
        Ok(Self {
            conn: Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?,
        })
    }
    pub fn doc_meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM doc_meta WHERE key=?", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub(crate) fn state(&self, key: &str) -> Result<Value> {
        let s: Option<String> = self
            .conn
            .query_row("SELECT value FROM progress WHERE key=?", [key], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(match s {
            Some(data) => serde_json::from_str(&data)?,
            None => Value::Null,
        })
    }
    pub(crate) fn set(&self, key: &str, value: &Value) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO progress VALUES(?,?)",
            params![key, value.to_string()],
        )?;
        Ok(())
    }
    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// The engine reference exactly as it was downloaded, for the newest few versions.
    #[cfg(feature = "package")]
    pub(crate) fn raw_dump(&self, sha: &str) -> Result<Option<Vec<u8>>> {
        use std::io::Read;
        let packed: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT gzipped_data FROM history_dumps WHERE content_sha256=?",
                [sha],
                |r| r.get(0),
            )
            .optional()?;
        let Some(packed) = packed else {
            return Ok(None);
        };
        let mut raw = Vec::new();
        flate2::read::GzDecoder::new(packed.as_slice()).read_to_end(&mut raw)?;
        Ok(Some(raw))
    }
    #[cfg(feature = "package")]
    pub(crate) fn raw_dumps(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT content_sha256 FROM history_dumps")?;
        let list = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(list)
    }

    pub fn counts(&self) -> Result<Counts> {
        let n = |table: &str| -> Result<i64> {
            Ok(self
                .conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?)
        };
        Ok(Counts {
            classes: n("classes")?,
            members: n("members")?,
            enums: n("enums")?,
            enum_items: n("enum_items")?,
        })
    }

    pub fn load_dump(&self) -> anyhow::Result<crate::model::Dump> {
        let version = self.meta("dump_version")?.unwrap_or_default();

        let mut stmt_members = self.conn.prepare(
            "SELECT class_name, kind, name, signature, category, default_value,
                    security, capabilities, flags, thread_safety, preferred_name
               FROM members ORDER BY id ASC",
        )?;
        let member_rows = stmt_members.query_map([], |r| {
            let class_name: String = r.get(0)?;
            let kind_str: String = r.get(1)?;
            let flags: String = r.get(8)?;
            let caps: String = r.get(7)?;
            let member = Member {
                class: class_name.clone(),
                kind: MemberKind::parse(&kind_str).ok_or(rusqlite::Error::InvalidQuery)?,
                name: r.get(2)?,
                signature: r.get(3)?,
                category: r.get(4)?,
                default_value: r.get(5)?,
                security: r.get(6)?,
                capabilities: split_list(&caps),
                caveats: caveats(&flags, r.get(9)?, r.get(10)?),
            };
            Ok((class_name, member))
        })?;

        let mut members_map: std::collections::HashMap<String, Vec<Member>> =
            std::collections::HashMap::new();
        for row in member_rows {
            let (cname, m) = row?;
            members_map.entry(cname).or_default().push(m);
        }

        let mut stmt_classes = self.conn.prepare(
            "SELECT name, superclass, memory_category, flags, thread_safety, preferred_name
               FROM classes ORDER BY rowid ASC",
        )?;
        let classes = stmt_classes
            .query_map([], |r| {
                let name: String = r.get(0)?;
                let flags: String = r.get(3)?;
                let class_caveats = caveats(&flags, r.get(4)?, r.get(5)?);
                Ok((name, r.get(1)?, r.get(2)?, class_caveats))
            })?
            .collect::<rusqlite::Result<Vec<(String, Option<String>, Option<String>, Caveats)>>>(
            )?;

        let mut class_models = Vec::with_capacity(classes.len());
        for (name, superclass, memory_category, class_caveats) in classes {
            let members = members_map.remove(&name).unwrap_or_default();
            class_models.push(Class {
                name,
                superclass,
                memory_category,
                caveats: class_caveats,
                members,
            });
        }

        let mut stmt_items = self.conn.prepare(
            "SELECT enum_name, name, value, flags, legacy_names
               FROM enum_items ORDER BY id ASC",
        )?;
        let item_rows = stmt_items.query_map([], |r| {
            let enum_name: String = r.get(0)?;
            let flags: String = r.get(3)?;
            let legacy: String = r.get(4)?;
            let item = EnumItem {
                name: r.get(1)?,
                value: r.get(2)?,
                caveats: caveats(&flags, None, None),
                legacy_names: split_list(&legacy),
            };
            Ok((enum_name, item))
        })?;

        let mut items_map: std::collections::HashMap<String, Vec<EnumItem>> =
            std::collections::HashMap::new();
        for row in item_rows {
            let (ename, item) = row?;
            items_map.entry(ename).or_default().push(item);
        }

        let mut stmt_enums = self
            .conn
            .prepare("SELECT name, flags FROM enums ORDER BY rowid ASC")?;
        let enum_rows = stmt_enums
            .query_map([], |r| {
                let name: String = r.get(0)?;
                let flags: String = r.get(1)?;
                let enum_caveats = caveats(&flags, None, None);
                Ok((name, enum_caveats))
            })?
            .collect::<rusqlite::Result<Vec<(String, Caveats)>>>()?;

        let mut enum_models = Vec::with_capacity(enum_rows.len());
        for (name, enum_caveats) in enum_rows {
            let items = items_map.remove(&name).unwrap_or_default();
            enum_models.push(Enum {
                name,
                caveats: enum_caveats,
                items,
            });
        }

        Ok(crate::model::Dump {
            version,
            classes: class_models,
            enums: enum_models,
        })
    }
    pub fn load_creator_docs(&self) -> anyhow::Result<crate::creator_docs::CreatorDocsDump> {
        let mut stmt_members = self.conn.prepare(
            "SELECT owner_kind, owner_name, member_name, raw_name, member_kind, summary,
                    description, code_samples, tags, deprecation_message, member_type
                ,parameters,returns FROM doc_members LEFT JOIN doc_signatures USING(id) ORDER BY id ASC",
        )?;
        let member_rows = stmt_members.query_map([], |r| {
            let owner_kind: String = r.get(0)?;
            let owner_name: String = r.get(1)?;
            let member_name: String = r.get(2)?;
            let raw_name: String = r.get(3)?;
            let member_kind: String = r.get(4)?;
            let summary: String = r.get(5)?;
            let description: String = r.get(6)?;
            let samples_json: String = r.get(7)?;
            let tags_str: String = r.get(8)?;
            let deprecation_message: String = r.get(9)?;
            let member_type: Option<String> = r.get(10)?;
            let (code_samples, samples) = parse_stored_samples(&samples_json)?;
            let member = crate::creator_docs::DocMember {
                owner_kind: owner_kind.clone(),
                owner_name: owner_name.clone(),
                name: member_name,
                raw_name,
                member_kind,
                summary,
                description,
                code_samples,
                samples,
                tags: split_list(&tags_str),
                deprecation_message,
                member_type,
                parameters: json_field(r, 11)?,
                returns: json_field(r, 12)?,
            };
            Ok(((owner_kind, owner_name), member))
        })?;

        let mut members_map: std::collections::HashMap<
            (String, String),
            Vec<crate::creator_docs::DocMember>,
        > = std::collections::HashMap::new();
        for row in member_rows {
            let (key, m) = row?;
            members_map.entry(key).or_default().push(m);
        }

        let mut stmt_entries = self.conn.prepare(
            "SELECT kind, name, summary, description, code_samples, tags,
                    deprecation_message, memory_category, inherits
                ,path,fingerprint FROM doc_entries LEFT JOIN doc_paths USING(id) ORDER BY id ASC",
        )?;
        let entry_rows = stmt_entries.query_map([], |r| {
            let kind: String = r.get(0)?;
            let name: String = r.get(1)?;
            let summary: String = r.get(2)?;
            let description: String = r.get(3)?;
            let samples_json: String = r.get(4)?;
            let tags_str: String = r.get(5)?;
            let deprecation_message: String = r.get(6)?;
            let memory_category: Option<String> = r.get(7)?;
            let inherits_str: String = r.get(8)?;
            let (code_samples, samples) = parse_stored_samples(&samples_json)?;
            Ok((
                kind,
                name,
                summary,
                description,
                code_samples,
                samples,
                tags_str,
                deprecation_message,
                memory_category,
                inherits_str,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, Option<String>>(10)?,
            ))
        })?;

        let mut entities = Vec::new();
        for row in entry_rows {
            let (
                kind,
                name,
                summary,
                description,
                code_samples,
                samples,
                tags_str,
                deprecation_message,
                memory_category,
                inherits_str,
                path,
                fingerprint,
            ) = row?;
            let members = members_map
                .remove(&(kind.clone(), name.clone()))
                .unwrap_or_default();
            entities.push(crate::creator_docs::DocEntity {
                kind,
                name,
                summary,
                description,
                code_samples,
                samples,
                tags: split_list(&tags_str),
                deprecation_message,
                memory_category,
                inherits: split_list(&inherits_str),
                path: path.unwrap_or_default(),
                fingerprint: fingerprint.unwrap_or_default(),
                members,
                interactive: false,
            });
        }

        Ok(crate::creator_docs::CreatorDocsDump {
            entities,
            parse_errors: Vec::new(),
            web: crate::web::load(self)?,
        })
    }
    pub(crate) fn status(&self, path: &Path) -> Result<Value> {
        let counts = self.counts()?;
        let count = |k: &str| {
            self.conn.query_row(
                "SELECT count(*) FROM doc_entries WHERE lower(kind)=?",
                [k],
                |r| r.get::<_, i64>(0),
            )
        };
        let (release, n): (Option<u32>, i64) =
            self.conn
                .query_row("SELECT max(release),count(*) FROM release_pages", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
        let at=self.conn.query_row("SELECT max(t) FROM (SELECT cast(value AS INTEGER) t FROM meta WHERE key='synced_at' UNION ALL SELECT cast(value AS INTEGER) FROM doc_meta WHERE key='synced_at' UNION ALL SELECT max(fetched_at) FROM release_pages)",[],|r|r.get::<_,Option<i64>>(0))?;
        Ok(
            json!({"ready":counts.classes>0,"engineVersion":self.meta("engine_version")?,
          "docsCommit":self.doc_meta("commit_sha")?,"docsDate":self.doc_meta("date")?,"latestRelease":release,"updatedAt":at,
          "dbBytes":std::fs::metadata(path)?.len(),"counts":{"classes":counts.classes,"members":counts.members,"enums":counts.enums,
          "datatypes":count("datatype")?,"libraries":count("library")?,"globals":count("global")?,"guides":count("guide")?,
          "samples":self.doc_meta("resolved_samples")?.map(|s|s.parse::<usize>()).transpose()?.unwrap_or(0),"releases":n},"lastCheck":self.state("lastCheck")?}),
        )
    }
}
fn unreadable(e: &anyhow::Error) -> bool {
    matches!(e.downcast_ref::<rusqlite::Error>(), Some(rusqlite::Error::SqliteFailure(f, _))
        if matches!(f.code, rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt))
}
fn beside(path: &Path, word: &str) -> std::path::PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}.{word}.sqlite"))
}
fn bad_json(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
}
fn json_field<T: serde::de::DeserializeOwned + Default>(
    row: &rusqlite::Row<'_>,
    i: usize,
) -> rusqlite::Result<T> {
    Ok(row
        .get::<_, Option<String>>(i)?
        .map(|s| serde_json::from_str(&s))
        .transpose()
        .map_err(bad_json)?
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg_attr(
        not(debug_assertions),
        ignore = "a finished app writes to its own library"
    )]
    fn a_library_in_a_source_folder_is_only_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sqlite");
        drop(Store::open(&path).unwrap());
        std::fs::create_dir_all(dir.path().join("core/src")).unwrap();
        std::fs::write(dir.path().join("core/src/store.rs"), "").unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();
        let before = std::fs::read(&path).unwrap();
        for way in [
            path.clone(),
            dir.path().join("core/../a.sqlite"),
            dir.path().join("new.sqlite"),
        ] {
            for error in [Store::open(&way).err(), Store::connect(&way).err()] {
                let error = crate::api::ApiError::from(error.expect("refused"));
                assert_eq!(error.code, "original", "{way:?}");
                assert!(error.message.contains("--allow-original"));
            }
        }
        assert!(!dir.path().join("new.sqlite").exists());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(Store::open_read_only(&path).is_ok());
        // The folders below are free for copies.
        assert!(Store::open(&dir.path().join("core/a.sqlite")).is_ok())
    }
}
