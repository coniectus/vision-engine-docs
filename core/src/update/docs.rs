//! Reference texts, guides and code examples.
use super::*;
use crate::creator_docs::*;
use std::collections::HashMap;

/// Changes when the reader stores more or other data from the same archive.
pub(super) const READER: &str = "5";
const DAY: i64 = 86_400;

fn persist(tx: &rusqlite::Connection, docs: &CreatorDocsDump) -> anyhow::Result<()> {
    tx.execute_batch("DELETE FROM doc_entries; DELETE FROM doc_members; DELETE FROM doc_signatures; DELETE FROM doc_paths;")?;
    let mut entity=tx.prepare("INSERT INTO doc_entries(kind,name,summary,description,code_samples,tags,deprecation_message,memory_category,inherits) VALUES(?,?,?,?,?,?,?,?,?)")?;
    let mut path = tx.prepare("INSERT INTO doc_paths VALUES(?,?,?)")?;
    let mut member=tx.prepare("INSERT INTO doc_members(owner_kind,owner_name,member_name,raw_name,member_kind,summary,description,code_samples,tags,deprecation_message,member_type) VALUES(?,?,?,?,?,?,?,?,?,?,?)")?;
    let mut signature = tx.prepare("INSERT INTO doc_signatures VALUES(?,?,?)")?;
    for e in &docs.entities {
        entity.execute(params![
            e.kind,
            e.name,
            e.summary,
            e.description,
            serde_json::to_string(&e.samples)?,
            e.tags.join(","),
            e.deprecation_message,
            e.memory_category,
            e.inherits.join(",")
        ])?;
        path.execute(params![tx.last_insert_rowid(), e.path, e.fingerprint])?;
        for m in &e.members {
            member.execute(params![
                m.owner_kind,
                m.owner_name,
                m.name,
                m.raw_name,
                m.member_kind,
                m.summary,
                m.description,
                serde_json::to_string(&m.samples)?,
                m.tags.join(","),
                m.deprecation_message,
                m.member_type
            ])?;
            signature.execute(params![
                tx.last_insert_rowid(),
                serde_json::to_string(&m.parameters)?,
                serde_json::to_string(&m.returns)?
            ])?;
        }
    }
    let counts = docs.compute_counts();
    for (k, v) in [
        ("entities", counts.entities),
        (
            "classes_with_descriptions",
            counts.classes_with_descriptions,
        ),
        (
            "members_with_descriptions",
            counts.members_with_descriptions,
        ),
        ("code_samples", counts.code_samples),
        ("resolved_samples", counts.resolved_samples),
        ("unresolved_samples", counts.unresolved_samples),
        ("total_chars", counts.total_chars),
    ] {
        tx.execute(
            "INSERT OR REPLACE INTO doc_meta VALUES(?,?)",
            params![k, v.to_string()],
        )?;
    }
    Ok(())
}

type Examples = HashMap<String, DocCodeSample>;
/// Examples of one reference page, valid for one content of its reference file.
struct Page {
    fingerprint: String,
    examples: Examples,
    at: i64,
    missing: i64,
}
fn pages(s: &Store) -> anyhow::Result<HashMap<String, Page>> {
    let mut stmt = s
        .conn
        .prepare("SELECT path,fingerprint,data,at,missing FROM sample_pages")?;
    let mut rows = stmt.query([])?;
    let mut pages = HashMap::new();
    while let Some(r) = rows.next()? {
        pages.insert(
            r.get(0)?,
            Page {
                fingerprint: r.get(1)?,
                examples: serde_json::from_str(&r.get::<_, String>(2)?)?,
                at: r.get(3)?,
                missing: r.get(4)?,
            },
        );
    }
    Ok(pages)
}
/// Whether the page of this entry has to be read for its examples.
fn due(e: &DocEntity, pages: &HashMap<String, Page>) -> bool {
    e.path.starts_with("reference/engine/")
        && e.all_samples().any(|s| !s.id.is_empty())
        && pages.get(&e.path).is_none_or(|p| {
            p.fingerprint != e.fingerprint || (p.missing > 0 && !(0..DAY).contains(&(now() - p.at)))
        })
}

