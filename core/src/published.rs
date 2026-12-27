//! Where a finished data package for other apps lies beside the library.
use crate::Store;
use std::path::{Path, PathBuf};

pub(crate) const POINTER: &str = "latest.json";

pub(crate) fn root(store: &Store) -> Option<PathBuf> {
    let file = store.conn.path().filter(|p| !p.is_empty())?;
    Some(Path::new(file).parent()?.join("package"))
}
/// The folder with the finished package of the stored engine reference.
pub fn published(store: &Store) -> Option<PathBuf> {
    let path = root(store)?.join(store.meta("sha256").ok()??);
    path.join(POINTER).is_file().then_some(path)
}
