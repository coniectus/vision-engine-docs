//! Turns the page source of the documentation into plain Markdown, at one place for everything that leaves
//! the core. Pages mix Markdown, HTML, components and whole programs, so this reads them with a real scanner.
//!
//! The result, small enough for one simple parser:
//! - Markdown with headings, lists, quotes, `**bold**`, `*italic*`, links with full addresses, code as it was
//! - tables with pipes, where a column sign in a cell is `\|` and a line break `<br>`, the only tag there is
//! - alerts as quotes that begin with `[!INFO]`, `[!SUCCESS]`, `[!WARNING]` or `[!ERROR]`
//! - titles of tabs and accordions as `**Title**` on a line of their own
//! - names of the reference in code, as `Class.Part.Size` or `Class.Part.Size|size` with other words
//! - pictures, films and sounds as `![words](address)`, see `media`. `![](address "caption")` is one that the
//!   caption right after it names
//! - no other tags, no components, no expressions and no entities
mod entities;
mod finish;
mod library;
mod media;
mod render;
mod scan;

pub(crate) use library::clean_docs;
pub use library::{check, leaks};
pub use media::{count as media, Media};
pub(crate) use media::{
    format as media_format, kind as media_kind, media as media_address, Kind as MediaKind,
};
use std::collections::HashMap;

pub const DOCS: &str = "https://create.roblox.com/docs";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Page {
    pub text: String,
    /// The page is mostly a program, and what it shows is on the site.
    pub interactive: bool,
    /// Media addresses that were refused.
    pub refused: Vec<String>,
}

/// `base` is the path of the page in the documentation, for links that are relative to it.
pub fn clean(source: &str, base: &str) -> String {
    page(source, base, &|_| None).text
}
/// `include` gives the source of a page part by its path.
pub fn page<'a>(source: &str, base: &str, include: &dyn Fn(&str) -> Option<&'a str>) -> Page {
    read(source, base, include, &HashMap::new(), 3)
}
fn read<'a>(
    source: &str,
    base: &str,
    include: &dyn Fn(&str) -> Option<&'a str>,
    props: &HashMap<String, String>,
    deep: usize,
) -> Page {
    if is_plain(source) {
        return Page {
            text: source.trim().into(),
            ..Page::default()
        };
    }
    let odd = |c: char| c.is_control() && c != '\n' && c != '\t';
    let tidy;
    let source = if source.contains(odd) {
        tidy = source.replace("\r\n", "\n").replace(odd, "");
        &tidy
    } else {
        source
    };
    let mut scan = scan::Scan::new(source, props, base);
    let nodes = scan.page();
    let program = scan.program;
    let mut render = render::Render {
        held: std::mem::take(&mut scan.held),
        imports: std::mem::take(&mut scan.imports),
        base,
        include,
        deep,
        caption: String::new(),
        single: false,
        refused: Vec::new(),
    };
    let marked = render.page(&nodes);
    let mut refused = render.refused;
    let text = finish::finish(&marked, &render.held, base, &mut refused);
    let interactive = program > 1000 && text.len() * 10 < program;
    Page {
        text,
        interactive,
        refused,
    }
}

/// Follows code blocks through clean text, line by line.
#[derive(Default)]
struct Fence(Option<(char, usize)>);
impl Fence {
    /// True for the lines of a code block and its marks.
    fn code(&mut self, line: &str) -> bool {
        let t = line.trim_start_matches([' ', '\t', '>', '-']);
        let t = t
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .trim_start_matches(['.', ' '])
            .trim_end();
        let mark = t.chars().next().filter(|c| matches!(c, '`' | '~'));
        let run = mark.map_or(0, |m| t.len() - t.trim_start_matches(m).len());
        match self.0 {
            Some((open, n)) => {
                if mark == Some(open) && run >= n && run == t.len() {
                    self.0 = None
                }
                true
            }
            None if run >= 3 && !t[run..].contains('`') => {
                self.0 = mark.map(|m| (m, run));
                true
            }
            None => false,
        }
    }
}

/// Most member texts have nothing to clean.
fn is_plain(s: &str) -> bool {
    !s.starts_with("import ")
        && !s
            .bytes()
            .any(|b| matches!(b, b'<' | b'{' | b'&' | b'\\' | b'[' | b'$' | b'\r' | b'#') || b < 9)
        && !s.contains("****")
        && !["Class.", "Datatype.", "Library.", "Global.", "Enum."]
            .iter()
            .any(|p| s.contains(p))
}

