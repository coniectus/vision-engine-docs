//! Deterministic library exports shared by the viewer and CLI.
mod files;
mod model;
mod starter;
mod types;
use crate::{api::ApiError, Store};
use model::{Entry, Member, Selection};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

struct Bundle {
    files: Vec<(String, Vec<u8>)>,
    count: usize,
    version: String,
    example: Value,
}

fn error(message: impl Into<String>) -> ApiError {
    ApiError::new("export", message)
}

fn string<'a>(v: &'a Value, k: &str) -> Result<&'a str, ApiError> {
    v[k].as_str()
        .filter(|x| !x.trim().is_empty() && !x.chars().any(char::is_control))
        .ok_or_else(|| error(format!("Choose a valid {k} for this export.")))
}

fn formats() -> Value {
    json!({"formats":[
     {"id":"luau-types","title":"Luau definitions","forWhom":"Luau editor completion and type checks","files":["roblox.d.luau","README.md"],"needs":["luau-lsp 1.71.0"]},
     {"id":"json","title":"JSON and schema","forWhom":"Tools that read engine data","files":["roblox.json","roblox.schema.json","README.md"],"needs":[]},
     {"id":"typescript","title":"TypeScript declarations","forWhom":"TypeScript and roblox-ts projects","files":["roblox.d.ts","README.md"],"needs":["TypeScript"]},
     {"id":"markdown","title":"Markdown reference","forWhom":"Readers and wiki authors","files":["index.md","One page per entry","README.md"],"needs":[]},
     {"id":"vdp","title":"Vision Docs Package","forWhom":"Vision apps using the whole published library","files":["roblox-engine-api.vdp.json","roblox-engine-api.facts.json","latest.json","README.md"],"needs":["A finished package in pkg/published"]},
     {"id":"app","title":"App for your game","forWhom":"A small web page on your computer to look after your own game","files":["app.mjs","page.html","blocks.json","README.md"],"needs":["Node 22"]}
    ]})
}

fn example(language: &str, code: &str, explains: &str) -> Value {
    json!({"language":language,"code":code,"explains":explains})
}

/// The file of every entry. Guides use their path, since titles may differ only in capitals.
fn pages<'a>(entries: &[&'a Entry]) -> BTreeMap<(&'a str, &'a str), String> {
    use sha2::{Digest, Sha256};
    let mut taken = BTreeSet::new();
    let mut out = BTreeMap::new();
    for e in entries {
        let source = if e.kind == "guide" && !e.path.is_empty() {
            &e.path
        } else {
            &e.name
        };
        let hash = || format!("{:x}", Sha256::digest(format!("{}/{}", e.kind, e.name)));
        let mut stem = String::new();
        for b in source.bytes() {
            match b {
                b'/' if e.kind == "guide" => stem.push('.'),
                b if b.is_ascii_alphanumeric() || b == b'-' => stem.push(b as char),
                b => write!(stem, "_{b:02x}").unwrap(),
            }
        }
        if stem.len() > 150 {
            stem = hash()
        }
        let mut file = format!("{}-{stem}.md", e.kind);
        if !taken.insert(file.to_lowercase()) {
            file = format!("{}-{stem}-{}.md", e.kind, &hash()[..12]);
            taken.insert(file.to_lowercase());
        }
        out.insert((e.kind.as_str(), e.name.as_str()), file);
    }
    out
}

const SHELVES: [(&str, &str); 6] = [
    ("class", "Classes"),
    ("datatype", "Datatypes"),
    ("enum", "Enums"),
    ("library", "Libraries"),
    ("global", "Globals"),
    ("guide", "Guides"),
];

