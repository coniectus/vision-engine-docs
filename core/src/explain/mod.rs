//! Explains a script line by line, points at mistakes and at parts Roblox replaced.
//! It reads only: the script is never run and never leaves this computer.
mod facts;
mod grammar;
mod near;
mod read;
mod walk;
mod words;

use crate::{api::ApiError, catalog::Catalog};
use facts::Facts;
pub(crate) use facts::{clean as plain, Names};
use serde_json::{json, Value};

/// Letters a script may have, the same as the editor of Studio allows.
const LONGEST: usize = 200_000;
/// Deep brackets need room. Only what is used is taken from the memory.
const STACK: usize = 64 << 20;

/// `side` is `server`, `client`, or anything else when it is not known.
pub(crate) fn explain(
    c: &Catalog,
    names: &Names,
    text: &str,
    side: &str,
) -> Result<Value, ApiError> {
    if text.chars().count() > LONGEST {
        return Err(ApiError::new(
            "long",
            "This script is too long. 200,000 letters are the most.",
        ));
    }
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let side = Some(side).filter(|s| matches!(*s, "server" | "client"));
    walked(c, names, &text, side, answer)
        .ok_or_else(|| ApiError::new("unread", "This script could not be read."))
}
/// The first line that uses a page that fits. A script with a mistake or an old part is no example.
pub(crate) fn first_use(
    c: &Catalog,
    names: &Names,
    text: &str,
    fits: &(dyn Fn(&str) -> bool + Sync),
) -> Option<usize> {
    let text = text.replace("\r\n", "\n");
    walked(c, names, &text, None, |_, w| {
        if !w.mistakes.is_empty() || !w.old.is_empty() {
            return None;
        }
        let mut lines = w.said.iter();
        lines
            .find(|(_, said)| said.iter().any(|(_, pages)| pages.iter().any(|p| fits(p))))
            .map(|(line, _)| line + 1)
    })?
}
fn walked<T: Send>(
    c: &Catalog,
    names: &Names,
    text: &str,
    side: Option<&str>,
    then: impl FnOnce(Facts, walk::Walk) -> T + Send,
) -> Option<T> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("explain".into())
            .stack_size(STACK)
            .spawn_scoped(scope, || {
                let tree = read::read(text)?;
                let facts = Facts { c, n: names };
                Some(then(facts, walk::Walk::new(facts, text, side).run(&tree)))
            })
            .ok()?
            .join()
            .ok()
            .flatten()
    })
}

fn answer(facts: Facts, w: walk::Walk) -> Value {
    let pages =
        |all: &[String]| -> Vec<Value> { all.iter().filter_map(|p| page(facts, p)).collect() };
    let mut lines: Vec<Value> = Vec::new();
    for (line, said) in &w.said {
        for (text, on) in said {
            lines.push(json!({"line": line + 1, "text": text, "pages": pages(on)}))
        }
    }
    let mut mistakes: Vec<_> = w.mistakes.iter().collect();
    mistakes.sort_by_key(|m| m.line);
    let mut old: Vec<_> = w.old.iter().collect();
    old.sort_by_key(|m| m.line);
    json!({
        "lines": lines,
        "only": w.only.as_ref().map(|o| json!({"line": o.line + 1, "text": format!("This only works in {}, because of {} in line {}.", if o.works == "server" { "a server Script" } else { "a LocalScript" }, o.label, o.line + 1), "pages": pages(&[o.page.clone()])})),
        "mistakes": mistakes.iter().map(|m| json!({"line": m.line + 1, "text": m.text, "kind": m.kind, "pages": pages(&m.pages)})).collect::<Vec<_>>(),
        "old": old.iter().map(|m| json!({"line": m.line + 1, "name": m.name, "now": m.now, "text": m.text, "pages": pages(&m.now.iter().chain(&m.pages).cloned().collect::<Vec<_>>())})).collect::<Vec<_>>(),
    })
}

/// `Humanoid.Health` as the reference the app opens.
fn page(facts: Facts, id: &str) -> Option<Value> {
    let kind = |name: &str| {
        if facts.is_class(name) {
            return Some("class");
        }
        if facts.is_enum(name) {
            return Some("enum");
        }
        ["datatype", "library", "global"]
            .into_iter()
            .find(|k| facts.page(k, name).is_some())
    };
    let Some((owner, name)) = id.rsplit_once('.') else {
        return Some(json!({"kind": kind(id)?, "name": id}));
    };
    let mut of = kind(owner)?;
    if owner == "Instance" && facts.own(owner, name).is_none() {
        of = "datatype"
    }
    Some(json!({"kind": of, "name": owner, "member": name}))
}

#[cfg(test)]
mod tests;