/// `Class.Part.Size|size` in code as `size`, for places where such a name cannot become a link.
pub fn names(text: &str) -> String {
    linked_names(text, &|_, _| None)
}
/// The same, where `target` can name the page for a kind and a name.
pub fn linked_names(text: &str, target: &dyn Fn(&str, &str) -> Option<String>) -> String {
    if !text.contains('`') {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    let mut fence = Fence::default();
    for line in text.split_inclusive('\n') {
        if fence.code(line) {
            out += line;
            continue;
        }
        let parts: Vec<_> = line.split('`').collect();
        // Inside a link the name is only a name.
        let mut link = 0;
        for (i, part) in parts.iter().enumerate() {
            let code = i % 2 == 1 && i + 1 < parts.len();
            let name = if code {
                finish::reference(part.as_bytes(), true)
            } else {
                None
            };
            let Some((from, to, _)) = name.filter(|n| n.2 == part.len()) else {
                if !code {
                    link += part.matches('[').count() as i32 - part.matches(']').count() as i32
                }
                out += part;
                if i + 1 < parts.len() {
                    out.push('`')
                }
                continue;
            };
            let mut path = part.split(['.', ':', '|', '\\', '(']);
            let kind = path.next().unwrap_or_default().to_lowercase();
            let page = path
                .next()
                .filter(|_| link <= 0)
                .and_then(|n| target(&kind, n));
            let label = part[from..to].replace("\\|", "|");
            // The sign that opened the code comes again with the name.
            out.pop();
            match page {
                Some(page) => out += &format!("[`{label}`]({page})"),
                None => out += &format!("`{label}`"),
            }
        }
    }
    out
}

/// Clean text for a place without any markup: names, words and code stay, pictures and links do not.
pub fn plain(clean: &str) -> String {
    let text = names(clean).replace("<br>", " ");
    let mut out = String::with_capacity(text.len());
    let mut fence = Fence::default();
    let mut prose = 0;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let was = fence.0.is_some();
        let code = fence.code(line);
        if code {
            bare(&text[prose..at], &mut out);
            if was && fence.0.is_some() {
                out += line
            }
            prose = at + line.len()
        }
        at += line.len()
    }
    bare(&text[prose..], &mut out);
    let lines: Vec<_> = out.lines().map(str::trim_end).collect();
    let mut out = String::new();
    for line in lines {
        if line.is_empty() && (out.is_empty() || out.ends_with("\n\n")) {
            continue;
        }
        out += line;
        out.push('\n')
    }
    out.truncate(out.trim_end().len());
    out
}
/// The first paragraph as one plain line, for rows of a list.
pub fn line(clean: &str) -> String {
    let lines = clean
        .split("\n\n")
        .map(|part| plain(part).split_whitespace().collect::<Vec<_>>().join(" "));
    lines
        .into_iter()
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}
fn bare(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some(i) = rest.find(['[', '!', '*', '>', '\\', '&', '`']) {
        *out += &rest[..i];
        rest = &rest[i..];
        let first = out
            .bytes()
            .rev()
            .take(80)
            .find(|b| *b != b' ')
            .is_none_or(|b| b == b'\n');
        // Where an address after `](` ends. The words before it hold no other bracket.
        let link = |from: usize| {
            let near = &rest[from..rest.floor_char_boundary(from + 2000)];
            let mid = from + near.find(['[', ']'])?;
            if !rest[mid..].starts_with("](") {
                return None;
            }
            let tail = &rest[mid..rest.floor_char_boundary(mid + 4000)];
            Some((mid, mid + tail.find(')')? + 1))
        };
        let (show, skip) = if let Some(code) = rest.strip_prefix('`') {
            let near = &code[..code.floor_char_boundary(2000)];
            let n = near.find('`').map_or(1, |e| e + 2);
            (rest[..n].to_owned(), n)
        } else if rest.starts_with("![") {
            link(2).map_or(("!".into(), 1), |l| (String::new(), l.1))
        } else if rest.starts_with("[!") && first {
            (String::new(), rest.find([']', '\n']).map_or(1, |e| e + 1))
        } else if rest.starts_with('[') {
            match link(1).filter(|l| !rest[1..l.0].contains('\n')) {
                Some((mid, end)) => (rest[1..mid].replace("**", ""), end),
                None => ("[".into(), 1),
            }
        } else if rest.starts_with("**") {
            (String::new(), 2)
        } else if rest.starts_with('>') && first {
            (String::new(), if rest.starts_with("> ") { 2 } else { 1 })
        } else if rest.starts_with('\\')
            && rest[1..].starts_with(|c: char| c.is_ascii_punctuation())
        {
            (rest[1..2].into(), 2)
        } else {
            (rest[..1].into(), 1)
        };
        *out += &show;
        rest = &rest[skip..]
    }
    *out += rest
}

/// An address on a page as a full one.
pub fn address(to: &str, base: &str) -> String {
    let to = to.trim().trim_start_matches('<').trim_end_matches('>');
    let to = &to.replace("&amp;", "&").replace("\\_", "_");
    let safe = |s: &str| {
        s.replace('(', "%28")
            .replace(')', "%29")
            .replace([' ', '\n'], "%20")
    };
    let scheme = to.find(':').is_some_and(|i| {
        i > 1
            && to[..i]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+')
    });
    if scheme || to.starts_with("//") {
        return safe(to);
    }
    let cut = to.find(['#', '?']).unwrap_or(to.len());
    let (path, rest) = to.split_at(cut);
    let mut parts: Vec<&str> = Vec::new();
    if path.is_empty() {
        parts.extend(base.split('/'))
    } else if !path.starts_with('/') {
        parts.extend(base.split('/'));
        parts.pop();
    }
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    if path.starts_with('/') && parts.first() == Some(&"docs") {
        parts.remove(0);
    }
    let first = parts.first().copied().unwrap_or_default();
    if first == "assets" {
        return format!("{}{}", media::FILES, safe(&parts.join("/")));
    }
    if path.starts_with('/') && matches!(first, "dashboard" | "store" | "talent" | "marketplace") {
        return format!(
            "https://create.roblox.com/{}{}",
            safe(&parts.join("/")),
            safe(rest)
        );
    }
    let path = parts.join("/");
    let path = path.trim_end_matches(".md").trim_end_matches(".mdx");
    let path = match path.strip_suffix("index") {
        Some(p) if p.is_empty() || p.ends_with('/') => p.trim_end_matches('/'),
        _ => path,
    };
    let slash = if path.is_empty() { "" } else { "/" };
    format!("{DOCS}{slash}{}{}", safe(path), safe(rest))
}

#[cfg(test)]
mod tests;