fn markdown(s: &Selection<'_>) -> Vec<(String, Vec<u8>)> {
    let names = pages(&s.entries);
    let target = |kind: &str, name: &str| names.get(&(kind, name)).cloned();
    let linked = |text: &str| crate::text::linked_names(text, &target);
    let mut index = format!("# Roblox engine {}\n", s.version);
    let known = |kind: &str| SHELVES.iter().any(|s| s.0 == kind);
    for (kind, title) in SHELVES.into_iter().chain([("", "Other")]) {
        let on = |e: &&&Entry| {
            if kind.is_empty() {
                !known(&e.kind)
            } else {
                e.kind == kind
            }
        };
        let mut list: Vec<_> = s.entries.iter().filter(on).collect();
        if list.is_empty() {
            continue;
        }
        list.sort_by_key(|e| (e.name.to_lowercase(), &e.name));
        writeln!(index, "\n## {title}\n").unwrap();
        for e in list {
            writeln!(
                index,
                "- [{}]({})",
                e.name,
                names[&(e.kind.as_str(), e.name.as_str())]
            )
            .unwrap()
        }
    }
    let mut files = vec![("index.md".into(), index.into_bytes())];
    for e in &s.entries {
        let mut text = format!(
            "# {}\n\n[Library](index.md) | {} | Engine {}\n",
            e.name, e.kind, s.version
        );
        for part in [&e.summary, &e.description] {
            if !part.is_empty() {
                write!(text, "\n{}\n", linked(part)).unwrap()
            }
        }
        if let Some(parent) = &e.superclass {
            match target("class", parent) {
                Some(file) => writeln!(text, "\nInherits from [{parent}]({file}).").unwrap(),
                None => writeln!(text, "\nInherits from {parent}.").unwrap(),
            }
        }
        if !e.items.is_empty() {
            text.push('\n')
        }
        for item in &e.items {
            writeln!(text, "- {} = {}", item.name, item.value).unwrap()
        }
        for m in &e.members {
            writeln!(
                text,
                "\n## {}\n\n{} | {}\n\n    {} {}\n\n{}",
                m.name,
                m.kind,
                m.security,
                m.name,
                m.signature,
                linked(&m.summary)
            )
            .unwrap()
        }
        files.push((
            names[&(e.kind.as_str(), e.name.as_str())].clone(),
            text.into_bytes(),
        ))
    }
    files
}

