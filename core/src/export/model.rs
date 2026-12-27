use super::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize)]
pub(super) struct Entry {
    pub kind: String,
    pub name: String,
    #[serde(skip)]
    pub path: String,
    pub superclass: Option<String>,
    pub tags: Vec<String>,
    pub summary: String,
    pub description: String,
    pub members: Vec<Member>,
    pub items: Vec<Item>,
}
#[derive(Serialize)]
pub(super) struct Member {
    pub kind: String,
    pub name: String,
    pub signature: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub security: String,
    #[serde(skip)]
    pub params: Vec<Param>,
    #[serde(skip)]
    pub result: String,
}
#[derive(Serialize)]
pub(super) struct Item {
    pub name: String,
    pub value: i64,
}
pub(super) struct Param {
    pub name: String,
    pub ty: String,
    pub optional: bool,
    pub variadic: bool,
}

fn split_params(signature: &str) -> Option<(&str, &str)> {
    let rest = signature.trim().strip_prefix('(')?;
    let mut depth = 1usize;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let args = &rest[..idx];
                    let ret = rest[idx + 1..].trim().trim_start_matches("->").trim();
                    return Some((args, ret));
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn split_top_level(text: &str, delimiter: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '<' | '{' | '[' => depth += 1,
            ')' | '>' | '}' | ']' => depth = depth.saturating_sub(1),
            c if c == delimiter && depth == 0 => {
                let slice = text[start..idx].trim();
                if !slice.is_empty() {
                    out.push(slice);
                }
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn split_default(value: &str) -> (&str, bool) {
    let mut depth = 0usize;
    for (idx, ch) in value.char_indices() {
        match ch {
            '(' | '<' | '{' | '[' => depth += 1,
            ')' | '>' | '}' | ']' => depth = depth.saturating_sub(1),
            '=' if depth == 0 => return (value[..idx].trim(), true),
            _ => {}
        }
    }
    (value.trim(), false)
}

impl Member {
    pub fn new(
        kind: String,
        name: String,
        signature: String,
        summary: String,
        tags: Vec<String>,
        security: String,
    ) -> Self {
        let mut params = Vec::new();
        let result = if let Some((args, ret)) = split_params(&signature) {
            for (idx, arg) in split_top_level(args, ',').into_iter().enumerate() {
                if let Some(rest) = arg.strip_prefix("...") {
                    let ty = rest.trim();
                    params.push(Param {
                        name: format!("args{idx}"),
                        ty: if ty.is_empty() { "unknown" } else { ty }.into(),
                        optional: false,
                        variadic: true,
                    });
                    continue;
                }
                if let Some((n, t)) = arg.split_once(':') {
                    let raw_name = n.trim();
                    let variadic = raw_name.starts_with("...") || raw_name.ends_with("...");
                    let clean_name = raw_name
                        .trim_start_matches("...")
                        .trim_end_matches("...")
                        .trim();
                    let name_opt = clean_name.ends_with('?');
                    let clean_name = clean_name.trim_end_matches('?').trim();
                    let (ty_part, has_default) = split_default(t);
                    let optional = !variadic && (name_opt || has_default || ty_part.ends_with('?'));
                    let ty = ty_part.trim_end_matches('?').trim();
                    params.push(Param {
                        name: if clean_name.is_empty() {
                            format!("arg{idx}")
                        } else {
                            clean_name.into()
                        },
                        ty: if ty.is_empty() { "unknown" } else { ty }.into(),
                        optional,
                        variadic: variadic || ty == "Tuple",
                    });
                }
            }
            ret
        } else {
            signature.as_str()
        };
        let result = result.to_owned();
        Self {
            kind,
            name,
            signature,
            summary,
            tags,
            security,
            params,
            result,
        }
    }
}
impl Entry {
    pub fn has(&self, tag: &str) -> bool {
        self.tags.iter().any(|x| x == tag)
    }
}
type Key = (String, String);
#[derive(Default)]
pub(super) struct Library {
    pub version: String,
    pub entries: BTreeMap<Key, Entry>,
}
pub(super) struct Selection<'a> {
    pub entries: Vec<&'a Entry>,
    pub roots: Vec<&'a Entry>,
    pub first: &'a Entry,
    pub version: &'a str,
}

fn type_tokens(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = None;
    for (idx, ch) in raw.char_indices() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(s) = start.take() {
            out.push(&raw[s..idx]);
        }
    }
    if let Some(s) = start {
        out.push(&raw[s..]);
    }
    out
}

impl Library {
    pub fn select(&self, scope: &Value) -> Result<Selection<'_>, ApiError> {
        let mut keys = BTreeSet::new();
        let (first, selected_roots) = if scope["all"] == true {
            keys.extend(self.entries.keys());
            let first = self
                .entries
                .get(&("class".into(), "Part".into()))
                .or_else(|| self.entries.values().next())
                .ok_or_else(|| error("Update the library before exporting."))?;
            (first, vec![first])
        } else {
            let roots = scope["roots"]
                .as_array()
                .filter(|v| !v.is_empty())
                .ok_or_else(|| error("Choose at least one entry to export."))?;
            let related = scope["withRelated"]
                .as_bool()
                .ok_or_else(|| error("Choose whether to include related entries."))?;
            let mut pending = Vec::new();
            let mut selected_roots = Vec::new();
            for root in roots {
                let key = (
                    string(root, "kind")?.to_owned(),
                    string(root, "name")?.to_owned(),
                );
                let (k, entry) = self.entries.get_key_value(&key).ok_or_else(|| {
                    error(format!(
                        "Could not find {} {} in the library.",
                        key.0, key.1
                    ))
                })?;
                if !selected_roots
                    .iter()
                    .any(|e: &&Entry| e.kind == entry.kind && e.name == entry.name)
                {
                    selected_roots.push(entry);
                }
                pending.push(k);
            }
            let first = selected_roots[0];
            while let Some(k) = pending.pop() {
                if !keys.insert(k) || !related {
                    continue;
                }
                let e = &self.entries[k];
                let mut add = |kind: &str, n: &str| {
                    if let Some((key, _)) = self.entries.get_key_value(&(kind.into(), n.into())) {
                        if !keys.contains(key) {
                            pending.push(key)
                        }
                    }
                };
                if let Some(parent) = &e.superclass {
                    add("class", parent)
                }
                if e.kind == "class" && e.has("Service") {
                    add("class", "DataModel")
                }
                if e.kind == "datatype" && e.name == "Instance" {
                    add("class", "Instance")
                }
                for m in &e.members {
                    if m.kind == "event" {
                        add("datatype", "RBXScriptSignal");
                        add("datatype", "RBXScriptConnection")
                    }
                    for raw in m
                        .params
                        .iter()
                        .map(|p| p.ty.as_str())
                        .chain([m.result.as_str()])
                    {
                        for token in type_tokens(raw) {
                            let n = token.trim_start_matches("Enum.");
                            if n == "Instances" {
                                add("class", "Instance")
                            }
                            for kind in ["class", "enum", "datatype"] {
                                add(kind, n)
                            }
                        }
                    }
                }
            }
            (first, selected_roots)
        };
        Ok(Selection {
            entries: keys.into_iter().map(|k| &self.entries[k]).collect(),
            roots: selected_roots,
            first,
            version: &self.version,
        })
    }
}

