//! The Cloud outbox (platform decision 0013 §4): what a joined node has
//! written to `sessions.db` and Orrery Cloud has not confirmed yet.
//!
//! Every local row of a session — its `branches`, `turns`, `entries` and
//! `events` — becomes one Cloud entry with a session-wide, contiguous `seq`,
//! assigned once, in the order the rows are first seen, and recorded in
//! `cloud_outbox`. The cursors and what Cloud acknowledged live in
//! `cloud_sync`. Both tables sit in the same file as the session, so the
//! outbox survives a restart exactly as the session does; they are created
//! only when a joined node opens the outbox, so a standalone `sessions.db`
//! never gains them.
//!
//! A row is never re-numbered: a resend after `409 expected=N` re-reads the
//! same rows from `cloud_outbox`, and Cloud's hash check makes the replay
//! idempotent. A body is built from the row's stored bytes, never
//! re-serialised, so its hash is stable across restarts and upgrades.
//!
//! **Forks.** When another machine took the session (`stale_epoch`), every
//! row not yet acknowledged, and every row after it, belongs to this node's
//! fork: [`Outbox::fork`] records where it starts, and the node pushes them
//! with `fork: true`. The local session keeps its rows unchanged (no row in
//! `branches` is added: a branch with no turns would be read back as a real
//! one by resume and listing). Taking the main log back is a handoff
//! (decision 0014), not this module.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

const DDL: &str = r"
CREATE TABLE IF NOT EXISTS cloud_sync (
    session      TEXT PRIMARY KEY,
    remote       TEXT NOT NULL,
    epoch        INTEGER,
    acked        INTEGER NOT NULL DEFAULT 0,
    branch_rowid INTEGER NOT NULL DEFAULT 0,
    turn_rowid   INTEGER NOT NULL DEFAULT 0,
    entry_seq    INTEGER NOT NULL DEFAULT 0,
    event_seq    INTEGER NOT NULL DEFAULT 0,
    fork_from    INTEGER,
    fork_epoch   INTEGER,
    gone         INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS cloud_outbox (
    session TEXT    NOT NULL,
    seq     INTEGER NOT NULL,
    source  TEXT    NOT NULL,
    ref     TEXT    NOT NULL,
    PRIMARY KEY (session, seq)
);
";

/// One Cloud entry waiting to be pushed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    /// Its Cloud `seq`.
    pub seq: i64,
    /// `branch`, `turn`, `entry` or `event`.
    pub kind: String,
    /// The local row it is: `turn:<id>`, `entry:<seq>`, …
    pub key: String,
    /// The row as JSON text; the stored payload is embedded byte for byte.
    pub body: String,
    /// The whole row, when `body` is it shortened to fit a push
    /// ([`MAX_ROW_BYTES`]): kept in Cloud as a blob the entry names.
    pub whole: Option<String>,
}

/// Where one session stands with Cloud.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncState {
    /// The id Cloud knows it by (the node's session id).
    pub remote: String,
    /// The lease epoch this node last held.
    pub epoch: Option<i64>,
    /// The highest `seq` Cloud confirmed.
    pub acked: i64,
    /// The highest `seq` assigned.
    pub assigned: i64,
    /// Where this node's fork starts, once another machine took the session.
    pub fork_from: Option<i64>,
    /// The epoch the fork was written under.
    pub fork_epoch: Option<i64>,
    /// Cloud deleted it: nothing more is pushed.
    pub gone: bool,
}

/// One entry of a session's log as Cloud keeps it (`GET …/log`): what a
/// handoff's target rebuilds the session from (decision 0014).
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    /// Its Cloud `seq`.
    pub seq: i64,
    /// `branch`, `turn`, `entry` or `event`.
    pub kind: String,
    /// The row, as the source's outbox sent it.
    pub body: serde_json::Value,
}

/// The outbox of one `sessions.db`.
pub struct Outbox {
    conn: Connection,
}

/// Bytes as JSON text: a stored payload is JSON already; anything else is
/// quoted, so the body always parses.
fn embed(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(text) if serde_json::from_str::<serde_json::Value>(text).is_ok() => text.to_owned(),
        _ => serde_json::Value::String(String::from_utf8_lossy(raw).into_owned()).to_string(),
    }
}

/// What a known secret becomes in a row sent to Cloud.
pub const REDACTED: &str = "[secret redacted before Cloud]";