fn find_property<'a>(entry: &'a Entry, entries: &[&'a Entry]) -> Option<&'a Member> {
    let mut current = Some(entry);
    let mut seen = BTreeSet::new();
    while let Some(e) = current {
        if !seen.insert(e.name.as_str()) {
            break;
        }
        if let Some(prop) = e.members.iter().find(|m| {
            m.kind == "property"
                && types::is_luau_ident(&m.name)
                && !m
                    .tags
                    .iter()
                    .any(|t| t == "Deprecated" || t == "NotScriptable")
        }) {
            return Some(prop);
        }
        if let Some(prop) = e
            .members
            .iter()
            .find(|m| m.kind == "property" && types::is_luau_ident(&m.name))
        {
            return Some(prop);
        }
        current = e.superclass.as_deref().and_then(|parent| {
            entries
                .iter()
                .copied()
                .find(|c| c.kind == "class" && c.name == parent)
        });
    }
    None
}

fn has_method(entry: &Entry, entries: &[&Entry], method: &str) -> bool {
    let mut current = Some(entry);
    let mut seen = BTreeSet::new();
    while let Some(e) = current {
        if !seen.insert(e.name.as_str()) {
            break;
        }
        if e.members
            .iter()
            .any(|m| m.kind == "method" && m.name == method)
        {
            return true;
        }
        current = e.superclass.as_deref().and_then(|parent| {
            entries
                .iter()
                .copied()
                .find(|c| c.kind == "class" && c.name == parent)
        });
    }
    false
}

fn luau_example(s: &Selection<'_>) -> (String, String) {
    let roots: Vec<&Entry> = s.roots.iter().copied().take(3).collect();
    let has_instance = s
        .entries
        .iter()
        .any(|e| e.kind == "class" && e.name == "Instance");
    let has_get_service = s
        .entries
        .iter()
        .any(|e| e.kind == "class" && e.name == "DataModel")
        && s.entries.iter().any(|e| {
            e.kind == "class"
                && e.name == "ServiceProvider"
                && e.members
                    .iter()
                    .any(|m| m.kind == "method" && m.name == "GetService")
        });

    let mut top_lines = vec!["--!strict".to_string()];
    let mut top_returns = Vec::new();
    let mut fn_params = Vec::new();
    let mut fn_returns = Vec::new();
    let mut names = Vec::new();

    for (i, e) in roots.iter().enumerate() {
        names.push(e.name.as_str());
        let sym = types::symbol(e);
        if e.kind == "enum" && !e.items.is_empty() {
            let item = e
                .items
                .iter()
                .find(|it| types::is_luau_ident(&it.name))
                .unwrap_or(&e.items[0]);
            let var = format!("item{i}");
            top_lines.push(format!(
                "local {var}: {sym} = Enum{}{}",
                types::luau_prop_access(&e.name),
                types::luau_prop_access(&item.name)
            ));
            top_returns.push(format!("{var}.Name"));
        } else if e.kind == "class"
            && !e.has("NotCreatable")
            && !e.has("Service")
            && has_instance
            && i < 7
        {
            let var = if roots.len() == 1 && e.name == "Part" {
                "part".to_string()
            } else {
                format!("v{i}")
            };
            top_lines.push(format!("local {var} = Instance.new({:?})", e.name));
            if let Some(prop) = find_property(e, &s.entries) {
                if prop.name == "Anchored"
                    && prop.result == "bool"
                    && !prop.tags.iter().any(|t| t == "ReadOnly")
                {
                    top_lines.push(format!("{var}.Anchored = true"));
                } else if !prop.tags.iter().any(|t| t == "ReadOnly") && prop.result == "bool" {
                    top_lines.push(format!("{var}.{} = true", prop.name));
                } else {
                    top_lines.push(format!("local p{i} = {var}.{}", prop.name));
                    top_returns.push(format!("p{i}"));
                }
            }
            if has_method(e, &s.entries, "Destroy") {
                top_lines.push(format!("{var}:Destroy()"));
            } else {
                top_returns.push(var);
            }
        } else if e.kind == "class" && e.has("Service") && has_get_service && i < 7 {
            let var = format!("svc{i}");
            top_lines.push(format!("local {var} = game:GetService({:?})", e.name));
            if let Some(prop) = find_property(e, &s.entries) {
                top_lines.push(format!("local p{i} = {var}.{}", prop.name));
                top_returns.push(format!("p{i}"));
            } else {
                top_returns.push(var);
            }
        } else {
            let var = if roots.len() == 1 {
                "value".to_string()
            } else {
                format!("value{i}")
            };
            fn_params.push(format!("{var}: {sym}"));
            if let Some(prop) = find_property(e, &s.entries) {
                fn_returns.push(format!("{var}.{}", prop.name));
            } else {
                fn_returns.push(var);
            }
        }
    }

    if !fn_params.is_empty() {
        top_lines.push(format!("local function inspect({})", fn_params.join(", ")));
        top_lines.push(format!("    return {}", fn_returns.join(", ")));
        top_lines.push("end".to_string());
        top_returns.push("inspect".to_string());
    }
    if !top_returns.is_empty() {
        top_lines.push(format!("return {}", top_returns.join(", ")));
    }

    let joined = names.join(", ");
    let note = format!("Type-checks {joined} against roblox.d.luau.");
    (top_lines.join("\n"), note)
}

fn ts_example(s: &Selection<'_>) -> (String, String) {
    let roots: Vec<&Entry> = s.roots.iter().copied().take(3).collect();
    let mut imports = BTreeSet::new();
    let mut params = Vec::new();
    let mut exprs = Vec::new();
    let mut names = Vec::new();

    for (i, e) in roots.iter().enumerate() {
        names.push(e.name.as_str());
        let sym = types::symbol(e);
        imports.insert(sym.clone());
        let var = if roots.len() == 1 {
            if e.kind == "enum" {
                "item".to_string()
            } else {
                "value".to_string()
            }
        } else {
            format!("v{i}")
        };
        params.push(format!("{var}: {sym}"));
        if e.kind == "enum" {
            exprs.push(format!("{var}.Name"));
        } else if let Some(prop) = find_property(e, &s.entries) {
            exprs.push(format!("{var}.{}", prop.name));
        } else {
            exprs.push(var);
        }
    }

    let import_list: Vec<_> = imports.into_iter().collect();
    let fn_name = if roots.len() == 1 && roots[0].kind == "enum" {
        "label"
    } else {
        "inspect"
    };
    let body = if exprs.len() == 1 {
        exprs[0].clone()
    } else {
        format!("[{}]", exprs.join(", "))
    };
    let code = format!(
        "import type {{ {} }} from \"./roblox\";\nexport function {fn_name}({}) {{\n  return {body};\n}}",
        import_list.join(", "),
        params.join(", ")
    );
    let note = format!(
        "Type-checks {} with roblox.d.ts. Misspelled members fail tsc --noEmit.",
        names.join(", ")
    );
    (code, note)
}

fn render(format: &str, s: &Selection<'_>) -> Result<Bundle, ApiError> {
    let first = s.first;
    let roots: Vec<&Entry> = s.roots.iter().copied().take(3).collect();
    let (files, sample) = match format {
        "luau-types" => {
            let (code, note) = luau_example(s);
            (
                vec![(
                    "roblox.d.luau".into(),
                    types::declarations(s, false).into_bytes(),
                )],
                example("luau", &code, &note),
            )
        }
        "typescript" => {
            let (code, note) = ts_example(s);
            (
                vec![(
                    "roblox.d.ts".into(),
                    types::declarations(s, true).into_bytes(),
                )],
                example("typescript", &code, &note),
            )
        }
        "json" => {
            #[derive(serde::Serialize)]
            #[serde(rename_all = "camelCase")]
            struct Document<'a> {
                schema_version: u8,
                engine_version: &'a str,
                entries: &'a [&'a Entry],
            }
            let data = serde_json::to_vec_pretty(&Document {
                schema_version: 1,
                engine_version: s.version,
                entries: &s.entries,
            })
            .map_err(|_| error("Could not encode the library as JSON."))?;
            let mut lines = vec!["const api = require(\"./roblox.json\");".to_string()];
            for (i, e) in roots.iter().enumerate() {
                let var = if roots.len() == 1 {
                    "entry".to_string()
                } else {
                    format!("entry{i}")
                };
                let count_field = if e.kind == "enum" {
                    "items.length"
                } else {
                    "members.length"
                };
                lines.push(format!(
                    "const {var} = api.entries.find(e => e.kind === {:?} && e.name === {:?});",
                    e.kind, e.name
                ));
                lines.push(format!("console.log({var}.summary, {var}.{count_field});"));
            }
            (
                vec![
                    ("roblox.json".into(), data),
                    (
                        "roblox.schema.json".into(),
                        include_bytes!("schema.json").to_vec(),
                    ),
                ],
                example(
                    "javascript",
                    &lines.join("\n"),
                    "Read the chosen entries from roblox.json in Node.",
                ),
            )
        }
        "markdown" => {
            let names = pages(&s.entries);
            let links: Vec<String> = roots
                .iter()
                .map(|e| {
                    format!(
                        "[{}]({})",
                        e.name,
                        names[&(e.kind.as_str(), e.name.as_str())]
                    )
                })
                .collect();
            let _ = first;
            (
                markdown(s),
                example(
                    "markdown",
                    &links.join("\n"),
                    "Link directly to the chosen pages beside index.md.",
                ),
            )
        }
        _ => return Err(error("Choose an available export format.")),
    };
    Ok(Bundle {
        files,
        count: s.entries.len(),
        version: s.version.into(),
        example: sample,
    })
}