fn same_text(a: &DocEntity, b: &DocEntity) -> bool {
    let texts = |e: &DocEntity| {
        let mut members: Vec<_> = e
            .members
            .iter()
            .map(|m| (m.name.clone(), m.summary.clone(), m.description.clone()))
            .collect();
        members.sort();
        members.dedup();
        members
    };
    a.summary == b.summary && a.description == b.description && texts(a) == texts(b)
}

/// What is different about the web API. None when much of it is missing, so that the saved list stays.
fn web_news(old: &[crate::web::Action], new: &[crate::web::Action]) -> Option<Counts> {
    if new.is_empty() || new.len() * 5 < old.len() * 4 {
        return None;
    }
    let mut before: HashMap<_, _> = old.iter().map(|a| (a.id(), a)).collect();
    let mut news = Counts::default();
    for a in new {
        match before.remove(&a.id()) {
            None => news.added += 1,
            Some(b) if a == b => {}
            Some(_) => news.changed += 1,
        }
    }
    news.removed = before.len();
    Some(news)
}

pub(super) fn apply(job: &mut Job<'_>, head: &Head) -> anyhow::Result<Counts> {
    let s = job.s;
    let url = format!(
        "https://codeload.github.com/Roblox/creator-docs/tar.gz/{}",
        head.id
    );
    job.emit("docs", "downloading", "Getting the documentation");
    let bytes = job.get(&url)?;
    job.emit("docs", "reading", "Reading the reference and the guides");
    let mut docs = parse_archive(&bytes, &head.id, || job.stopped())?;
    drop(bytes);
    let old = s.load_creator_docs()?;
    let counts = |d: &CreatorDocsDump| {
        let n = |k: &str| {
            d.entities
                .iter()
                .filter(|e| e.kind.eq_ignore_ascii_case(k))
                .count()
        };
        [
            d.entities.len(),
            n("class"),
            n("datatype"),
            n("library"),
            n("global"),
            n("enum"),
            n("guide"),
            d.entities.iter().map(|e| e.members.len()).sum(),
        ]
    };
    validate(counts(&old), counts(&docs))?;

    let known: Examples = old
        .entities
        .iter()
        .flat_map(DocEntity::all_samples)
        .filter(|s| s.resolved && !s.id.is_empty())
        .map(|s| (s.id.clone(), s.clone()))
        .collect();
    let pages = pages(s)?;
    let mut previous = old
        .entities
        .iter()
        .map(|d| ((d.kind.to_lowercase(), d.name.clone()), d))
        .collect::<HashMap<_, _>>();
    let mut result = Counts::default();
    for e in &mut docs.entities {
        match previous.remove(&(e.kind.clone(), e.name.clone())) {
            None => result.added += 1,
            Some(prior) if prior.fingerprint == e.fingerprint => {}
            Some(prior) if prior.fingerprint.is_empty() && same_text(prior, e) => {}
            Some(_) => result.changed += 1,
        }
        if let Some(page) = pages
            .get(&e.path)
            .filter(|p| p.fingerprint == e.fingerprint)
        {
            e.resolve(&page.examples, false);
        }
        // An example of a changed file keeps its last code until its page is read again.
        e.resolve(&known, false);
    }
    result.removed = previous.len();
    let web = web_news(&crate::web::load(s)?, &docs.web);
    if let Some(news) = web {
        result.added += news.added;
        result.changed += news.changed;
        result.removed += news.removed;
    }
    let same = result.total() == 0 && s.doc_meta("reader")?.as_deref() == Some(READER);
    job.save("docs", result.save(!same), |tx| {
        if !same {
            // The old uniqueness rule dropped constructor overloads.
            let old_rule = tx
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE name='doc_members'",
                    [],
                    |r| r.get::<_, String>(0),
                )?
                .contains("UNIQUE");
            if old_rule {
                tx.execute_batch("DROP TABLE doc_members")?;
                tx.execute_batch(crate::store::SCHEMA)?;
            }
            persist(tx, &docs)?;
            if web.is_some() {
                crate::web::save(tx, &docs.web)?
            }
        }
        tx.execute_batch("DELETE FROM sample_pages WHERE NOT EXISTS (SELECT 1 FROM doc_paths WHERE path=sample_pages.path)")?;
        for (k, v) in [
            ("source", url.as_str()),
            ("commit_sha", &head.id),
            ("date", &head.date),
            ("synced_at", &now().to_string()),
            ("reader", READER),
        ] {
            tx.execute("INSERT OR REPLACE INTO doc_meta VALUES(?,?)", params![k, v])?;
        }
        Ok(())
    })?;
    Ok(result)
}

