//! What a person meets around an update: the report, undo, stopping, old and broken files, settings.
#[allow(dead_code)]
#[path = "sim/world.rs"]
mod world;

use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc, Arc, Mutex,
    },
};
use vw_docs_core::{api::Api, fetch::Network};
use world::*;

fn call(api: &Api, name: &str, args: Value) -> Value {
    api.call(name, args, |_| {}).unwrap()
}
fn filled(path: &Path) -> (Api, Arc<World>) {
    let world = World::new(Revision {
        api: 1,
        docs: 1,
        releases: 3,
    });
    let api = Api::with_network(path, world.clone()).unwrap();
    assert_eq!(call(&api, "update.run", json!({}))["ok"], true);
    (api, world)
}

#[test]
fn an_update_without_news_says_so_and_leaves_nothing_to_undo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sqlite");
    let (api, _) = filled(&path);
    // The same content, but stored by an older reader.
    Connection::open(&path)
        .unwrap()
        .execute("UPDATE doc_meta SET value='old' WHERE key='reader'", [])
        .unwrap();
    let report = call(&api, "update.run", json!({}));
    assert_eq!(
        (&report["changed"], &report["undo"]),
        (&json!(false), &Value::Null),
        "{report}"
    );
    assert!(report["parts"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["state"] == "current"));
    let items = call(&api, "update.history", json!({}))["items"].take();
    assert!(
        items
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["canUndo"] == false),
        "{items}"
    );
}
#[test]
fn entries_of_older_versions_without_news_cannot_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sqlite");
    let (api, _) = filled(&path);
    let parts =
        json!([{"id":"api","state":"current","added":0,"changed":0,"removed":0}]).to_string();
    let db = Connection::open(&path).unwrap();
    for text in ["Everything is up to date", "Update interrupted"] {
        db.execute(
            "INSERT INTO jobs(at,parts,summary,can_undo) VALUES(1,?,?,1)",
            [parts.as_str(), text],
        )
        .unwrap();
    }
    let items = call(&api, "update.history", json!({}))["items"].take();
    assert_eq!(items.as_array().unwrap().len(), 3);
    assert!(
        items
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["canUndo"] == false),
        "{items}"
    );
}
#[test]
fn release_lists_say_what_ordinary_scripts_cannot_use() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sqlite");
    let (api, world) = filled(&path);
    world.now.lock().unwrap().api = 3;
    let report = call(&api, "update.run", json!({}));
    let release = report["parts"][0]["to"]
        .as_str()
        .unwrap()
        .split('.')
        .nth(1)
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let hidden = || {
        let added = call(&api, "release", json!({ "release": release }))["api"]["added"].take();
        let find = |name: &str| {
            let r = added.as_array().unwrap().iter().find(|r| r["name"] == name);
            r.unwrap_or_else(|| panic!("{name} in {added}"))["hidden"].clone()
        };
        (find("New2"), find("Secret2"), find("Inside2"))
    };
    assert_eq!(hidden(), (json!(false), json!(true), json!(true)));
    // Lists from before the mark existed answer the same.
    Connection::open(&path)
        .unwrap()
        .execute("UPDATE changes SET data=replace(replace(data,'\"hidden\":true,',''),'\"hidden\":false,','')", [])
        .unwrap();
    let plain: String = Connection::open(&path)
        .unwrap()
        .query_row("SELECT group_concat(data) FROM changes", [], |r| r.get(0))
        .unwrap();
    assert!(!plain.contains("\"hidden\""), "{plain}");
    assert_eq!(hidden(), (json!(false), json!(true), json!(true)));
}
#[test]
fn members_and_guides_say_where_they_belong() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _) = filled(&dir.path().join("a.sqlite"));
    let hit = |q: &str| call(&api, "search", json!({ "q": q }))["hits"][0].take();
    assert_eq!(hit("Part.Value0")["ownerKind"], "class");
    assert_eq!(hit("task.wait")["ownerKind"], "library");
    assert_eq!(hit("Material.Neon")["ownerKind"], "enum");
    assert_eq!(hit("Guide 1")["path"], "guides/g1");
    assert_eq!(
        call(&api, "browse", json!({"kind":"guide"}))["items"][0]["path"],
        "guides/g0"
    );
    let by = |name: &str| call(&api, "entry", json!({"kind":"guide","name":name}));
    assert_eq!(by("guides/g1"), by("Guide 1"));
    assert_eq!(by("guides/g1")["path"], "guides/g1");
    assert_eq!(by("guides/none"), Value::Null);
}
#[test]
fn examples_that_are_refused_follow_later() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(Revision::default());
    let api = Api::with_network(dir.path().join("a.sqlite"), world.clone()).unwrap();
    world.plan(Default::default(), Some(("/classes/", Fault::Status(429))));
    let report = call(&api, "update.run", json!({}));
    assert_eq!(
        (&report["ok"], &report["parts"][1]["state"]),
        (&json!(true), &json!("updated"))
    );
    let text = report["parts"][1]["message"].as_str().unwrap();
    assert!(
        text.ends_with("code examples follow with the next update."),
        "{text}"
    );
    let asked = world
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains("/classes/"))
        .count();
    assert!(asked <= 2, "asked {asked} times after the refusal");
    assert_eq!(
        call(&api, "status", json!({}))["lastCheck"]["state"],
        "behind"
    );
    world.plan(Default::default(), None);
    assert_eq!(
        call(&api, "update.run", json!({}))["parts"][1]["state"],
        "updated"
    );
    assert_eq!(
        call(&api, "status", json!({}))["lastCheck"]["state"],
        "current"
    );
}

