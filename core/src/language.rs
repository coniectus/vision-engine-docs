//! Translation models that a reader asked for. Each file has a fixed address, size and checksum.
use crate::{api::ApiError, fetch::sha256_hex, update::Network};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicU8, OnceLock},
};

const SOURCE: &str = "https://firefox-settings-attachments.cdn.mozilla.net/";

#[derive(Deserialize)]
struct Language {
    code: String,
    version: String,
    files: Vec<Piece>,
}
#[derive(Deserialize)]
struct Piece {
    part: String,
    url: String,
    bytes: u64,
    sha256: String,
}

fn all() -> &'static [Language] {
    static LIST: OnceLock<Vec<Language>> = OnceLock::new();
    LIST.get_or_init(|| {
        serde_json::from_str(include_str!("languages.json"))
            .expect("the list of languages is valid")
    })
}
fn find(code: &str) -> Result<&'static Language, ApiError> {
    all().iter().find(|l| l.code == code).ok_or_else(|| {
        ApiError::new(
            "language",
            "There is no translation model for this language.",
        )
    })
}
/// Models stand beside the library, one folder for each language.
fn folder(library: &Path, language: &Language) -> PathBuf {
    library
        .with_file_name("languages")
        .join(format!("{}-{}", language.code, language.version))
}
fn complete(folder: &Path, piece: &Piece) -> bool {
    fs::metadata(folder.join(&piece.part)).is_ok_and(|m| m.len() == piece.bytes)
}
fn disk(error: std::io::Error) -> ApiError {
    ApiError {
        hint: Some(match error.kind() {
            std::io::ErrorKind::StorageFull => "The disk is full.".into(),
            _ => "Check the free space and the permissions of the folder.".into(),
        }),
        ..ApiError::new("disk", "The language could not be saved.")
    }
}

pub fn list(library: &Path) -> Value {
    let languages: Vec<_> = all()
        .iter()
        .map(|l| {
            let folder = folder(library, l);
            json!({
                "code": l.code,
                "version": l.version,
                "bytes": l.files.iter().map(|f| f.bytes).sum::<u64>(),
                "parts": l.files.iter().map(|f| &f.part).collect::<Vec<_>>(),
                "ready": l.files.iter().all(|f| complete(&folder, f)),
            })
        })
        .collect();
    json!({ "languages": languages })
}

/// Fetches what is missing. A file gets its name only after its checksum was right.
/// A `stop` value of 2 ends it.
pub fn load(
    library: &Path,
    network: &dyn Network,
    code: &str,
    stop: &AtomicU8,
    progress: &mut dyn FnMut(Value),
) -> Result<Value, ApiError> {
    let language = find(code)?;
    let folder = folder(library, language);
    fs::create_dir_all(&folder).map_err(disk)?;
    let total: u64 = language.files.iter().map(|f| f.bytes).sum();
    let mut done = 0;
    for piece in &language.files {
        if !complete(&folder, piece) {
            let mut told = 0;
            let data = network.get_model(&format!("{SOURCE}{}", piece.url), stop, &mut |here| {
                // Each part of a megabyte is enough for a bar.
                if here >= told + (1 << 19) {
                    told = here;
                    progress(json!({"step":"downloading","done":done + here,"total":total}))
                }
            })?;
            if sha256_hex(&data) != piece.sha256 {
                return Err(ApiError::new(
                    "checksum",
                    "The language arrived damaged, so it was not used. Try again.",
                ));
            }
            let part = folder.join(format!("{}.part", piece.part));
            fs::write(&part, &data)
                .and_then(|_| fs::rename(&part, folder.join(&piece.part)))
                .map_err(disk)?;
        }
        done += piece.bytes;
        progress(json!({"step":"downloading","done":done,"total":total}));
    }
    Ok(json!({"ready":true}))
}

pub fn file(library: &Path, code: &str, part: &str) -> Result<Value, ApiError> {
    use base64::Engine;
    let language = find(code)?;
    let piece = language
        .files
        .iter()
        .find(|f| f.part == part)
        .ok_or_else(ApiError::invalid)?;
    let path = folder(library, language).join(&piece.part);
    let data = fs::read(&path)
        .map_err(|_| ApiError::new("missing", "The language is not on this computer yet."))?;
    if sha256_hex(&data) != piece.sha256 {
        // Without the damaged file the next load fetches it again.
        let _ = fs::remove_file(&path);
        return Err(ApiError::new(
            "checksum",
            "The saved language was damaged. Choose it again to fetch it.",
        ));
    }
    Ok(json!({"data":base64::engine::general_purpose::STANDARD.encode(&data)}))
}

pub fn remove(library: &Path, code: &str) -> Result<Value, ApiError> {
    let language = find(code)?;
    let folder = folder(library, language);
    for piece in &language.files {
        for name in [piece.part.clone(), format!("{}.part", piece.part)] {
            match fs::remove_file(folder.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(disk(e)),
                _ => {}
            }
        }
    }
    let _ = fs::remove_dir(&folder);
    Ok(json!({"ready":false}))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Vec<u8>);
    impl Network for Fixed {
        fn get(&self, _: &str, _: &AtomicU8) -> Result<Vec<u8>, ApiError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn the_list_is_complete_and_its_names_are_safe() {
        assert_eq!(all().len(), 57);
        for l in all() {
            assert!(
                l.code.chars().all(|c| c.is_ascii_alphabetic() || c == '-'),
                "{}",
                l.code
            );
            assert!(l
                .version
                .chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == '-'));
            assert!(l.files.len() >= 3, "{}", l.code);
            for f in &l.files {
                assert!(["lex", "model", "vocab", "srcvocab", "trgvocab"]
                    .contains(&f.part.trim_start_matches("back-")));
                assert_eq!(f.sha256.len(), 64);
                assert!(f.bytes > 0 && f.bytes < crate::fetch::MODEL_LIMIT as u64);
                assert!(!f.url.contains(".."));
            }
        }
    }
    #[test]
    fn a_wrong_download_is_never_kept() {
        let room = tempfile::tempdir().unwrap();
        let library = room.path().join("a.sqlite");
        let error = load(
            &library,
            &Fixed(b"other".to_vec()),
            "es",
            &AtomicU8::new(1),
            &mut |_| {},
        )
        .unwrap_err();
        assert_eq!(error.code, "checksum");
        let left = fs::read_dir(folder(&library, find("es").unwrap()))
            .unwrap()
            .count();
        assert_eq!(left, 0);
        assert_eq!(file(&library, "es", "model").unwrap_err().code, "missing");
        for bad in ["../es", "", "xx"] {
            assert!(load(
                &library,
                &Fixed(vec![]),
                bad,
                &AtomicU8::new(1),
                &mut |_| {}
            )
            .is_err());
        }
        assert!(file(&library, "es", "../a.sqlite").is_err());
    }
    #[test]
    fn a_damaged_file_goes_away_and_removing_twice_is_fine() {
        let room = tempfile::tempdir().unwrap();
        let library = room.path().join("a.sqlite");
        let language = find("es").unwrap();
        let folder = folder(&library, language);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("vocab"), b"damaged").unwrap();
        assert_eq!(file(&library, "es", "vocab").unwrap_err().code, "checksum");
        assert!(!folder.join("vocab").exists());
        assert!(remove(&library, "es").is_ok() && remove(&library, "es").is_ok());
        assert!(!folder.exists());
    }
}
