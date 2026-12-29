//! Names first, then parts of names and typing errors. A question goes to `question`, and last come the texts.
mod question;
use crate::{
    api::ApiError,
    catalog::{internal, Catalog},
    DocCodeSample, DocEntity,
};
use question::{Questions, Source};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// What nearly every script touches. Everything else is ranked by how often the documentation uses it.
pub fn popularity(name: &str) -> u8 {
    match name {
        "Part" | "BasePart" | "Instance" | "Humanoid" | "Model" | "Player" | "Players"
        | "Workspace" | "Vector3" | "CFrame" | "Color3" | "Destroy" | "Anchored" | "Position"
        | "Size" | "Parent" | "Name" | "GetService" | "WaitForChild" | "FindFirstChild"
        | "GetChildren" | "Touched" | "new" | "Character" | "Health" | "task" => 0,
        "RunService" | "UserInputService" | "RemoteEvent" | "DataModel" | "Camera" | "Frame"
        | "TextLabel" | "Script" | "LocalScript" | "ReplicatedStorage" | "Transparency"
        | "CanCollide" | "Clone" | "Changed" | "IsA" | "GetDescendants" | "Color" | "Material"
        | "WalkSpeed" | "ScreenGui" | "TweenService" | "DataStoreService" | "PlayerAdded"
        | "ClickDetector" | "Luau globals" | "Roblox globals" => 1,
        _ => 2,
    }
}

pub struct Row {
    pub kind: &'static str,
    owner: String,
    scope: &'static str,
    pub name: String,
    lower: String,
    /// Letters and digits only, as typed without looking.
    compact: String,
    parts: Vec<String>,
    owner_parts: Vec<String>,
    signature: Option<String>,
    pub summary: String,
    pub deprecated: bool,
    pub hidden: bool,
    internal: bool,
    rank: u8,
    /// The same for the owner alone.
    family: u8,
}
#[derive(Default)]
pub struct Index {
    pub rows: Vec<Row>,
    owners: HashMap<String, Vec<usize>>,
    /// Lowercase word to the rows whose text contains it, with how often.
    words: HashMap<String, Vec<(usize, u8)>>,
    /// How often examples and guides use a name.
    usage: HashMap<String, u32>,
    questions: Questions,
}

/// `FindFirstChild` as find, first, child.
fn parts(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut start = 0;
    let bytes = name.as_bytes();
    for (i, ch) in name.char_indices() {
        if !ch.is_alphanumeric() {
            if i > start {
                words.push(name[start..i].to_ascii_lowercase())
            }
            start = i + ch.len_utf8()
        } else if i > start
            && ch.is_uppercase()
            && (!bytes[i - 1].is_ascii_uppercase()
                || bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase))
        {
            words.push(name[start..i].to_ascii_lowercase());
            start = i
        }
    }
    if start < name.len() {
        words.push(name[start..].to_ascii_lowercase())
    }
    words
}
fn compact(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| (2..=64).contains(&w.len()))
}