/// `body` with the known secret patterns replaced by [`REDACTED`] (platform
/// decision 0013, open question: a first version blocks the known patterns;
/// a full scanner is later). No pattern matches a quote or a backslash, so a
/// row stays valid JSON; a private key's escaped newlines sit inside it.
/// Deterministic, so a resend hashes the same. The local row is untouched.
#[must_use]
pub fn redact(body: String) -> String {
    static KNOWN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----",
            r"|sk-ant-[A-Za-z0-9_-]{20,}",
            r"|sk-(?:proj-)?[A-Za-z0-9_-]{32,}",
            r"|gh[pousr]_[A-Za-z0-9]{36,}",
            r"|github_pat_[A-Za-z0-9_]{22,}",
            r"|AKIA[0-9A-Z]{16}",
            r"|xox[abprs]-[A-Za-z0-9-]{10,}",
            r"|AIza[0-9A-Za-z_-]{35}",
        ))
        .expect("the patterns compile")
    });
    match KNOWN.replace_all(&body, REDACTED) {
        std::borrow::Cow::Borrowed(_) => body,
        std::borrow::Cow::Owned(out) => out,
    }
}

/// The largest row this sends as it is: under Cloud's default cap on a
/// session push (`CLOUD_MAX_SESSION_BODY`, 32 MiB), with room for the batch.
pub const MAX_ROW_BYTES: usize = 24 << 20;

/// `body`, or, when it is over `max`, the same JSON with its longest strings
/// (inline attachments, a huge output) each replaced by a note of its size,
/// so one row never holds every row after it back. Deterministic: a resend
/// hashes the same. The local row keeps everything.
#[must_use]
pub fn fit(body: String, max: usize) -> String {
    if body.len() <= max {
        return body;
    }
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&body) else {
        return body;
    };
    fn cut(v: &mut serde_json::Value, over: usize) {
        match v {
            serde_json::Value::String(s) if s.len() > over => {
                *s = format!(
                    "[{} bytes not synced to Cloud: too large; the machine that ran it keeps them]",
                    s.len()
                );
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|x| cut(x, over)),
            serde_json::Value::Object(o) => o.values_mut().for_each(|x| cut(x, over)),
            _ => {}
        }
    }
    let mut over = 64 << 10;
    loop {
        cut(&mut v, over);
        let text = v.to_string();
        if text.len() <= max || over <= 256 {
            return text;
        }
        over /= 4;
    }
}

fn quote(s: &str) -> String {
    serde_json::Value::String(s.to_owned()).to_string()
}

impl Outbox {
    /// Open the outbox of the session database at `db`, creating its tables.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses (the file missing included).
    pub fn open(db: &Path) -> rusqlite::Result<Self> {
        let mut conn =
            Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        crate::schema::prepare(&mut conn)?;
        conn.execute_batch(DDL)?;
        Ok(Self { conn })
    }

