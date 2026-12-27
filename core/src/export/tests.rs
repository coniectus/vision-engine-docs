use super::*;
use std::{collections::BTreeSet, env, fs, path::PathBuf};

fn check_luau_refs(text: &str, seed: u64) {
    let mut lines = text.lines();
    let meta = lines.next().expect("metadata line");
    let meta_json: Value = serde_json::from_str(
        meta.strip_prefix("--#METADATA#")
            .expect("luau-lsp metadata prefix"),
    )
    .expect("valid metadata json");
    assert!(meta_json["CREATABLE_INSTANCES"].is_array());
    assert!(meta_json["SERVICES"].is_array());

    let mut declared = BTreeSet::new();
    let mut bases = Vec::new();
    let mut open_blocks = 0usize;
    for line in lines {
        if let Some(rest) = line.strip_prefix("declare extern type ") {
            let header = if let Some(h) = rest.strip_suffix(" with end") {
                h
            } else {
                open_blocks += 1;
                rest.strip_suffix(" with").expect("extern type header")
            };
            if let Some((name, base)) = header.split_once(" extends ") {
                declared.insert(name.trim().to_string());
                bases.push(base.trim().to_string());
            } else {
                declared.insert(header.trim().to_string());
            }
        } else if line == "end" {
            open_blocks = open_blocks
                .checked_sub(1)
                .unwrap_or_else(|| panic!("unmatched end at {seed}"));
        }
    }
    assert_eq!(open_blocks, 0, "unclosed extern type block at {seed}");
    for base in bases {
        assert!(
            declared.contains(&base),
            "missing base {base} in luau-types at {seed}"
        );
    }
}

fn check_ts_refs(text: &str, seed: u64) {
    let mut declared = BTreeSet::new();
    let mut bases = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("export interface ") {
            let head = rest.split('{').next().unwrap_or("").trim();
            let (clean_name, after_name) = if let Some((n, r)) = head.split_once('<') {
                let (_, tail) = r.split_once('>').unwrap_or(("", ""));
                (n.trim(), tail.trim())
            } else {
                let n = head.split_whitespace().next().unwrap_or(head);
                (n, head.strip_prefix(n).unwrap_or("").trim())
            };
            declared.insert(clean_name.to_string());
            if let Some(ext) = after_name.strip_prefix("extends ") {
                let ext = ext.trim();
                if let Some(omit) = ext.strip_prefix("Omit<") {
                    if let Some(base) = omit.split(',').next() {
                        bases.push(base.trim().to_string());
                    }
                } else {
                    bases.push(ext.to_string());
                }
            }
        }
    }
    for base in bases {
        assert!(
            declared.contains(&base),
            "missing base {base} in typescript at {seed}"
        );
    }
}

fn check(bundle: &Bundle, format: &str, seed: u64) {
    let mut names = BTreeSet::new();
    for (path, bytes) in &bundle.files {
        assert!(names.insert(path.to_lowercase()), "duplicate at {seed}");
        let text = std::str::from_utf8(bytes).unwrap();
        if matches!(path.as_str(), "README.md" | "roblox.d.luau" | "roblox.d.ts") {
            assert!(!text.contains('\u{2014}'), "em dash in {path} at {seed}");
        }
        if path.ends_with(".json") {
            let value: Value = serde_json::from_slice(bytes).unwrap();
            if path == "roblox.json" {
                assert_eq!(value["entries"].as_array().unwrap().len(), bundle.count)
            }
        }
        if path == "README.md" {
            assert!(text.lines().count() <= 25, "README too long at {seed}");
        }
        if path == "roblox.d.luau" {
            check_luau_refs(text, seed);
        }
        if path == "roblox.d.ts" {
            check_ts_refs(text, seed);
        }
    }
    if format == "markdown" {
        let (index, pages) = bundle.files.split_first().unwrap();
        let text = std::str::from_utf8(&index.1).unwrap();
        assert_eq!(
            text.lines().filter(|l| l.starts_with("- [")).count(),
            bundle.count
        );
        for line in text.lines().filter(|l| l.starts_with("- [")) {
            let file = line.rsplit_once("](").unwrap().1.split_once(')').unwrap().0;
            assert!(
                names.contains(&file.to_lowercase()),
                "missing page at {seed}"
            )
        }
        assert_eq!(pages.len(), bundle.count + 1);
    }
}

#[test]
#[ignore = "Set VW_EXPORT_COPY to a disposable copy of the library"]
fn seeded_scopes() {
    let path = PathBuf::from(env::var_os("VW_EXPORT_COPY").expect("VW_EXPORT_COPY"));
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("copy.sqlite");
    fs::copy(path, &db).unwrap();
    // Older copies need the current empty signature tables before read-only use.
    drop(Store::open(&db).unwrap());
    let store = Store::open_read_only(&db).unwrap();
    let lib = model::load(&store).unwrap();
    let roots: Vec<_> = lib.entries.keys().collect();
    let output = env::var_os("VW_EXPORT_SAMPLES").map(PathBuf::from);
    if let Some(dir) = &output {
        fs::create_dir_all(dir).unwrap()
    }
    let mut state = 0x791c_eda1_5662_08efu64;
    let mut counts = [0; 5];
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut package = None;
    for i in 0..1305 {
        let seed = random();
        let index = if i < 5 { i } else { (random() % 5) as usize };
        counts[index] += 1;
        let format = ["luau-types", "typescript", "json", "markdown", "vdp"][index];
        let picks = (0..=random() % 3)
            .map(|_| {
                let (kind, name) = roots[(random() as usize) % roots.len()];
                json!({"kind":kind,"name":name})
            })
            .collect::<Vec<_>>();
        let scope = if i < 5 {
            json!({"all":true})
        } else {
            json!({"roots":picks,"withRelated":random()%2==0})
        };
        let build = || {
            let mut b = if format == "vdp" {
                files::package(&store).unwrap()
            } else {
                render(format, &lib.select(&scope).unwrap()).unwrap()
            };
            let steps = finish(format, ".", &mut b);
            assert_eq!(steps.as_array().unwrap().len(), 3);
            b
        };
        // Published packages are scope independent. Verify both copies once.
        if format == "vdp" && package.is_some() {
            assert_eq!(
                lib.select(&scope).unwrap().first.name,
                scope["roots"][0]["name"]
            );
            continue;
        }
        let a = build();
        let b = build();
        assert!(
            a.files == b.files && a.example == b.example,
            "seed {seed}, {scope}"
        );
        check(&a, format, seed);
        if let Some(dir) = &output {
            let dest = dir.join(format!("{i}-{format}"));
            fs::create_dir(&dest).unwrap();
            let ext = match format {
                "typescript" => "ts",
                "luau-types" => "luau",
                "markdown" => "md",
                _ => "cjs",
            };
            fs::write(
                dest.join(format!("sample.{ext}")),
                a.example["code"].as_str().unwrap(),
            )
            .unwrap();
            for (path, bytes) in &a.files {
                if format != "markdown"
                    || path == "index.md"
                    || a.example["code"].as_str().unwrap().contains(path)
                {
                    fs::write(dest.join(path), bytes).unwrap()
                }
            }
        }
        if format == "vdp" {
            package = Some(a)
        }
    }
    eprintln!("{} entries, scope counts {counts:?}", roots.len());
}