pub(super) fn load(store: &Store) -> anyhow::Result<Library> {
    let dump = store.load_dump()?;
    let mut lib = Library {
        version: store
            .meta("engine_version")?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into()),
        ..Library::default()
    };
    for c in dump.classes {
        let members = c
            .members
            .into_iter()
            .map(|m| {
                let kind = match m.kind.as_str() {
                    "Function" => "method".into(),
                    k => k.to_lowercase(),
                };
                Member::new(
                    kind,
                    m.name,
                    m.signature,
                    String::new(),
                    m.caveats.flags,
                    m.security,
                )
            })
            .collect();
        let superclass = c.superclass.filter(|s| s != "<<<ROOT>>>" && !s.is_empty());
        lib.entries.insert(
            ("class".into(), c.name.clone()),
            Entry {
                kind: "class".into(),
                name: c.name,
                superclass,
                tags: c.caveats.flags,
                members,
                ..Entry::default()
            },
        );
    }
    for e in dump.enums {
        let items = e
            .items
            .into_iter()
            .map(|i| Item {
                name: i.name,
                value: i.value,
            })
            .collect();
        lib.entries.insert(
            ("enum".into(), e.name.clone()),
            Entry {
                kind: "enum".into(),
                name: e.name,
                tags: e.caveats.flags,
                items,
                ..Entry::default()
            },
        );
    }
    let mut docs = store.load_creator_docs()?.entities;
    crate::text::clean_docs(&mut docs);
    for doc in docs {
        let kind = doc.kind.to_lowercase();
        let key = (kind.clone(), doc.name.clone());
        if matches!(kind.as_str(), "class" | "enum") && !lib.entries.contains_key(&key) {
            continue;
        }
        let e = lib.entries.entry(key).or_insert_with(|| Entry {
            kind,
            name: doc.name,
            tags: doc.tags,
            ..Entry::default()
        });
        e.path = doc.path;
        e.summary = doc.summary;
        e.description = doc.description;
        for member in doc.members {
            let kind = member.member_kind.to_lowercase();
            if e.kind == "class" {
                for m in e
                    .members
                    .iter_mut()
                    .filter(|m| m.name == member.name && m.kind == kind)
                {
                    m.summary.clone_from(&member.summary)
                }
            } else if e.kind != "enum" {
                let signature = if let Some(t) = member.member_type.filter(|t| !t.trim().is_empty())
                {
                    t
                } else if !member.parameters.is_empty() || !member.returns.is_empty() {
                    let args = member
                        .parameters
                        .into_iter()
                        .map(|p| {
                            format!(
                                "{}: {}{}",
                                p.name,
                                p.param_type,
                                p.default_val.map(|d| format!(" = {d}")).unwrap_or_default()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let ret = match member.returns.len() {
                        0 => "unknown".into(),
                        1 => member.returns[0].return_type.clone(),
                        _ => format!(
                            "({})",
                            member
                                .returns
                                .iter()
                                .map(|r| r.return_type.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    };
                    format!("({args}) -> {ret}")
                } else {
                    "unknown".into()
                };
                e.members.push(Member::new(
                    kind,
                    member.name,
                    signature,
                    member.summary,
                    member.tags,
                    "unknown".into(),
                ));
            }
        }
    }
    Ok(lib)
}