    /// Rebuild `session` from Cloud's log into the database at `db` (made if
    /// missing): the target's side of a handoff (decision 0014). Every row
    /// keeps its Cloud `seq` and is recorded as numbered and confirmed under
    /// `epoch`, so nothing is pushed twice; `then` (the `handoff` entry, as
    /// `(kind, payload)`) is written after them, and is the first thing this
    /// node pushes. The session's id here is `session` (any id: the kept rows
    /// name their branches and turns, never the session); `remote` is Cloud's.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses, a log with no root branch included.
    #[allow(clippy::too_many_arguments)]
    pub fn import(
        db: &Path,
        session: &str,
        remote: &str,
        epoch: i64,
        workspace: &str,
        profile: &str,
        log: &[Kept],
        then: Option<(&str, &[u8])>,
    ) -> rusqlite::Result<()> {
        let mut conn = crate::schema::open_write(db)?;
        conn.execute_batch(DDL)?;
        let now = crate::convert::now_ms();
        let s = |v: &serde_json::Value| v.as_str().map(str::to_owned);
        let bytes = |v: &serde_json::Value| serde_json::to_vec(v).unwrap_or_default();
        let root = log
            .iter()
            .find(|k| k.kind == "branch" && k.body["parent_branch"].is_null())
            .and_then(|k| s(&k.body["id"]))
            .ok_or_else(|| {
                rusqlite::Error::InvalidParameterName("the kept log has no root branch".into())
            })?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO sessions (id, workspace, profile, root_branch, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![session, workspace, profile, root, now],
        )?;
        let mut last = 0;
        for k in log {
            let b = &k.body;
            let reference = match k.kind.as_str() {
                "branch" => {
                    tx.execute(
                        "INSERT INTO branches (id, session, parent_branch, forked_at_turn, label, state)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'open')",
                        params![s(&b["id"]), session, s(&b["parent_branch"]), s(&b["forked_at_turn"]), s(&b["label"])],
                    )?;
                    s(&b["id"]).unwrap_or_default()
                }
                "turn" => {
                    tx.execute(
                        "INSERT INTO turns (id, branch, seq, kind, payload, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![s(&b["id"]), s(&b["branch"]), b["seq"].as_i64(), s(&b["kind"]), bytes(&b["payload"]), b["created_at"].as_i64()],
                    )?;
                    s(&b["id"]).unwrap_or_default()
                }
                "entry" => {
                    tx.execute(
                        "INSERT INTO entries (session, seq, kind, payload, at) VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![session, b["seq"].as_i64(), s(&b["kind"]), bytes(&b["payload"]), b["at"].as_i64().unwrap_or(now)],
                    )?;
                    b["seq"].as_i64().unwrap_or_default().to_string()
                }
                "event" => {
                    tx.execute(
                        "INSERT INTO events (session, seq, payload) VALUES (?1, ?2, ?3)",
                        params![session, b["seq"].as_i64(), bytes(&b["payload"])],
                    )?;
                    b["seq"].as_i64().unwrap_or_default().to_string()
                }
                // shortcut: a kind this build does not know is not rebuilt;
                // its seq stays Cloud's, so nothing is numbered twice.
                _ => continue,
            };
            tx.execute(
                "INSERT INTO cloud_outbox (session, seq, source, ref) VALUES (?1, ?2, ?3, ?4)",
                params![session, k.seq, k.kind, reference],
            )?;
            last = last.max(k.seq);
        }
        tx.execute(
            "INSERT INTO cloud_sync (session, remote, epoch, acked, branch_rowid, turn_rowid, entry_seq, event_seq)
             VALUES (?1, ?2, ?3, ?4,
               (SELECT COALESCE(MAX(rowid), 0) FROM branches WHERE session = ?1),
               (SELECT COALESCE(MAX(t.rowid), 0) FROM turns t JOIN branches b ON b.id = t.branch WHERE b.session = ?1),
               (SELECT COALESCE(MAX(seq), 0) FROM entries WHERE session = ?1),
               (SELECT COALESCE(MAX(seq), 0) FROM events WHERE session = ?1))",
            params![session, remote, epoch, last],
        )?;
        if let Some((kind, payload)) = then {
            tx.execute(
                "INSERT INTO entries (session, seq, kind, payload, at)
                 VALUES (?1, (SELECT COALESCE(MAX(seq), 0) + 1 FROM entries WHERE session = ?1), ?2, ?3, ?4)",
                params![session, kind, payload, now],
            )?;
        }
        tx.commit()
    }

