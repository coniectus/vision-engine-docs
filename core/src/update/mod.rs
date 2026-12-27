//! One update: three independent parts, each staged, checked and saved in one step.
mod docs;
mod engine;
mod history;
mod releases;

pub use crate::fetch::Network;
pub use history::{history, undo};
pub use releases::{release, releases};

use crate::{api::ApiError, Store};
use history::Save;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU8, Ordering},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const PARTS: [&str; 3] = ["api", "docs", "releases"];
/// How often a part is repeated when its source moves during the update.
const ROUNDS: usize = 3;

pub(crate) fn cancelled() -> ApiError {
    ApiError::new("cancelled", "Stopped. The next update continues from here.")
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn validate<const N: usize>(old: [usize; N], new: [usize; N]) -> anyhow::Result<()> {
    if new[0] == 0 || old.into_iter().zip(new).any(|(a, b)| b * 5 < a * 4) {
        return Err(ApiError::new(
            "short",
            "Much of the download was missing, so the saved copy stays. Try again later.",
        )
        .into());
    }
    Ok(())
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Counts {
    added: usize,
    changed: usize,
    removed: usize,
}
impl Counts {
    fn from_delta(d: &Value) -> Self {
        let n = |k: &str| d[k].as_array().map_or(0, Vec::len);
        Self {
            added: n("added"),
            changed: n("changed"),
            removed: n("removed"),
        }
    }
    /// Adds this round to what is known about the part.
    fn note(&self, v: &mut Value, to: Value) {
        if self.total() > 0 {
            v["state"] = json!("updated")
        }
        v["to"] = to;
        for (k, n) in [
            ("added", self.added),
            ("changed", self.changed),
            ("removed", self.removed),
        ] {
            v[k] = json!(v[k].as_u64().unwrap_or(0) + n as u64)
        }
    }
    /// A save with these counts. Without any difference there is nothing to undo.
    fn save(&self, stored: bool) -> Save {
        match (stored, self.total()) {
            (false, _) => Save::Note,
            (true, 0) => Save::Extra,
            (true, _) => Save::Undoable(*self),
        }
    }
    fn total(&self) -> usize {
        self.added + self.changed + self.removed
    }
}
/// The newest state of a source.
struct Head {
    id: String,
    date: String,
}
#[derive(Clone, Copy)]
struct Undo {
    id: i64,
    possible: bool,
}
struct Job<'a> {
    s: &'a Store,
    net: &'a dyn Network,
    stop: &'a AtomicU8,
    progress: &'a mut dyn FnMut(Value),
    undo: Option<Undo>,
    behind: bool,
    requests: usize,
    github_calls: usize,
    parts: Vec<Value>,
}

impl Job<'_> {
    fn emit(&mut self, part: &str, step: &str, text: &str) {
        (self.progress)(json!({"part":part,"step":step,"text":text}))
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire) == 2
    }
    fn active(&self) -> Result<(), ApiError> {
        if self.stopped() {
            Err(cancelled())
        } else {
            Ok(())
        }
    }
    fn allow(&mut self, urls: &[String]) -> Result<(), ApiError> {
        self.active()?;
        if self.requests + urls.len() > 1200 {
            return Err(ApiError::new(
                "limit",
                "This update asked for enough pages, the next one continues.",
            ));
        }
        self.requests += urls.len();
        urls.iter()
            .try_for_each(|u| crate::fetch::ensure_host_allowed(u))
    }
    fn get(&mut self, url: &str) -> Result<Vec<u8>, ApiError> {
        self.allow(&[url.to_owned()])?;
        self.net.get(url, self.stop)
    }
    fn get_pair(&mut self, urls: &[String]) -> Result<Vec<Result<Vec<u8>, ApiError>>, ApiError> {
        if let Err(e) = self.allow(urls) {
            return Ok(urls.iter().map(|_| Err(e.clone())).collect());
        }
        Ok(self.net.get_pair(urls, self.stop))
    }
    fn head(&mut self, part: &str) -> anyhow::Result<Head> {
        let (repo, branch) = match part {
            "api" => ("MaximumADHD/Roblox-Client-Tracker", "roblox"),
            "docs" => ("Roblox/creator-docs", "main"),
            _ => {
                return Ok(Head {
                    id: releases::latest(self)?.to_string(),
                    date: String::new(),
                })
            }
        };
        let valid = |s: &str| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
        if self.github_calls < 2 {
            self.github_calls += 1;
            let answer = self.get(&format!(
                "https://api.github.com/repos/{repo}/commits/{branch}"
            ));
            match answer {
                Ok(bytes) => {
                    let v: Value = serde_json::from_slice(&bytes)?;
                    if let Some(id) = v["sha"].as_str().filter(|s| valid(s)) {
                        return Ok(Head {
                            id: id.into(),
                            date: v["commit"]["committer"]["date"]
                                .as_str()
                                .unwrap_or_default()
                                .into(),
                        });
                    }
                    anyhow::bail!("Missing commit")
                }
                Err(e) if e.code == "403" || e.code == "429" => {}
                Err(e) => return Err(e.into()),
            }
        }
        // The feed has no request limit and names the same commit.
        let feed = self.get(&format!("https://github.com/{repo}/commits/{branch}.atom"))?;
        let xml = String::from_utf8(feed)?;
        let entry = xml
            .split_once("<entry>")
            .and_then(|(_, s)| s.split_once("</entry>"))
            .map(|(s, _)| s);
        let entry = entry.ok_or_else(|| anyhow::anyhow!("Missing entry"))?;
        let after = |mark: &str| {
            entry
                .split_once(mark)
                .and_then(|(_, s)| s.split('<').next())
        };
        let id = after("Commit/").filter(|s| valid(s));
        Ok(Head {
            id: id.ok_or_else(|| anyhow::anyhow!("Missing commit"))?.into(),
            date: after("<updated>").unwrap_or_default().into(),
        })
    }
    fn local(&self, part: &str) -> anyhow::Result<Value> {
        Ok(match part {
            "api" => json!(self.s.meta("engine_version")?),
            "docs" => json!(self.s.doc_meta("commit_sha")?),
            _ => json!(releases::current(self.s)?),
        })
    }
    fn matches(&self, part: &str, head: &Head) -> anyhow::Result<bool> {
        Ok(match part {
            "api" => {
                self.s.meta("commit_sha")?.as_ref() == Some(&head.id)
                    && self.s.meta("engine_version")?.is_some()
            }
            "docs" => {
                self.s.doc_meta("commit_sha")?.as_ref() == Some(&head.id)
                    && self.s.doc_meta("reader")?.as_deref() == Some(docs::READER)
            }
            _ => releases::current(self.s)? == Some(head.id.parse()?),
        })
    }
    fn look(&mut self, part: &str, index: usize) -> anyhow::Result<()> {
        self.emit(part, "looking", "Checking for changes");
        let head = self.head(part)?;
        let current = self.matches(part, &head)?;
        let (have, latest) = match part {
            "api" => (json!(self.s.meta("commit_sha")?), json!(head.id)),
            "docs" => (self.local(part)?, json!(head.id)),
            _ => (self.local(part)?, json!(head.id.parse::<u32>()?)),
        };
        self.parts[index] = json!({"id":part,"state":if current{"current"}else{"behind"},"have":have,"latest":latest});
        Ok(())
    }
    /// Brings one part to the newest state. Returns whether it has to be looked at again.
    fn step(&mut self, part: &str, round: usize, index: usize) -> anyhow::Result<bool> {
        self.emit(
            part,
            "looking",
            if round == 0 {
                "Checking for changes"
            } else {
                "Checking once more"
            },
        );
        let head = self.head(part)?;
        // Notes of releases that are already here can change, so the first round always reads them.
        if self.matches(part, &head)? && (part != "releases" || round > 0) {
            let step = if round == 0 { "skipped" } else { "done" };
            self.emit(part, step, "Up to date");
            return Ok(round == 0);
        }
        if round == ROUNDS {
            self.behind = true;
            self.parts[index]["message"] =
                json!("Something newer appeared meanwhile. The next update gets it.");
            self.emit(part, "done", "Saved");
            return Ok(false);
        }
        let result = match part {
            "api" => engine::apply(self, &head)?,
            "docs" => docs::apply(self, &head)?,
            _ => releases::apply(self, head.id.parse()?)?,
        };
        let to = self.local(part)?;
        result.note(&mut self.parts[index], to);
        self.emit(
            part,
            "done",
            if result.total() > 0 {
                "Saved"
            } else {
                "Up to date"
            },
        );
        Ok(true)
    }
    fn fail(&mut self, part: &str, index: usize, state: &str, error: anyhow::Error) {
        let message = if self.stopped() {
            cancelled()
        } else {
            describe(error, part)
        }
        .message;
        self.parts[index]["state"] = json!(state);
        self.parts[index]["message"] = json!(message);
        self.emit(part, "failed", &message);
    }
    fn older(&mut self, index: usize) {
        // The newest notes are here, so this is no failure. The next update continues.
        if let Err(e) = releases::older(self, index) {
            if !self.stopped() {
                self.parts[index]["message"] = json!(describe(e, "releases").message)
            }
        }
        self.emit("releases", "done", "Saved");
    }
    fn examples(&mut self, index: usize) {
        let (state, note) = match docs::fill(self) {
            Ok((saved, left)) => (
                saved,
                (left > 0).then(|| format!("{left} code examples follow with the next update.")),
            ),
            Err(_) => (
                0,
                Some("More code examples follow with the next update.".into()),
            ),
        };
        let v = &mut self.parts[index];
        if state > 0 && v["state"] == "current" {
            v["state"] = json!("updated");
            v["changed"] = json!(state)
        }
        if let Some(note) = note {
            self.behind = true;
            v["message"] = json!(note)
        }
    }
}
/// Whether the content of any part is different from before.
fn news(parts: &Value) -> bool {
    let counts = ["added", "changed", "removed"];
    let mut parts = parts.as_array().into_iter().flatten();
    parts.any(|v| counts.iter().any(|k| v[*k].as_u64().unwrap_or(0) > 0))
}
fn summary(parts: &[Value]) -> String {
    let mut names = Vec::new();
    for p in parts.iter().filter(|p| p["state"] == "updated") {
        let to = p["to"].as_str().unwrap_or_default();
        names.push(match p["id"].as_str() {
            Some("api") => {
                let short: Vec<_> = to.split('.').take(2).collect();
                let counts: Vec<_> = [
                    ("added", "new"),
                    ("changed", "changed"),
                    ("removed", "removed"),
                ]
                .iter()
                .filter(|(k, _)| p[*k] != 0)
                .map(|(k, word)| format!("{} {word}", p[*k]))
                .collect();
                format!("engine {} ({})", short.join("."), counts.join(", "))
            }
            Some("docs") => "documentation".into(),
            _ => format!("release notes up to {}", p["to"]),
        })
    }
    if names.is_empty() {
        return "Everything is up to date".into();
    }
    format!("Updated: {}", names.join(", "))
}

