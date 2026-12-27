//! Release notes, from the newest page back to the first one.
use super::*;
use crate::release_page::*;

/// Notes of the newest releases still change from pending to live. Older pending notes stay that way
/// for years, so those pages are only read again after some weeks.
const ACTIVE_RELEASES: u32 = 12;
const OLD_PENDING_AGE: i64 = 30 * 86_400;
/// So many numbers in a row without a page are the beginning of the notes, not a gap.
const BEGINNING: u32 = 8;

/// Every known release. A number without a page is listed as not stored, which is not the same as a page
/// without notes.
pub fn releases(s: &Store) -> anyhow::Result<Value> {
    let mut items = BTreeMap::new();
    let mut stmt = s
        .conn
        .prepare("SELECT release,title,last_updated,note_count FROM release_pages")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let n: u32 = r.get(0)?;
        let mut item = json!({"release":n,"title":r.get::<_,String>(1)?,"notes":r.get::<_,usize>(3)?,"stored":true});
        if let Some(date) = r
            .get::<_, Option<String>>(2)?
            .filter(|s| !s.is_empty() && s != "null")
        {
            item["date"] = json!(date)
        }
        items.insert(n, item);
    }
    let known = s
        .conn
        .prepare("SELECT release FROM changes")?
        .query_map([], |r| r.get::<_, u32>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let first = items.keys().next().copied();
    let last = items.keys().next_back().copied();
    for n in known
        .into_iter()
        .chain(first.unwrap_or(1)..last.unwrap_or(0))
    {
        items.entry(n).or_insert_with(
            || json!({"release":n,"title":format!("Release {n}"),"notes":0,"stored":false}),
        );
    }
    Ok(json!({"items":items.into_values().rev().collect::<Vec<_>>()}))
}
pub fn release(s: &Store, n: u32, hidden: impl Fn(&Value) -> bool) -> anyhow::Result<Value> {
    let page: Option<String> = s
        .conn
        .query_row(
            "SELECT content_json FROM release_pages WHERE release=?",
            [n],
            |r| r.get(0),
        )
        .optional()?;
    let delta: Option<String> = s
        .conn
        .query_row("SELECT data FROM changes WHERE release=?", [n], |r| {
            r.get(0)
        })
        .optional()?;
    let notes: Vec<PublishedNote> = serde_json::from_str(page.as_deref().unwrap_or("[]"))?;
    let notes: Vec<_> = notes
        .into_iter()
        .map(|n| {
            json!({"kind":if n.note_type=="Fixes"{"fix"}else{"improvement"},
            "text":crate::text::clean(&readable_text(&n.text), "release-notes/index"),"status":n.status.to_lowercase()})
        })
        .collect();
    let mut api: Option<Value> = delta.map(|d| serde_json::from_str(&d)).transpose()?;
    if let Some(api) = &mut api {
        for list in ["added", "removed", "changed"] {
            for v in api[list].as_array_mut().into_iter().flatten() {
                let v = if list == "changed" { &mut v["ref"] } else { v };
                // Lists from before this mark existed.
                if v["hidden"].is_null() {
                    v["hidden"] = json!(hidden(v))
                }
            }
        }
    }
    Ok(json!({"release":n,"url":release_page_url(n),"notes":notes,"api":api}))
}

pub(super) fn latest(job: &mut Job<'_>) -> anyhow::Result<u32> {
    let body = String::from_utf8(job.get("https://create.roblox.com/docs/release-notes")?)?;
    let data: Value = serde_json::from_str(extract_next_data(&body)?)?;
    fn walk(v: &Value) -> Option<u32> {
        match v {
            Value::Object(o) => o
                .get("path")
                .and_then(Value::as_str)
                .and_then(number)
                .into_iter()
                .chain(o.values().filter_map(walk))
                .max(),
            Value::Array(items) => items.iter().filter_map(walk).max(),
            _ => None,
        }
    }
    walk(&data["props"]["pageProps"]["navigation"])
        .filter(|&n| n > 0)
        .ok_or_else(|| anyhow::anyhow!("Missing release number"))
}
fn number(path: &str) -> Option<u32> {
    path.rsplit_once("release-notes-")?.1.parse().ok()
}
pub(super) fn current(s: &Store) -> anyhow::Result<Option<u32>> {
    Ok(s.conn
        .query_row("SELECT max(release) FROM release_pages", [], |r| r.get(0))?)
}