/// The answers for all items in their order, worked out on a few threads.
fn spread<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    // Long and short texts stand in groups, so everyone takes small shares until none is left.
    let size = (items.len() / (threads * 16)).max(1);
    let shares: Vec<&[T]> = items.chunks(size).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<(usize, Vec<R>)> = std::thread::scope(|scope| {
        let run = || {
            let mut mine = Vec::new();
            loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(share) = shares.get(at) else {
                    return mine;
                };
                mine.push((at, share.iter().map(&work).collect()))
            }
        };
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(run)).collect();
        let mut all = run();
        for other in others {
            match other.join() {
                Ok(part) => all.extend(part),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        all
    });
    done.sort_unstable_by_key(|(at, _)| *at);
    done.into_iter().flat_map(|(_, part)| part).collect()
}
/// Lowercase word to the rows whose text contains it, with how often.
fn text_words(rows: &[Row], sources: &[Source<'_>]) -> HashMap<String, Vec<(usize, u8)>> {
    // Addresses and markup are not words of a text.
    let bodies = spread(sources, |s| crate::text::plain(s.body));
    let mut all: HashMap<String, Vec<(usize, u8)>> = HashMap::new();
    for (id, (row, body)) in rows.iter().zip(&bodies).enumerate() {
        for word in words(&row.summary).chain(words(body)) {
            let word = word.to_ascii_lowercase();
            let list = match all.get_mut(&word) {
                Some(list) => list,
                None => all.entry(word).or_default(),
            };
            match list.last_mut() {
                Some((last, n)) if *last == id => *n = n.saturating_add(1),
                _ => list.push((id, 1)),
            }
        }
    }
    all
}

struct Item<'a> {
    kind: &'static str,
    owner: &'a str,
    scope: &'static str,
    name: &'a str,
    signature: Option<String>,
    internal: bool,
    tags: &'a [String],
    summary: &'a str,
    body: &'a str,
    samples: &'a [DocCodeSample],
}
impl Index {
    pub fn new<'a>(c: &'a Catalog) -> Self {
        let mut usage: HashMap<&str, u32> = HashMap::new();
        for d in c.docs.values() {
            let guide = (d.kind == "guide").then_some(d.description.as_str());
            for text in guide
                .into_iter()
                .chain(d.all_samples().map(|s| s.code.as_str()))
            {
                for word in words(text) {
                    *usage.entry(word).or_default() += 1
                }
            }
        }
        let common = |name: &str| {
            let uses = usage.get(name).copied().unwrap_or(0);
            // 0 for the most used names, 12 for names the documentation never uses.
            (12 - (uses + 1).ilog2().min(12)) as u8 + 3 * popularity(name)
        };
        let mut idx = Self::default();
        let mut sources = Vec::new();
        let mut push = |item: Item<'a>| {
            let id = idx.rows.len();
            sources.push(Source {
                row: id as u32,
                body: item.body,
                samples: item.samples,
            });
            if !item.owner.is_empty() {
                idx.owners.entry(item.owner.into()).or_default().push(id)
            }
            let kind = match item.kind {
                "class" | "datatype" | "library" | "global" => 0,
                "enum" => 1,
                "enumItem" => 12,
                _ => 4,
            };
            // A member is as well known as the thing it belongs to.
            // Code never names the abstract ones, it works with what inherits from them.
            let family = match item.owner {
                "" => common(item.name),
                "BasePart" => 2,
                "WorldRoot" => common("Workspace"),
                "ServiceProvider" => common("DataModel"),
                "GlobalDataStore" => common("DataStoreService"),
                owner => common(owner),
            };
            let deprecated = item.tags.iter().any(|s| s == "Deprecated");
            idx.rows.push(Row {
                kind: item.kind,
                owner: item.owner.into(),
                scope: item.scope,
                name: item.name.into(),
                lower: item.name.to_ascii_lowercase(),
                compact: compact(item.name),
                parts: parts(item.name),
                owner_parts: parts(item.owner),
                signature: item.signature,
                summary: item.summary.into(),
                deprecated,
                hidden: deprecated || item.internal,
                internal: item.internal,
                rank: kind + common(item.name) + family,
                family,
            })
        };
        static EMPTY: std::sync::LazyLock<DocEntity> = std::sync::LazyLock::new(DocEntity::default);
        let empty: &DocEntity = &EMPTY;
        let parents: HashSet<_> = c
            .classes
            .values()
            .filter_map(|c| c.superclass.as_deref())
            .collect();
        for (name, cl) in &c.classes {
            let doc = c.doc("class", name).unwrap_or(empty);
            push(Item {
                kind: "class",
                owner: "",
                scope: "class",
                name,
                signature: None,
                // Nothing in it is usable, nothing is written about it and nothing builds on it.
                internal: !cl.members.is_empty()
                    && cl.members.iter().all(internal)
                    && doc.summary.is_empty()
                    && !parents.contains(name.as_str()),
                tags: &cl.caveats.flags,
                summary: &doc.summary,
                body: &doc.description,
                samples: &doc.samples,
            });
            let texts: HashMap<_, _> = doc.members.iter().map(|d| (&d.name, d)).collect();
            for m in &cl.members {
                let d = texts.get(&m.name);
                push(Item {
                    kind: "member",
                    owner: name,
                    scope: "class",
                    name: &m.name,
                    signature: Some(m.signature.clone()),
                    internal: internal(m),
                    tags: &m.caveats.flags,
                    summary: d.map_or("", |d| &d.summary),
                    body: d.map_or("", |d| &d.description),
                    samples: d.map_or(&[], |d| &d.samples),
                });
            }
        }
        for (name, e) in &c.enums {
            let doc = c.doc("enum", name).unwrap_or(empty);
            push(Item {
                kind: "enum",
                owner: "",
                scope: "enum",
                name,
                signature: None,
                internal: false,
                tags: &e.caveats.flags,
                summary: &doc.summary,
                body: &doc.description,
                samples: &doc.samples,
            });
            for item in &e.items {
                let d = doc.members.iter().find(|d| d.name == item.name);
                push(Item {
                    kind: "enumItem",
                    owner: name,
                    scope: "enum",
                    name: &item.name,
                    signature: Some(item.value.to_string()),
                    internal: false,
                    tags: &item.caveats.flags,
                    summary: d.map_or("", |d| &d.summary),
                    body: "",
                    samples: &[],
                })
            }
        }
        for ((kind, name), d) in &c.docs {
            let kind = match kind.as_str() {
                "guide" => "guide",
                "library" => "library",
                "global" => "global",
                "datatype" => "datatype",
                _ => continue,
            };
            push(Item {
                kind,
                owner: "",
                scope: kind,
                name,
                signature: None,
                internal: false,
                tags: &d.tags,
                summary: &d.summary,
                body: &d.description,
                samples: &d.samples,
            });
            for m in &d.members {
                push(Item {
                    kind: "member",
                    owner: name,
                    scope: kind,
                    name: &m.name,
                    signature: Some(m.signature()),
                    internal: false,
                    tags: &m.tags,
                    summary: &m.summary,
                    body: &m.description,
                    samples: &m.samples,
                })
            }
        }
        let rows = &idx.rows;
        let (texts, questions) = std::thread::scope(|scope| {
            let texts = scope.spawn(|| text_words(rows, &sources));
            let questions = Questions::new(rows, &sources);
            (texts.join().unwrap_or_default(), questions)
        });
        idx.words = texts;
        idx.questions = questions;
        idx.usage = c
            .classes
            .values()
            .flat_map(|c| c.members.iter().map(|m| m.name.as_str()))
            .chain(
                c.docs
                    .values()
                    .flat_map(|d| d.members.iter().map(|m| m.name.as_str())),
            )
            .filter_map(|n| Some((n.to_owned(), *usage.get(n)?)))
            .collect();
        idx
    }
    pub fn uses(&self, name: &str) -> u32 {
        self.usage.get(name).copied().unwrap_or(0)
    }
}

