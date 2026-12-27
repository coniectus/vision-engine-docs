use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
use vw_docs_core::{export::call, Store};

fn fixture(path: &Path) -> Store {
    let db = path.join("test.sqlite");
    drop(Store::open(&db).unwrap());
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch("
 INSERT INTO meta VALUES('engine_version','0.999.0'),('sha256','abc123');
 INSERT INTO classes(name,superclass,flags) VALUES
 ('Instance',NULL,'NotCreatable'),('BasePart','Instance','NotCreatable'),('Part','BasePart',''),('Other','Instance',''),('Players','Instance','Service,NotCreatable'),('ServiceProvider','Instance','NotCreatable'),('DataModel','ServiceProvider','NotCreatable');
 INSERT INTO members(class_name,name,kind,signature,flags) VALUES
 ('Instance','Destroy','Function','() -> null',''),
 ('Instance','ClassName','Property','string','ReadOnly'),
 ('ServiceProvider','GetService','Function','(name: string) -> Instance',''),
 ('Players','MaxPlayers','Property','int',''),
 ('Part','Shape','Property','PartType',''),
 ('Part','ParentType','Property','Other',''),
 ('Part','Position','Property','Vector3',''),
 ('Part','Missing','Property','Unavailable',''),
 ('Part','Changed','Event','(name: string)',''),
 ('Part','Moved','Event','(a: number, b: string)',''),
 ('Part','Call','Function','(end: bool = true, args: Tuple) -> Tuple',''),
 ('Part','Active Color','Property','string',''),
 ('BasePart','Anchored','Property','bool','');
 INSERT INTO enums(name) VALUES ('PartType');
 INSERT INTO enum_items(enum_name,name,value) VALUES ('PartType','Ball',1),('PartType','end',2);
 INSERT INTO doc_entries(kind,name,summary) VALUES ('dataType','Vector3','A vector.'),('guide','../unsafe','Example.');
 ").unwrap();
    Store::open_read_only(&db).unwrap()
}

fn args(folder: &Path, format: &str, related: bool) -> Value {
    json!({"folder":folder,"format":format,"scope":{"roots":[{"kind":"class","name":"Part"}],"withRelated":related}})
}

fn formats(store: &Store) -> Vec<String> {
    let all = call(store, "export.list", &json!({})).unwrap();
    let ids = all["formats"].as_array().unwrap().iter();
    ids.map(|f| f["id"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn everything_exports_when_guides_differ_only_in_capitals() {
    let temp = tempfile::tempdir().unwrap();
    drop(fixture(temp.path()));
    let db = temp.path().join("test.sqlite");
    let c = rusqlite::Connection::open(&db).unwrap();
    for (name, path) in [
        ("Get Started", "studio/get-started"),
        ("Get started", "education/get-started"),
        ("Create and Destroy", "a/create"),
        ("Create and destroy", "b/create"),
        ("No path", ""),
        ("No Path", ""),
    ] {
        let text = "A &amp; B, see `Class.Part.Anchored|anchored`, `Class.Gone` and <b>this</b> {/* note */}\n\n<img src=\"/assets/a.png\" />";
        c.execute("INSERT INTO doc_entries(kind,name,summary,description) VALUES('guide',?1,'<b>Start</b> here.',?2)", [name, text]).unwrap();
        c.execute(
            "INSERT INTO doc_paths VALUES(last_insert_rowid(),?1,'')",
            [path],
        )
        .unwrap();
    }
    drop(c);
    let store = Store::open_read_only(&db).unwrap();
    for format in formats(&store) {
        let folder = temp.path().join(&format);
        let args = json!({"folder":folder,"format":format,"scope":{"all":true}});
        let report =
            call(&store, "export.write", &args).unwrap_or_else(|e| panic!("{format}: {e:?}"));
        for file in report["files"].as_array().unwrap() {
            assert!(folder.join(file["path"].as_str().unwrap()).is_file())
        }
    }
    let read = |file: &str| fs::read_to_string(temp.path().join("markdown").join(file)).unwrap();
    let page = read("guide-studio.get-started.md");
    assert!(
        page.contains("A & B, see [`anchored`](class-Part.md), `Gone` and **this**"),
        "{page}"
    );
    assert!(page.contains("![](https://prod.docsiteassets.roblox.com/assets/a.png)"));
    assert!(page.contains("\n**Start** here.\n") && !page.contains("note"));
    let index = read("index.md");
    let places: Vec<_> = ["## Classes", "## Datatypes", "## Enums", "## Guides"]
        .iter()
        .map(|t| index.find(t).unwrap())
        .collect();
    assert!(places.is_sorted(), "{index}");
    let links = index
        .lines()
        .filter_map(|l| l.strip_prefix("- [")?.split_once("](")?.1.strip_suffix(')'));
    let mut files: Vec<_> = links.map(str::to_lowercase).collect();
    assert_eq!(files.len(), 16, "{index}");
    files.sort();
    files.dedup();
    assert_eq!(files.len(), 16, "{index}");
    let data = fs::read_to_string(temp.path().join("json/roblox.json")).unwrap();
    assert!(data.contains("A & B") && !data.contains("<b>") && !data.contains("note"));
}

#[test]
fn preview_matches_written_files_and_keeps_previous_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let store = fixture(temp.path());
    let folder = temp.path().join("reference");
    // The package is offered only where one can be exported.
    let listed = formats(&store).contains(&"vdp".to_string());
    let vdp = json!({"folder":folder,"format":"vdp","scope":{"all":true}});
    assert_eq!(listed, call(&store, "export.preview", &vdp).is_ok());
    assert_eq!(formats(&store).len(), 4 + usize::from(listed));
    for format in ["luau-types", "typescript", "json", "markdown"] {
        let args = args(&folder, format, true);
        let preview = call(&store, "export.preview", &args).unwrap();
        assert_eq!(preview["entries"], 6);
        assert_eq!(preview["howTo"].as_array().unwrap().len(), 3);
        assert!(preview["howTo"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("The files are in "));
        assert!(preview["howTo"][0]["text"]
            .as_str()
            .unwrap()
            .contains(folder.to_str().unwrap()));
        let report = call(&store, "export.write", &args).unwrap();
        for (i, file) in report["files"].as_array().unwrap().iter().enumerate() {
            let text = fs::read_to_string(folder.join(file["path"].as_str().unwrap())).unwrap();
            assert_eq!(
                text.len(),
                preview["files"][i]["bytes"].as_u64().unwrap() as usize
            );
            assert!(text.starts_with(preview["files"][i]["head"].as_str().unwrap()));
            assert!(!text.contains('\u{2014}'));
        }
        assert!(
            fs::read_to_string(folder.join("README.md"))
                .unwrap()
                .lines()
                .count()
                <= 25
        );
        let repeat = call(&store, "export.write", &args).unwrap();
        assert!(repeat["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["state"] == "same"));
    }
    let luau = fs::read_to_string(folder.join("roblox.d.luau")).unwrap();
    for term in [
        "Part extends BasePart",
        "read ClassName: string",
        "Shape: EnumPartType",
        "Missing: unknown",
        "Changed: RBXScriptSignal<string>",
        "Moved: RBXScriptSignal<number, string>",
        "_end: boolean?",
        "...: unknown",
        "[\"Active Color\"]: string",
        "[\"end\"]: EnumPartType",
        "EnumPartType_INTERNAL extends Enum with",
        "type ENUM_LIST = {",
        "declare Instance: { new: ((className: string, parent: Instance?) -> Instance) }",
        "Position: Vector3",
    ] {
        assert!(luau.contains(term), "{term}")
    }
    fs::write(folder.join("roblox.json"), "personal data").unwrap();
    let report = call(&store, "export.write", &args(&folder, "json", false)).unwrap();
    let kept = report["kept"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|p| p.ends_with("roblox.json"))
        .unwrap();
    assert!(kept.starts_with("replaced-"));
    assert_eq!(
        fs::read_to_string(folder.join(kept)).unwrap(),
        "personal data"
    );
    let data: Value =
        serde_json::from_slice(&fs::read(folder.join("roblox.json")).unwrap()).unwrap();
    assert_eq!(data["entries"].as_array().unwrap().len(), 1);
}

#[test]
fn vdp_prefers_store_package_and_flags_older_version() {
    let temp = tempfile::tempdir().unwrap();
    let store = fixture(temp.path());
    let pkg_dir = temp.path().join("package").join("abc123");
    fs::create_dir_all(&pkg_dir).unwrap();
    let vdp_bytes = br#"{"classes":[{"name":"Part"}],"enums":[]}"#;
    let facts_bytes = br#"{"facts":[]}"#;
    let vdp_sha = format!("{:x}", Sha256::digest(vdp_bytes));
    let facts_sha = format!("{:x}", Sha256::digest(facts_bytes));
    let latest = json!({
        "package": {"file": "roblox-engine-api.vdp.json", "sha256": vdp_sha},
        "facts": {"file": "roblox-engine-api.facts.json", "sha256": facts_sha},
        "source": {"apiDump": {"robloxVersion": "0.745.0.7451137"}}
    });
    fs::write(pkg_dir.join("roblox-engine-api.vdp.json"), vdp_bytes).unwrap();
    fs::write(pkg_dir.join("roblox-engine-api.facts.json"), facts_bytes).unwrap();
    fs::write(
        pkg_dir.join("latest.json"),
        serde_json::to_vec(&latest).unwrap(),
    )
    .unwrap();

    let out = temp.path().join("vdp-out");
    let preview = call(
        &store,
        "export.preview",
        &json!({
            "format": "vdp",
            "scope": {"roots": [{"kind": "class", "name": "Part"}], "withRelated": true},
            "folder": out
        }),
    )
    .unwrap();
    assert_eq!(preview["entries"], 1);
    assert!(preview["note"]
        .as_str()
        .unwrap()
        .contains("full published package"));
    let readme_head = preview["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == "README.md")
        .unwrap()["head"]
        .as_str()
        .unwrap();
    assert!(readme_head.contains("0.745.0.7451137 (older than library 0.999.0)"));
}

#[test]
fn multi_root_example_includes_chosen_classes() {
    let temp = tempfile::tempdir().unwrap();
    let store = fixture(temp.path());
    let folder = temp.path().join("multi");
    let preview = call(
        &store,
        "export.preview",
        &json!({
            "format": "luau-types",
            "folder": folder,
            "scope": {
                "roots": [
                    {"kind": "class", "name": "Part"},
                    {"kind": "class", "name": "Players"},
                    {"kind": "enum", "name": "PartType"}
                ],
                "withRelated": true
            }
        }),
    )
    .unwrap();
    let code = preview["example"]["code"].as_str().unwrap();
    assert!(code.contains("Instance.new(\"Part\")"), "{code}");
    assert!(code.contains("game:GetService(\"Players\")"), "{code}");
    assert!(code.contains("Enum.PartType.Ball"), "{code}");
    assert!(code.contains("EnumPartType"), "{code}");
    let out_dir = temp.path().join("multi-write");
    call(
        &store,
        "export.write",
        &json!({
            "format": "luau-types",
            "folder": out_dir,
            "scope": {
                "roots": [
                    {"kind": "class", "name": "Part"},
                    {"kind": "class", "name": "Players"},
                    {"kind": "enum", "name": "PartType"}
                ],
                "withRelated": true
            }
        }),
    )
    .unwrap();
    let luau = fs::read_to_string(out_dir.join("roblox.d.luau")).unwrap();
    assert!(luau.contains("function GetService(self, name: string): Instance"));
    assert!(luau.contains("declare game: DataModel"));
    let readme = fs::read_to_string(out_dir.join("README.md")).unwrap();
    assert!(readme
        .lines()
        .any(|l| serde_json::from_str::<Value>(l).is_ok()));
}

#[test]
fn omits_unknown_engine_version_and_supports_math_metamethods() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("unknown_ver.sqlite");
    drop(Store::open(&db).unwrap());
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(
        "
        INSERT INTO classes(name,superclass,flags) VALUES ('Instance',NULL,'NotCreatable');
        INSERT INTO doc_entries(kind,name,summary) VALUES ('dataType','Vector3','3D vector');
        INSERT INTO doc_members(owner_kind,owner_name,member_name,member_kind,member_type) VALUES
            ('dataType','Vector3','+','MathOperation',NULL);
        INSERT INTO doc_signatures(id,parameters,returns) VALUES
            (last_insert_rowid(),'[{\"name\":\"a\",\"param_type\":\"Vector3\",\"summary\":\"\"},{\"name\":\"b\",\"param_type\":\"Vector3\",\"summary\":\"\"}]','[{\"return_type\":\"Vector3\",\"summary\":\"\"}]');
        ",
    )
    .unwrap();
    drop(c);
    let store = Store::open_read_only(&db).unwrap();
    let out = temp.path().join("out");
    call(
        &store,
        "export.write",
        &json!({"format":"luau-types","folder":out,"scope":{"all":true}}),
    )
    .unwrap();
    let readme = fs::read_to_string(out.join("README.md")).unwrap();
    assert!(!readme.contains("unknown"));
    let luau = fs::read_to_string(out.join("roblox.d.luau")).unwrap();
    assert!(luau.contains("__add: ((self: Vector3, other: Vector3) -> Vector3)"));
}

#[test]
fn rejects_escapes_and_missing_roots() {
    let temp = tempfile::tempdir().unwrap();
    let store = fixture(temp.path());
    let mut a = args(&temp.path().join("export"), "markdown", false);
    a["scope"]["roots"][0] = json!({"kind":"guide","name":"../unsafe"});
    let r = call(&store, "export.write", &a).unwrap();
    assert!(r["files"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| Path::new(f["path"].as_str().unwrap()).components().count() == 1));
    a["scope"]["roots"][0]["name"] = json!("unknown");
    assert!(call(&store, "export.preview", &a).is_err());
    assert!(call(
        &store,
        "export.write",
        &args(&temp.path().join("../escape"), "json", true)
    )
    .is_err());
    let dir = temp.path().join("collision");
    fs::create_dir_all(dir.join("roblox.json")).unwrap();
    assert!(call(&store, "export.write", &args(&dir, "json", true)).is_err());
    assert!(!dir.join("README.md").exists());
}
