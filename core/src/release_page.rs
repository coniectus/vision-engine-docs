//! Release-note pages published on create.roblox.com.
//!
//! The pages are rendered by Next.js and embed their data as JSON in a `<script id="__NEXT_DATA__">`
//! block. No markdown or API variant of these pages exists, so that block is the only machine-readable
//! source. Parsing is strict: a page that does not match the expected shape is rejected instead of
//! being partly imported.

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

const PAGE_URL_PREFIX: &str = "https://create.roblox.com/docs/release-notes/release-notes-";

pub fn release_page_url(release: u32) -> String {
    format!("{PAGE_URL_PREFIX}{release}")
}

/// One note exactly as the page publishes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedNote {
    #[serde(rename = "ReleaseNotesText")]
    pub text: String,
    #[serde(rename = "ReleaseNotesType")]
    pub note_type: String,
    #[serde(rename = "Status")]
    pub status: String,
    #[serde(rename = "anchorId")]
    pub anchor_id: String,
}

/// A parsed release page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleasePage {
    pub release: u32,
    pub title: String,
    /// Path of the previous release page as published, for example `/release-notes/release-notes-744`.
    pub previous: Option<String>,
    pub last_updated: Option<String>,
    pub notes: Vec<PublishedNote>,
    /// SHA-256 of the notes as published. Equal hashes mean identical published content.
    pub content_sha256: String,
}

impl ReleasePage {
    pub fn new(
        release: u32,
        title: String,
        previous: Option<String>,
        last_updated: Option<String>,
        notes: Vec<PublishedNote>,
    ) -> Self {
        let canonical = serde_json::to_string(&notes).unwrap_or_default();
        let content_sha256 = crate::fetch::sha256_hex(canonical.as_bytes());
        Self {
            release,
            title,
            previous,
            last_updated,
            notes,
            content_sha256,
        }
    }
}
/// Strips the documentation link prefixes (`Class.`, `Datatype.`, `Global.`, `Library.`) that follow an
/// opening backtick, so symbols read the way the viewer shows them. `Enum.` stays because it is part of
/// the symbol's name.
pub fn readable_text(text: &str) -> String {
    let mut out = text.to_string();
    for prefix in ["`Class.", "`Datatype.", "`Global.", "`Library."] {
        out = out.replace(prefix, "`");
    }
    out
}
/// Returns the JSON text of the `__NEXT_DATA__` script block.
pub fn extract_next_data(html: &str) -> Result<&str> {
    let marker = html
        .find("id=\"__NEXT_DATA__\"")
        .ok_or_else(|| anyhow!("page has no __NEXT_DATA__ block"))?;
    let body_start = html[marker..]
        .find('>')
        .map(|i| marker + i + 1)
        .ok_or_else(|| anyhow!("__NEXT_DATA__ tag is not terminated"))?;
    let body_end = html[body_start..]
        .find("</script>")
        .map(|i| body_start + i)
        .ok_or_else(|| anyhow!("__NEXT_DATA__ block is not terminated"))?;
    Ok(&html[body_start..body_end])
}

fn title_names_release(title: &str, release: u32) -> bool {
    let wanted = release.to_string();
    title
        .split(|c: char| !c.is_ascii_digit())
        .any(|part| part == wanted)
}

/// Parses the HTML of a release page. The page title must name `release`, so a redirect to another page
/// is rejected.
pub fn parse_release_page(release: u32, html: &str) -> Result<ReleasePage> {
    let json = extract_next_data(html)?;
    let root: serde_json::Value =
        serde_json::from_str(json).context("__NEXT_DATA__ is not valid JSON")?;
    let data = root
        .pointer("/props/pageProps/data")
        .ok_or_else(|| anyhow!("page data not found at props.pageProps.data"))?;
    let contents = data
        .get("releaseNoteContents")
        .ok_or_else(|| anyhow!("page has no releaseNoteContents"))?;

    let title = contents
        .get("title")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("page has no title"))?
        .to_string();
    if !title_names_release(&title, release) {
        bail!("page title {title:?} does not name release {release}");
    }

    let raw_notes = contents
        .get("content")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("page has no content array"))?;
    let mut notes = Vec::with_capacity(raw_notes.len());
    for (index, item) in raw_notes.iter().enumerate() {
        let note: PublishedNote = serde_json::from_value(item.clone())
            .with_context(|| format!("note {index} does not match the expected shape"))?;
        if !matches!(note.status.as_str(), "Live" | "Pending")
            || !matches!(note.note_type.as_str(), "Improvements" | "Fixes")
            || note.anchor_id.is_empty()
            || note.text.trim().is_empty()
        {
            bail!("note {index} is missing its anchor or text");
        }
        notes.push(note);
    }

    let previous = contents
        .get("prev")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let last_updated = data.get("lastUpdated").filter(|v| !v.is_null()).map(|v| {
        v.as_str()
            .map(str::to_string)
            .unwrap_or_else(|| v.to_string())
    });
    Ok(ReleasePage::new(
        release,
        title,
        previous,
        last_updated,
        notes,
    ))
}
