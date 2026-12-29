//! An example for a page that has none: the best script of another page that really uses the name.
use crate::{catalog::Catalog, explain, explain::Names, DocEntity};
use serde_json::{json, Value};

/// Lines of a script that shows one thing well.
const FITTING: usize = 14;
/// Longer scripts show too much at once.
const LONGEST: usize = 60;
/// Scripts that are read closely before giving up.
const TRIES: usize = 30;

struct Script<'a> {
    code: &'a str,
    title: &'a str,
    of: &'a DocEntity,
    member: Option<&'a str>,
}

/// The Luau blocks of a guide.
fn blocks(text: &str) -> Vec<&str> {
    let (mut out, mut at, mut open) = (Vec::new(), 0, None);
    for line in text.split_inclusive('\n') {
        if let Some(tag) = line.trim_start().strip_prefix("```") {
            open = match open {
                None => {
                    let tag = tag.split_whitespace().next().unwrap_or_default();
                    Some((matches!(tag, "lua" | "luau"), at + line.len()))
                }
                Some((ours, from)) => {
                    out.extend(ours.then(|| &text[from..at]));
                    None
                }
            }
        }
        at += line.len()
    }
    out
}
fn scripts(doc: &DocEntity) -> Vec<Script<'_>> {
    let mut all: Vec<_> = doc
        .samples
        .iter()
        .filter(|s| s.resolved)
        .map(|s| (s.code.as_str(), s.title.as_str(), None))
        .collect();
    for m in &doc.members {
        let samples = m.samples.iter().filter(|s| s.resolved);
        all.extend(samples.map(|s| (s.code.as_str(), s.title.as_str(), Some(m.name.as_str()))))
    }
    if doc.kind == "guide" {
        let blocks = blocks(&doc.description).into_iter();
        all.extend(blocks.map(|code| (code, doc.name.as_str(), None)))
    }
    all.into_iter()
        .map(|(code, title, member)| Script {
            code,
            title,
            of: doc,
            member,
        })
        .collect()
}
fn says(code: &str, word: &str) -> bool {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    code.match_indices(word).any(|(at, _)| {
        !part(code[..at].chars().next_back()) && !part(code[at + word.len()..].chars().next())
    })
}

fn from(s: &Script) -> Value {
    let mut from = json!({"kind": s.of.kind, "name": s.of.name});
    if let Some(member) = s.member {
        from["member"] = json!(member)
    }
    from
}

/// The scripts that hold every word in their title, their page or their code, the best first.
pub(crate) fn list(c: &Catalog, words: &str, limit: usize) -> Value {
    let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
    let mut all: Vec<(usize, String, Script)> = c
        .docs
        .values()
        .flat_map(scripts)
        .filter(|s| s.code.trim().lines().count() > 1)
        .filter_map(|s| {
            let title = s.title.to_lowercase();
            let page = format!("{} {}", s.of.name, s.member.unwrap_or_default()).to_lowercase();
            let mut far = 0;
            let mut code = None;
            for w in &words {
                far += if title.contains(w) {
                    0
                } else if page.contains(w) {
                    1
                } else {
                    let code = code.get_or_insert_with(|| s.code.to_lowercase());
                    if !code.contains(w) {
                        return None;
                    }
                    4
                }
            }
            // A script that has only the name of its guide says less about itself.
            far = far * 2 + usize::from(s.of.kind == "guide");
            if title.contains("(deprecated)") {
                far += 20
            }
            Some((far, title, s))
        })
        .collect();
    all.sort_by(|a, b| (a.0, &a.1, a.2.code).cmp(&(b.0, &b.1, b.2.code)));
    // The same script stands on the pages of several members.
    let mut seen = std::collections::HashSet::new();
    all.retain(|(_, _, s)| seen.insert(s.code.trim()));
    let items: Vec<_> = all
        .iter()
        .take(limit)
        .map(|(_, _, s)| json!({"title": s.title, "code": s.code.trim_end(), "from": from(s)}))
        .collect();
    json!({"total": all.len(), "items": items})
}