impl Index {
    /// Rows whose text has every word, with how often the rarest of them appears.
    fn texts(&self, words: &[&str], mut found: impl FnMut(usize, u8)) {
        let lists: Option<Vec<_>> = words.iter().map(|w| self.words.get(*w)).collect();
        let Some(mut lists) = lists else { return };
        lists.sort_by_key(|l| l.len());
        'rows: for &(id, n) in lists[0] {
            let mut uses = n;
            for list in &lists[1..] {
                match list.binary_search_by_key(&id, |(i, _)| *i) {
                    Ok(at) => uses = uses.min(list[at].1),
                    Err(_) => continue 'rows,
                }
            }
            found(id, uses)
        }
    }
}

/// One insertion, deletion, substitution or swapped pair.
fn near(a: &[u8], b: &[u8]) -> bool {
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[n..], &b[n..]);
    if a.len() > b.len() {
        &a[1..] == b
    } else if b.len() > a.len() {
        &b[1..] == a
    } else {
        a.is_empty()
            || a[1..] == b[1..]
            || (a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..])
    }
}

/// Rank from which a member counts as rarely used.
const RARE: u8 = 26;
/// Rank of an owner that hardly any script names.
const OBSCURE: u8 = 15;
/// Rank of names the documentation practically never uses.
const UNKNOWN: u8 = 30;
const EXACT: u8 = 0;
const PREFIX: u8 = 1;
const PARTS: u8 = 2;
const WITH_OWNER: u8 = 3;
const INITIALS: u8 = 4;
const TYPO: u8 = 5;
const TEXT: u8 = 6;

