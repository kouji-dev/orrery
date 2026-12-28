//! The read path: a second, read-only connection under `spawn_blocking`.
//!
//! WAL is what makes this work — a reader never blocks the writer and the
//! writer never blocks a reader, so `materialise` on a long branch does not
//! stall the turn that is appending to it.
//!
//! Every query here is synchronous and takes a `&Connection`. The async wrapper
//! is a thin shell over `spawn_blocking`, so the interesting half is testable
//! without a runtime.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use orrery_proto::{BranchId, Seq, SessionId, TokenBudget, TurnId};
use orrery_session::SessionError;
use orrery_session::algebra::{Fitted, TokenCounter, View, effective_mark};
use orrery_session::lease::BranchStatus;
use orrery_session::turn::{SessionHandle, SessionSummary, StoredEvent, TurnRow};
use rusqlite::{Connection, OptionalExtension, params};

use crate::convert::{self, map_err};

/// What the `branches` table knows about one branch.
#[derive(Clone, Debug)]
pub struct BranchRow {
    /// Which session it belongs to.
    pub session: SessionId,
    /// Its parent, if it is not the root.
    pub parent: Option<BranchId>,
    /// The turn it forked at, if it is not the root.
    pub forked_at: Option<TurnId>,
    /// Whether it still takes turns.
    pub status: BranchStatus,
}

/// How many branches keep their rows, and how many their view: past this the
/// least recently read is dropped, and read in full again if asked for.
pub const CACHED_BRANCHES: usize = 32;

/// Per-branch entries, at most [`CACHED_BRANCHES`], the least recently used out first.
#[derive(Debug)]
struct Lru<T> {
    map: HashMap<BranchId, (u64, T)>,
    tick: u64,
}

impl<T> Default for Lru<T> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
            tick: 0,
        }
    }
}

impl<T> Lru<T> {
    fn get(&mut self, branch: BranchId) -> Option<&mut T> {
        self.tick += 1;
        let tick = self.tick;
        self.map.get_mut(&branch).map(|(used, v)| {
            *used = tick;
            v
        })
    }

    fn put(&mut self, branch: BranchId, value: T) {
        if !self.map.contains_key(&branch) && self.map.len() >= CACHED_BRANCHES {
            let oldest = self
                .map
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(b, _)| *b);
            if let Some(oldest) = oldest {
                self.map.remove(&oldest);
            }
        }
        self.tick += 1;
        self.map.insert(branch, (self.tick, value));
    }

    fn remove(&mut self, branch: BranchId) {
        self.map.remove(&branch);
    }
}

/// Each branch's rows, decoded once. Rows are never edited and a branch's seq
/// only grows, so a read only needs what came after the last row held.
type RowCache = Arc<Mutex<Lru<Arc<Vec<TurnRow>>>>>;

/// A branch's view and how many of its own rows it was built from.
#[derive(Debug)]
struct Viewed {
    leaf: usize,
    view: View,
}

/// The read-only half of the store.
#[derive(Clone)]
pub struct Reader {
    conn: Arc<Mutex<Connection>>,
    path: PathBuf,
    rows: RowCache,
    views: Arc<Mutex<Lru<Viewed>>>,
}

fn poisoned(what: &str) -> SessionError {
    SessionError::Backend {
        detail: format!("the {what} cache is poisoned"),
    }
}

/// A branch's ancestry as shared rows, and its own highest watermark.
#[derive(Debug)]
pub struct Ancestry {
    /// Root first: a branch's rows, how many of them this read saw, and the
    /// last seq kept (where the branch below forked), `None` for the leaf.
    parts: Vec<(Arc<Vec<TurnRow>>, usize, Option<Seq>)>,
    /// The highest watermark on the branch itself, not one it inherits.
    pub watermark: Option<Seq>,
}

impl Ancestry {
    /// The branch's own rows: the only part a later read can have more of.
    fn leaf(&self) -> &[TurnRow] {
        self.parts
            .last()
            .map_or(&[][..], |(rows, len, _)| &rows[..*len])
    }

    /// The rows, oldest first, as [`ancestry_blocking`] returns them.
    #[must_use]
    pub fn rows(&self) -> Vec<&TurnRow> {
        self.parts
            .iter()
            .flat_map(|(rows, len, cut)| {
                rows[..*len]
                    .iter()
                    .filter(move |r| cut.is_none_or(|c| r.seq <= c))
            })
            .collect()
    }
}