/// Pages of an update that was stopped are kept for an hour, so the next one continues there.
fn staged(job: &Job<'_>, n: u32, latest: u32) -> anyhow::Result<Option<ReleasePage>> {
    let staged: Option<String> = job
        .s
        .conn
        .query_row(
            "SELECT data FROM staged_pages WHERE release=? AND at>?",
            params![n, now() - 3600],
            |r| r.get(0),
        )
        .optional()?;
    let page: Option<ReleasePage> = staged.map(|d| serde_json::from_str(&d)).transpose()?;
    // The newest ones may have changed since then.
    let settled = |p: &ReleasePage| {
        n + ACTIVE_RELEASES <= latest
            || (!p.notes.is_empty() && p.notes.iter().all(|n| n.status != "Pending"))
    };
    Ok(page.filter(settled))
}
fn read(job: &Job<'_>, n: u32, body: &[u8]) -> anyhow::Result<ReleasePage> {
    let page = parse_release_page(n, std::str::from_utf8(body)?)?;
    if page
        .previous
        .as_deref()
        .is_some_and(|s| number(s).is_none_or(|v| v >= n || v == 0))
    {
        anyhow::bail!("Invalid previous release")
    }
    job.s.conn.execute(
        "INSERT OR REPLACE INTO staged_pages VALUES(?,?,?)",
        params![n, serde_json::to_string(&page)?, now()],
    )?;
    Ok(page)
}