/// How well a name fits. `typo` also accepts small errors, which costs more time.
fn score(row: &Row, q: &str, words: &[&str], typo: bool) -> Option<u8> {
    if typo {
        return misspelled(row, q, words).then_some(TYPO);
    }
    if row.lower == q || row.compact == q {
        return Some(EXACT);
    }
    if row.compact.starts_with(q) {
        return Some(PREFIX);
    }
    let starts = |list: &[String], w: &str| list.iter().any(|p| p.starts_with(w));
    if words.iter().all(|w| starts(&row.parts, w)) {
        return Some(PARTS);
    }
    if words.len() > 1 {
        // "walk speed" for walkspeed: words may also lie inside the plain name.
        if words.iter().all(|w| w.len() > 2 && row.lower.contains(w)) {
            return Some(PARTS);
        }
        if words.iter().any(|w| starts(&row.parts, w))
            && words
                .iter()
                .all(|w| starts(&row.parts, w) || starts(&row.owner_parts, w))
        {
            return Some(WITH_OWNER);
        }
    } else if (3..=6).contains(&q.len())
        && row.parts.len() == q.len()
        && row
            .parts
            .iter()
            .zip(q.bytes())
            .all(|(p, c)| p.as_bytes().first() == Some(&c))
    {
        return Some(INITIALS);
    }
    None
}
fn misspelled(row: &Row, q: &str, words: &[&str]) -> bool {
    let q8 = q.as_bytes();
    if q.len() >= 4 && near(row.lower.as_bytes(), q8) {
        return true;
    }
    // Long names allow a second error, one in each half.
    if q.len() >= 10 && row.lower.is_ascii() && row.lower.len().abs_diff(q.len()) <= 2 {
        let half = q8.len() / 2;
        let name = row.lower.as_bytes();
        for cut in half.saturating_sub(1)..=half + 1 {
            if cut <= name.len()
                && near(&name[..cut], &q8[..half])
                && near(&name[cut..], &q8[half..])
            {
                return true;
            }
        }
    }
    if words.len() < 2 {
        return false;
    }
    let starts = |list: &[String], w: &str| list.iter().any(|p| p.starts_with(w));
    let close = |list: &[String], w: &str| {
        starts(list, w) || (w.len() >= 4 && list.iter().any(|p| near(p.as_bytes(), w.as_bytes())))
    };
    words.iter().any(|w| close(&row.parts, w))
        && words
            .iter()
            .all(|w| close(&row.parts, w) || close(&row.owner_parts, w))
}
/// Words of a question that say nothing about what is looked for.
fn filler(word: &str) -> bool {
    matches!(
        word,
        "how"
            | "to"
            | "a"
            | "an"
            | "the"
            | "do"
            | "does"
            | "i"
            | "my"
            | "is"
            | "in"
            | "of"
            | "for"
            | "with"
            | "make"
            | "can"
            | "what"
            | "and"
            | "on"
            | "it"
    )
}

