//! Saving one part at a time, the copies for undo, and the list of past updates.
use super::*;

const TABLES: &[&str] = &[
    "meta",
    "classes",
    "members",
    "enums",
    "enum_items",
    "doc_meta",
    "doc_entries",
    "doc_members",
    "doc_signatures",
    "doc_paths",
    "release_pages",
    "changes",
    "web_actions",
];

pub fn history(s: &Store) -> anyhow::Result<Value> {
    let mut stmt = s
        .conn
        .prepare("SELECT id,at,summary,parts,can_undo FROM jobs ORDER BY id DESC LIMIT 50")?;
    let mut rows = stmt.query([])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let parts: Value = serde_json::from_str(&row.get::<_, String>(3)?)?;
        items.push(json!({"id":row.get::<_,i64>(0)?.to_string(),"at":row.get::<_,i64>(1)?,"summary":row.get::<_,String>(2)?,"canUndo":row.get::<_,bool>(4)?&&news(&parts),"parts":parts}))
    }
    Ok(json!({ "items": items }))
}
fn discard(s: &Store, id: i64) -> anyhow::Result<()> {
    for table in TABLES {
        s.conn
            .execute_batch(&format!("DROP TABLE IF EXISTS undo_{id}_{table}"))?;
    }
    s.conn
        .execute("UPDATE jobs SET can_undo=0 WHERE id=?", [id])?;
    Ok(())
}
/// Notes the update and copies the state before it. An empty library has nothing to go back to.
fn begin(s: &Store, parts: &[Value]) -> anyhow::Result<Undo> {
    let conn = &s.conn;
    let filled: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM classes) OR EXISTS(SELECT 1 FROM doc_entries) OR EXISTS(SELECT 1 FROM release_pages)",
        [],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO jobs(at,parts,summary,can_undo) VALUES(?,?,'Update interrupted',?)",
        params![now(), json!(parts).to_string(), filled],
    )?;
    let id = conn.last_insert_rowid();
    if filled {
        for table in TABLES {
            conn.execute_batch(&format!(
                "CREATE TABLE undo_{id}_{table} AS SELECT * FROM {table}"
            ))?
        }
        let expired = conn
            .query_row(
                "SELECT id FROM jobs WHERE can_undo ORDER BY id DESC LIMIT 1 OFFSET 3",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(old) = expired {
            discard(s, old)?
        }
    }
    conn.execute("DELETE FROM jobs WHERE id<=?-50 AND NOT can_undo", [id])?;
    Ok(Undo {
        id,
        possible: filled,
    })
}
/// Readers compare the revision, so they load the new data at their next question.
fn revise(s: &Store) -> anyhow::Result<()> {
    let next = s.state("revision")?.as_u64().unwrap_or_default() + 1;
    s.set("revision", &json!(next))?;
    s.set("lastCheck", &Value::Null)
}
pub fn undo(s: &Store, id: &str) -> Result<(), ApiError> {
    let id = id.parse::<i64>().map_err(|_| ApiError::invalid())?;
    let tx =
        rusqlite::Transaction::new_unchecked(&s.conn, rusqlite::TransactionBehavior::Immediate)?;
    let valid: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM jobs WHERE id=? AND can_undo)",
        [id],
        |r| r.get(0),
    )?;
    if !valid {
        return Err(ApiError::new(
            "undo",
            "The copy from before this update is gone, choose a newer one.",
        ));
    }
    for table in TABLES {
        // A copy of an older version of the app does not have every table.
        let copied: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name=?)",
            [format!("undo_{id}_{table}")],
            |r| r.get(0),
        )?;
        if !copied {
            continue;
        }
        tx.execute_batch(&format!(
            "DELETE FROM {table}; INSERT INTO {table} SELECT * FROM undo_{id}_{table};"
        ))?;
    }
    let ids = tx
        .prepare("SELECT id FROM jobs WHERE can_undo AND id>=?")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    for n in ids {
        discard(s, n)?
    }
    tx.execute(
        "UPDATE jobs SET summary='Undone: '||summary WHERE id>=? AND summary NOT LIKE 'Undone: %'",
        [id],
    )?;
    revise(s)?;
    // The undone version is known to be old. An automatic update waits for its next turn.
    s.set(
        "lastCheck",
        &json!({"at":now(),"state":"behind","message":"The last update was undone."}),
    )?;
    tx.execute_batch("DELETE FROM staged_pages")?;
    tx.commit()?;
    Ok(())
}

pub(super) fn note(s: &Store, id: i64, summary: &str, parts: &[Value]) -> anyhow::Result<()> {
    s.conn.execute(
        "UPDATE jobs SET summary=?,parts=? WHERE id=?",
        params![summary, json!(parts).to_string(), id],
    )?;
    Ok(())
}

/// What a saved change means for undo and for readers.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Save {
    /// New content: keep the state before.
    Undoable(Counts),
    /// The same content stored in another way, or examples that arrive later.
    Extra,
    /// Only where the unchanged content was last seen.
    Note,
}
impl Job<'_> {
    pub(super) fn save(
        &mut self,
        part: &str,
        kind: Save,
        write: impl FnOnce(&rusqlite::Connection) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        self.emit(part, "saving", "Saving");
        self.active()?;
        let tx = rusqlite::Transaction::new_unchecked(
            &self.s.conn,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let mut undo = self.undo;
        if matches!(kind, Save::Undoable(_)) && undo.is_none() {
            undo = Some(begin(self.s, &self.parts)?)
        }
        self.active()?;
        write(&tx)?;
        if kind != Save::Note {
            revise(self.s)?;
        }
        if let (Save::Undoable(counts), Some(undo)) = (kind, &undo) {
            // A process that ends right after this leaves a true entry behind.
            let mut parts = self.parts.clone();
            let to = self.local(part)?;
            if let Some(v) = parts.iter_mut().find(|v| v["id"] == part) {
                counts.note(v, to)
            }
            note(
                self.s,
                undo.id,
                &format!("Stopped early. {}", summary(&parts)),
                &parts,
            )?
        }
        self.active()?;
        tx.commit()?;
        self.undo = undo;
        Ok(())
    }
}