fn describe(e: anyhow::Error, part: &str) -> ApiError {
    if e.is::<ApiError>() || e.is::<rusqlite::Error>() {
        return e.into();
    }
    let source = match part {
        "api" => "engine reference",
        "docs" => "documentation",
        _ => "release notes",
    };
    ApiError::new(
        "parse",
        format!("The {source} arrived in a form that could not be read, so the saved copy stays. Try again later."),
    )
}
fn choose(args: &Value) -> Result<Vec<&'static str>, ApiError> {
    let Some(parts) = args.get("parts") else {
        return Ok(PARTS.to_vec());
    };
    let list = parts.as_array().filter(|a| !a.is_empty());
    let names: Option<Vec<&str>> = list.and_then(|a| a.iter().map(Value::as_str).collect());
    let names = names.filter(|n| n.iter().all(|n| PARTS.contains(n)));
    let names = names.ok_or_else(ApiError::invalid)?;
    Ok(PARTS.into_iter().filter(|p| names.contains(p)).collect())
}

pub(crate) fn run(
    s: &Store,
    net: &dyn Network,
    stop: &AtomicU8,
    check: bool,
    args: &Value,
    progress: &mut dyn FnMut(Value),
) -> Result<Value, ApiError> {
    let start = Instant::now();
    let selected = choose(args)?;
    let mut job = Job {
        s,
        net,
        stop,
        progress,
        undo: None,
        behind: false,
        requests: 0,
        github_calls: 0,
        parts: Vec::new(),
    };
    for part in &selected {
        let have = job.local(part)?;
        job.parts.push(if check {
            json!({"id":part,"state":"unknown","have":have,"latest":null})
        } else {
            json!({"id":part,"state":"current","from":have,"to":have,"added":0,"changed":0,"removed":0})
        })
    }
    if check {
        for (index, &part) in selected.iter().enumerate() {
            if let Err(e) = job.look(part, index) {
                job.fail(part, index, "unknown", e)
            }
        }
        let has = |state: &str| job.parts.iter().any(|v| v["state"] == state);
        let state = if has("behind") {
            "behind"
        } else if has("unknown") {
            "unknown"
        } else {
            "current"
        };
        remember(&job, selected.len() == PARTS.len(), state)?;
        return Ok(json!({"state":state,"parts":job.parts}));
    }

    let mut pending = vec![true; selected.len()];
    for round in 0..=ROUNDS {
        for (index, &part) in selected.iter().enumerate() {
            if !pending[index] {
                continue;
            }
            pending[index] = match job.step(part, round, index) {
                Ok(again) => again,
                Err(e) => {
                    job.fail(part, index, "failed", e);
                    false
                }
            };
        }
        // Older notes and examples are extra, so they come after the newest texts are safe.
        if round == 0 {
            if let Some(index) = selected.iter().position(|&p| p == "releases") {
                if pending[index] && !job.stopped() {
                    job.older(index)
                }
            }
            if let Some(index) = selected.iter().position(|&p| p == "docs") {
                if pending[index] && !job.stopped() {
                    job.examples(index)
                }
            }
        }
        if job.stopped() || !pending.contains(&true) {
            break;
        }
    }
    let stopped = job.stopped();
    #[cfg(feature = "package")]
    if !stopped {
        job.emit("finish", "saving", "Preparing the package for other apps");
        if crate::package::refresh(s, stop).is_err() && !job.stopped() {
            job.behind = true;
        }
    }
    let failed = job.parts.iter().any(|v| v["state"] == "failed");
    let state = if failed || stopped {
        "unknown"
    } else if job.behind {
        "behind"
    } else {
        "current"
    };
    remember(&job, selected.len() == PARTS.len(), state)?;
    let ok = !failed && !stopped;
    let changed = news(&json!(job.parts));
    let mut summary = summary(&job.parts);
    if stopped {
        summary = if changed {
            format!("Stopped early. {summary}")
        } else {
            "Stopped".into()
        }
    } else if failed && !changed {
        summary = "Some sources could not be updated".into()
    }
    if let Some(undo) = &job.undo {
        history::note(s, undo.id, &summary, &job.parts)?;
    }
    job.emit("finish", if ok { "done" } else { "failed" }, &summary);
    let undo = job.undo.as_ref().filter(|u| u.possible);
    Ok(
        json!({"ok":ok,"changed":changed,"parts":job.parts,"undo":undo.map(|u|u.id.to_string()),"seconds":start.elapsed().as_secs_f64()}),
    )
}
/// Only a look at all parts says something about the whole library.
fn remember(job: &Job<'_>, all: bool, state: &str) -> anyhow::Result<()> {
    if !all {
        return Ok(());
    }
    let mut last = json!({"at":now(),"state":state});
    if let Some(message) = job.parts.iter().find_map(|v| v["message"].as_str()) {
        last["message"] = json!(message)
    }
    job.s.set("lastCheck", &last)
}
