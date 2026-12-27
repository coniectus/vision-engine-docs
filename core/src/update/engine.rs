use super::*;
use crate::{
    catalog::{closed, restricted},
    fetch::sha256_hex,
    parse::parse_dump,
    Dump,
};
use std::collections::HashSet;

fn write(tx: &rusqlite::Connection, dump: &Dump) -> anyhow::Result<()> {
    tx.execute_batch(
        "DELETE FROM members; DELETE FROM classes; DELETE FROM enum_items; DELETE FROM enums;",
    )?;
    {
        let mut ins_class = tx.prepare(
                "INSERT INTO classes (name, superclass, memory_category, flags, thread_safety, preferred_name)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
        let mut ins_member = tx.prepare(
            "INSERT INTO members (class_name, kind, name, signature, category, default_value,
                                      security, capabilities, flags, thread_safety, preferred_name)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        for c in &dump.classes {
            ins_class.execute(params![
                c.name,
                c.superclass,
                c.memory_category,
                c.caveats.join_flags(),
                c.caveats.thread_safety,
                c.caveats.preferred_name
            ])?;
            for m in &c.members {
                ins_member.execute(params![
                    c.name,
                    m.kind.as_str(),
                    m.name,
                    m.signature,
                    m.category,
                    m.default_value,
                    m.security,
                    m.capabilities.join(","),
                    m.caveats.join_flags(),
                    m.caveats.thread_safety,
                    m.caveats.preferred_name
                ])?;
            }
        }

        let mut ins_enum = tx.prepare("INSERT INTO enums (name, flags) VALUES (?1, ?2)")?;
        let mut ins_item = tx.prepare(
            "INSERT INTO enum_items (enum_name, name, value, flags, legacy_names)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for e in &dump.enums {
            ins_enum.execute(params![e.name, e.caveats.join_flags()])?;
            for it in &e.items {
                ins_item.execute(params![
                    e.name,
                    it.name,
                    it.value,
                    it.caveats.join_flags(),
                    it.legacy_names.join(",")
                ])?;
            }
        }
    }

    Ok(())
}

type Key = (String, String, String);
/// What a person can notice about one entry, as named facts.
type Facts = Vec<(&'static str, String)>;

fn tags(c: &crate::Caveats) -> String {
    if c.flags.is_empty() {
        "none".into()
    } else {
        c.flags.join(", ")
    }
}
fn records(d: &Dump) -> BTreeMap<Key, Facts> {
    let mut rows = BTreeMap::new();
    for c in &d.classes {
        rows.insert(
            key("class", "", &c.name),
            vec![
                ("parent", c.superclass.clone().unwrap_or("none".into())),
                ("tags", tags(&c.caveats)),
            ],
        );
        for m in &c.members {
            rows.insert(
                key("member", &c.name, &m.name),
                vec![
                    ("kind", m.kind.as_str().to_lowercase()),
                    ("type", m.signature.clone()),
                    ("access", m.security.clone()),
                    ("tags", tags(&m.caveats)),
                    ("default", m.default_value.clone().unwrap_or("none".into())),
                ],
            );
        }
    }
    for e in &d.enums {
        rows.insert(key("enum", "", &e.name), vec![("tags", tags(&e.caveats))]);
        for i in &e.items {
            rows.insert(
                key("enumItem", &e.name, &i.name),
                vec![("value", i.value.to_string()), ("tags", tags(&i.caveats))],
            );
        }
    }
    rows
}
fn reference((kind, owner, name): &Key, hidden: bool) -> Value {
    json!({"kind":kind,"name":name,"owner":(!owner.is_empty()).then_some(owner),"hidden":hidden})
}
fn key(kind: &str, owner: &str, name: &str) -> Key {
    (kind.into(), owner.into(), name.into())
}
/// What an ordinary script cannot use, by class and member.
fn hidden(d: &Dump) -> HashSet<Key> {
    let mut found = HashSet::new();
    for c in &d.classes {
        if closed(c) {
            found.insert(key("class", "", &c.name));
        }
        let members = c.members.iter().filter(|m| restricted(m));
        found.extend(members.map(|m| key("member", &c.name, &m.name)))
    }
    found
}
/// The API changes between two dumps, added to the changes already known for the same release.
fn changes(old: &Dump, new: &Dump, known: Option<&Value>) -> Value {
    #[derive(PartialEq)]
    enum Change {
        Added,
        Removed,
        Changed(BTreeMap<String, (String, String)>),
    }
    let mut all: BTreeMap<Key, Change> = BTreeMap::new();
    let mut earlier = HashSet::new();
    if let Some(known) = known {
        let key = |v: &Value| -> Key {
            let text = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
            (text("kind"), text("owner"), text("name"))
        };
        for v in known["removed"].as_array().into_iter().flatten() {
            if v["hidden"] == true {
                earlier.insert(key(v));
            }
        }
        let list = |k: &str| known[k].as_array().cloned().unwrap_or_default();
        all.extend(list("added").iter().map(|v| (key(v), Change::Added)));
        all.extend(list("removed").iter().map(|v| (key(v), Change::Removed)));
        for v in list("changed") {
            let facts = |k: &str| -> BTreeMap<String, String> {
                v[k].as_str()
                    .unwrap_or_default()
                    .split("; ")
                    .filter_map(|f| f.split_once(": "))
                    .map(|(a, b)| (a.into(), b.into()))
                    .collect()
            };
            let mut after = facts("after");
            let pairs = facts("before")
                .into_iter()
                .filter_map(|(k, b)| after.remove(&k).map(|a| (k, (b, a))))
                .collect();
            all.insert(key(&v["ref"]), Change::Changed(pairs));
        }
    }
    // The newest known state decides, for something removed the last one it had.
    let (hid, hides) = (hidden(old), hidden(new));
    let (old, new) = (records(old), records(new));
    let reference = |key: &Key| {
        let hidden = if new.contains_key(key) {
            hides.contains(key)
        } else {
            hid.contains(key) || earlier.contains(key)
        };
        reference(key, hidden)
    };
    for (key, facts) in &new {
        let Some(before) = old.get(key) else {
            // Removed and back again within one release is no change.
            if all.remove(key) != Some(Change::Removed) {
                all.insert(key.clone(), Change::Added);
            }
            continue;
        };
        if before == facts || all.get(key) == Some(&Change::Added) {
            continue;
        }
        let entry = all
            .entry(key.clone())
            .or_insert_with(|| Change::Changed(BTreeMap::new()));
        if let Change::Changed(pairs) = entry {
            for ((name, b), (_, a)) in before.iter().zip(facts).filter(|(b, a)| b != a) {
                pairs
                    .entry(name.to_string())
                    .and_modify(|p| p.1 = a.clone())
                    .or_insert_with(|| (b.clone(), a.clone()));
            }
        }
    }
    for key in old.keys().filter(|k| !new.contains_key(*k)) {
        if all.remove(key) != Some(Change::Added) {
            all.insert(key.clone(), Change::Removed);
        }
    }
    let (mut added, mut removed, mut changed) = (Vec::new(), Vec::new(), Vec::new());
    for (key, change) in &all {
        match change {
            Change::Added => added.push(reference(key)),
            Change::Removed => removed.push(reference(key)),
            Change::Changed(pairs) => {
                let side = |pick: fn(&(String, String)) -> &String| {
                    let facts: Vec<_> = pairs
                        .iter()
                        .filter(|(_, p)| p.0 != p.1)
                        .map(|(k, p)| format!("{k}: {}", pick(p)))
                        .collect();
                    facts.join("; ")
                };
                let (before, after) = (side(|p| &p.0), side(|p| &p.1));
                if before != after {
                    changed.push(json!({"ref":reference(key),"before":before,"after":after}))
                }
            }
        }
    }
    json!({"added":added,"removed":removed,"changed":changed})
}

fn keep_raw(
    tx: &rusqlite::Connection,
    version: &str,
    commit: &str,
    date: &str,
    sha: &str,
    raw: &[u8],
) -> anyhow::Result<()> {
    use std::io::Write;
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gzip.write_all(raw)?;
    tx.execute(
        "INSERT OR REPLACE INTO history_dumps(version,commit_sha,committed_at,fetched_at,content_sha256,bytes,gzipped_data) VALUES(?,?,?,?,?,?,?)",
        params![version, commit, date, now(), sha, raw.len(), gzip.finish()?],
    )?;
    tx.execute("DELETE FROM history_dumps WHERE version NOT IN (SELECT version FROM history_dumps ORDER BY fetched_at DESC,rowid DESC LIMIT 4)", [])?;
    Ok(())
}

pub(super) fn apply(job: &mut Job<'_>, head: &Head) -> anyhow::Result<Counts> {
    let s = job.s;
    let raw = format!(
        "https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/{}",
        head.id
    );
    let url = format!("{raw}/Full-API-Dump.json");
    job.emit("api", "downloading", "Getting the engine reference");
    let version = String::from_utf8(job.get(&format!("{raw}/version.txt"))?)?
        .trim()
        .to_owned();
    let numbers = version
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()?;
    if numbers.len() != 4 || numbers[1] == 0 {
        anyhow::bail!("Invalid version")
    }
    let bytes = job.get(&url)?;
    job.emit("api", "reading", "Reading classes and enums");
    let sha = sha256_hex(&bytes);
    let same = s.meta("sha256")?.as_ref() == Some(&sha);
    let old = s.load_dump()?;
    let new = parse_dump(&bytes)?;
    let counts = |d: &Dump| {
        [
            d.classes.len(),
            d.enums.len(),
            d.classes.iter().map(|c| c.members.len()).sum(),
            d.enums.iter().map(|e| e.items.len()).sum(),
        ]
    };
    validate(counts(&old), counts(&new))?;
    let result = Counts::from_delta(&changes(&old, &new, None));
    job.save("api", result.save(!same), |tx| {
        if !same {
            write(tx, &new)?;
            keep_raw(tx, &version, &head.id, &head.date, &sha, &bytes)?;
            if !old.classes.is_empty() {
                let known: Option<String> = tx
                    .query_row(
                        "SELECT data FROM changes WHERE release=?",
                        [numbers[1]],
                        |r| r.get(0),
                    )
                    .optional()?;
                let known: Option<Value> = known.map(|d| serde_json::from_str(&d)).transpose()?;
                let merged = changes(&old, &new, known.as_ref());
                tx.execute(
                    "INSERT OR REPLACE INTO changes VALUES(?,?)",
                    params![numbers[1], merged.to_string()],
                )?;
            }
        }
        for (k, v) in [
            ("engine_version", &version),
            ("commit_sha", &head.id),
            ("sha256", &sha),
            ("source", &url),
            ("dump_version", &new.version),
            ("synced_at", &now().to_string()),
        ] {
            tx.execute("INSERT OR REPLACE INTO meta VALUES(?,?)", params![k, v])?;
        }
        Ok(())
    })?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dump(json: Value) -> Dump {
        parse_dump(json.to_string().as_bytes()).unwrap()
    }
    fn part(members: Value) -> Dump {
        dump(
            json!({"Version":1,"Classes":[{"Name":"Part","Superclass":"Instance","Members":members}],"Enums":[]}),
        )
    }
    fn property(name: &str, ty: &str) -> Value {
        json!({"MemberType":"Property","Name":name,"ValueType":{"Name":ty},"Security":"None"})
    }

    #[test]
    fn a_change_names_only_what_differs() {
        let d = changes(
            &part(json!([property("Size", "Vector3"), property("Old", "int")])),
            &part(json!([property("Size", "Vector2"), property("New", "int")])),
            None,
        );
        assert_eq!(d["changed"][0]["before"], "type: Vector3");
        assert_eq!(d["changed"][0]["after"], "type: Vector2");
        assert_eq!(d["added"][0]["name"], "New");
        assert_eq!(
            d["removed"][0],
            json!({"kind":"member","name":"Old","owner":"Part","hidden":false})
        );
    }
    #[test]
    fn two_updates_in_one_release_add_up() {
        let a = part(json!([
            property("Size", "Vector3"),
            property("Gone", "int")
        ]));
        let b = part(json!([
            property("Size", "Vector2"),
            property("New", "int"),
            property("Brief", "int")
        ]));
        let c = part(json!([
            property("Size", "CFrame"),
            property("New", "bool"),
            property("Gone", "int")
        ]));
        let first = changes(&a, &b, None);
        let both = changes(&b, &c, Some(&first));
        assert_eq!(both, changes(&a, &c, None));
        let back = changes(&c, &a, Some(&both));
        assert_eq!(back, json!({"added":[],"removed":[],"changed":[]}));
    }
}
