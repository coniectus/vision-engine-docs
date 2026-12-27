//! Cleans everything a library holds, and counts what is left of page source.
use super::{clean, page};
use crate::{
    creator_docs::{DocCodeSample, DocEntity},
    Store,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    time::{Duration, Instant},
};

/// The address of a page below the documentation.
fn place(e: &DocEntity) -> String {
    if !e.path.is_empty() {
        return e.path.clone();
    }
    let shelf = match e.kind.to_ascii_lowercase().as_str() {
        "class" => "classes",
        "enum" => "enums",
        "datatype" => "datatypes",
        "library" => "libraries",
        _ => "globals",
    };
    format!("reference/engine/{shelf}/{}", e.name)
}
type Parts = HashMap<String, String>;
fn parts(docs: &[DocEntity]) -> Parts {
    let part =
        |e: &&DocEntity| e.kind.eq_ignore_ascii_case("guide") && e.path.starts_with("includes/");
    let docs = docs.iter().filter(part);
    docs.map(|e| (e.path.clone(), e.description.clone()))
        .collect()
}
fn clean_entry(e: &mut DocEntity, parts: &Parts) {
    let base = place(e);
    let tidy = |s: &mut String| {
        if !s.is_empty() {
            *s = clean(s, &base)
        }
    };
    let samples = |list: &mut Vec<DocCodeSample>| {
        for s in list {
            tidy(&mut s.title);
            tidy(&mut s.description)
        }
    };
    let whole = page(&e.description, &base, &|path| {
        parts.get(path).map(String::as_str)
    });
    e.description = whole.text;
    e.interactive = whole.interactive;
    tidy(&mut e.summary);
    if e.summary.is_empty() {
        // The first line was program, so the first sentence of the page stands for it.
        let mut lines = e
            .description
            .lines()
            .filter(|l| l.starts_with(char::is_alphabetic));
        e.summary = lines.next().unwrap_or_default().into()
    }
    tidy(&mut e.deprecation_message);
    samples(&mut e.samples);
    for m in &mut e.members {
        tidy(&mut m.summary);
        tidy(&mut m.description);
        tidy(&mut m.deprecation_message);
        samples(&mut m.samples);
        m.parameters.iter_mut().for_each(|p| tidy(&mut p.summary));
        m.returns.iter_mut().for_each(|r| tidy(&mut r.summary));
    }
}
/// The stored texts stay as they came, so undo and a better reader later need nothing new.
pub(crate) fn clean_docs(docs: &mut [DocEntity]) {
    let parts = &parts(docs);
    let size = docs.len().div_ceil(4).max(1);
    std::thread::scope(|scope| {
        for chunk in docs.chunks_mut(size) {
            scope.spawn(move || chunk.iter_mut().for_each(|e| clean_entry(e, parts)));
        }
    })
}

/// Text without its code, line by line.
fn prose(s: &str) -> String {
    let mut out = String::new();
    let mut fence = super::Fence::default();
    for line in s.lines() {
        if fence.code(line) {
            continue;
        }
        let parts: Vec<_> = line.split('`').collect();
        for (i, part) in parts.iter().enumerate() {
            if i % 2 == 0 || i + 1 == parts.len() {
                out += part
            } else {
                out.push('c')
            }
        }
        out.push('\n')
    }
    out
}
/// What a reader should never see, with the first example of each.
pub fn leaks(s: &str) -> Vec<(&'static str, String)> {
    let text = prose(s);
    let b = text.as_bytes();
    let mut found: Vec<(&'static str, String)> = Vec::new();
    let mut add = |kind: &'static str, i: usize| {
        let from = text.floor_char_boundary(i.saturating_sub(40));
        let to = text.ceil_char_boundary(i + 60);
        found.push((kind, text[from..to].replace('\n', "\u{23ce}")))
    };
    for (i, c) in b.iter().enumerate() {
        let rest = &b[i + 1..];
        let next = rest.first().copied().unwrap_or(b' ');
        match c {
            b'<' if next.is_ascii_alphabetic() || matches!(next, b'/' | b'>' | b'!') => {
                if !b[i..].starts_with(b"<br>") && (i == 0 || b[i - 1] != b'\\') {
                    add("tag", i)
                }
            }
            b'&' if (i == 0 || b[i - 1] != b'\\')
                && super::entities::entity(&text[i + 1..]).is_some() =>
            {
                add("entity", i)
            }
            b'{' if matches!(next, b'/' | b'\'' | b'`') => add("expression", i),
            b'=' if next == b'>' => add("program", i),
            b'=' if matches!(next, b'{' | b'"') && i > 0 && b[i - 1].is_ascii_alphabetic() => {
                add("attribute", i)
            }
            b'*' if rest.starts_with(b"***")
                && (i == 0 || b[i - 1] != b'*')
                && rest.get(3) != Some(&b'*') =>
            {
                add("empty bold", i)
            }
            b'\\' if matches!(next, b'$' | b'{' | b'}') => add("escape", i),
            b']' if next == b'[' => add("link", i),
            b'C' | b'D' | b'L' | b'G'
                if (i == 0
                    || !(b[i - 1].is_ascii_alphanumeric() || b"_./-:|".contains(&b[i - 1])))
                    && super::finish::reference(&b[i..], false).is_some() =>
            {
                add("name", i)
            }
            _ => {}
        }
    }
    for (i, _) in text.match_indices("](") {
        let near = &text[..i];
        let line = near.rfind("\n\n").map_or(0, |n| n + 2);
        let picture = text[..i].ends_with("![");
        if !near[line..].contains('[') || (text[..i].ends_with('[') && !picture) {
            add("link", i)
        }
    }
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        let word = |w: &str| t.starts_with(w);
        if (word("import ") && t.contains(" from "))
            || word("export const ")
            || word("export default ")
            || word("const ")
            || word("return (")
        {
            add("program", at)
        }
        if matches!(t, "{" | "}" | "};" | ")}" | "})}" | ")" | ");") {
            add("program", at)
        }
        let item = super::scan::marker(t);
        if item > 0
            && t[item..].starts_with('#')
            && t[item..].trim_start_matches('#').starts_with(' ')
        {
            add("heading", at)
        }
        at += line.len()
    }
    found
}
/// Page source without its tags, styles and addresses, to compare how many words stay.
fn untagged(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['<', ']']) {
        out += &rest[..i];
        rest = &rest[i..];
        let end = if rest.starts_with("<style") {
            rest.find("</style>").map(|e| e + 8)
        } else if rest.starts_with("](") {
            rest.find(')').map(|e| e + 1)
        } else if let Some(tag) = rest.strip_prefix('<') {
            tag.find(['<', '>'])
                .filter(|e| rest.as_bytes()[e + 1] == b'>')
                .map(|e| e + 2)
        } else {
            None
        };
        out.push(' ');
        rest = &rest[end.unwrap_or(1)..]
    }
    out + rest
}
fn words(s: &str) -> usize {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1)
        .count()
}