    /// Number every row of `session` not numbered yet, in one transaction.
    /// `remote` is the id Cloud knows it by. Returns how many were added.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses.
    pub fn enqueue(&mut self, session: &str, remote: &str) -> rusqlite::Result<usize> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO cloud_sync (session, remote) VALUES (?1, ?2) ON CONFLICT(session) DO NOTHING",
            params![session, remote],
        )?;
        let (branch_rowid, turn_rowid, entry_seq, event_seq): (i64, i64, i64, i64) = tx.query_row(
            "SELECT branch_rowid, turn_rowid, entry_seq, event_seq FROM cloud_sync WHERE session = ?1",
            [session],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let mut rows: Vec<(&str, String)> = Vec::new();
        let mut cursor = (branch_rowid, turn_rowid, entry_seq, event_seq);
        {
            let mut st = tx.prepare(
                "SELECT rowid, id FROM branches WHERE session = ?1 AND rowid > ?2 ORDER BY rowid",
            )?;
            for row in st.query_map(params![session, branch_rowid], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })? {
                let (rowid, id) = row?;
                cursor.0 = rowid;
                rows.push(("branch", id));
            }
            let mut st = tx.prepare(
                "SELECT t.rowid, t.id FROM turns t JOIN branches b ON b.id = t.branch
                 WHERE b.session = ?1 AND t.rowid > ?2 ORDER BY t.rowid",
            )?;
            for row in st.query_map(params![session, turn_rowid], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })? {
                let (rowid, id) = row?;
                cursor.1 = rowid;
                rows.push(("turn", id));
            }
            let mut st =
                tx.prepare("SELECT seq FROM entries WHERE session = ?1 AND seq > ?2 ORDER BY seq")?;
            for row in st.query_map(params![session, entry_seq], |r| r.get::<_, i64>(0))? {
                let seq = row?;
                cursor.2 = seq;
                rows.push(("entry", seq.to_string()));
            }
            let mut st =
                tx.prepare("SELECT seq FROM events WHERE session = ?1 AND seq > ?2 ORDER BY seq")?;
            for row in st.query_map(params![session, event_seq], |r| r.get::<_, i64>(0))? {
                let seq = row?;
                cursor.3 = seq;
                rows.push(("event", seq.to_string()));
            }
        }
        let first: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM cloud_outbox WHERE session = ?1",
            [session],
            |r| r.get(0),
        )?;
        for (next, (source, reference)) in (first..).zip(&rows) {
            tx.execute(
                "INSERT INTO cloud_outbox (session, seq, source, ref) VALUES (?1, ?2, ?3, ?4)",
                params![session, next, source, reference],
            )?;
        }
        tx.execute(
            "UPDATE cloud_sync SET branch_rowid = ?2, turn_rowid = ?3, entry_seq = ?4, event_seq = ?5 WHERE session = ?1",
            params![session, cursor.0, cursor.1, cursor.2, cursor.3],
        )?;
        tx.commit()?;
        Ok(rows.len())
    }

    /// Where `session` stands, once it was enqueued.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses.
    pub fn state(&self, session: &str) -> rusqlite::Result<Option<SyncState>> {
        self.conn
            .query_row(
                "SELECT remote, epoch, acked, fork_from, fork_epoch, gone,
                        (SELECT COALESCE(MAX(seq), 0) FROM cloud_outbox WHERE session = ?1)
                 FROM cloud_sync WHERE session = ?1",
                [session],
                |r| {
                    Ok(SyncState {
                        remote: r.get(0)?,
                        epoch: r.get(1)?,
                        acked: r.get(2)?,
                        fork_from: r.get(3)?,
                        fork_epoch: r.get(4)?,
                        gone: r.get::<_, i64>(5)? != 0,
                        assigned: r.get(6)?,
                    })
                },
            )
            .optional()
    }

    /// The entries after `acked`, in order: at most `limit`, and no more than
    /// `max_bytes` of bodies once the first is in.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses.
    pub fn pending(
        &self,
        session: &str,
        limit: usize,
        max_bytes: usize,
    ) -> rusqlite::Result<Vec<Pending>> {
        let acked: i64 = self
            .conn
            .query_row(
                "SELECT acked FROM cloud_sync WHERE session = ?1",
                [session],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let refs: Vec<(i64, String, String)> = {
            let mut st = self.conn.prepare(
                "SELECT seq, source, ref FROM cloud_outbox WHERE session = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3",
            )?;
            st.query_map(params![session, acked, limit as i64], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        let mut out = Vec::new();
        let mut bytes = 0;
        for (seq, source, reference) in refs {
            let full = redact(self.body(session, &source, &reference)?);
            let (body, whole) = if full.len() > MAX_ROW_BYTES {
                (fit(full.clone(), MAX_ROW_BYTES), Some(full))
            } else {
                (full, None)
            };
            bytes += body.len();
            if !out.is_empty() && bytes > max_bytes {
                break;
            }
            out.push(Pending {
                seq,
                key: format!("{source}:{reference}"),
                kind: source,
                body,
                whole,
            });
        }
        Ok(out)
    }

    fn body(&self, session: &str, source: &str, reference: &str) -> rusqlite::Result<String> {
        let c = &self.conn;
        Ok(match source {
            "branch" => c.query_row(
                "SELECT id, parent_branch, forked_at_turn, label FROM branches WHERE id = ?1",
                [reference],
                |r| {
                    let opt = |v: Option<String>| v.map_or_else(|| "null".to_owned(), |s| quote(&s));
                    Ok(format!(
                        r#"{{"id":{},"parent_branch":{},"forked_at_turn":{},"label":{}}}"#,
                        quote(&r.get::<_, String>(0)?),
                        opt(r.get(1)?),
                        opt(r.get(2)?),
                        opt(r.get(3)?),
                    ))
                },
            )?,
            "turn" => c.query_row(
                "SELECT id, branch, seq, kind, created_at, payload FROM turns WHERE id = ?1",
                [reference],
                |r| {
                    Ok(format!(
                        r#"{{"id":{},"branch":{},"seq":{},"kind":{},"created_at":{},"payload":{}}}"#,
                        quote(&r.get::<_, String>(0)?),
                        quote(&r.get::<_, String>(1)?),
                        r.get::<_, i64>(2)?,
                        quote(&r.get::<_, String>(3)?),
                        r.get::<_, Option<i64>>(4)?.map_or_else(|| "null".to_owned(), |v| v.to_string()),
                        embed(&r.get::<_, Vec<u8>>(5)?),
                    ))
                },
            )?,
            "entry" => c.query_row(
                "SELECT seq, kind, at, payload FROM entries WHERE session = ?1 AND seq = ?2",
                params![session, reference],
                |r| {
                    Ok(format!(
                        r#"{{"seq":{},"kind":{},"at":{},"payload":{}}}"#,
                        r.get::<_, i64>(0)?,
                        quote(&r.get::<_, String>(1)?),
                        r.get::<_, i64>(2)?,
                        embed(&r.get::<_, Vec<u8>>(3)?),
                    ))
                },
            )?,
            _ => c.query_row(
                "SELECT seq, payload FROM events WHERE session = ?1 AND seq = ?2",
                params![session, reference],
                |r| {
                    Ok(format!(
                        r#"{{"seq":{},"payload":{}}}"#,
                        r.get::<_, i64>(0)?,
                        embed(&r.get::<_, Vec<u8>>(1)?),
                    ))
                },
            )?,
        })
    }

    /// Cloud confirmed every entry up to `seq`.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses.
    pub fn ack(&self, session: &str, seq: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE cloud_sync SET acked = MAX(acked, ?2) WHERE session = ?1",
            params![session, seq],
        )?;
        Ok(())
    }

    /// Cloud said `expected=N`: send again from `N` (or skip to it, when Cloud
    /// has what an answer lost), never past what was assigned.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses.
    pub fn resend_from(&self, session: &str, expected: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE cloud_sync SET acked = MAX(0, MIN(?2 - 1,
                (SELECT COALESCE(MAX(seq), 0) FROM cloud_outbox WHERE session = ?1)))
             WHERE session = ?1",
            params![session, expected],
        )?;
        Ok(())
    }

    /// Record the lease epoch this node now holds.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses.
    pub fn set_epoch(&self, session: &str, epoch: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE cloud_sync SET epoch = ?2 WHERE session = ?1",
            params![session, epoch],
        )?;
        Ok(())
    }

    /// Another machine took the session: everything after `acked` is this
    /// node's fork, written under its last epoch. Idempotent.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses.
    pub fn fork(&self, session: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE cloud_sync SET fork_from = acked + 1, fork_epoch = COALESCE(epoch, 0)
             WHERE session = ?1 AND fork_from IS NULL",
            [session],
        )?;
        Ok(())
    }

    /// Cloud deleted the session: stop pushing it.
    ///
    /// # Errors
    ///
    /// Anything SQLite refuses.
    pub fn gone(&self, session: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE cloud_sync SET gone = 1 WHERE session = ?1",
            [session],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{REDACTED, fit, redact};

    #[test]
    fn known_secrets_never_leave_and_the_row_stays_json() {
        let row = serde_json::json!({
            "kind": "tool_result",
            "payload": { "output": format!(
                "ANTHROPIC_API_KEY=sk-ant-api03-{}
AWS=AKIAABCDEFGHIJKLMNOP
token ghp_{}
{}
PATH=/usr/bin",
                "a".repeat(40),
                "b".repeat(36),
                "-----BEGIN OPENSSH PRIVATE KEY-----
abc
-----END OPENSSH PRIVATE KEY-----",
            ) }
        })
        .to_string();
        let out = redact(row);
        let v: serde_json::Value = serde_json::from_str(&out).expect("still JSON");
        let text = v["payload"]["output"].as_str().unwrap();
        for gone in ["sk-ant-", "AKIA", "ghp_", "BEGIN OPENSSH"] {
            assert!(!text.contains(gone), "{gone} in {text}");
        }
        assert_eq!(text.matches(REDACTED).count(), 4, "{text}");
        assert!(text.contains("PATH=/usr/bin"), "the rest stays: {text}");
        let plain = r#"{"text":"sk-short and nothing else"}"#.to_owned();
        assert_eq!(redact(plain.clone()), plain, "no match: unchanged");
    }

    #[test]
    fn a_row_over_the_cap_keeps_its_shape_and_notes_what_stayed() {
        let small = r#"{"kind":"user","payload":{"text":"hi"}}"#.to_owned();
        assert_eq!(fit(small.clone(), 1000), small, "under the cap: as it is");
        let big = serde_json::json!({
            "kind": "user",
            "payload": { "text": "look", "parts": [{ "image": "A".repeat(200_000) }] }
        })
        .to_string();
        let out = fit(big.clone(), 10_000);
        assert!(out.len() <= 10_000, "{}", out.len());
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["kind"], "user");
        assert_eq!(v["payload"]["text"], "look", "short strings stay");
        assert!(
            v["payload"]["parts"][0]["image"]
                .as_str()
                .unwrap()
                .starts_with("[200000 bytes not synced to Cloud"),
            "{out}"
        );
        assert_eq!(
            fit(big, 10_000),
            out,
            "deterministic: a resend hashes the same"
        );
    }
}