fn format_title(format: &str) -> &'static str {
    match format {
        "luau-types" => "Roblox Luau definitions",
        "typescript" => "Roblox TypeScript declarations",
        "json" => "Roblox JSON and schema",
        "markdown" => "Roblox Markdown reference",
        "vdp" => "Roblox Vision Docs Package",
        _ => "Roblox export",
    }
}

fn format_summary(format: &str) -> &'static str {
    match format {
        "luau-types" => "Luau type definitions for Roblox editors and strict checks.",
        "typescript" => "TypeScript declarations for Roblox API types.",
        "json" => "Machine-readable Roblox API entries and JSON Schema.",
        "markdown" => "Readable Markdown pages and an index for the chosen entries.",
        "vdp" => "Published Vision Docs Package (always contains the full package).",
        _ => "Exported Roblox engine reference.",
    }
}

fn join_slash(folder: &str, file: &str) -> String {
    export_path(cfg!(target_os = "linux"), folder, file)
}

fn export_path(linux: bool, folder: &str, file: &str) -> String {
    if linux && !folder.is_empty() && folder != "." {
        return format!("{}/{file}", folder.trim_end_matches('/'));
    }
    let trimmed = folder.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed == "." {
        format!("./{file}")
    } else {
        format!("{}/{file}", trimmed.replace('\\', "/"))
    }
}

fn instructions(format: &str, folder: &str) -> Value {
    let location = format!("The files are in {folder}.");
    let defs_path = join_slash(folder, "roblox.d.luau");
    let ts_path = join_slash(folder, "roblox.d.ts");
    let json_path = join_slash(folder, "roblox.json");
    let schema_path = join_slash(folder, "roblox.schema.json");
    let index_path = join_slash(folder, "index.md");
    let latest_path = join_slash(folder, "latest.json");
    let vdp_path = join_slash(folder, "roblox-engine-api.vdp.json");

    let (title, text, code, step3_title, last) = match format {
        "luau-types" => (
            "Configure VS Code",
            "Add these settings to .vscode/settings.json:".to_string(),
            Some(
                json!({
                    "luau-lsp.platform.type": "roblox",
                    "luau-lsp.types.definitionFiles": { "@roblox": defs_path }
                })
                .to_string(),
            ),
            "Analyze scripts",
            "Restart luau-lsp and open a --!strict Luau script.".to_string(),
        ),
        "typescript" => (
            "Import types",
            format!("Save your script beside {ts_path} and import with import type."),
            None,
            "Type-check code",
            format!("Run tsc --strict --noEmit with {ts_path}."),
        ),
        "json" => (
            "Validate JSON",
            format!("Check {json_path} against {schema_path} with a Draft 2020-12 validator."),
            None,
            "Read entries",
            format!("Load {json_path} and look up entries by kind and name."),
        ),
        "markdown" => (
            "Open index.md",
            format!("Open {index_path} to browse the exported pages."),
            None,
            "Keep pages together",
            format!("Copy all .md files from {folder} together so links work."),
        ),
        _ => (
            "Check latest.json",
            format!("Read {latest_path} for the package engine version and hashes."),
            None,
            "Load package",
            format!("Load {vdp_path} in your Vision app."),
        ),
    };
    let mut middle = json!({"title":title,"text":text});
    if let Some(c) = code {
        middle["code"] = json!(c);
    }
    json!([
        {"title":"Locate the files","text":location},
        middle,
        {"title":step3_title,"text":last}
    ])
}