/// Gets missing code examples from their reference pages, two pages at a time.
/// Returns how many entries gained or changed examples and how many examples are still to come.
pub(super) fn fill(job: &mut Job<'_>) -> anyhow::Result<(usize, usize)> {
    let s = job.s;
    let mut pages = pages(s)?;
    let mut docs = s.load_creator_docs()?;
    let mut touched = std::collections::BTreeSet::new();
    let mut queue = Vec::new();
    for (i, e) in docs.entities.iter_mut().enumerate() {
        if let Some(page) = pages
            .get(&e.path)
            .filter(|p| p.fingerprint == e.fingerprint)
        {
            if e.resolve(&page.examples, true) {
                touched.insert(i);
            }
        }
        if due(e, &pages) {
            queue.push(i)
        }
    }
    let total = queue.len();
    let mut fresh = Examples::new();
    let mut errors = 0;
    let mut done = 0;
    let mut queue = queue.into_iter().peekable();
    'pages: while queue.peek().is_some() && errors < 3 {
        // A page also carries the examples of its ancestors, so later pages can often be skipped.
        let mut pair = Vec::new();
        while pair.len() < 2 {
            let Some(i) = queue.next() else { break };
            let e = &docs.entities[i];
            if e.all_samples()
                .all(|s| s.id.is_empty() || fresh.contains_key(&s.id))
            {
                store_page(s, &mut pages, e, &fresh)?;
                done += 1;
                if docs.entities[i].resolve(&fresh, true) {
                    touched.insert(i);
                }
            } else {
                pair.push(i)
            }
        }
        let Some(first) = pair.first() else { break };
        (job.progress)(
            json!({"part":"docs","step":"downloading","done":done,"total":total,
            "text":format!("Getting examples for {}",docs.entities[*first].name)}),
        );
        let urls: Vec<_> = pair
            .iter()
            .map(|i| format!("https://create.roblox.com/docs/{}", docs.entities[*i].path))
            .collect();
        let mut pause = false;
        for (i, answer) in pair.into_iter().zip(job.get_pair(&urls)?) {
            let e = &mut docs.entities[i];
            let found = match answer {
                Ok(bytes) => std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(|html| page_samples(html).ok())
                    // This page should have examples. None at all is a bad answer, not news.
                    .filter(|found| !found.is_empty()),
                Err(e) if e.code == "404" => Some(Examples::new()),
                Err(e) => {
                    pause |= matches!(e.code.as_str(), "429" | "403" | "cancelled" | "limit")
                        || e.hint.is_some();
                    None
                }
            };
            let Some(found) = found else {
                errors += 1;
                continue;
            };
            errors = 0;
            done += 1;
            fresh.extend(found);
            store_page(s, &mut pages, e, &fresh)?;
            if e.resolve(&fresh, true) {
                touched.insert(i);
            }
        }
        if pause {
            break 'pages;
        }
    }
    let left = docs
        .entities
        .iter()
        .filter(|e| due(e, &pages))
        .flat_map(DocEntity::all_samples)
        .filter(|s| !s.resolved)
        .count();
    if !touched.is_empty() {
        job.save("docs", Save::Extra, |tx| persist(tx, &docs))?;
        job.emit("docs", "done", "Examples saved");
    }
    Ok((touched.len(), left))
}
fn store_page(
    s: &Store,
    pages: &mut HashMap<String, Page>,
    e: &DocEntity,
    fresh: &Examples,
) -> anyhow::Result<()> {
    let ids = || e.all_samples().filter(|s| !s.id.is_empty());
    let examples: Examples = ids()
        .filter_map(|s| Some((s.id.clone(), fresh.get(&s.id)?.clone())))
        .collect();
    let page = Page {
        fingerprint: e.fingerprint.clone(),
        missing: ids().filter(|s| !examples.contains_key(&s.id)).count() as i64,
        at: now(),
        examples,
    };
    let data = serde_json::to_string(&page.examples.iter().collect::<BTreeMap<_, _>>())?;
    s.conn.execute(
        "INSERT OR REPLACE INTO sample_pages VALUES(?,?,?,?,?)",
        params![e.path, page.fingerprint, data, page.at, page.missing],
    )?;
    pages.insert(e.path.clone(), page);
    Ok(())
}