struct Stored {
    sha: String,
    notes: usize,
    pending: bool,
    at: i64,
}
pub(super) fn apply(job: &mut Job<'_>, latest: u32) -> anyhow::Result<Counts> {
    let s = job.s;
    let old = s
        .conn
        .prepare("SELECT release,content_sha256,note_count,instr(content_json,'\"Pending\"')>0,fetched_at FROM release_pages")?
        .query_map([], |r| {
            Ok((r.get::<_, u32>(0)?, Stored { sha: r.get(1)?, notes: r.get(2)?, pending: r.get(3)?, at: r.get(4)? }))
        })?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    if old.keys().next_back().is_some_and(|&n| n > latest) {
        anyhow::bail!("Release index is behind")
    }
    let mut pages = BTreeMap::new();
    let mut cursor = Some(latest);
    while let Some(n) = cursor {
        job.emit("releases", "downloading", &format!("Reading release {n}"));
        let known = if n == latest {
            None
        } else {
            staged(job, n, latest)?
        };
        let page = match known {
            Some(page) => page,
            None => {
                let body = job.get(&release_page_url(n))?;
                read(job, n, &body)?
            }
        };
        let same = old.get(&n).is_some_and(|o| o.sha == page.content_sha256);
        cursor = if same {
            None
        } else {
            page.previous.as_deref().and_then(number)
        };
        pages.insert(n, page);
    }
    let min = old
        .keys()
        .chain(pages.keys())
        .min()
        .copied()
        .unwrap_or(latest);
    if latest - min > 4096 {
        anyhow::bail!("Invalid release range")
    }
    let again = |n: u32, o: &Stored| {
        (o.pending || o.notes == 0)
            && (n + ACTIVE_RELEASES > latest || now() - o.at > OLD_PENDING_AGE)
    };
    let queue: Vec<u32> = (min..=latest)
        .rev()
        .filter(|n| !pages.contains_key(n) && old.get(n).is_none_or(|o| again(*n, o)))
        .collect();
    let total = queue.len();
    let mut missing = Vec::new();
    for n in queue {
        match staged(job, n, latest)? {
            Some(page) => {
                pages.insert(n, page);
            }
            None => missing.push(n),
        }
    }
    for (i, pair) in missing.chunks(2).enumerate() {
        (job.progress)(
            json!({"part":"releases","step":"downloading","text":format!("Checking release {}",pair[0]),
            "done":total-missing.len()+i*2,"total":total}),
        );
        let urls: Vec<_> = pair.iter().map(|n| release_page_url(*n)).collect();
        let answers = job.get_pair(&urls)?;
        for (&n, answer) in pair.iter().zip(answers) {
            match answer {
                Ok(body) => {
                    let page = read(job, n, &body)?;
                    pages.insert(n, page);
                }
                // Some numbers never had a page.
                Err(e) if e.code == "404" => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    job.emit("releases", "reading", "Comparing release notes");
    // A page that had notes and now has none is a broken page, the stored one stays.
    pages.retain(|n, p| !p.notes.is_empty() || old.get(n).is_none_or(|o| o.notes == 0));
    let notes = |n: &u32, o: &Stored| pages.get(n).map_or(o.notes, |p| p.notes.len());
    let before: usize = old.values().map(|o| o.notes).sum();
    let after = old.iter().map(|(n, o)| notes(n, o)).sum::<usize>()
        + pages
            .iter()
            .filter(|(n, _)| !old.contains_key(n))
            .map(|(_, p)| p.notes.len())
            .sum::<usize>();
    validate([before], [after])?;

    let mut result = Counts::default();
    let mut seen = Vec::new();
    pages.retain(|n, p| match old.get(n) {
        None => {
            result.added += 1;
            true
        }
        Some(o) if o.sha == p.content_sha256 => {
            seen.push(*n);
            false
        }
        Some(_) => {
            result.changed += 1;
            true
        }
    });
    job.save("releases", result.save(!pages.is_empty()), |tx| {
        store(tx, pages.values())?;
        let mut touch = tx.prepare("UPDATE release_pages SET fetched_at=? WHERE release=?")?;
        for n in &seen {
            touch.execute(params![now(), n])?;
        }
        tx.execute("DELETE FROM staged_pages", [])?;
        Ok(())
    })?;
    Ok(result)
}

fn store<'a>(
    tx: &rusqlite::Connection,
    pages: impl Iterator<Item = &'a ReleasePage>,
) -> anyhow::Result<()> {
    let mut insert=tx.prepare("INSERT OR REPLACE INTO release_pages(release,url,title,previous,last_updated,content_sha256,note_count,content_json,fetched_at,mark) VALUES(?,?,?,?,?,?,?,?,?,'REPRODUCED')")?;
    for p in pages {
        insert.execute(params![
            p.release,
            release_page_url(p.release),
            p.title,
            p.previous,
            p.last_updated,
            p.content_sha256,
            p.notes.len(),
            serde_json::to_string(&p.notes)?,
            now()
        ])?;
    }
    Ok(())
}

/// Gets the pages before the oldest one here. Only the newest pages name the one before them, so the
/// numbers are counted down. Every group is saved at once, and the next update continues below it.
pub(super) fn older(job: &mut Job<'_>, index: usize) -> anyhow::Result<()> {
    loop {
        let first: Option<u32> =
            job.s
                .conn
                .query_row("SELECT min(release) FROM release_pages", [], |r| r.get(0))?;
        let Some(first) = first else { return Ok(()) };
        if job.s.state("firstRelease")? == json!(first) {
            return Ok(());
        }
        let numbers: Vec<u32> = (first.saturating_sub(BEGINNING).max(1)..first)
            .rev()
            .collect();
        let mut pages = Vec::new();
        let mut failed = None;
        'group: for pair in numbers.chunks(2) {
            // The first time these are hundreds, so the reader is told that it takes a while.
            (job.progress)(json!({"part":"releases","step":"downloading","older":true,
                "text":format!("Reading release {}", pair[0])}));
            let urls: Vec<_> = pair.iter().map(|n| release_page_url(*n)).collect();
            let answers = match job.get_pair(&urls) {
                Ok(answers) => answers,
                Err(e) => {
                    failed = Some(e.into());
                    break;
                }
            };
            for (&n, answer) in pair.iter().zip(answers) {
                let page = match answer {
                    Ok(body) => std::str::from_utf8(&body)
                        .map_err(anyhow::Error::from)
                        .and_then(|text| parse_release_page(n, text)),
                    Err(e) if e.code == "404" => continue,
                    Err(e) => Err(e.into()),
                };
                match page {
                    Ok(page) => pages.push(page),
                    // The ones below wait, so no hole is left.
                    Err(e) => {
                        failed = Some(e);
                        break 'group;
                    }
                }
            }
        }
        if !pages.is_empty() {
            let counts = Counts {
                added: pages.len(),
                ..Counts::default()
            };
            job.save("releases", counts.save(true), |tx| store(tx, pages.iter()))?;
            let to = job.local("releases")?;
            counts.note(&mut job.parts[index], to);
        } else if failed.is_none() {
            job.s.set("firstRelease", &json!(first))?;
        }
        if let Some(e) = failed {
            return Err(e);
        }
    }
}
