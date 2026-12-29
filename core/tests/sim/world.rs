//! A small documentation world. Every content is a function of its revision, so a mix of two revisions
//! inside one part is visible.
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex, OnceLock,
    },
};
use vw_docs_core::{api::ApiError, fetch::Network};

pub const FIRST_RELEASE: u32 = 700;
/// This number never had a page.
pub const GAP: u32 = 702;
const CLASSES: [&str; 6] = [
    "Object", "Instance", "BasePart", "Part", "Sound", "Humanoid",
];

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Revision {
    pub api: u32,
    pub docs: u32,
    pub releases: u32,
}
/// Every third revision moves the source without changing the content.
pub fn content(revision: u32) -> u32 {
    revision - u32::from(revision % 3 == 2)
}
pub fn commit(part: &str, revision: u32) -> String {
    vw_docs_core::fetch::sha256_hex(format!("{part} {revision}").as_bytes())[..40].into()
}
pub fn version(revision: u32) -> String {
    format!("0.{}.0.{}", 700 + revision / 2, 7_000_000 + revision)
}
pub fn latest(revision: u32) -> u32 {
    FIRST_RELEASE + 4 + revision / 2
}
pub fn dump(revision: u32) -> String {
    let c = content(revision);
    let classes: Vec<_> = CLASSES
        .iter()
        .map(|n| n.to_string())
        .chain((0..c).flat_map(|i| [format!("New{i}"), format!("Secret{i}")]))
        .enumerate()
        .map(|(i, name)| {
            let members: Vec<_> = (0..4)
                .map(|m| {
                    let secret = name.strip_prefix("Secret");
                    let read = if secret.is_some() { "RobloxScriptSecurity" } else { "None" };
                    let member = match secret {
                        Some(i) if m == 0 => format!("Inside{i}"),
                        _ => format!("Value{m}"),
                    };
                    json!({"MemberType":"Property","Name":member,"Default":format!("r{c}"),
                        "ValueType":{"Category":"Primitive","Name":"int"},"Security":{"Read":read,"Write":"None"}})
                })
                .collect();
            let parent = if i == 0 { "<<<ROOT>>>" } else { CLASSES[(i - 1).min(3)] };
            json!({"Name":name,"Superclass":parent,"MemoryCategory":"Instances","Members":members})
        })
        .collect();
    json!({"Version":1,"Classes":classes,"Enums":[{"Name":"Material","Items":[{"Name":"Plastic","Value":256},{"Name":"Neon","Value":c}]}]}).to_string()
}
pub fn doc_count(revision: u32) -> usize {
    CLASSES.len() + 3 + content(revision) as usize
}
pub fn example(id: &str, revision: u32) -> String {
    format!("print(\"{id} d{}\")", content(revision))
}
fn archive(revision: u32, keep: usize) -> Vec<u8> {
    let c = content(revision);
    let root = format!("creator-docs-{}", commit("docs", revision));
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::fast(),
    ));
    let mut add = |path: String, text: String| {
        let mut header = tar::Header::new_gnu();
        header.set_size(text.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, format!("{root}/{path}"), text.as_bytes())
            .unwrap()
    };
    for (i, name) in CLASSES.iter().enumerate().take(keep) {
        add(
            format!("content/en-us/reference/engine/classes/{name}.yaml"),
            format!("name: {name}\ntype: class\nsummary: d{c}\ndescription: Text d{c}\ncode_samples:\n  - {name}-Use\nproperties:\n  - name: {name}.Value0\n    summary: d{c}\n    type: int\n    code_samples:\n      - {}-Use\n", CLASSES[i.saturating_sub(1)]),
        );
    }
    if keep > 1 {
        add("content/en-us/reference/engine/libraries/task.yaml".into(), format!("name: task\ntype: library\nsummary: d{c}\nfunctions:\n  - name: task.wait\n    summary: d{c}\n    parameters:\n      - name: duration\n        type: number\n    returns:\n      - type: number\n"));
        add("content/en-us/reference/cloud/openapi.json".into(), json!({
            "servers": [{"url": "https://apis.example"}],
            "paths": {"/v1/rooms": {"get": {"summary": format!("d{c}")}, "post": {"summary": format!("d{c}")}}},
        }).to_string());
        for n in 0..c + 2 {
            add(
                format!("content/en-us/guides/g{n}.md"),
                format!("---\ntitle: Guide {n}\ndescription: d{c}\n---\nText d{c}"),
            );
        }
    }
    tar.into_inner().unwrap().finish().unwrap()
}
fn page(data: Value) -> Vec<u8> {
    format!("<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{data}</script></html>")
        .into_bytes()
}
pub fn notes(release: u32, revision: u32) -> Vec<(String, &'static str)> {
    // The notes of a release go live two revisions after its page appears.
    let born = (release - FIRST_RELEASE).saturating_sub(4) * 2;
    let status = if revision >= born + 2 {
        "Live"
    } else {
        "Pending"
    };
    vec![
        (format!("First of {release}"), "Live"),
        (format!("Second of {release}"), status),
    ]
}
fn release_page(release: u32, revision: u32, empty: bool) -> Vec<u8> {
    let list: Vec<_> = notes(release, revision)
        .into_iter()
        .enumerate()
        .filter(|_| !empty)
        .map(|(i, (text, status))| json!({"ReleaseNotesText":text,"ReleaseNotesType":"Fixes","Status":status,"anchorId":format!("n{i}")}))
        .collect();
    let before = if release - 1 == GAP {
        GAP - 1
    } else {
        release - 1
    };
    let mut contents = json!({"title":format!("Release Notes for {release}"),"content":list});
    // Only the newest pages name the one before them.
    if release + 2 > latest(revision) && release > FIRST_RELEASE {
        contents["prev"] = json!(format!("/release-notes/release-notes-{before}"))
    }
    page(json!({"props":{"pageProps":{"data":{"releaseNoteContents":contents}}}}))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    Lost,
    Status(u16),
    Wrong,
    Truncated,
    Empty,
    Partial,
    Stop,
    Move,
    Kill,
}
type Archives = HashMap<(u32, usize), Vec<u8>>;
pub struct World {
    pub now: Mutex<Revision>,
    /// What happens at which request of this run.
    pub plan: Mutex<HashMap<usize, Fault>>,
    pub count: Mutex<usize>,
    /// A fault for the first request with this in its address.
    pub aim: Mutex<Option<(&'static str, Fault)>>,
    pub log: Mutex<Vec<String>>,
}
impl World {
    pub fn new(now: Revision) -> Arc<Self> {
        Arc::new(Self {
            now: Mutex::new(now),
            plan: Mutex::default(),
            count: Mutex::default(),
            aim: Mutex::default(),
            log: Mutex::default(),
        })
    }
    pub fn plan(&self, plan: HashMap<usize, Fault>, aim: Option<(&'static str, Fault)>) {
        *self.aim.lock().unwrap() = aim;
        *self.plan.lock().unwrap() = plan;
        *self.count.lock().unwrap() = 0;
    }
    pub fn advance(&self, which: usize) {
        let mut now = self.now.lock().unwrap();
        match which % 3 {
            0 => now.api += 1,
            1 => now.docs += 1,
            _ => now.releases += 1,
        }
    }
    fn answer(&self, url: &str, fault: Option<Fault>) -> Option<Vec<u8>> {
        let now = *self.now.lock().unwrap();
        let empty = fault == Some(Fault::Empty);
        let partial = fault == Some(Fault::Partial);
        let tail = url.rsplit('/').next().unwrap();
        let head = if url.contains("Client-Tracker") {
            ("api", now.api)
        } else {
            ("docs", now.docs)
        };
        if url.starts_with("https://api.github.com/") {
            let sha = if empty {
                String::new()
            } else {
                commit(head.0, head.1)
            };
            return Some(
                json!({"sha":sha,"commit":{"committer":{"date":"2026-12-26T00:00:00Z"}}})
                    .to_string()
                    .into_bytes(),
            );
        }
        if url.ends_with(".atom") {
            let id = commit(head.0, head.1);
            return Some(format!("<feed><entry><id>tag:github.com,2008:Grit::Commit/{id}</id><updated>2026-12-26T00:00:00Z</updated></entry></feed>").into_bytes());
        }
        if url.starts_with("https://raw.githubusercontent.com/") {
            let sha = url.rsplit('/').nth(1).unwrap();
            let revision = (0..=now.api).find(|r| commit("api", *r) == sha)?;
            if tail == "version.txt" {
                return Some(version(revision).into_bytes());
            }
            let mut dump: Value = serde_json::from_str(&dump(revision)).unwrap();
            if empty || partial {
                dump["Classes"]
                    .as_array_mut()
                    .unwrap()
                    .truncate(if empty { 0 } else { 2 })
            }
            return Some(dump.to_string().into_bytes());
        }
        if url.starts_with("https://codeload.github.com/") {
            let revision = (0..=now.docs).find(|r| commit("docs", *r) == tail)?;
            static CACHE: OnceLock<Mutex<Archives>> = OnceLock::new();
            let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
            let keep = if empty {
                0
            } else if partial {
                1
            } else {
                9
            };
            return Some(
                cache
                    .entry((revision, keep))
                    .or_insert_with(|| archive(revision, keep))
                    .clone(),
            );
        }
        if tail == "release-notes" {
            let top = latest(now.releases) - if partial { 2 } else { 0 };
            let list: Vec<_> = (FIRST_RELEASE..=top)
                .map(|n| json!({"path":format!("/release-notes/release-notes-{n}")}))
                .collect();
            return Some(page(
                json!({"props":{"pageProps":{"navigation":if empty { json!([]) } else { json!(list) }}}}),
            ));
        }
        if let Some(n) = tail.strip_prefix("release-notes-") {
            let n: u32 = n.parse().unwrap();
            if n == GAP || n > latest(now.releases) || n < FIRST_RELEASE {
                return None;
            }
            return Some(release_page(n, now.releases, empty || partial));
        }
        let at = CLASSES.iter().position(|c| *c == tail)?;
        // One example is missing on its page for good.
        let list: Vec<_> = [at, at.saturating_sub(1)]
            .iter()
            .filter(|i| CLASSES[**i] != "Sound" && !empty)
            .map(|i| format!("{}-Use", CLASSES[*i]))
            .map(|id| json!({"identifier":id,"displayName":id,"codeSample":example(&id, now.docs)}))
            .collect();
        Some(page(
            json!({"props":{"pageProps":{"data":{"apiReference":{"codeSamples":list}}}}}),
        ))
    }
}
impl Network for World {
    fn get(&self, url: &str, stop: &AtomicU8) -> Result<Vec<u8>, ApiError> {
        if stop.load(Ordering::Acquire) == 2 {
            return Err(ApiError::new("cancelled", "Stopped"));
        }
        let index = {
            let mut count = self.count.lock().unwrap();
            *count += 1;
            *count - 1
        };
        let mut fault = self.plan.lock().unwrap().get(&index).copied();
        let mut aim = self.aim.lock().unwrap();
        if let Some((_, f)) = aim.take_if(|(part, _)| url.contains(*part)) {
            fault = Some(f)
        }
        drop(aim);
        self.log
            .lock()
            .unwrap()
            .push(format!("{index} {url} {fault:?}"));
        let error = |status: u16| {
            let mut e = ApiError::new(status.to_string(), "Refused");
            if status == 429 {
                e.hint = Some("It can be asked again in 60 seconds.".into())
            }
            Err(e)
        };
        match fault {
            Some(Fault::Lost) => return Err(ApiError::new("offline", "Lost")),
            Some(Fault::Status(status)) => return error(status),
            Some(Fault::Wrong) => return Ok(b"<html><body>Please sign in</body></html>".to_vec()),
            Some(Fault::Stop) => {
                stop.store(2, Ordering::Release);
                return Err(ApiError::new("cancelled", "Stopped"));
            }
            Some(Fault::Kill) => std::process::abort(),
            Some(Fault::Move) => self.advance(index),
            _ => {}
        }
        let Some(mut body) = self.answer(url, fault) else {
            return error(404);
        };
        if fault == Some(Fault::Truncated) && url.ends_with("version.txt") {
            // Half a version can look like a version. The real network refuses a body that is shorter than announced.
            return Err(ApiError::new("offline", "Cut"));
        }
        if fault == Some(Fault::Truncated) {
            // At any byte, from nothing to all but one.
            let cut = (index * 7919 + body.len() / 3) % body.len();
            body.truncate(cut)
        }
        Ok(body)
    }
}