impl Catalog {
    pub fn search(&self, args: &Value) -> Result<Value, ApiError> {
        let q = args["q"].as_str().ok_or_else(ApiError::invalid)?;
        let q = q.trim().split('(').next().unwrap_or_default().trim_end();
        let q = q.to_ascii_lowercase();
        if q.len() > 256 {
            return Err(ApiError::new("long", "Search for a few words at a time."));
        }
        let (q, enums_only) = match q.strip_prefix("enum.") {
            Some(rest) => (rest, true),
            None => (q.as_str(), false),
        };
        let mut words: Vec<_> = q
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|s| !s.is_empty())
            .collect();
        if words.is_empty() {
            return Ok(json!({"hits":[],"total":0}));
        }
        let typed = words.clone();
        if words.len() > 2 && words.iter().any(|w| !filler(w)) {
            words.retain(|w| !filler(w))
        }
        let dotted = q.contains(['.', ':']);
        let limit = args["limit"].as_u64().unwrap_or(40).min(500) as usize;
        let filter = args["kinds"].as_array().filter(|k| !k.is_empty());
        let all = args["hidden"] == true;
        let allowed = |r: &Row, score: u8| {
            // The exact name of something old is still an answer, listed last.
            (!r.hidden || all || (score == EXACT && !r.internal))
                && (!enums_only || r.scope == "enum")
                && filter.is_none_or(|ks| ks.iter().any(|k| k == r.scope || k == r.kind))
        };
        let whole = if dotted { q.to_owned() } else { words.concat() };
        let mut results = Vec::new();
        let mut found = vec![false; self.index.rows.len()];
        let mut names = HashSet::new();
        let best = std::cell::Cell::new(u8::MAX);
        let mut add = |i: usize, score: u8, uses: u8, owner: Option<&str>| {
            let r = &self.index.rows[i];
            if found[i] || !allowed(r, score) {
                return;
            }
            found[i] = true;
            best.set(best.get().min(score));
            // Overloads are one answer.
            if r.kind == "member" && !names.insert((owner.unwrap_or(&r.owner).to_owned(), &r.name))
            {
                return;
            }
            // An item named like a common word is only meant when its enum is named too, and a rarely used
            // member is no better than a well known name that starts the same way.
            let rare = r.kind == "enumItem"
                || (r.kind == "member" && (r.rank > RARE || r.family > OBSCURE));
            let vague = if r.kind == "guide" {
                score == PARTS
            } else {
                score <= PARTS && words.len() > 1 && !dotted && r.rank > UNKNOWN
            };
            let score_key = if vague {
                WITH_OWNER
            } else if score == EXACT && owner.is_none() && rare {
                PREFIX
            } else {
                score
            };
            // A well known name with the word inside beats an obscure one that starts with it.
            let (tier, cost) = match (score_key, score) {
                (PREFIX, EXACT) => (PREFIX, r.rank + 8),
                (PREFIX | PARTS, _) => {
                    let word = |p: Option<&String>| p.is_some_and(|p| *p == whole);
                    let cost = if r.kind == "class" && word(r.parts.last()) {
                        // MeshPart is a part.
                        0
                    } else if r.kind == "guide" && score == PREFIX && words.len() > 1 {
                        // Several words that begin a title mean that title, unless a well known name fits too.
                        return results.push((
                            (r.hidden, PREFIX, false, u8::MAX, 22, r.lower.len(), i),
                            score,
                            i,
                            None,
                        ));
                    } else if word(r.parts.first()) || words.len() > 1 {
                        6 + 2 * (score - PREFIX)
                    } else if r.parts.contains(&whole) {
                        8
                    } else {
                        // Party and particle only begin like part.
                        12 + 2 * (score - PREFIX)
                    };
                    (PREFIX, r.rank + cost)
                }
                (tier, _) => (tier, r.rank),
            };
            let key = (
                r.hidden && (score != EXACT || !r.owner.is_empty()),
                tier,
                r.hidden
                    || r.kind == "enumItem"
                    || (r.kind == "guide" && (words.len() < 2 || score > PREFIX)),
                u8::MAX - uses,
                cost,
                r.lower.len(),
                i,
            );
            results.push((key, score, i, owner.map(String::from)))
        };
        let mut owners = Vec::new();
        if words.len() > 1 || q.ends_with(['.', ':']) {
            for (index, word) in words.iter().enumerate() {
                if index > 0 && dotted {
                    break;
                }
                let word = match *word {
                    "game" => "datamodel",
                    word => word,
                };
                let owner = self
                    .classes
                    .keys()
                    .find(|n| n.eq_ignore_ascii_case(word))
                    .or_else(|| {
                        let mut names = self.index.owners.keys();
                        names.find(|n| n.eq_ignore_ascii_case(word))
                    });
                let Some(owner) = owner else { continue };
                let mut rest = words.clone();
                rest.remove(index);
                let mut chain = self.chain(owner);
                if chain.is_empty() {
                    chain.push(owner)
                }
                owners.push((owner, chain, rest))
            }
        }
        for typo in [false, true] {
            for (owner, chain, rest) in &owners {
                let term = rest.concat();
                for name in chain {
                    for &i in self.index.owners.get(*name).into_iter().flatten() {
                        if let Some(s) = score(&self.index.rows[i], &term, rest, typo) {
                            add(i, s, 0, Some(owner))
                        }
                    }
                }
            }
            for (i, r) in self.index.rows.iter().enumerate() {
                if let Some(s) = score(r, &whole, &words, typo) {
                    add(i, s, 0, None)
                }
            }
            if !typo {
                self.index.texts(&words, |i, uses| add(i, TEXT, uses, None))
            }
            if best.get() != u8::MAX {
                break;
            }
        }
        // With its typing errors gone, a question may name something after all.
        if best.get() >= TYPO && !dotted {
            if let Some(q) = self.index.questions.corrected(&words) {
                let mut args = args.clone();
                args["q"] = json!(q);
                return self.search(&args);
            }
        }
        results.sort_unstable_by_key(|r| r.0);
        let mut results: Vec<_> = results
            .into_iter()
            .map(|(_, score, i, owner)| (score, i, owner))
            .collect();
        // One word that is a name, or the start of one, is no question.
        let named = best.get() < TYPO || (best.get() == TYPO && words.len() == 1);
        // "How to tween" asks for the way to do it, "tween" for the name.
        let asks = typed.len() > 1 && typed[0] == "how" && !typed.contains(&"use");
        if words.len() == 1 && (best.get() > EXACT || asks) && !enums_only {
            let means = self.index.questions.means(&whole).into_iter();
            let means = means.filter(|i| allowed(&self.index.rows[*i], TEXT));
            results.splice(0..0, means.map(|i| (PREFIX, i, None)));
        }
        if !enums_only && !(named && words.len() == 1) {
            let asked = self
                .index
                .questions
                .ask(&self.index.rows, q, limit, |r| allowed(r, TEXT));
            let texts = results.partition_point(|(score, _, _)| named && *score != TEXT);
            let mut rest = results.split_off(texts);
            results.extend(asked.into_iter().map(|i| (TEXT, i, None)));
            results.append(&mut rest);
        }
        // An everyday phrase that is the whole question has a known answer.
        if best.get() > EXACT && !dotted && !enums_only {
            let means = self.index.questions.phrase(&typed).into_iter();
            let means = means.filter(|i| allowed(&self.index.rows[*i], TEXT));
            results.splice(0..0, means.map(|i| (PREFIX, i, None)));
        }
        let mut seen = HashSet::new();
        results.retain(|(_, i, owner)| {
            let r = &self.index.rows[*i];
            seen.insert((r.scope, owner.as_ref().unwrap_or(&r.owner).clone(), &r.name))
        });
        let total = results.len();
        results.truncate(limit);
        let hits: Vec<_> = results.into_iter().map(|(score, i, owner)| {
            let r = &self.index.rows[i];
            let owner = owner.as_deref().or((!r.owner.is_empty()).then_some(r.owner.as_str()));
            let mut v = json!({"kind":r.kind,"owner":owner,"name":r.name,"summary":crate::text::line(&r.summary),"deprecated":r.deprecated,
                "matched":if score==TEXT{"text"}else{"name"}});
            if !r.owner.is_empty() {
                v["ownerKind"] = json!(r.scope)
            }
            if let Some(path) = self.guide_path(r.kind, &r.name) {
                v["path"] = json!(path)
            }
            if let Some(sig) = &r.signature {
                v["signature"] = json!(sig)
            }
            v
        }).collect();
        Ok(json!({"total":total,"hits":hits}))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn names_fall_into_words() {
        assert_eq!(
            parts("FindFirstChildOfClass"),
            ["find", "first", "child", "of", "class"]
        );
        assert_eq!(parts("HTTPRequest"), ["http", "request"]);
        assert_eq!(parts("C0"), ["c0"]);
    }
    #[test]
    fn one_error_is_near() {
        for (a, b) in [
            ("part", "prat"),
            ("part", "par"),
            ("part", "parts"),
            ("part", "pert"),
        ] {
            assert!(near(a.as_bytes(), b.as_bytes()), "{a} {b}");
        }
        assert!(!near(b"part", b"trap"));
    }

