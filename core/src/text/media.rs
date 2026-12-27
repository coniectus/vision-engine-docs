//! Pictures, films and sounds of a page. Only files of the documentation and YouTube films count, everything
//! else leaves its caption.
use serde::Serialize;

/// The documentation site shows its files from here and refuses them under its own address.
pub const FILES: &str = "https://prod.docsiteassets.roblox.com/";
/// Behind an address: the caption after the medium names it.
pub const NAMED: &str = " \"caption\"";
const YOUTUBE: &str = "https://www.youtube-nocookie.com/embed/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Animation,
    Video,
    Sound,
    Youtube,
}
/// How many of each a text holds.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Media {
    pub pictures: usize,
    pub animations: usize,
    pub videos: usize,
    pub sounds: usize,
    pub youtube: usize,
}

/// What an address from `media` shows.
pub fn kind(url: &str) -> Option<Kind> {
    if url.starts_with(YOUTUBE) {
        return Some(Kind::Youtube);
    }
    let end = url
        .strip_prefix(FILES)?
        .rsplit('/')
        .next()?
        .rsplit_once('.')?
        .1;
    Some(match end.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "svg" => Kind::Picture,
        "gif" => Kind::Animation,
        "mp4" | "webm" | "mov" => Kind::Video,
        "mp3" | "ogg" | "wav" | "m4a" => Kind::Sound,
        _ => return None,
    })
}

/// The full address of a file on the page `base`. None for another host, a way out of the
/// documentation and a file of an unknown type.
pub fn media(to: &str, base: &str) -> Option<String> {
    let to = to
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .replace("&amp;", "&")
        .replace("\\_", "_");
    let lower = to.to_ascii_lowercase();
    if to.contains(['\\', '\n', '@'])
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
    {
        return None;
    }
    for host in [
        "https://www.youtube-nocookie.com/",
        "https://www.youtube.com/",
    ] {
        if let Some(rest) = to.strip_prefix(host) {
            let id = rest
                .strip_prefix("embed/")
                .or_else(|| rest.strip_prefix("watch?v="))?;
            let id = id.split(['?', '&', '#', '/']).next()?;
            let ok = id.len() == 11
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
            return ok.then(|| format!("{YOUTUBE}{id}"));
        }
    }
    let file = to.split(['?', '#']).next()?;
    let mut parts: Vec<&str> = Vec::new();
    let path = if let Some(path) = file.strip_prefix(FILES) {
        path
    } else if file.contains(':') || file.starts_with("//") {
        return None;
    } else if let Some(path) = file.strip_prefix('/') {
        path
    } else {
        parts.extend(base.split('/'));
        parts.pop();
        file
    };
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    if parts.len() < 2 || parts[0] != "assets" {
        return None;
    }
    let path = parts
        .join("/")
        .replace('(', "%28")
        .replace(')', "%29")
        .replace(' ', "%20");
    let url = format!("{FILES}{path}");
    kind(&url).map(|_| url)
}