impl Reader {
    /// Open the read connection.
    ///
    /// # Errors
    ///
    /// [`SessionError::Backend`] when SQLite will not open the file.
    pub fn open(path: PathBuf) -> Result<Self, SessionError> {
        let conn = crate::schema::open_read(&path).map_err(map_err)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path,
            rows: RowCache::default(),
            views: Arc::default(),
        })
    }

    /// Drop a branch's cached rows and view: it closed or its session was deleted.
    pub fn forget(&self, branch: BranchId) {
        if let Ok(mut rows) = self.rows.lock() {
            rows.remove(branch);
        }
        if let Ok(mut views) = self.views.lock() {
            views.remove(branch);
        }
    }

    /// The branch's view over `ancestry`, fitted to `budget`: its cached view
    /// extended by the rows read since, or built again when the watermark moved
    /// or the new rows cannot simply be added.
    ///
    /// # Errors
    ///
    /// [`SessionError::Backend`] when the cache is poisoned.
    pub fn fit(
        &self,
        branch: BranchId,
        ancestry: &Ancestry,
        budget: TokenBudget,
        counter: &dyn TokenCounter,
    ) -> Result<Fitted, SessionError> {
        let mut views = self.views.lock().map_err(|_| poisoned("view"))?;
        let leaf = ancestry.leaf();
        // Rows before the leaf's never change: a branch's parent and fork point are fixed.
        // Nor does a mark inherited from them: only one of the branch's own replaces it.
        let same_mark = |v: &Viewed| {
            ancestry
                .watermark
                .is_none_or(|m| v.view.watermark() == Some(m))
        };
        let extended = match views.get(branch) {
            Some(v) if same_mark(v) && v.leaf <= leaf.len() => {
                let added = v.view.extend(&leaf[v.leaf..], counter);
                v.leaf = leaf.len();
                added
            }
            _ => false,
        };
        if !extended {
            let rows = ancestry.rows();
            let mark = effective_mark(rows.iter().copied(), branch, ancestry.watermark);
            let view = View::new(rows, mark, counter);
            views.put(
                branch,
                Viewed {
                    leaf: leaf.len(),
                    view,
                },
            );
        }
        let viewed = views.get(branch).ok_or_else(|| poisoned("view"))?;
        Ok(viewed.view.fit(budget, counter))
    }

    /// How many branches have their rows, and their view, cached.
    #[cfg(test)]
    fn cached(&self) -> (usize, usize) {
        (
            self.rows.lock().map_or(0, |l| l.map.len()),
            self.views.lock().map_or(0, |l| l.map.len()),
        )
    }

    /// A branch's rows as the cache holds them, without a copy.
    pub async fn turns_shared(&self, branch: BranchId) -> Result<Arc<Vec<TurnRow>>, SessionError> {
        let cache = Arc::clone(&self.rows);
        self.with(move |c| cached_rows(c, &cache, branch)).await
    }

    /// A branch's rows after `after`, read and handed over, not cached: a
    /// caller that holds the rest asks each pass, and the cache would hold a
    /// second copy of a long turn.
    pub async fn turns_after(
        &self,
        branch: BranchId,
        after: Option<Seq>,
    ) -> Result<Vec<TurnRow>, SessionError> {
        self.with(move |c| turns_after(c, branch, after)).await
    }

    /// Where the database is.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Run a query off the runtime's worker threads.
    async fn with<T, F>(&self, f: F) -> Result<T, SessionError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, SessionError> + Send + 'static,
    {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let guard = conn.lock().map_err(|_| SessionError::Backend {
                detail: "the read connection is poisoned".into(),
            })?;
            f(&guard)
        })
        .await
        .map_err(SessionError::backend)?
    }

    /// One session, with every branch in it.
    pub async fn session(&self, session: SessionId) -> Result<SessionHandle, SessionError> {
        self.with(move |c| session_blocking(c, session)).await
    }

    /// Every session, newest first.
    pub async fn sessions(&self) -> Result<Vec<SessionSummary>, SessionError> {
        self.with(sessions_blocking).await
    }

    /// One branch.
    pub async fn branch(&self, branch: BranchId) -> Result<BranchRow, SessionError> {
        self.with(move |c| branch_blocking(c, branch)).await
    }

    /// The sequence number the branch's next turn will take.
    pub async fn next_seq(&self, branch: BranchId) -> Result<Seq, SessionError> {
        self.with(move |c| next_seq_blocking(c, branch)).await
    }

    /// Which branch a turn sits on.
    pub async fn turn_branch(&self, turn: TurnId) -> Result<BranchId, SessionError> {
        self.with(move |c| turn_branch_blocking(c, turn)).await
    }

    /// A branch's whole ancestry, oldest first, and its own highest watermark.
    /// One call, because `materialise` needs both and two round trips could
    /// straddle a compaction.
    pub async fn ancestry(&self, branch: BranchId) -> Result<Ancestry, SessionError> {
        let cache = Arc::clone(&self.rows);
        self.with(move |c| ancestry_cached(c, &cache, branch)).await
    }

    /// The events for a session, `since` exclusive.
    pub async fn events_since(
        &self,
        session: SessionId,
        since: Option<Seq>,
    ) -> Result<Vec<StoredEvent>, SessionError> {
        self.with(move |c| events_since_blocking(c, session, since))
            .await
    }

    /// The session's entries after `since`, in order (decision 0006).
    pub async fn entries(
        &self,
        session: SessionId,
        since: Option<u64>,
    ) -> Result<Vec<orrery_session::Entry>, SessionError> {
        self.with(move |c| entries_blocking(c, session, since))
            .await
    }

    /// Every turn on one branch, ignoring ancestry and ignoring watermarks.
    /// This is what a compaction test reads to prove the originals survived.
    pub async fn turns_on(&self, branch: BranchId) -> Result<Vec<TurnRow>, SessionError> {
        let cache = Arc::clone(&self.rows);
        self.with(move |c| Ok(cached_rows(c, &cache, branch)?.as_ref().clone()))
            .await
    }
}