/// Holds one download until the test lets it go.
struct Slow {
    world: Arc<World>,
    arrived: Mutex<mpsc::Sender<()>>,
    go: Mutex<mpsc::Receiver<()>>,
}
impl Network for Slow {
    fn get(
        &self,
        url: &str,
        stop: &std::sync::atomic::AtomicU8,
    ) -> Result<Vec<u8>, vw_docs_core::api::ApiError> {
        if url.contains("codeload") {
            self.arrived.lock().unwrap().send(()).unwrap();
            self.go.lock().unwrap().recv().unwrap();
        }
        self.world.get(url, stop)
    }
}
#[test]
fn reading_goes_on_and_stopping_works_during_an_update() {
    let dir = tempfile::tempdir().unwrap();
    let (arrived, wait) = mpsc::channel();
    let (go, held) = mpsc::channel();
    let slow = Slow {
        world: World::new(Revision::default()),
        arrived: Mutex::new(arrived),
        go: Mutex::new(held),
    };
    let api = Api::with_network(dir.path().join("a.sqlite"), Arc::new(slow)).unwrap();
    std::thread::scope(|scope| {
        let run = scope.spawn(|| call(&api, "update.run", json!({})));
        wait.recv().unwrap();
        // The engine part is in, the texts are on their way.
        assert_eq!(
            call(&api, "search", json!({"q":"part"}))["hits"][0]["name"],
            "Part"
        );
        assert_eq!(call(&api, "status", json!({}))["ready"], true);
        assert_eq!(
            call(&api, "settings.set", json!({"changes":{"textScale":1.5}}))["textScale"],
            1.5
        );
        assert_eq!(
            api.call("update.run", json!({}), |_| {}).unwrap_err().code,
            "busy"
        );
        assert_eq!(call(&api, "update.cancel", json!({}))["cancelled"], true);
        go.send(()).unwrap();
        let report = run.join().unwrap();
        assert_eq!(report["ok"], false);
        assert_eq!(report["parts"][0]["state"], "updated");
        assert_eq!(report["parts"][1]["state"], "failed");
    });
    assert_eq!(call(&api, "update.cancel", json!({}))["cancelled"], false);
}
/// A transfer that only ends when it is told to.
struct Endless(Mutex<mpsc::Sender<()>>);
impl Network for Endless {
    fn get(&self, _: &str, stop: &AtomicU8) -> Result<Vec<u8>, vw_docs_core::api::ApiError> {
        self.0.lock().unwrap().send(()).unwrap();
        for _ in 0..500 {
            if stop.load(Ordering::Acquire) == 2 {
                return Err(vw_docs_core::api::ApiError::new("cancelled", "Stopped."));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("nobody stopped it")
    }
}
#[test]
fn a_language_on_its_way_stops_and_can_be_asked_for_again() {
    let dir = tempfile::tempdir().unwrap();
    let (arrived, wait) = mpsc::channel();
    let api = Api::with_network(
        dir.path().join("a.sqlite"),
        Arc::new(Endless(Mutex::new(arrived))),
    )
    .unwrap();
    for _ in 0..2 {
        std::thread::scope(|scope| {
            let load = scope.spawn(|| api.call("language.load", json!({"code":"es"}), |_| {}));
            wait.recv().unwrap();
            // Removing waits for the transfer, so nothing of it is left behind.
            let remove = scope.spawn(|| api.call("language.remove", json!({"code":"es"}), |_| {}));
            call(&api, "language.stop", json!({}));
            assert_eq!(load.join().unwrap().unwrap_err().code, "cancelled");
            assert!(remove.join().unwrap().is_ok());
        });
        let left = std::fs::read_dir(dir.path().join("languages"))
            .unwrap()
            .count();
        assert_eq!(left, 0);
    }
}
#[test]
fn saved_settings_win_and_wrong_ones_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sqlite");
    let world = World::new(Revision::default());
    let api = Api::with_network(&path, world.clone()).unwrap();
    assert_eq!(call(&api, "settings.get", json!({}))["theme"], "dark");
    call(&api, "settings.set", json!({"changes":{"theme":"light"}}));
    assert!(api
        .call("settings.set", json!({"changes":{"theme":1}}), |_| {})
        .is_err());
    assert!(api
        .call("settings.set", json!({"changes":{"unknown":1}}), |_| {})
        .is_err());
    drop(api);
    let api = Api::with_network(&path, world).unwrap();
    assert_eq!(call(&api, "settings.get", json!({}))["theme"], "light");
    let first = json!({"show":false,"pictures":true,"animations":true,"videos":true,"sounds":true,"youtube":false});
    assert_eq!(call(&api, "settings.get", json!({}))["media"], first);
    let changes = json!({"media":{"show":true,"videos":false,"pictures":"no","other":true}});
    let mut want = first.clone();
    want["show"] = json!(true);
    want["videos"] = json!(false);
    assert_eq!(
        call(&api, "settings.set", json!({ "changes": changes }))["media"],
        want
    );
    assert_eq!(call(&api, "settings.get", json!({}))["media"], want);
    want["youtube"] = json!(true);
    assert_eq!(
        call(
            &api,
            "settings.set",
            json!({"changes":{"media":{"youtube":true}}})
        )["media"],
        want
    );
}
#[test]
fn an_old_library_is_copied_before_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vw-docs.sqlite");
    let (api, world) = filled(&path);
    drop(api);
    {
        // The old program had none of the newer tables.
        let db = Connection::open(&path).unwrap();
        db.execute_batch("DROP TABLE progress; DROP TABLE jobs; DROP TABLE sample_pages; DROP TABLE changes; PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;").unwrap();
    }
    let api = Api::with_network(&path, world).unwrap();
    assert_eq!(call(&api, "status", json!({}))["ready"], true);
    let copy = Connection::open(dir.path().join("vw-docs.before-rebuild.sqlite")).unwrap();
    let count =
        |db: &Connection, sql: &str| db.query_row(sql, [], |r| r.get::<_, usize>(0)).unwrap();
    assert_eq!(count(&copy, "SELECT count(*) FROM classes"), 8);
    assert_eq!(
        count(
            &copy,
            "SELECT count(*) FROM sqlite_master WHERE name='progress'"
        ),
        0
    );
    assert_eq!(call(&api, "update.run", json!({}))["ok"], true);
}
#[test]
fn a_broken_file_is_put_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vw-docs.sqlite");
    let junk = b"this was never a library ".repeat(400);
    std::fs::write(&path, &junk).unwrap();
    let api = Api::with_network(&path, World::new(Revision::default())).unwrap();
    assert_eq!(call(&api, "status", json!({}))["ready"], false);
    let aside = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path());
    let aside: Vec<_> = aside
        .filter(|p| p.to_string_lossy().contains(".unreadable-"))
        .collect();
    assert_eq!(aside.len(), 1);
    assert_eq!(std::fs::read(&aside[0]).unwrap(), junk);
}
#[test]
fn listed_classes_carry_the_chain_and_tags_of_their_entry() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _) = filled(&dir.path().join("a.sqlite"));
    let list = |kind: &str| call(&api, "browse", json!({ "kind": kind }))["items"].take();
    let classes = list("class");
    assert!(!classes.as_array().unwrap().is_empty());
    for item in classes.as_array().unwrap() {
        let entry = call(&api, "entry", json!({"kind":"class","name":item["name"]}));
        assert_eq!(
            (&item["chain"], &item["tags"]),
            (&entry["chain"], &entry["tags"])
        );
        assert_eq!(item["chain"][0], item["name"]);
    }
    assert!(list("enum")[0]["chain"].is_null());
}