/// The type of a file by its first bytes. The server names some files only as bytes.
pub fn format(b: &[u8]) -> Option<(Kind, &'static str)> {
    let at = |i: usize, sign: &[u8]| b.get(i..i + sign.len()) == Some(sign);
    let riff = |kind: &[u8]| at(0, b"RIFF") && at(8, kind);
    // Layer III, and none of the values that do not exist.
    let frame = b.len() > 3
        && b[0] == 0xff
        && b[1] & 0xe6 == 0xe2
        && b[1] & 0x18 != 0x08
        && b[2] & 0xf0 != 0xf0
        && b[2] & 0x0c != 0x0c;
    Some(if at(0, b"ID3") || frame {
        (Kind::Sound, "audio/mpeg")
    } else if at(0, b"OggS") {
        (Kind::Sound, "audio/ogg")
    } else if riff(b"WAVE") {
        (Kind::Sound, "audio/wav")
    } else if at(4, b"ftypM4A") {
        (Kind::Sound, "audio/mp4")
    } else if at(4, b"ftypqt") {
        (Kind::Video, "video/quicktime")
    } else if at(4, b"ftyp") {
        (Kind::Video, "video/mp4")
    } else if at(0, &[0x1a, 0x45, 0xdf, 0xa3]) {
        (Kind::Video, "video/webm")
    } else if at(0, b"\x89PNG\r\n\x1a\n") {
        (Kind::Picture, "image/png")
    } else if at(0, &[0xff, 0xd8, 0xff]) {
        (Kind::Picture, "image/jpeg")
    } else if riff(b"WEBP") {
        (Kind::Picture, "image/webp")
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        (Kind::Animation, "image/gif")
    } else if is_svg(b) {
        (Kind::Picture, "image/svg+xml")
    } else {
        return None;
    })
}
/// The first element has to be the drawing itself, a page with a drawing in it is no picture.
fn is_svg(b: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&b[..b.len().min(4096)]);
    let mut rest = head.trim_start_matches('\u{feff}').trim_start();
    while let Some((_, close)) = [("<?xml", "?>"), ("<!--", "-->"), ("<!DOCTYPE svg", ">")]
        .into_iter()
        .find(|part| rest.starts_with(part.0))
    {
        let Some(end) = rest.find(close) else {
            return false;
        };
        rest = rest[end + close.len()..].trim_start()
    }
    rest.strip_prefix("<svg")
        .is_some_and(|r| r.starts_with(|c: char| c.is_whitespace() || c == '>'))
}

/// Whether two texts say the same, apart from case, spaces and a final period.
pub fn same(a: &str, b: &str) -> bool {
    let signs = |s: &str| -> String {
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        s.trim_end_matches('.').to_lowercase()
    };
    signs(a) == signs(b)
}

/// Words for the square brackets of a picture.
pub fn alt(s: &str) -> String {
    let mut out = String::new();
    let mut signs = s.chars().peekable();
    while let Some(c) = signs.next() {
        match c {
            '\\' if signs.peek() == Some(&'|') => out.push(c),
            '[' | ']' | '`' | '\\' | '<' | '>' => {}
            c => out.push(c),
        }
    }
    let words =
        out.split_whitespace()
            .map(|w| match super::finish::reference(w.as_bytes(), false) {
                Some((from, to, end)) => format!("{}{}", &w[from..to], &w[end..]),
                None => w.into(),
            });
    words.collect::<Vec<_>>().join(" ")
}

/// The picture at the start of a text: its address and where it ends.
pub fn picture(s: &str) -> Option<(&str, usize)> {
    let near = &s[..s.floor_char_boundary(6000)];
    // Words of a picture hold no brackets.
    let mid = near.strip_prefix("![")?.find(['[', ']'])? + 2;
    if !near[mid..].starts_with("](") {
        return None;
    }
    let end = mid + near[mid..].find(')')?;
    let url = &s[mid + 2..end];
    Some((url.strip_suffix(NAMED).unwrap_or(url), end + 1))
}
/// The pictures of a line that holds nothing else.
pub fn only(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = line.trim();
    while !rest.is_empty() {
        let Some((_, end)) = picture(rest) else {
            return Vec::new();
        };
        out.push(&rest[..end]);
        rest = rest[end..].trim_start()
    }
    out
}
/// Counts the media in clean text.
pub fn count(clean: &str) -> Media {
    let mut out = Media::default();
    let mut fence = super::Fence::default();
    for line in clean.lines() {
        if fence.code(line) {
            continue;
        }
        for (i, _) in line.match_indices("![") {
            match picture(&line[i..]).and_then(|p| kind(p.0)) {
                Some(Kind::Picture) => out.pictures += 1,
                Some(Kind::Animation) => out.animations += 1,
                Some(Kind::Video) => out.videos += 1,
                Some(Kind::Sound) => out.sounds += 1,
                Some(Kind::Youtube) => out.youtube += 1,
                None => {}
            }
        }
    }
    out
}