/// A branch's rows, from the cache plus whatever was written after its last row.
fn cached_rows(
    c: &Connection,
    cache: &Mutex<Lru<Arc<Vec<TurnRow>>>>,
    branch: BranchId,
) -> Result<Arc<Vec<TurnRow>>, SessionError> {
    let mut cache = cache.lock().map_err(|_| poisoned("row"))?;
    if cache.get(branch).is_none() {
        cache.put(branch, Arc::default());
    }
    let rows = cache.get(branch).ok_or_else(|| poisoned("row"))?;
    let new = turns_after(c, branch, rows.last().map(|r| r.seq))?;
    if !new.is_empty() {
        // Copies only while an earlier read still holds the old rows.
        Arc::make_mut(rows).extend(new);
    }
    Ok(Arc::clone(rows))
}

/// [`ancestry_blocking`] over the cache: each branch on the way up decoded once.
fn ancestry_cached(
    c: &Connection,
    cache: &Mutex<Lru<Arc<Vec<TurnRow>>>>,
    branch: BranchId,
) -> Result<Ancestry, SessionError> {
    // The watermark before the rows: a compaction in between shows its summary
    // and the rows above the older mark, never a gap.
    let watermark = watermark_blocking(c, branch)?;
    let mut parts = Vec::new();
    let mut at = branch;
    let mut cut = None;
    loop {
        let row = branch_blocking(c, at)?;
        let rows = cached_rows(c, cache, at)?;
        let len = rows.len();
        parts.push((rows, len, cut));
        let (Some(parent), Some(forked)) = (row.parent, row.forked_at) else {
            break;
        };
        let seq: i64 = c
            .query_row(
                "SELECT seq FROM turns WHERE id = ?1",
                params![convert::id_str(&forked)],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_err)?
            .ok_or(SessionError::NoSuchTurn { turn: forked })?;
        cut = Some(Seq(seq as u64));
        at = parent;
    }
    parts.reverse();
    Ok(Ancestry { parts, watermark })
}