/// Answers every address with the same bytes.
struct Fixed(Vec<u8>, Mutex<usize>);
impl Network for Fixed {
    fn get(
        &self,
        _: &str,
        _: &std::sync::atomic::AtomicU8,
    ) -> Result<Vec<u8>, vw_docs_core::api::ApiError> {
        *self.1.lock().unwrap() += 1;
        Ok(self.0.clone())
    }
}
#[test]
fn a_sound_comes_only_when_it_is_wanted_and_is_one() {
    const URL: &str = "https://prod.docsiteassets.roblox.com/assets/a/b.m4a";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sqlite");
    let with = |bytes: &[u8]| {
        let net = Arc::new(Fixed(bytes.to_vec(), Mutex::new(0)));
        (Api::with_network(&path, net.clone()).unwrap(), net)
    };
    let code = |api: &Api, url: &str| {
        let answer = api.call("media.sound", json!({ "url": url }), |_| {});
        answer.err().map_or("ok".into(), |e| e.code)
    };
    let (api, net) = with(b"\0\0\0\x20ftypM4A \0\0\0\0");
    let set = |media: Value| call(&api, "settings.set", json!({"changes":{"media":media}}));
    assert_eq!(code(&api, URL), "off");
    set(json!({"show":true,"sounds":false}));
    assert_eq!(code(&api, URL), "off");
    set(json!({"sounds":true}));
    for bad in [
        "https://example.com/assets/a.mp3",
        "https://prod.docsiteassets.roblox.com/assets/a.png",
        "https://prod.docsiteassets.roblox.com/assets/../a.mp3",
        "/assets/a.mp3",
        "https://www.youtube-nocookie.com/embed/dVmnD5pn3QI",
    ] {
        assert_eq!(code(&api, bad), "source", "{bad}");
    }
    assert_eq!(*net.1.lock().unwrap(), 0, "a refused address was opened");
    let sound = call(&api, "media.sound", json!({ "url": URL }));
    assert_eq!(
        sound,
        json!({"type":"audio/mp4","bytes":16,"data":"AAAAIGZ0eXBNNEEgAAAAAA=="})
    );
    let general = with(b"\0\0\0\x20ftypisom\0\0\0\0").0;
    assert_eq!(
        call(&general, "media.sound", json!({ "url": URL }))["type"],
        "audio/mp4"
    );
    for bytes in [
        &b"<!DOCTYPE html><html></html>"[..],
        b"\x89PNG\r\n\x1a\n",
        b"",
    ] {
        assert_eq!(code(&with(bytes).0, URL), "type");
    }
    let mut large = vec![0; vw_docs_core::fetch::SOUND_LIMIT + 1];
    large[..4].copy_from_slice(b"OggS");
    assert_eq!(code(&with(&large).0, URL), "size");
}
#[test]
fn an_update_from_before_the_web_list_can_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sqlite");
    let (api, world) = filled(&path);
    world.now.lock().unwrap().docs = 4;
    let id = call(&api, "update.run", json!({}))["undo"].take();
    let copy = format!("undo_{}_web_actions", id.as_str().unwrap());
    let db = Connection::open(&path).unwrap();
    db.execute_batch(&format!("DROP TABLE {copy}")).unwrap();
    let list = || call(&api, "web.list", json!({}))["items"].take();
    let before = list();
    assert_eq!(before.as_array().unwrap().len(), 2);
    let entry = call(&api, "web.entry", json!({"id": before[0]["id"]}));
    assert_eq!(entry["address"], "apis.example/v1/rooms");
    call(&api, "update.undo", json!({ "id": id }));
    // The older copy had no list, so the newest one stays.
    assert_eq!(list(), before);
}
