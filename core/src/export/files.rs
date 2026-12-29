use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static WRITE_SEQ: AtomicU64 = AtomicU64::new(0);

/// True when there is a package to export.
pub(super) fn has_package(store: &Store) -> bool {
    crate::published(store).is_some() || published().is_ok()
}
fn published() -> Result<PathBuf, ApiError> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        roots.extend(exe.ancestors().skip(1).map(Path::to_path_buf))
    }
    #[cfg(feature = "package")]
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
    roots
        .into_iter()
        .map(|p| p.join("pkg/published"))
        .find(|p| p.join("latest.json").is_file())
        .ok_or_else(|| error("Place the published Vision package in pkg/published beside the app."))
}

pub(super) fn package(store: &Store) -> Result<Bundle, ApiError> {
    let dir = match crate::published(store) {
        Some(p) => p,
        None => published()?,
    };
    let mut files = Vec::new();
    let bad = || {
        error("The published package is incomplete or damaged, finish publishing it and try again.")
    };
    let latest = fs::read(dir.join("latest.json")).map_err(|_| bad())?;
    let info: Value = serde_json::from_slice(&latest).map_err(|_| bad())?;
    let version = info["source"]["apiDump"]["robloxVersion"]
        .as_str()
        .filter(|v| !v.is_empty())
        .unwrap_or("unknown")
        .to_owned();
    let engine = store.meta("engine_version")?;
    let number = |v: &str| {
        v.split('.')
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()
    };
    let version = match engine {
        Some(current) if !current.is_empty() && current != version => {
            let relation = match (number(&version), number(&current)) {
                (Some(a), Some(b)) if a < b => "older than",
                _ => "different from",
            };
            format!("{version} ({relation} library {current})")
        }
        _ => version,
    };
    let mut count = 0;
    for (key, file) in [
        ("package", "roblox-engine-api.vdp.json"),
        ("facts", "roblox-engine-api.facts.json"),
    ] {
        if info[key]["file"] != file {
            return Err(bad());
        }
        let data = fs::read(dir.join(file)).map_err(|_| bad())?;
        if info[key]["sha256"] != format!("{:x}", Sha256::digest(&data)) {
            return Err(bad());
        }
        if key == "package" {
            #[derive(serde::Deserialize)]
            struct Package {
                classes: Vec<serde::de::IgnoredAny>,
                enums: Vec<serde::de::IgnoredAny>,
            }
            let pkg: Package = serde_json::from_slice(&data).map_err(|_| bad())?;
            count = pkg.classes.len() + pkg.enums.len();
            if count == 0 {
                return Err(bad());
            }
        }
        files.push((file.into(), data))
    }
    files.push(("latest.json".into(), latest));
    Ok(Bundle {
        files,
        count,
        version,
        example: example(
            "javascript",
            r#"const api = require("./roblox-engine-api.vdp.json");
const part = api.classes.find(c => c.name === "Part");
console.log(part.superclass);"#,
            "Read Part's parent class from the published package.",
        ),
    })
}

fn check(path: &Path) -> io::Result<Option<fs::Metadata>> {
    let meta = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other(
                "Choose a folder without junctions or links",
            ));
        }
    }
    if meta.is_symlink() {
        return Err(io::Error::other("Choose a folder without links"));
    }
    Ok(Some(meta))
}

pub(super) fn write(store: &Store, folder: &str, b: &Bundle) -> io::Result<Value> {
    let dir = Path::new(folder);
    if dir
        .components()
        .any(|v| matches!(v, std::path::Component::ParentDir))
    {
        return Err(io::Error::other("Choose a direct folder path"));
    }
    for parent in dir.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        check(parent)?;
    }
    fs::create_dir_all(dir)?;
    let root = dir.canonicalize()?;
    for source in [published().ok(), crate::published(store)]
        .into_iter()
        .flatten()
    {
        if root.starts_with(source.canonicalize()?) {
            return Err(io::Error::other(
                "Choose a folder outside the published package",
            ));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for (file, _) in &b.files {
        if !file
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || (file.starts_with('.') && !matches!(file.as_str(), ".gitignore" | ".env.example"))
            || !seen.insert(file.to_ascii_lowercase())
        {
            return Err(io::Error::other("Invalid or repeated export filename"));
        }
        if check(&root.join(file))?.is_some_and(|m| !m.is_file()) {
            return Err(io::Error::other("A folder occupies an export filename"));
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    let seq = WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut backup = format!("replaced-{secs}-{seq}");
    while root.join(&backup).exists() {
        let next = WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
        backup = format!("replaced-{secs}-{next}");
    }
    let mut kept = Vec::new();
    let mut report = Vec::new();
    for (i, (file, data)) in b.files.iter().enumerate() {
        let target = root.join(file);
        let exists = check(&target)?.is_some();
        let same = exists && fs::read(&target)? == *data;
        if !same {
            let temp = root.join(format!(".export-{secs}-{seq}-{i}.tmp"));
            let mut stream = fs::File::create_new(&temp)?;
            let install = (|| -> io::Result<()> {
                stream.write_all(data)?;
                stream.sync_all()?;
                drop(stream);
                if exists {
                    if kept.is_empty() {
                        fs::create_dir(root.join(&backup))?;
                    }
                    check(&root.join(&backup))?;
                    fs::rename(&target, root.join(&backup).join(file))?;
                    kept.push(format!("{backup}/{file}"));
                }
                if check(&target)?.is_some() {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "Destination file appeared during export",
                    ));
                }
                fs::rename(&temp, &target)
            })();
            if let Err(err) = install {
                let _ = fs::remove_file(&temp);
                return Err(err);
            }
        }
        report.push(json!({"path":file,"bytes":data.len(),"state":if same{"same"}else{"written"}}))
    }
    Ok(json!({"folder":folder,"files":report,"kept":kept}))
}