/// Whether a line sets or calls the member.
fn acts(code: &str, member: &str) -> bool {
    code.match_indices(member).any(|(at, _)| {
        let rest = code[at + member.len()..].trim_start();
        let sets = rest.starts_with('=') && !rest.starts_with("==");
        let by = ["+=", "-=", "*=", "/="].iter().any(|s| rest.starts_with(s));
        sets || by || rest.starts_with(['(', ':'])
    })
}

/// `member` is empty for the page of a class or another type.
pub(crate) fn find(c: &Catalog, names: &Names, name: &str, member: &str) -> Value {
    let word = if member.is_empty() { name } else { member };
    if word.is_empty() {
        return Value::Null;
    }
    let mut all: Vec<(usize, Script)> = c
        .docs
        .values()
        .flat_map(scripts)
        .filter(|s| says(s.code, word))
        .filter_map(|s| {
            let lines = s.code.trim().lines().count();
            // Twice as short is as far off as twice as long, and the page's own scripts come first.
            let off = lines.max(FITTING) * 10 / lines.clamp(1, FITTING);
            let own = usize::from(s.of.name != name) * 4;
            // To set a value, call a method or wait for an event shows more than to read a value.
            let reads = usize::from(!member.is_empty() && !acts(s.code, member)) * 8;
            (lines <= LONGEST).then_some((off + own + reads, s))
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.code.cmp(b.1.code)));
    all.dedup_by(|a, b| a.1.code == b.1.code);
    let wanted = format!("{name}.{member}");
    let fits = |page: &str| {
        if member.is_empty() {
            page == name
                || page
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with('.'))
        } else {
            page == wanted
        }
    };
    for (_, s) in all.iter().take(TRIES) {
        let Some(line) = explain::first_use(c, names, s.code, &fits) else {
            continue;
        };
        return json!({"title": s.title, "description": "", "code": s.code, "language": "luau", "line": line, "from": from(s)});
    }
    Value::Null
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_without_an_example_borrows_one_that_uses_it() {
        let mut library = crate::search::tests::library();
        // The library of the tests has no scripts, so one guide gets some.
        let guide = library.docs.values_mut().find(|d| d.kind == "guide");
        guide.unwrap().description = "```luau\nlocal player = game.Players.LocalPlayer\n\
            local humanoid = player.Character:FindFirstChildOfClass(\"Humanoid\")\n\
            if humanoid then\n\thumanoid.Health = 0\nend\n```\n"
            .into();
        let own = |name: &str, member: &str| library.example(name, member);
        let health = own("Humanoid", "Health");
        assert!(says(health["code"].as_str().unwrap(), "Health"), "{health}");
        assert!(health["from"]["name"].is_string());
        // The line is one that names it.
        let line = health["line"].as_u64().unwrap() as usize;
        assert!(health["code"]
            .as_str()
            .unwrap()
            .lines()
            .nth(line - 1)
            .is_some());
        for (name, member) in [("Humanoid", "Helth"), ("", ""), ("Nothing", "Health")] {
            assert_eq!(own(name, member), Value::Null, "{name}.{member}");
        }
        let found = |words: &str| list(&library, words, 5)["total"].as_u64().unwrap();
        assert_eq!((found("HUMANOID health"), found("")), (1, 1));
        assert_eq!(found("humanoid zebra"), 0);
    }
    #[test]
    fn only_luau_blocks_of_a_guide_are_scripts() {
        let text =
            "a\n```lua\nprint(1)\n```\n```json\n{}\n```\n```\nplain\n```\n```luau\nprint(2)\n";
        assert_eq!(blocks(text), ["print(1)\n"]);
        assert!(says("part.Color = red", "Color") && !says("part.Color3 = red", "Color"));
        assert!(acts("a.Health -= 5", "Health") && !acts("if a.Health == 5", "Health"));
    }
}