fn finish(format: &str, folder: &str, b: &mut Bundle) -> Value {
    if format == "app" {
        return starter::steps(folder);
    }
    let steps = instructions(format, folder);
    let ver_line = if b.version == "unknown" {
        format!("{} entries", b.count)
    } else {
        format!("Engine {} | {} entries", b.version, b.count)
    };
    let mut readme = format!(
        "# {}\n\n{}\n{}\n\n",
        format_title(format),
        format_summary(format),
        ver_line
    );
    for (i, step) in steps.as_array().unwrap().iter().enumerate() {
        writeln!(readme, "{}. {}", i + 1, step["text"].as_str().unwrap()).unwrap();
        if let Some(code) = step["code"].as_str() {
            writeln!(readme, "{code}").unwrap();
        }
    }
    readme.push_str("\nTo renew, update Vision Engine Docs and export to this folder again.\nChanged files move to replaced-<time>/ before writing.\n");
    b.files.push(("README.md".into(), readme.into_bytes()));
    steps
}

pub fn call(store: &Store, name: &str, args: &Value) -> Result<Value, ApiError> {
    if name == "export.list" {
        let mut all = formats();
        if let Some(list) = all["formats"]
            .as_array_mut()
            .filter(|_| !files::has_package(store))
        {
            list.retain(|f| f["id"] != "vdp")
        }
        let blocks = starter::list(store)?;
        if let Some(list) = all["formats"].as_array_mut() {
            if blocks.is_empty() {
                // They come with the web API, which older libraries do not have yet.
                list.retain(|f| f["id"] != "app")
            } else if let Some(app) = list.iter_mut().find(|f| f["id"] == "app") {
                app["blocks"] = json!(blocks)
            }
        }
        return Ok(all);
    }
    if !matches!(name, "export.preview" | "export.write") {
        return Err(ApiError::invalid());
    }
    let format = string(args, "format")?;
    let folder = if name == "export.preview" && args.get("folder").is_none() {
        "."
    } else {
        string(args, "folder")?
    };
    let mut bundle = if format == "vdp" {
        files::package(store)?
    } else if format == "app" {
        starter::make(store, &args["scope"]["blocks"])?
    } else {
        let lib = model::load(store)?;
        render(format, &lib.select(&args["scope"])?)?
    };
    let steps = finish(format, folder, &mut bundle);
    if name == "export.write" {
        return files::write(store, folder, &bundle).map_err(|e| {
            error(format!(
                "Could not save the export ({e}), check the folder and available space."
            ))
        });
    }
    let files = bundle
        .files
        .iter()
        .map(|(path, data)| {
            let head = String::from_utf8_lossy(&data[..data.len().min(1024)])
                .lines()
                .take(6)
                .collect::<Vec<_>>()
                .join("\n");
            json!({"path":path,"bytes":data.len(),"head":head})
        })
        .collect::<Vec<_>>();
    let mut preview =
        json!({"files":files,"entries":bundle.count,"howTo":steps,"example":bundle.example});
    if format == "vdp"
        && (args["scope"]["roots"]
            .as_array()
            .is_some_and(|r| !r.is_empty())
            || args["scope"]["all"] == false)
    {
        preview["note"] = json!(
            "This format always contains the full published package and ignores chosen roots."
        );
    }
    Ok(preview)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[test]
fn linux_export_paths_preserve_case_and_backslashes() {
    assert_eq!(export_path(true, r"/Data/A\B/", "file"), r"/Data/A\B/file");
    assert_eq!(export_path(true, "/", "file"), "/file");
    assert_eq!(export_path(false, r"C:\Data\", "file"), "C:/Data/file");
}
