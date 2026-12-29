//! Seeded update runs with faults. After every run the library opens, each part is completely one revision,
//! and a run without faults ends with the newest one.
//!
//! VW_SIM_RUNS sets how many runs (300), VW_SIM_FROM the first seed, VW_SIM_JOBS the threads (3).
#[path = "sim/world.rs"]
mod world;

use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use vw_docs_core::api::{should_update_on_open, Api};
use world::*;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

/// What happens at the steps the update reports, beside the faults of the network.
#[derive(Clone, Debug, Default)]
struct Plan {
    network: HashMap<usize, Fault>,
    aim: Option<(&'static str, Fault)>,
    /// A broken or killed step inside the database, by how much work was done before.
    inside: Option<(usize, bool)>,
    steps: BTreeMap<usize, Fault>,
    /// Pages the library may still grow, as on a disk that is nearly full.
    room: Option<u32>,
}
impl Plan {
    /// Without a saved copy nothing tells that a readable download is short, so that fault needs one.
    fn settle(&mut self, whole: bool) {
        let aim = self.aim.as_mut().map(|a| &mut a.1);
        let faults = self.network.values_mut().chain(aim);
        for f in faults.filter(|f| !whole && **f == Fault::Partial) {
            *f = Fault::Truncated
        }
    }
}
fn whole(parts: &Parts) -> bool {
    parts.0.is_some() && parts.1.is_some() && parts.2.is_some()
}
fn plan(dice: &mut Dice, kill: bool) -> Plan {
    let mut plan = Plan::default();
    let faults = [
        Fault::Lost,
        Fault::Status(403),
        Fault::Status(429),
        Fault::Status(500),
        Fault::Status(503),
        Fault::Wrong,
        Fault::Truncated,
        Fault::Truncated,
        Fault::Empty,
        Fault::Partial,
        Fault::Stop,
        Fault::Move,
        Fault::Move,
    ];
    for _ in 0..dice.below(4) {
        plan.network
            .insert(dice.below(26), faults[dice.below(faults.len())]);
    }
    if dice.chance(50) {
        let sources = [
            "Full-API-Dump",
            "version.txt",
            "codeload",
            "docs/release-notes",
            "release-notes-",
            "/classes/",
        ];
        plan.aim = Some((
            sources[dice.below(sources.len())],
            faults[dice.below(faults.len())],
        ));
    }
    if dice.chance(if kill { 60 } else { 25 }) {
        // Small numbers are the most likely, all of an update is reached.
        let reach = 1 << dice.below(13);
        plan.inside = Some((dice.below(reach), kill))
    }
    if dice.chance(15) {
        // A source that is gone for the whole run.
        plan.network = (0..60).map(|i| (i, Fault::Lost)).collect()
    }
    for _ in 0..dice.below(3) {
        let fault = if dice.chance(50) {
            Fault::Stop
        } else {
            Fault::Move
        };
        plan.steps.insert(dice.below(45), fault);
    }
    if dice.chance(15) {
        plan.room = Some(dice.below(40) as u32)
    }
    if kill {
        if dice.chance(50) {
            plan.network.insert(dice.below(26), Fault::Kill);
        } else {
            plan.steps.insert(dice.below(45), Fault::Kill);
        }
    }
    plan
}

fn connect(path: &Path) -> Connection {
    Connection::open(path).unwrap()
}
fn update(path: &Path, world: &Arc<World>, plan: &Plan) -> Result<(Value, Vec<Value>), String> {
    let mut api = Api::with_network(path, world.clone()).map_err(|e| format!("open: {e:?}"))?;
    if let Some(room) = plan.room {
        let pages: u32 = connect(path)
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap();
        api.limit_pages(Some(pages + room))
    }
    world.plan(plan.network.clone(), plan.aim);
    if let Some((after, kill)) = plan.inside {
        let work = AtomicUsize::new(0);
        api.disturb(move || {
            let now = work.fetch_add(1, Ordering::Relaxed) == after;
            if now && kill {
                std::process::abort()
            }
            now
        })
    }
    let mut steps = Vec::new();
    let mut trouble = None;
    let result = api.call("update.run", json!({}), |p| {
        let n = steps.len();
        match plan.steps.get(&n) {
            Some(Fault::Stop) => {
                api.call("update.cancel", json!({}), |_| {}).unwrap();
            }
            Some(Fault::Move) => world.advance(n),
            Some(Fault::Kill) => std::process::abort(),
            _ => {}
        }
        // Reading goes on during the update.
        if n % 5 == 0 && trouble.is_none() {
            let found = api.call("search", json!({"q":"part"}), |_| {});
            let status = api.call("status", json!({}), |_| {});
            match (found, status) {
                (Ok(found), Ok(status)) => {
                    if p["step"] != "saving" && status["ready"] == true && found["total"] == 0 {
                        trouble = Some(format!("nothing found at step {n}: {p}"))
                    }
                }
                other => trouble = Some(format!("reading failed at step {n}: {other:?}")),
            }
        }
        steps.push(p);
    });
    if let Some(trouble) = trouble {
        return Err(trouble);
    }
    match result {
        Ok(report) => Ok((report, steps)),
        // Even the note about the last check may not fit on a full disk.
        Err(e) if plan.room.is_some() && e.code == "full" => {
            Ok((json!({"ok":false,"parts":[],"full":true}), steps))
        }
        Err(e) if plan.inside.is_some() && e.code == "storage" => {
            Ok((json!({"ok":false,"parts":[],"full":true}), steps))
        }
        Err(e) => Err(format!("update: {e:?}")),
    }
}

type Parts = (Option<u32>, Option<u32>, Option<u32>);
/// The revision each part is at. Fails when a part is a mix or incomplete.
fn inspect(path: &Path, world: &World) -> Result<Parts, String> {
    let now = *world.now.lock().unwrap();
    let db = connect(path);
    let check: String = db
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    if check != "ok" {
        return Err(format!("damaged file: {check}"));
    }
    let list = |sql: &str| -> Vec<String> {
        let mut stmt = db.prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    let one = |sql: &str| list(sql).pop();

    let sha = one("SELECT value FROM meta WHERE key='commit_sha'");
    let api = match &sha {
        None => {
            if one("SELECT count(*)||'' FROM classes").as_deref() != Some("0") {
                return Err("classes without a source".into());
            }
            None
        }
        Some(sha) => {
            let r = (0..=now.api)
                .find(|r| commit("api", *r) == *sha)
                .ok_or("unknown api commit")?;
            let raw: Value = serde_json::from_str(&dump(r)).unwrap();
            let names: Vec<_> = raw["Classes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["Name"].as_str().unwrap())
                .collect();
            if list("SELECT name FROM classes ORDER BY rowid") != names {
                return Err(format!("classes are not those of revision {r}"));
            }
            if list("SELECT DISTINCT default_value FROM members") != [format!("r{}", content(r))] {
                return Err(format!("members are not those of revision {r}"));
            }
            if one("SELECT count(*)||'' FROM members") != Some((names.len() * 4).to_string()) {
                return Err("members are missing".into());
            }
            if one("SELECT value||'' FROM enum_items WHERE name='Neon'")
                != Some(content(r).to_string())
            {
                return Err("enums are of another revision".into());
            }
            if one("SELECT value FROM meta WHERE key='engine_version'") != Some(version(r)) {
                return Err("version and content differ".into());
            }
            Some(r)
        }
    };
    let sha = one("SELECT value FROM doc_meta WHERE key='commit_sha'");
    let docs = match &sha {
        None => None,
        Some(sha) => {
            let r = (0..=now.docs)
                .find(|r| commit("docs", *r) == *sha)
                .ok_or("unknown docs commit")?;
            let mark = format!("d{}", content(r));
            if list("SELECT DISTINCT summary FROM doc_entries UNION SELECT DISTINCT summary FROM doc_members") != [mark.clone()] {
                return Err(format!("texts are not those of revision {r}"));
            }
            if one("SELECT count(*)||'' FROM doc_entries") != Some(doc_count(r).to_string()) {
                return Err("texts are missing".into());
            }
            if list("SELECT json_extract(data,'$.title') FROM web_actions")
                != [mark.clone(), mark.clone()]
            {
                return Err(format!("web actions are not those of revision {r}"));
            }
            for samples in list("SELECT code_samples FROM doc_entries UNION ALL SELECT code_samples FROM doc_members") {
                for s in serde_json::from_str::<Vec<Value>>(&samples).unwrap() {
                    let id = s["id"].as_str().unwrap();
                    if s["resolved"] == true && !(0..=now.docs).any(|r| s["code"] == example(id, r)) {
                        return Err(format!("wrong example {s}"));
                    }
                }
            }
            Some(r)
        }
    };
    let pages: Vec<(u32, String)> = db
        .prepare("SELECT release,content_json FROM release_pages ORDER BY release")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let top = pages.last().map(|p| p.0);
    if let Some(top) = top {
        let numbers: Vec<_> = pages.iter().map(|p| p.0).collect();
        let wanted: Vec<_> = (numbers[0]..=top).filter(|n| *n != GAP).collect();
        if numbers != wanted {
            return Err(format!("releases have holes: {numbers:?}"));
        }
        for (n, text) in &pages {
            let stored: Vec<Value> = serde_json::from_str(text).unwrap();
            let stored: Vec<_> = stored
                .iter()
                .map(|v| {
                    (
                        v["ReleaseNotesText"].as_str().unwrap().to_owned(),
                        v["Status"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            let fits = (0..=now.releases).any(|r| {
                notes(*n, r)
                    .iter()
                    .map(|(t, s)| (t.clone(), s.to_string()))
                    .collect::<Vec<_>>()
                    == stored
            });
            // A page may be empty at first. It is read again until it has notes.
            if !fits && !stored.is_empty() {
                return Err(format!(
                    "release {n} has notes that never existed: {stored:?}"
                ));
            }
        }
    }
    let undo = one("SELECT count(*)||'' FROM jobs WHERE can_undo")
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let copies = one(
        "SELECT count(*)||'' FROM sqlite_master WHERE type='table' AND name GLOB 'undo_[0-9]*'",
    )
    .unwrap()
    .parse::<usize>()
    .unwrap();
    if undo > 3 || copies != undo * 13 {
        return Err(format!(
            "{undo} updates can be undone, {copies} copied tables"
        ));
    }
    Ok((api, docs, top))
}
/// All content of the three parts, to compare states exactly. Where unchanged content was last seen is not content.
fn content_of(path: &Path) -> String {
    let db = connect(path);
    let mut out = String::new();
    for table in [
        "classes",
        "members",
        "enums",
        "enum_items",
        "doc_entries",
        "doc_members",
        "doc_signatures",
        "doc_paths",
        "release_pages",
        "changes",
        "web_actions",
    ] {
        let mut stmt = db
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1"))
            .unwrap();
        let columns: Vec<_> = (0..stmt.column_count())
            .filter(|i| stmt.column_name(*i).unwrap() != "fetched_at")
            .collect();
        let mut rows = stmt.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            for &i in &columns {
                out += &format!("{:?}|", row.get_ref(i).unwrap())
            }
            out.push('\n')
        }
    }
    out
}

fn child_plan(seed: u64, run: usize, whole: bool) -> Plan {
    let mut plan = plan(&mut Dice(seed ^ (run as u64) << 40 ^ 0xC0FFEE), true);
    plan.settle(whole);
    plan
}
/// Runs one update in a process of its own that ends in the middle.
fn killed(seed: u64, run: usize, path: &Path, now: Revision, wait: Option<u64>, whole: bool) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "one_update_that_is_killed", "--ignored"])
        .env(
            "VW_SIM_CHILD",
            format!(
                "{seed} {run} {} {} {} {} {}",
                now.api,
                now.docs,
                now.releases,
                u8::from(wait.is_some()),
                u8::from(whole)
            ),
        )
        .env("VW_SIM_PATH", path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    if let Some(ms) = wait {
        std::thread::sleep(Duration::from_millis(ms));
        let _ = child.kill();
    }
    child.wait().unwrap();
}
#[test]
#[ignore = "started by the simulation"]
fn one_update_that_is_killed() {
    let Ok(text) = std::env::var("VW_SIM_CHILD") else {
        return;
    };
    let n: Vec<u64> = text.split(' ').map(|n| n.parse().unwrap()).collect();
    let world = World::new(Revision {
        api: n[2] as u32,
        docs: n[3] as u32,
        releases: n[4] as u32,
    });
    let plan = if n[5] == 1 {
        Plan::default()
    } else {
        child_plan(n[0], n[1] as usize, n[6] == 1)
    };
    let path = std::env::var_os("VW_SIM_PATH").unwrap();
    let _ = update(Path::new(&path), &world, &plan);
}

/// The app as it opens after a run: does it start an update by itself, now and an hour later?
fn starts_itself(
    path: &Path,
    world: &Arc<World>,
    failed: bool,
    tally: &Tally,
) -> Result<(), String> {
    let api = Api::with_network(path, world.clone()).map_err(|e| format!("open: {e:?}"))?;
    let last = api
        .call("status", json!({}), |_| {})
        .map_err(|e| format!("{e:?}"))?["lastCheck"]
        .take();
    let complete = last["at"].as_i64().filter(|_| last["state"] != "unknown");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let soon = should_update_on_open(true, complete, now);
    tally.add(if soon {
        "opening starts an update"
    } else {
        "opening waits for the next hour"
    });
    if soon != (failed || complete.is_none()) {
        return Err(format!("opening the app gives {soon} after {last}"));
    }
    if !should_update_on_open(true, complete, now + 3600) || should_update_on_open(false, None, now)
    {
        return Err("the hour or the setting is not respected".into());
    }
    Ok(())
}

#[derive(Default)]
struct Tally(Mutex<BTreeMap<String, usize>>);
impl Tally {
    fn add(&self, name: &str) {
        *self.0.lock().unwrap().entry(name.into()).or_default() += 1
    }
}

fn simulate(seed: u64, tally: &Tally) -> Result<(), String> {
    let mut dice = Dice(seed);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vw-docs.sqlite");
    let world = World::new(Revision {
        api: dice.below(5) as u32,
        docs: dice.below(5) as u32,
        releases: dice.below(5) as u32,
    });
    let clean = Plan::default();
    if dice.chance(75) {
        update(&path, &world, &clean)?;
    } else {
        Api::with_network(&path, world.clone()).map_err(|e| format!("{e:?}"))?;
    }
    let mut before = inspect(&path, &world)?;
    let runs = 1 + dice.below(3);
    for run in 0..runs {
        for _ in 0..dice.below(4) {
            world.advance(dice.below(3))
        }
        if dice.chance(12) {
            let wait = dice.chance(40).then(|| 20 + dice.below(120) as u64);
            tally.add(if wait.is_some() {
                "killed at any moment"
            } else {
                "killed at a step"
            });
            // A step inside the child may move its own world, so this one has to know those revisions too.
            killed(
                seed,
                run,
                &path,
                *world.now.lock().unwrap(),
                wait,
                whole(&before),
            );
            {
                let mut now = world.now.lock().unwrap();
                now.api += 3;
                now.docs += 3;
                now.releases += 3;
            }
            before =
                inspect(&path, &world).map_err(|e| format!("after the kill in run {run}: {e}"))?;
            starts_itself(&path, &world, false, tally)?;
            continue;
        }
        let mut plan = plan(&mut dice, false);
        plan.settle(whole(&before));
        let start = content_of(&path);
        let context = |e: String| {
            format!(
                "run {run}, {plan:?}, world {:?}: {e}",
                world.now.lock().unwrap()
            )
        };
        let (report, steps) = update(&path, &world, &plan).map_err(&context)?;
        let after = inspect(&path, &world).map_err(&context)?;
        for f in plan.network.values().chain(plan.steps.values()) {
            tally.add(&format!("planned {f:?}"))
        }
        if report["full"] == true
            || steps.iter().any(|s| {
                s["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("disk is full"))
            })
        {
            tally.add("disk was full")
        }
        if plan.inside.is_some() {
            tally.add("a database step was broken")
        }
        if let Some((_, f)) = plan.aim {
            tally.add(&format!("aimed {f:?}"))
        }
        if report["full"] != true && (report["changed"] == true) == (content_of(&path) == start) {
            return Err(context(format!(
                "says changed {}: {report}",
                report["changed"]
            )));
        }
        tally.add(if report["ok"] == true {
            "faulty run ended well"
        } else {
            "faulty run reported a failure"
        });
        for part in report["parts"].as_array().unwrap() {
            let (old, new, stored) = match part["id"].as_str().unwrap() {
                "api" => (
                    before.0.map(|r| json!(version(r))),
                    after.0.map(|r| json!(version(r))),
                    "api",
                ),
                "docs" => (
                    before.1.map(|r| json!(commit("docs", r))),
                    after.1.map(|r| json!(commit("docs", r))),
                    "docs",
                ),
                _ => (
                    before.2.map(|r| json!(r)),
                    after.2.map(|r| json!(r)),
                    "releases",
                ),
            };
            if part["to"] != new.clone().unwrap_or_default() {
                return Err(context(format!(
                    "{stored} reports {} but has {new:?}",
                    part["to"]
                )));
            }
            if part["from"] != old.unwrap_or_default() {
                return Err(context(format!(
                    "{stored} reports a wrong start {}",
                    part["from"]
                )));
            }
            if part["state"] == "failed" && part["message"].as_str().is_none_or(str::is_empty) {
                return Err(context("a failure without a reason".into()));
            }
        }
        // A full disk may not even hold the note about the failure.
        if report["full"] != true {
            starts_itself(&path, &world, report["ok"] != true, tally).map_err(&context)?;
        }
        if (after.0 < before.0) || (after.1 < before.1) || (after.2 < before.2) {
            return Err(context(format!("went back from {before:?} to {after:?}")));
        }
        before = after
    }

    // Without faults everything ends current.
    if dice.chance(30) {
        world.advance(dice.below(3))
    }
    let state = content_of(&path);
    let (report, _) = update(&path, &world, &clean)?;
    let now = *world.now.lock().unwrap();
    let log = || world.log.lock().unwrap().join("\n");
    if report["ok"] != true {
        return Err(format!("the clean run failed: {report}\n{}", log()));
    }
    let end = inspect(&path, &world)?;
    if end != (Some(now.api), Some(now.docs), Some(latest(now.releases))) {
        return Err(format!(
            "the clean run ended at {end:?}, the world is at {now:?}"
        ));
    }
    let api = Api::with_network(&path, world.clone()).unwrap();
    let call = |name: &str, args: Value| {
        api.call(name, args, |_| {})
            .map_err(|e| format!("{name}: {e:?}"))
    };
    let status = call("status", json!({}))?;
    if status["lastCheck"]["state"] != "current" {
        return Err(format!(
            "the clean run does not end current: {}",
            status["lastCheck"]
        ));
    }
    let newest = call("release", json!({"release":latest(now.releases)}))?;
    let wanted = notes(latest(now.releases), now.releases);
    for n in (FIRST_RELEASE..=latest(now.releases)).filter(|n| *n != GAP) {
        if call("release", json!({ "release": n }))?["notes"]
            .as_array()
            .unwrap()
            .len()
            != 2
        {
            return Err(format!("the notes of {n} are missing at the end"));
        }
    }
    if newest["notes"][1]["status"] != wanted[1].1.to_lowercase() {
        return Err("the newest notes are old".into());
    }
    for class in ["Part", "Humanoid"] {
        let entry = call("entry", json!({"kind":"class","name":class}))?;
        if entry["samples"][0]["code"].is_null() {
            return Err(format!("the example of {class} is missing\n{}", log()));
        }
    }
    if call("entry", json!({"kind":"class","name":"Sound"}))?["samples"] != json!([]) {
        return Err("an example without code is shown".into());
    }
    if cfg!(feature = "package")
        && vw_docs_core::published(&vw_docs_core::Store::open(&path).unwrap()).is_none()
    {
        return Err("the package is missing".into());
    }

    // Undo brings back exactly the state before, and the next update is current again.
    if let Some(id) = report["undo"].as_str() {
        tally.add("undone");
        call("update.undo", json!({ "id": id }))?;
        let back = content_of(&path);
        if back != state {
            let differ = |a: &str, b: &str| {
                a.lines()
                    .filter(|l| !b.contains(l))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            return Err(format!(
                "undo did not bring back the state before, gone:\n{}\nnew:\n{}",
                differ(&state, &back),
                differ(&back, &state)
            ));
        }
        inspect(&path, &world)?;
        update(&path, &world, &clean)?;
        if inspect(&path, &world)? != end {
            return Err("the update after undo is not current".into());
        }
    }
    let (report, _) = update(&path, &world, &clean)?;
    if report["changed"] != false || !report["undo"].is_null() {
        return Err(format!(
            "an update without news changed something: {report}"
        ));
    }
    Ok(())
}

#[test]
fn updates_survive_faults() {
    let number = |name: &str, default: usize| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let (runs, from, jobs) = (
        number("VW_SIM_RUNS", 300),
        number("VW_SIM_FROM", 0),
        number("VW_SIM_JOBS", 3),
    );
    let next = AtomicUsize::new(from);
    let tally = Tally::default();
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed >= from + runs || failures.lock().unwrap().len() >= 5 {
                    break;
                }
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    simulate(seed as u64, &tally)
                }))
                .unwrap_or_else(|_| Err("panicked".into()));
                match result {
                    Ok(()) => tally.add("seeds passed"),
                    Err(e) => failures.lock().unwrap().push(format!("seed {seed}: {e}")),
                }
            });
        }
    });
    for (name, count) in tally.0.lock().unwrap().iter() {
        println!("{count:6} {name}")
    }
    let failures = failures.into_inner().unwrap();
    assert!(
        failures.is_empty(),
        "\n{}\nRepeat one with VW_SIM_FROM=<seed> VW_SIM_RUNS=1",
        failures.join("\n\n")
    );
}