    fn unpack(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(data)
            .read_to_end(&mut out)
            .unwrap();
        out
    }
    /// All names, summaries and real word counts of engine 0.751. See tools/make-search-fixture.py.
    pub(crate) fn library() -> Catalog {
        library_with(|_| ())
    }
    pub(crate) fn library_with(
        change: impl FnOnce(&mut Vec<crate::creator_docs::DocEntity>),
    ) -> Catalog {
        let dump =
            crate::parse::parse_dump(&unpack(include_bytes!("../tests/fixtures/api-751.json.gz")))
                .unwrap();
        let mut docs = serde_json::from_slice(&unpack(include_bytes!(
            "../tests/fixtures/docs-751.json.gz"
        )))
        .unwrap();
        change(&mut docs);
        Catalog::build(dump, docs)
    }
    #[test]
    fn everyday_questions_find_the_right_thing_first() {
        let library = library();
        let mut wrong = Vec::new();
        let mut slowest = std::time::Duration::ZERO;
        let table: Vec<_> = include_str!("../tests/fixtures/searches.txt")
            .lines()
            .filter_map(|l| {
                let first = l.split_once(" = ").map(|(q, w)| (q, w, 1));
                // Several good answers belong near the top.
                first
                    .or_else(|| l.split_once(" ~3 ").map(|(q, w)| (q, w, 3)))
                    .or_else(|| l.split_once(" ~ ").map(|(q, w)| (q, w, 6)))
            })
            .collect();
        assert!(table.len() >= 60);
        for (q, wanted, within) in table {
            let start = std::time::Instant::now();
            let found = library.search(&json!({"q":q,"limit":6})).unwrap();
            slowest = slowest.max(start.elapsed());
            let names: Vec<_> = found["hits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| {
                    let owner = h["owner"]
                        .as_str()
                        .map_or(String::new(), |o| format!("{o}."));
                    format!(
                        "{} {owner}{}",
                        h["kind"].as_str().unwrap(),
                        h["name"].as_str().unwrap()
                    )
                })
                .collect();
            let top = &names[..names.len().min(within)];
            if !wanted.split(", ").all(|w| top.iter().any(|n| n == w)) {
                wrong.push(format!("{q}: wanted {wanted}, got {names:?}"))
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        // The budget of 30 ms holds for the shipped build. This one is not optimized.
        assert!(slowest.as_millis() < 250, "{slowest:?}");
    }
    #[test]
    fn old_names_are_found_only_when_typed_exactly() {
        let library = library();
        let find = |q: &str, hidden: bool| {
            library
                .search(&json!({"q":q,"hidden":hidden,"limit":500}))
                .unwrap()["hits"]
                .as_array()
                .unwrap()
                .iter()
                .any(|h| h["name"] == "BodyVelocity")
        };
        assert!(find("BodyVelocity", false));
        assert!(!find("bodyvel", false));
        assert!(find("bodyvel", true));
    }
    #[test]
    fn everyday_words_name_known_pages() {
        let library = library();
        let ids: HashSet<String> = library
            .index
            .rows
            .iter()
            .map(|r| match r.owner.as_str() {
                "" => r.name.clone(),
                owner => format!("{owner}.{}", r.name),
            })
            .collect();
        let list: HashMap<String, HashMap<String, f32>> =
            serde_json::from_str(include_str!("search/everyday.json")).unwrap();
        let pages: HashSet<_> = list.values().flat_map(HashMap::keys).collect();
        // A few pages come and go with the documentation. Many missing ones mean a broken list.
        let gone: Vec<_> = pages.iter().filter(|p| !ids.contains(**p)).collect();
        assert!(gone.len() * 20 < pages.len(), "{gone:?}");
        assert!(list
            .values()
            .flat_map(HashMap::values)
            .all(|v| *v > 0.0 && *v <= 1.0));
    }
    #[test]
    fn questions_short_forms_and_errors_are_understood() {
        let library = library();
        for (q, wanted) in [
            ("plr", "Player"),
            ("uis", "UserInputService"),
            ("scrollframe", "ScrollingFrame"),
            ("humaniod helth", "Health"),
            ("how do i make a part invisible", "Transparency"),
            ("bodygyro", "BodyGyro"),
        ] {
            let found = library.search(&json!({"q":q,"limit":3})).unwrap();
            let names: Vec<_> = found["hits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| &h["name"])
                .collect();
            assert!(names.iter().any(|n| *n == wanted), "{q}: {names:?}");
        }
        // Strange input is answered too.
        for q in [
            "\u{e9}\u{e9}\u{e9} \u{1f600}",
            "-- ; '' \"",
            "a a a a a a a a",
            "enum.",
            "?",
        ] {
            library.search(&json!({"q":q})).unwrap();
        }
    }
    #[test]
    fn kinds_narrow_the_answer() {
        let found = library()
            .search(&json!({"q":"sound","kinds":["guide"]}))
            .unwrap();
        let hits = found["hits"].as_array().unwrap();
        assert!(!hits.is_empty() && hits.iter().all(|h| h["kind"] == "guide"));
    }
}
