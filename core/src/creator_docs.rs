use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocCodeSample {
    pub id: String,
    pub title: String,
    pub code: String,
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocParam {
    pub name: String,
    pub param_type: String,
    pub default_val: Option<String>,
    pub summary: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocReturn {
    pub return_type: String,
    pub summary: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocMember {
    pub owner_kind: String,
    pub owner_name: String,
    pub name: String,
    pub raw_name: String,
    pub member_kind: String,
    pub summary: String,
    pub description: String,
    pub code_samples: Vec<String>,
    pub samples: Vec<DocCodeSample>,
    pub tags: Vec<String>,
    pub deprecation_message: String,
    pub member_type: Option<String>,
    pub parameters: Vec<DocParam>,
    pub returns: Vec<DocReturn>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocEntity {
    pub kind: String,
    pub name: String,
    pub summary: String,
    pub description: String,
    pub code_samples: Vec<String>,
    pub samples: Vec<DocCodeSample>,
    pub tags: Vec<String>,
    pub deprecation_message: String,
    pub memory_category: Option<String>,
    pub inherits: Vec<String>,
    pub members: Vec<DocMember>,
    pub path: String,
    pub fingerprint: String,
    /// Found while the text is cleaned, never stored.
    #[serde(skip)]
    pub interactive: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatorDocsCounts {
    pub entities: usize,
    pub classes_with_descriptions: usize,
    pub members_with_descriptions: usize,
    pub code_samples: usize,
    pub resolved_samples: usize,
    pub unresolved_samples: usize,
    pub total_chars: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatorDocsProvenance {
    pub source: String,
    pub commit_sha: String,
    pub synced_at: i64,
    pub counts: CreatorDocsCounts,
}

#[derive(Debug, Clone, Default)]
pub struct CreatorDocsDump {
    pub entities: Vec<DocEntity>,
    pub parse_errors: Vec<String>,
    /// Empty when the archive had none that could be read.
    pub web: Vec<crate::web::Action>,
}
impl CreatorDocsDump {
    pub fn compute_counts(&self) -> CreatorDocsCounts {
        let mut classes_with_desc = 0;
        let mut members_with_desc = 0;
        let mut total_samples = 0;
        let mut resolved_samples = 0;
        let mut unresolved_samples = 0;
        let mut total_chars = 0;

        for e in &self.entities {
            total_chars += e.name.len();
            total_chars += e.summary.len();
            total_chars += e.description.len();
            total_chars += e.deprecation_message.len();
            for s in &e.samples {
                total_chars += s.code.len();
                total_chars += s.title.len();
                if s.resolved && !s.code.is_empty() {
                    resolved_samples += 1;
                } else {
                    unresolved_samples += 1;
                }
            }
            total_samples += e.samples.len();

            if e.kind == "class" && (!e.description.is_empty() || !e.summary.is_empty()) {
                classes_with_desc += 1;
            }

            for m in &e.members {
                total_chars += m.name.len();
                total_chars += m.summary.len();
                total_chars += m.description.len();
                total_chars += m.deprecation_message.len();
                for s in &m.samples {
                    total_chars += s.code.len();
                    total_chars += s.title.len();
                    if s.resolved && !s.code.is_empty() {
                        resolved_samples += 1;
                    } else {
                        unresolved_samples += 1;
                    }
                }
                total_samples += m.samples.len();

                if !m.description.is_empty() || !m.summary.is_empty() {
                    members_with_desc += 1;
                }
            }
        }

        CreatorDocsCounts {
            entities: self.entities.len(),
            classes_with_descriptions: classes_with_desc,
            members_with_descriptions: members_with_desc,
            code_samples: total_samples,
            resolved_samples,
            unresolved_samples,
            total_chars,
        }
    }
}

/// Check if a string looks like a bare sample identifier (e.g. kebab-case or Pascal-Kebab slug).
pub fn is_bare_id(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.contains(' ')
        || trimmed.contains('\t')
    {
        return false;
    }
    if trimmed.chars().any(|c| {
        matches!(
            c,
            '=' | '(' | ')' | '{' | '}' | '[' | ']' | '"' | '\'' | ';' | ':' | '<' | '>'
        )
    }) {
        return false;
    }
    trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn humanize_id(id: &str) -> String {
    let clean = id.trim().trim_start_matches("Example-");
    let parts: Vec<&str> = clean.split(['-', '_']).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return clean.to_string();
    }
    let mut capitalized = Vec::new();
    for p in parts {
        let mut chars = p.chars();
        if let Some(first) = chars.next() {
            capitalized.push(format!("{}{}", first.to_ascii_uppercase(), chars.as_str()));
        }
    }
    capitalized.join(" ")
}

use crate::fetch::sha256_hex;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
};

fn text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_owned(),
        _ => v.to_string(),
    }
}
fn list<'a>(v: &'a Value, k: &str) -> Result<&'a [Value]> {
    match &v[k] {
        Value::Null => Ok(&[]),
        Value::Array(items) => Ok(items),
        _ => bail!("Invalid list in {k}"),
    }
}
fn strings(v: &Value, k: &str) -> Result<Vec<String>> {
    Ok(list(v, k)?.iter().map(text).collect())
}
fn sample(v: &Value) -> DocCodeSample {
    let id = if v.is_string() {
        text(v)
    } else {
        text(&v["identifier"])
    };
    let code = if v.is_object() {
        text(v.get("codeSample").unwrap_or(&v["code"]))
    } else if !is_bare_id(&id) {
        id.clone()
    } else {
        String::new()
    };
    let title = text(v.get("displayName").unwrap_or(&v["title"]));
    DocCodeSample {
        title: if title.is_empty() {
            humanize_id(&id)
        } else {
            title
        },
        id,
        resolved: !code.is_empty(),
        code,
        description: text(&v["description"]),
    }
}
fn examples(v: &Value) -> Result<Vec<DocCodeSample>> {
    Ok(list(v, "code_samples")?.iter().map(sample).collect())
}
impl DocEntity {
    pub fn all_samples(&self) -> impl Iterator<Item = &DocCodeSample> {
        self.samples
            .iter()
            .chain(self.members.iter().flat_map(|m| m.samples.iter()))
    }
    fn samples_mut(&mut self) -> impl Iterator<Item = &mut DocCodeSample> {
        self.samples
            .iter_mut()
            .chain(self.members.iter_mut().flat_map(|m| m.samples.iter_mut()))
    }
    /// Fills in examples by identifier. With `replace`, examples that have code are renewed too.
    /// Returns whether anything changed.
    pub(crate) fn resolve(
        &mut self,
        examples: &HashMap<String, DocCodeSample>,
        replace: bool,
    ) -> bool {
        let mut changed = false;
        for s in self.samples_mut().filter(|s| replace || !s.resolved) {
            if let Some(found) = examples.get(&s.id).filter(|f| *f != s) {
                *s = found.clone();
                changed = true
            }
        }
        changed
    }
}
pub(crate) fn page_samples(html: &str) -> Result<HashMap<String, DocCodeSample>> {
    fn collect(v: &Value, output: &mut HashMap<String, DocCodeSample>) {
        match v {
            Value::Object(o) if o.contains_key("identifier") && o.contains_key("codeSample") => {
                let s = sample(v);
                if s.resolved {
                    output.insert(s.id.clone(), s);
                }
            }
            Value::Object(o) => o.values().for_each(|item| collect(item, output)),
            Value::Array(a) => a.iter().for_each(|item| collect(item, output)),
            _ => {}
        }
    }
    let json: Value = serde_json::from_str(crate::release_page::extract_next_data(html)?)?;
    let mut out = HashMap::new();
    let data = &json["props"]["pageProps"]["data"];
    if !data["apiReference"].is_object() {
        bail!("The page has no reference")
    }
    collect(data, &mut out);
    Ok(out)
}

impl DocMember {
    pub(crate) fn signature(&self) -> String {
        if let Some(ty) = &self.member_type {
            return ty.clone();
        }
        let params = self
            .parameters
            .iter()
            .map(|p| {
                let default = p
                    .default_val
                    .as_ref()
                    .map(|d| format!(" = {d}"))
                    .unwrap_or_default();
                format!("{}: {}{default}", p.name, p.param_type)
            })
            .collect::<Vec<_>>()
            .join(", ");
        let ret = self
            .returns
            .iter()
            .map(|r| r.return_type.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if ret.is_empty() {
            format!("({params})")
        } else {
            format!("({params}) -> {ret}")
        }
    }
}
fn required(v: &Value, k: &str) -> Result<String> {
    let s = text(&v[k]);
    if s.is_empty() {
        bail!("Missing {k}")
    }
    Ok(s)
}
pub fn parse_creator_docs_yaml(body: &str, path: &str) -> Result<DocEntity> {
    let v: Value = serde_norway::from_str(body)?;
    let kind = required(&v, "type")?.to_ascii_lowercase();
    if !matches!(
        kind.as_str(),
        "class" | "datatype" | "library" | "global" | "enum"
    ) {
        bail!("Unknown reference type")
    }
    let name = required(&v, "name")?;
    let mut members = Vec::new();
    for (section, member_kind) in [
        ("properties", "property"),
        ("methods", "method"),
        ("events", "event"),
        ("callbacks", "callback"),
        ("items", "item"),
        ("functions", "function"),
        ("constructors", "constructor"),
        ("constants", "constant"),
        ("math_operations", "function"),
    ] {
        for m in list(&v, section)? {
            let raw_name = required(m, "name")?;
            let mut parameters = Vec::new();
            for p in list(m, "parameters")? {
                parameters.push(DocParam {
                    name: required(p, "name")?,
                    param_type: required(p, "type")?,
                    default_val: (!p["default"].is_null()).then(|| text(&p["default"])),
                    summary: text(&p["summary"]),
                })
            }
            let mut returns = Vec::new();
            for r in list(m, "returns")? {
                returns.push(DocReturn {
                    return_type: required(r, "type")?,
                    summary: text(&r["summary"]),
                })
            }
            if section == "math_operations" {
                for key in ["type_a", "type_b"] {
                    if !m[key].is_null() {
                        parameters.push(DocParam {
                            name: key[5..].into(),
                            param_type: text(&m[key]),
                            ..Default::default()
                        })
                    }
                }
                returns.push(DocReturn {
                    return_type: required(m, "return_type")?,
                    summary: String::new(),
                })
            }
            if member_kind == "constructor" && returns.is_empty() {
                returns.push(DocReturn {
                    return_type: name.clone(),
                    summary: String::new(),
                })
            }
            members.push(DocMember {
                owner_kind: kind.clone(),
                owner_name: name.clone(),
                name: raw_name
                    .rsplit(['.', ':'])
                    .next()
                    .unwrap_or(&raw_name)
                    .to_owned(),
                raw_name,
                summary: text(&m["summary"]),
                description: text(&m["description"]),
                samples: examples(m)?,
                tags: strings(m, "tags")?,
                deprecation_message: text(&m["deprecation_message"]),
                member_kind: member_kind.into(),
                member_type: (!m["type"].is_null()).then(|| text(&m["type"])),
                parameters,
                returns,
                ..Default::default()
            })
        }
    }
    Ok(DocEntity {
        kind,
        name,
        summary: text(&v["summary"]),
        description: text(&v["description"]),
        samples: examples(&v)?,
        tags: strings(&v, "tags")?,
        deprecation_message: text(&v["deprecation_message"]),
        memory_category: v["memory_category"].as_str().map(String::from),
        inherits: strings(&v, "inherits")?,
        members,
        path: path.into(),
        fingerprint: sha256_hex(body.as_bytes()),
        ..Default::default()
    })
}

fn guide(s: &str, path: &str) -> Result<DocEntity> {
    let s = s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let (header, body) = if let Some(front) = s.strip_prefix("---\n") {
        let (metadata, body) = front
            .split_once("\n---")
            .context("Incomplete front matter")?;
        (serde_norway::from_str::<Value>(metadata)?, body.trim())
    } else {
        (Value::Null, s.trim())
    };
    let title = header["title"]
        .as_str()
        .or_else(|| body.lines().find_map(|l| l.strip_prefix("# ")))
        .unwrap_or(path);
    let summary = header["description"]
        .as_str()
        .or_else(|| header["summary"].as_str())
        .or_else(|| body.lines().find(|l| l.starts_with(char::is_alphabetic)))
        .unwrap_or("");
    Ok(DocEntity {
        kind: "guide".into(),
        name: title.trim().into(),
        summary: summary.trim().into(),
        description: body.into(),
        path: path.into(),
        fingerprint: sha256_hex(s.as_bytes()),
        ..Default::default()
    })
}
pub fn parse_archive(
    bytes: &[u8],
    commit: &str,
    stopped: impl Fn() -> bool,
) -> Result<CreatorDocsDump> {
    let gzip = flate2::read::MultiGzDecoder::new(bytes);
    let mut archive = tar::Archive::new(gzip.take(512 * 1024 * 1024));
    let mut docs = CreatorDocsDump::default();
    let mut ids = HashSet::new();
    let mut samples = HashMap::new();
    let prefix = format!("creator-docs-{commit}/");
    for entry in archive.entries()? {
        if stopped() {
            bail!("Stopped")
        }
        let mut file = entry?;
        if !file.header().entry_type().is_file() {
            continue;
        }
        let file_name = file.path()?.to_string_lossy().replace('\\', "/");
        let relative = file_name
            .strip_prefix(&prefix)
            .context("Unexpected archive revision")?;
        let Some(path) = relative.strip_prefix("content/en-us/") else {
            continue;
        };
        if path == crate::web::FILE && file.size() <= 64 * 1024 * 1024 {
            let mut body = String::new();
            file.read_to_string(&mut body)?;
            // The rest of the documentation does not wait for this file.
            docs.web = crate::web::read(&body).unwrap_or_default();
            continue;
        }
        let yaml = path.ends_with(".yaml") || path.ends_with(".yml");
        let reference = path.starts_with("reference/engine/") && yaml;
        let snippet = path.contains("code-samples/") || path.contains("code_samples/");
        let markdown = !path.starts_with("reference/") && path.ends_with(".md");
        if !reference && !markdown && !snippet {
            continue;
        }
        if file.size() > 8 * 1024 * 1024 {
            bail!("Document too large")
        }
        let mut body = String::new();
        file.read_to_string(&mut body)?;
        let (stem, _) = path.rsplit_once('.').context("Missing file type")?;
        if snippet {
            let id = stem
                .rsplit('/')
                .next()
                .context("Missing sample identifier")?;
            let mut item = if yaml {
                sample(&serde_norway::from_str(&body)?)
            } else {
                let code = if markdown {
                    body.split("```")
                        .nth(1)
                        .and_then(|s| s.split_once('\n'))
                        .map(|(_, s)| s.trim())
                        .unwrap_or_default()
                } else {
                    body.trim()
                };
                DocCodeSample {
                    code: code.into(),
                    resolved: !code.is_empty(),
                    ..Default::default()
                }
            };
            if item.id.is_empty() {
                item.id = id.into()
            }
            if item.title.is_empty() {
                item.title = humanize_id(id)
            }
            if item.resolved {
                samples.insert(item.id.clone(), item);
            }
            continue;
        }
        let mut entity = if reference {
            parse_creator_docs_yaml(&body, stem)
        } else {
            guide(&body, stem)
        }
        .with_context(|| format!("Reading {path}"))?;
        if !ids.insert((entity.kind.clone(), entity.name.clone())) {
            if reference {
                bail!("Duplicate reference at {path}")
            }
            entity.name = format!("{} ({stem})", entity.name);
        }
        docs.entities.push(entity);
    }
    let mut gzip = archive.into_inner();
    std::io::copy(&mut gzip, &mut std::io::sink())?;
    if gzip.limit() == 0 || docs.entities.is_empty() {
        bail!("Invalid archive size")
    }
    for e in &mut docs.entities {
        e.resolve(&samples, false);
    }
    Ok(docs)
}