/// Reads the whole library and reports what is wrong with its texts.
pub fn check(store: &Store) -> anyhow::Result<Value> {
    let raw = store.load_creator_docs()?.entities;
    let parts = parts(&raw);
    let start = Instant::now();
    let mut clean = raw.clone();
    clean_docs(&mut clean);
    let all = start.elapsed();
    let mut before: BTreeMap<&str, usize> = BTreeMap::new();
    let mut after = before.clone();
    let (mut texts, mut examples, mut lost, mut interactive) =
        (0, Vec::new(), Vec::new(), Vec::new());
    let mut slowest = (Duration::ZERO, "");
    let mut refused: BTreeMap<String, usize> = BTreeMap::new();
    let (mut media, mut files) = (
        BTreeMap::<String, usize>::new(),
        std::collections::BTreeSet::new(),
    );
    fn each<'a>(e: &'a DocEntity, see: &mut dyn FnMut(String, &'a str)) {
        for (what, text) in [
            ("summary", &e.summary),
            ("text", &e.description),
            ("deprecated", &e.deprecation_message),
        ] {
            see(format!("{} {} {what}", e.kind, e.name), text)
        }
        for m in &e.members {
            let name = format!("{} {}.{}", e.kind, e.name, m.name);
            for text in [&m.summary, &m.description, &m.deprecation_message] {
                see(name.clone(), text)
            }
            let params = m.parameters.iter().map(|p| &p.summary);
            for text in params.chain(m.returns.iter().map(|r| &r.summary)) {
                see(name.clone(), text)
            }
        }
    }
    for (old, new) in raw.iter().zip(&clean) {
        let t = Instant::now();
        let whole = page(&old.description, &place(old), &|p| {
            parts.get(p).map(String::as_str)
        });
        if t.elapsed() > slowest.0 {
            slowest = (t.elapsed(), &old.name)
        }
        for url in whole.refused {
            *refused.entry(url).or_default() += 1
        }
        each(old, &mut |_, text| {
            for (kind, _) in leaks(text) {
                *before.entry(kind).or_default() += 1
            }
        });
        each(new, &mut |name, text| {
            texts += usize::from(!text.is_empty());
            for (i, _) in text.match_indices("![") {
                let Some((url, _)) = super::media::picture(&text[i..]) else {
                    continue;
                };
                files.insert(url);
                let kind = super::media::kind(url).map_or("unknown".into(), |k| format!("{k:?}"));
                *media.entry(kind).or_insert(0) += 1
            }
            for (kind, near) in leaks(text) {
                *after.entry(kind).or_default() += 1;
                examples.push(json!({"in":name,"kind":kind,"near":near}))
            }
        });
        let (a, b) = (
            words(&untagged(&old.description)),
            words(&untagged(&new.description)),
        );
        if a > 12 && b * 2 < a {
            lost.push(json!({"name":new.name,"path":new.path,"before":a,"after":b,"interactive":new.interactive}))
        }
        if new.interactive {
            interactive.push(&new.name)
        }
    }
    Ok(
        json!({"pages":clean.len(),"texts":texts,"before":before,"after":after,"examples":examples,"underHalf":lost,
        "media":media,"mediaFiles":files,"mediaRefused":refused,"interactive":interactive,"slowest":{"page":slowest.1,"ms":slowest.0.as_secs_f64()*1000.0},"allMs":all.as_secs_f64()*1000.0}),
    )
}