/// See [`Reader::session`].
pub fn session_blocking(c: &Connection, session: SessionId) -> Result<SessionHandle, SessionError> {
    let id = convert::id_str(&session);
    let (workspace, profile, root): (String, String, String) = c
        .query_row(
            "SELECT workspace, profile, root_branch FROM sessions WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(map_err)?
        .ok_or(SessionError::NoSuchSession { session })?;

    let mut stmt = c
        .prepare("SELECT id FROM branches WHERE session = ?1 ORDER BY rowid")
        .map_err(map_err)?;
    let branches = stmt
        .query_map(params![id], |r| r.get::<_, String>(0))
        .map_err(map_err)?
        .map(|row| {
            row.map_err(map_err)
                .and_then(|raw| convert::parse_id::<BranchId>(&raw, "branches.id"))
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(SessionHandle {
        session,
        root: convert::parse_id(&root, "sessions.root_branch")?,
        workspace,
        profile,
        branches,
    })
}

/// See [`Reader::sessions`].
///
/// The turn count is a correlated subquery rather than a second round trip: a
/// listing that counted turns in Rust would read every row of every session to
/// print one number per line.
pub fn sessions_blocking(c: &Connection) -> Result<Vec<SessionSummary>, SessionError> {
    let mut stmt = c
        .prepare(
            "SELECT s.id, s.workspace, s.profile, COALESCE(s.created_at, 0),                     (SELECT COUNT(*) FROM turns t                       JOIN branches b ON t.branch = b.id                      WHERE b.session = s.id)              FROM sessions s ORDER BY s.created_at DESC, s.rowid DESC",
        )
        .map_err(map_err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })
        .map_err(map_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_err)?;

    rows.into_iter()
        .map(|(id, workspace, profile, created_at, turns)| {
            Ok(SessionSummary {
                session: convert::session_id(&id)?,
                workspace,
                profile,
                created_at,
                turns: turns.max(0) as u64,
            })
        })
        .collect()
}

/// See [`Reader::branch`].
pub fn branch_blocking(c: &Connection, branch: BranchId) -> Result<BranchRow, SessionError> {
    let (session, parent, forked_at, state): (String, Option<String>, Option<String>, String) = c
        .query_row(
            "SELECT session, parent_branch, forked_at_turn, state FROM branches WHERE id = ?1",
            params![convert::id_str(&branch)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(map_err)?
        .ok_or(SessionError::NoSuchBranch { branch })?;

    Ok(BranchRow {
        session: convert::session_id(&session)?,
        parent: parent
            .map(|p| convert::parse_id::<BranchId>(&p, "branches.parent_branch"))
            .transpose()?,
        forked_at: forked_at
            .map(|t| convert::parse_id::<TurnId>(&t, "branches.forked_at_turn"))
            .transpose()?,
        status: if state == "open" {
            BranchStatus::Open
        } else {
            BranchStatus::Closed
        },
    })
}

/// See [`Reader::next_seq`]. After the branch's last turn and after the one it
/// forked at: a fork stored by an older version has numbers below that one.
pub fn next_seq_blocking(c: &Connection, branch: BranchId) -> Result<Seq, SessionError> {
    let max: i64 = c
        .query_row(
            "SELECT MAX( \
               COALESCE((SELECT MAX(seq) FROM turns WHERE branch = ?1), 0), \
               COALESCE((SELECT t.seq FROM branches b JOIN turns t ON t.id = b.forked_at_turn \
                         WHERE b.id = ?1), 0))",
            params![convert::id_str(&branch)],
            |r| r.get(0),
        )
        .map_err(map_err)?;
    Ok(Seq(max as u64 + 1))
}

/// See [`Reader::turn_branch`].
pub fn turn_branch_blocking(c: &Connection, turn: TurnId) -> Result<BranchId, SessionError> {
    let raw: String = c
        .query_row(
            "SELECT branch FROM turns WHERE id = ?1",
            params![convert::id_str(&turn)],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_err)?
        .ok_or(SessionError::NoSuchTurn { turn })?;
    convert::parse_id(&raw, "turns.branch")
}

/// See [`Reader::turns_on`].
pub fn turns_on_blocking(c: &Connection, branch: BranchId) -> Result<Vec<TurnRow>, SessionError> {
    turns_after(c, branch, None)
}

/// A branch's rows after `after`, in order; `None` is every row.
fn turns_after(
    c: &Connection,
    branch: BranchId,
    after: Option<Seq>,
) -> Result<Vec<TurnRow>, SessionError> {
    let mut stmt = c
        .prepare_cached(
            "SELECT id, branch, seq, kind, payload, created_at \
             FROM turns WHERE branch = ?1 AND seq > ?2 ORDER BY seq",
        )
        .map_err(map_err)?;
    let floor = after.map_or(-1i64, |s| s.0 as i64);
    let rows = stmt
        .query_map(params![convert::id_str(&branch), floor], |r| {
            Ok(convert::turn_row(r))
        })
        .map_err(map_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_err)?;
    rows.into_iter().collect()
}

/// See [`Reader::ancestry`]. Walks parent-ward, taking each ancestor's rows up
/// to the turn the child forked at, then appends the branch's own.
pub fn ancestry_blocking(c: &Connection, branch: BranchId) -> Result<Vec<TurnRow>, SessionError> {
    let row = branch_blocking(c, branch)?;
    let mut rows = match (row.parent, row.forked_at) {
        (Some(parent), Some(at)) => {
            let cut: i64 = c
                .query_row(
                    "SELECT seq FROM turns WHERE id = ?1",
                    params![convert::id_str(&at)],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_err)?
                .ok_or(SessionError::NoSuchTurn { turn: at })?;
            let mut up = ancestry_blocking(c, parent)?;
            up.retain(|r| r.branch != parent || r.seq.0 <= cut as u64);
            up
        }
        _ => Vec::new(),
    };
    rows.extend(turns_on_blocking(c, branch)?);
    Ok(rows)
}

/// See [`Reader::ancestry`]. The highest watermark on the branch wins; an
/// earlier compaction is superseded, not undone.
pub fn watermark_blocking(c: &Connection, branch: BranchId) -> Result<Option<Seq>, SessionError> {
    let max: Option<i64> = c
        .query_row(
            "SELECT MAX(upto_seq) FROM compactions WHERE branch = ?1",
            params![convert::id_str(&branch)],
            |r| r.get(0),
        )
        .map_err(map_err)?;
    Ok(max.map(|v| Seq(v as u64)))
}

/// See [`Reader::events_since`].
pub fn events_since_blocking(
    c: &Connection,
    session: SessionId,
    since: Option<Seq>,
) -> Result<Vec<StoredEvent>, SessionError> {
    let id = convert::id_str(&session);
    let exists: i64 = c
        .query_row(
            "SELECT count(*) FROM sessions WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(map_err)?;
    if exists == 0 {
        return Err(SessionError::NoSuchSession { session });
    }

    let floor = since.map_or(0i64, |s| s.0 as i64);
    let mut stmt = c
        .prepare("SELECT seq, payload FROM events WHERE session = ?1 AND seq > ?2 ORDER BY seq")
        .map_err(map_err)?;
    let rows = stmt
        .query_map(params![id, floor], |r| {
            let seq: i64 = r.get(0)?;
            let payload: Vec<u8> = r.get(1)?;
            Ok((seq, payload))
        })
        .map_err(map_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_err)?;

    rows.into_iter()
        .map(|(seq, payload)| {
            Ok(StoredEvent {
                seq: Seq(seq as u64),
                event: convert::decode_event(&payload)?,
            })
        })
        .collect()
}

/// See [`Reader::entries`].
pub fn entries_blocking(
    c: &Connection,
    session: SessionId,
    since: Option<u64>,
) -> Result<Vec<orrery_session::Entry>, SessionError> {
    let mut stmt = c
        .prepare(
            "SELECT seq, at, payload FROM entries WHERE session = ?1 AND seq > ?2 ORDER BY seq",
        )
        .map_err(map_err)?;
    let since = i64::try_from(since.unwrap_or(0)).unwrap_or(i64::MAX);
    let rows = stmt
        .query_map(params![session.to_string(), since], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Vec<u8>>(2)?,
            ))
        })
        .map_err(map_err)?;
    let mut out = Vec::new();
    for row in rows {
        let (seq, at, payload) = row.map_err(map_err)?;
        let kind: orrery_session::EntryKind = serde_json::from_slice(&payload)
            .map_err(|e| SessionError::corrupt(format!("entry {seq}: {e}")))?;
        out.push(orrery_session::Entry {
            session,
            seq: u64::try_from(seq).unwrap_or(0),
            at,
            kind,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use orrery_proto::{TokenBudget, Usage, UserInput};
    use orrery_session::SessionStore;
    use orrery_session::algebra::{CharsOverFour, materialise};
    use orrery_session::turn::{NewTurn, TurnKind};

    use super::*;

    fn user(text: &str) -> NewTurn {
        NewTurn::new(TurnKind::User {
            by: orrery_proto::Origin::Person,
            input: UserInput::text(text),
        })
    }

    fn summary(upto: u64) -> NewTurn {
        NewTurn::new(TurnKind::Summary {
            covers: (Seq(1), Seq(upto)),
            text: format!("up to {upto}"),
            usage: Usage::default(),
        })
    }

    /// Additive and keyed, as the kernel's counter is: the view keeps its counts.
    struct Kept;

    impl TokenCounter for Kept {
        fn count(&self, messages: &[orrery_proto::Message]) -> u64 {
            messages
                .iter()
                .map(|m| CharsOverFour.count(std::slice::from_ref(m)) + 3)
                .sum()
        }
        fn additive(&self) -> bool {
            true
        }
        fn cache_key(&self) -> Option<u64> {
            Some(1)
        }
    }

    /// The cached read against a fresh read of the database: same rows, same
    /// view, with counts kept and with a counter that recounts.
    async fn same_as_uncached(store: &crate::SqliteSessionStore, c: &Connection, branch: BranchId) {
        let rows = turns_on_blocking(c, branch).expect("rows");
        assert_eq!(store.turns(branch).await.expect("cached rows"), rows);
        assert_eq!(
            *store.turns_shared(branch).await.expect("shared rows"),
            rows
        );
        let own = watermark_blocking(c, branch).expect("mark");
        let all = ancestry_blocking(c, branch).expect("all rows");
        let mark = effective_mark(&all, branch, own);
        let counters: [&dyn TokenCounter; 2] = [&Kept, &CharsOverFour];
        for counter in counters {
            for max in [u64::MAX, 12] {
                let budget = TokenBudget { max, reserve: 0 };
                assert_eq!(
                    store
                        .materialise(branch, budget, counter)
                        .await
                        .expect("cached"),
                    materialise(&all, mark, budget, counter),
                );
            }
        }
    }

    /// The row cache only adds what was written since, and a view from it is the
    /// view a full read gives: after each append, each compaction and a fork.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_cached_view_is_the_view_a_full_read_gives() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = crate::SqliteSessionStore::open(dir.path().join("sessions.db")).expect("open");
        let c = crate::schema::open_read(store.reader().path()).expect("read connection");
        let session = store.create("/ws", "default").await.expect("create");
        let root = store.open(session).await.expect("open").root;
        let lease = store.lease(root).await.expect("lease");
        same_as_uncached(&store, &c, root).await;
        for i in 1..=6 {
            store
                .append(&lease, user(&format!("root {i}")))
                .await
                .expect("append");
            same_as_uncached(&store, &c, root).await;
        }
        store
            .compact(&lease, Seq(2), summary(2))
            .await
            .expect("compact");
        same_as_uncached(&store, &c, root).await;
        store
            .compact(&lease, Seq(4), summary(4))
            .await
            .expect("compact");
        same_as_uncached(&store, &c, root).await;
        let at = store.append(&lease, user("root 9")).await.expect("append");
        store.append(&lease, user("root 10")).await.expect("append");
        let child = store.branch(at, "fork").await.expect("fork");
        let child_lease = store.lease(child).await.expect("lease");
        same_as_uncached(&store, &c, child).await;
        for i in 1..=4 {
            store
                .append(&child_lease, user(&format!("child {i}")))
                .await
                .expect("append");
            store
                .append(&lease, user(&format!("root after fork {i}")))
                .await
                .expect("append");
            same_as_uncached(&store, &c, child).await;
            same_as_uncached(&store, &c, root).await;
        }
        store
            .compact(&child_lease, Seq(11), summary(11))
            .await
            .expect("compact");
        store
            .append(&child_lease, user("child 6"))
            .await
            .expect("append");
        same_as_uncached(&store, &c, child).await;
        store.reader().forget(root);
        same_as_uncached(&store, &c, child).await;
        same_as_uncached(&store, &c, root).await;
        // A summary the view must be rebuilt for, then rows extending it again.
        store
            .compact(&lease, Seq(12), summary(12))
            .await
            .expect("compact");
        same_as_uncached(&store, &c, root).await;
        store
            .append(&lease, user("root after the third"))
            .await
            .expect("append");
        same_as_uncached(&store, &c, root).await;
        // Past the cap the least recently read are dropped, then read in full again.
        for i in 0..=CACHED_BRANCHES {
            let other = store.fresh_branch(session, "other").await.expect("fresh");
            let other_lease = store.lease(other).await.expect("lease");
            store
                .append(&other_lease, user(&format!("other {i}")))
                .await
                .expect("append");
            same_as_uncached(&store, &c, other).await;
        }
        let (rows, views) = store.reader().cached();
        assert!(
            rows <= CACHED_BRANCHES && views <= CACHED_BRANCHES,
            "{rows} rows, {views} views"
        );
        store
            .append(&lease, user("root after eviction"))
            .await
            .expect("append");
        store
            .append(&child_lease, user("child after eviction"))
            .await
            .expect("append");
        same_as_uncached(&store, &c, root).await;
        same_as_uncached(&store, &c, child).await;
    }

    /// What one pass costs the store as the branch grows: a call and its result
    /// appended, then the view and the rows read, shared, as the kernel reads
    /// them, with a keyed additive counter like the kernel's. Prints the time a
    /// pass per size, split by step, and the ratio to the size before; `copy` is
    /// the kernel's one copy of the messages into its draft, not in the total.
    /// Asserts nothing.
    /// `cargo test -p orrery-ext-session-sqlite --lib pass_cost_scaling -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "a measurement, not a check"]
    async fn pass_cost_scaling() {
        use std::time::{Duration, Instant};
        let ms = |d: Duration, n: u64| d.as_secs_f64() * 1000.0 / n as f64;
        let mut last: Option<f64> = None;
        for n in [200u64, 400, 800, 1600] {
            let dir = tempfile::tempdir().expect("tempdir");
            let store =
                crate::SqliteSessionStore::open(dir.path().join("sessions.db")).expect("open");
            let session = store.create("/ws", "default").await.expect("create");
            let root = store.open(session).await.expect("open").root;
            let lease = store.lease(root).await.expect("lease");
            store
                .append(&lease, user("read the file"))
                .await
                .expect("append");
            let zero = Duration::ZERO;
            let (mut append, mut view, mut turns, mut copy) = (zero, zero, zero, zero);
            for _ in 0..n {
                let at = Instant::now();
                let call = orrery_proto::CallId::new();
                let ask = TurnKind::Assistant {
                    by: orrery_proto::Origin::Main,
                    content: vec![orrery_proto::ContentBlock::ToolUse {
                        call,
                        name: "builtin.read".into(),
                        input: serde_json::json!({ "path": "README.md" }),
                    }],
                    usage: Usage::default(),
                };
                store
                    .append(&lease, NewTurn::new(ask))
                    .await
                    .expect("append");
                let result = TurnKind::ToolResult {
                    call,
                    r#ref: "builtin.read".parse().expect("a tool ref"),
                    outcome: orrery_proto::Outcome::Ok {
                        surface: None,
                        value: Some(serde_json::json!({ "text": "x".repeat(400) })),
                    },
                };
                store
                    .append(&lease, NewTurn::new(result))
                    .await
                    .expect("append");
                append += at.elapsed();
                let at = Instant::now();
                let budget = TokenBudget {
                    max: u64::MAX,
                    reserve: 0,
                };
                let fitted = store
                    .materialise_shared(root, budget, &Kept)
                    .await
                    .expect("view");
                view += at.elapsed();
                let at = Instant::now();
                let rows = store.turns_shared(root).await.expect("rows");
                turns += at.elapsed();
                let at = Instant::now();
                let owned = (*fitted.messages).clone();
                copy += at.elapsed();
                drop((fitted, rows, owned));
            }
            let pass = ms(append + view + turns, n);
            let ratio = last.map_or(String::new(), |l| format!(", x{:.2} the last", pass / l));
            println!(
                "{n} passes: {pass:.3} ms a pass{ratio} (append {:.3}, materialise {:.3}, turns {:.3}; copy {:.3})",
                ms(append, n),
                ms(view, n),
                ms(turns, n),
                ms(copy, n),
            );
            last = Some(pass);
        }
    }
}
