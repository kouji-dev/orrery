# 25 · Sessions as an event thread — resume, continue, list, search

> **Partly built by [plan 27](27-runs-agents-extensions.md) step 1 (2026-09-26):** the entry log beside the turn tree (schema v2 `entries`), the writer lease (`writers`), `--continue` / `--resume`, and the entries runs and agents need. The rest of this plan is still to do.

> **Amended by [decision 0011](../decisions/0011-agent-tree-bounded-and-resumable.md):** the log also carries a run's agents, messages, inboxes, locks, holds and claims, and resume continues every unfinished agent of the run, not only the main thread. Built in [`plans/27`](27-runs-agents-extensions.md) step 6, on steps 1–5 of this plan.

**Goal.** A session is an append-only log of domain events in one user-level
SQLite database; the model's context, the thread a client draws and the
session listing are projections kept current on append. A person can
`orrery --resume`, `--continue`, `/resume` with type-to-search, and a script
can do the same with `run -p --resume` and `sessions list|search --json`.
Clients hold a window of the session, not all of it. Decision
[0006](../decisions/0006-session-event-thread.md).

**Crates.** `orrery-proto`, `orrery-session`, `extensions/orrery-ext-session-sqlite`,
`orrery-kernel`, `orrery-harness`, `orrery-cli`, `orrery-transport`,
`orrery-agui`, `orrery-client`, `orrery-config`, `orrery-audit`,
`clients/{ratatui,ink,json,sdk-ts,conformance}`.

**Depends on.** [`02`](02-session-store.md), [`05`](05-kernel-loop.md),
[`08`](08-protocol-transport.md), [`17`](17-cli.md), [`22`](22-declarative-ui-tree.md),
[`23`](23-provider-setup.md) (the dock), decision [0005](../decisions/0005-reasoning-folded-and-instant-stop.md)
(partial messages on cancel).

**Line numbers** below are from this branch on 2026-09-24. Another change is
editing `turn.rs`, `session.rs`, the client store, `orrery-agui`, the broker
and the transport at the same time: grep the named symbol before trusting a
line.

---

## Impact check

Full table in decision 0006 ("Impact check"). In short:

- **Invariants kept:** 1 (extension writes need a `session.write` token),
  2, 3, 4, 5, 6 (describe is bounded), 7 (`recall` is resolved content; no
  tool reads another session), 8, 11, 12.
- **Invariant 9 strengthened:** a late client's snapshot goes to it alone.
- **Invariant 10:** manifests unchanged; `orrery-session` takes a major bump
  (trait v2). No third-party store exists.
- **Decision 0003:** every new setting is a key, reachable from a command:
  `sessions.path`, `sessions.describe`, `sessions.describeModel`,
  `sessions.keepTurns`, `commands."<name>".record`.
- **Amends:** plan 02 (schema, `materialise`, location), plan 08 q3 (cursor,
  cold replay), plan 17 (`sessions` noun, tasks 7 and 8), the `orrery-agui`
  drift list (`MESSAGES_SNAPSHOT`), decision 0004 (the dock hosts the picker).

UX and DX checks: decision 0006. Both modes: every step below lists its
interactive and non-interactive test.

---

## Architecture

### The entry

```rust
// orrery-session/src/entry.rs
pub struct Entry {
    pub id: EntryId,              // ULID, sortable
    pub parent: Option<EntryId>,  // None only for session.start
    pub session: SessionId,
    pub branch: BranchId,
    pub seq: LogSeq,              // session-wide, one-based, contiguous: THE cursor
    pub at: i64,                  // unix ms
    pub kind: EntryKind,
}

pub struct NewEntry { pub parent: Option<EntryId>, pub kind: EntryKind } // id/seq from the lease

#[non_exhaustive]
#[derive(Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum EntryKind {
    #[serde(rename = "session.start")]
    SessionStart { workspace: String, profile: String, harness: Option<String>,
                   model: Option<ModelRef>, version: String, migrated_from: Option<String> },
    #[serde(rename = "user.input")]
    UserInput { input: UserInput },
    #[serde(rename = "command")]
    Command { name: String, args: Option<String>, source: CommandSource /* typed|cli|flow|extension */,
              context: bool /* model sees it */ },
    #[serde(rename = "command.result")]
    CommandResult { command: EntryId, status: CommandStatus /* ok|error|cancelled */,
                    output: Payload, config_changed: Vec<String> /* key paths only */ },
    #[serde(rename = "model.message")]
    ModelMessage { message: MessageId, model: ModelRef, content: Vec<ContentBlock> /* incl. Thinking, ToolUse */,
                   usage: Usage, stop: StopReason, partial: bool /* true when cancelled, 0005 */ },
    #[serde(rename = "tool.call")]
    ToolCall { call: CallId, tool: ToolRef, args: serde_json::Value, decision: DecisionRef },
    #[serde(rename = "tool.result")]
    ToolResult { call: CallId, outcome: Outcome, output: Payload, duration_ms: u64 },
    #[serde(rename = "consent")]
    Consent { prompt: PromptId, call: Option<CallId>, asked: String,
              answer: ConsentAnswerKind, by: Answerer /* person|fallback|rule */ },
    #[serde(rename = "setting.change")]
    SettingChange { key: String, layer: String, value: Option<serde_json::Value> /* None when secret */,
                    secret: bool, via: Option<EntryId> /* the command that did it */ },
    #[serde(rename = "turn.end")]
    TurnEnd { status: TurnStatus /* done | cancelled{reason} | error{code,message} */,
              duration_ms: u64, usage: Usage },
    #[serde(rename = "compaction")]
    Compaction { summary: String, from: LogSeq, upto: LogSeq, usage: Usage },
    #[serde(rename = "recall")]
    Recall { provider: String, entries: Vec<RecalledEntry> },          // invariant 7
    #[serde(rename = "branch.result")]
    BranchResult { child: BranchId, outcome: BranchOutcome },          // parent writes the join (plan 02)
    #[serde(rename = "ext.state")]
    ExtState { ext: String, key: String, value: serde_json::Value },   // never to the model
    #[serde(rename = "ext.message")]
    ExtMessage { ext: String, content: Vec<ContentBlock>, display: bool }, // to the model
    #[serde(rename = "title")]
    Title { title: Option<String>, description: Option<String>, source: TitleSource /* user|auto */ },
}

pub enum Payload {
    Inline { text: String },
    Blob { hash: BlobHash /* blake3 */, bytes: u64, mime: String, preview: String /* ≤ 2 KiB / 40 lines */ },
}
```

- `EntryKind::model_visible()` is the one definition of what reaches the
  model: `user.input`, `model.message`, `tool.result`, `compaction`,
  `recall`, `branch.result`, `ext.message`, and `command` / `command.result`
  only when `context: true`. Everything else is thread-only.
- `StopReason` moves from `orrery-provider/src/event.rs:73` to `orrery-proto`:
  `orrery-session` must not depend on the provider crate.
- Output above **32 KiB** becomes a `Blob`; the constant lives in
  `orrery-session`, beside the preview rule.

### Projections

Pure functions in `orrery-session/src/project/`, so every backend shares them
and they test without a database:

```rust
pub mod project {
    /// Model context for one branch: entries since the last compaction, rendered.
    pub struct ContextState { base: Option<LogSeq>, messages: Vec<Message>, tokens: u64 }
    impl ContextState {
        pub fn rebuild(entries: &[Entry]) -> Self;                   // on open / resume
        pub fn push(&mut self, e: &Entry, counter: &dyn TokenCounter); // on append, O(1) amortised
        pub fn fit(&self, budget: TokenBudget, counter: &dyn TokenCounter) -> Materialised; // plan 02's algebra
    }
    /// The thread a client draws: entries → TurnView items, a page at a time.
    pub fn view(entries: &[Entry]) -> Vec<TurnView>;
    /// The index row an append changes: title, first prompt, counts, last activity.
    pub fn index_delta(row: &IndexRow, e: &Entry) -> IndexRow;
    /// Searchable text of one entry (never thinking, never ext.state, tool output = preview only).
    pub fn search_text(e: &Entry) -> Option<SearchText>;
}
```

`TurnView` moves from `orrery-client` to `orrery-proto` (it becomes a wire
shape for `history.page`), and `project::view` is the only producer of it on
the host side.

### Trait v2

```rust
#[async_trait]
pub trait SessionStore: Send + Sync + 'static {
    // lifecycle
    async fn create(&self, start: SessionStart) -> Result<SessionHandle, SessionError>;
    async fn open(&self, session: SessionId) -> Result<SessionHandle, SessionError>;
    async fn resolve(&self, prefix: &str) -> Result<SessionId, SessionError>; // Ambiguous{candidates} | NoSuchSession
    async fn delete(&self, session: SessionId) -> Result<(), SessionError>;

    // one writer per session (process), one turn per branch (task)
    async fn claim(&self, session: SessionId, holder: Holder) -> Result<WriterLease, SessionError>; // Held{holder}
    async fn lease(&self, w: &WriterLease, branch: BranchId) -> Result<BranchLease, SessionError>;
    async fn append(&self, lease: &BranchLease, entry: NewEntry) -> Result<Appended, SessionError>; // {id, seq}
    async fn branch(&self, from: EntryId, label: &str) -> Result<BranchId, SessionError>;
    async fn close_branch(&self, lease: BranchLease, outcome: BranchOutcome) -> Result<(), SessionError>;
    async fn compact(&self, lease: &BranchLease, upto: LogSeq, summary: String, usage: Usage)
        -> Result<Appended, SessionError>;

    // projections
    async fn context(&self, branch: BranchId, budget: TokenBudget, counter: &dyn TokenCounter)
        -> Result<Materialised, SessionError>;                       // replaces materialise
    async fn entries(&self, session: SessionId, range: SeqRange) -> Result<Vec<Entry>, SessionError>;
    async fn page(&self, session: SessionId, before: Option<LogSeq>, turns: u32)
        -> Result<ViewPage, SessionError>;                           // TurnViews + `older: bool`
    async fn blob(&self, hash: BlobHash) -> Result<Vec<u8>, SessionError>;

    // index — default impls scan; SQLite overrides with the index + FTS
    async fn index(&self, q: IndexQuery) -> Result<IndexPage, SessionError> { scan::index(self, q).await }
    async fn search(&self, q: SearchQuery) -> Result<Vec<SearchHit>, SessionError> { scan::search(self, q).await }
    fn capabilities(&self) -> StoreCaps { StoreCaps { indexed_search: false } }
}
```

- `events_since` and `turns` are removed: `entries(range)` is both.
- The defaults are **correct**, only slow, so they are conformant (plan 02's
  rule was against defaults that refuse). `capabilities()` lets `/resume` say
  `searching (full scan — this store has no index)`.
- `IndexQuery { workspace: Option<String>, limit, after: Option<Cursor> }`,
  `SearchQuery { text, workspace: Option<String>, limit }`,
  `SearchHit { session, seq, kind, snippet, rank }`.

### SQLite schema v2

```sql
-- ~/.orrery/sessions/sessions.db   (sessions.path overrides the directory)
PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;

CREATE TABLE sessions (
    id             TEXT PRIMARY KEY,
    workspace      TEXT NOT NULL,              -- as the person sees it
    workspace_key  TEXT NOT NULL,              -- canonical, '/'-separated, case-folded on Windows
    profile        TEXT NOT NULL,
    harness        TEXT,
    created_at     INTEGER NOT NULL,
    last_seq       INTEGER NOT NULL DEFAULT 0,
    -- the index row (projection), written in the append's transaction
    title          TEXT,
    title_source   TEXT CHECK (title_source IN ('user','auto')),
    description    TEXT,
    first_prompt   TEXT,                       -- first 200 chars of the first user.input
    last_activity  INTEGER NOT NULL,
    turns          INTEGER NOT NULL DEFAULT 0,
    tool_calls     INTEGER NOT NULL DEFAULT 0,
    tokens_in      INTEGER NOT NULL DEFAULT 0,
    tokens_out     INTEGER NOT NULL DEFAULT 0,
    last_status    TEXT                        -- done | cancelled | error, from turn.end
);
CREATE INDEX sessions_ws_activity ON sessions(workspace_key, last_activity DESC);
CREATE INDEX sessions_activity    ON sessions(last_activity DESC);

CREATE TABLE branches (
    id TEXT PRIMARY KEY, session TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    parent_branch TEXT, forked_at TEXT, label TEXT, head TEXT, state TEXT NOT NULL
);
CREATE INDEX branches_session ON branches(session);   -- missing today (read.rs:178)

CREATE TABLE entries (
    session  TEXT    NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    seq      INTEGER NOT NULL,
    id       TEXT    NOT NULL UNIQUE,
    parent   TEXT,
    branch   TEXT    NOT NULL,
    kind     TEXT    NOT NULL,                 -- 'model.message', …
    visible  INTEGER NOT NULL,                 -- EntryKind::model_visible()
    payload  BLOB    NOT NULL,                 -- serde_json of the kind
    at       INTEGER NOT NULL,
    PRIMARY KEY (session, seq)
);                                             -- rowid table: payloads are KBs, too big for WITHOUT ROWID
CREATE INDEX entries_branch ON entries(branch, seq);
CREATE INDEX entries_turns  ON entries(session, seq) WHERE kind IN ('user.input','turn.end');

CREATE TABLE blobs (
    hash TEXT PRIMARY KEY, bytes INTEGER NOT NULL, mime TEXT NOT NULL, data BLOB NOT NULL
);
CREATE TABLE blob_refs (
    session TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    hash TEXT NOT NULL, PRIMARY KEY (session, hash)
) WITHOUT ROWID;                               -- delete drops unreferenced blobs in the same txn

CREATE VIRTUAL TABLE search USING fts5(
    title, body,                               -- title column only on the per-session row
    session UNINDEXED, seq UNINDEXED, kind UNINDEXED,
    tokenize = 'unicode61 remove_diacritics 2'
);                                             -- rank: bm25(search, 4.0, 1.0)

CREATE TABLE writers (
    session TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    pid INTEGER NOT NULL, host TEXT NOT NULL, kind TEXT NOT NULL,   -- interactive | serve | run
    endpoint TEXT, started_at INTEGER NOT NULL, heartbeat_at INTEGER NOT NULL
);

CREATE TABLE compactions (branch TEXT NOT NULL, upto INTEGER NOT NULL, entry TEXT NOT NULL,
                          PRIMARY KEY (branch, upto));
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);     -- schema_version = 2
```

One append = one transaction: `INSERT entries` → (`blobs` + `blob_refs`) →
`UPDATE sessions` (the index delta) → `INSERT search` (when `search_text` is
`Some`; a `title` entry replaces the session's title row) → `UPDATE branches
SET head`. The writer actor keeps each open branch's `ContextState` in memory
and pushes to it after commit.

### Wire

| Message | Direction | Shape |
| --- | --- | --- |
| `session.attach` | client → host (control) | `{ session, since: Option<LogSeq> }` → `{ last: LogSeq, mode: "replay" \| "snapshot" }` |
| catch-up snapshot | host → **that client only** | `MESSAGES_SNAPSHOT` (last `keepTurns` turns) + `STATE_SNAPSHOT` (`/ui`) + the hub's frames since the last committed entry (the live, unstored message) + `CUSTOM orrery.history.window { first: LogSeq, older: bool }` |
| `history.page` | client → host (`query`) | `{ session, before: LogSeq, turns }` → `{ messages: [...], views: [TurnView], first: LogSeq, older: bool }` |
| `tool.output` | client → host (`query`) | `{ call }` → `{ text, bytes, mime }` (from the blob) |
| `sessions.list` | client → host (`query`) | `IndexQuery` → `IndexPage` |
| `sessions.search` | client → host (`query`) | `SearchQuery` → `[SearchHit]` |
| `session.resume` | client → host (intent) | `{ session }`; the host switches, then sends a snapshot to every client of this host |
| frame header | host → client | `{ seq: FrameSeq /* process-local */, log: LogSeq /* last committed entry */, … }` |
| `TOOL_CALL_RESULT` | host → client | `content` = preview; `outcome` = status + `{ ref, bytes, truncated }`, never the body again |

`query` (`orrery-cli/src/control.rs:251-257`) gets its handler here.
`MESSAGES_SNAPSHOT` leaves `KNOWN_UNEMITTED` in `orrery-agui/src/drift.rs:88`:
a stock AG-UI client gets the history in its own vocabulary.

### Config keys

```toml
[sessions]
path          = "~/.orrery/sessions"   # the directory holding sessions.db
keepTurns     = 200                    # turns a client holds before paging
describe      = false                  # describe a session when it ends
describeModel = "local/qwen3:4b"       # instance/model; default: the session's model

[commands."/shell"]
record = "hidden"                      # off | hidden | context; default from the command
```

Both routes (decision 0003): each key is written by hand **and** set by a
command. `/sessions` opens a page in the dock — describe on/off, the describe
model (the `/model` list), `keepTurns`, the path, and per-command recording —
and saves only these keys. The CLI mirror is `orrery sessions config [<key>
[<value>]]`. A test per key checks the file alone reproduces what the page
did.

---

## Steps

Order matters: each step lands green before the next. Unit tests name the
crate; "ConPTY" means the real `orrery` binary driven through `tui_drive.py`;
"`-p`" means `orrery run -p` with and without `--json`; "wire" means `serve` +
`attach` / the json client. Fixture provider only — no paid API.

### 0 · Docs (this change)

- `decisions/0006-session-event-thread.md`, this plan.
- `vision.md` §5 row and `docs/README.md` rows: held by another change; the
  exact rows are in the hand-off note of this change.
- Amendment notes (one line each, linking 0006) in plan 02 (Architecture,
  SQLite backend), plan 08 (open question 3), plan 17 (command tree, tasks 7
  and 8), `orrery-agui/src/drift.rs` comment when step 6 lands.

### 1 · The entry model and projections (`orrery-session`, `orrery-proto`)

Files: `orrery-session/src/{entry,project/{context,view,index,search},scan,trait,conformance}.rs`;
`orrery-proto/src/{ids,stop,turn_view}.rs`.

- **Failing tests first** (`cargo test -p orrery-session`):
  - `entry::every_kind_round_trips` — serde for each `EntryKind`, wire names
    are the dotted ones.
  - `entry::model_visible_is_the_documented_set` — a table over every kind.
  - `project::context_push_equals_rebuild` — for a generated 1 000-entry
    log, pushing one at a time equals `rebuild` at every step (property test).
  - `project::compaction_resets_the_base` and
    `project::context_never_contains_ext_state_or_hidden_commands`.
  - `project::partial_message_is_in_context` (0005: what was said stays).
  - `project::view_groups_by_turn` — `user.input … turn.end` is one
    `TurnView`; commands between turns are their own thread items.
  - `project::search_text_skips_thinking_and_blobs`.
  - `conformance::*` — plan 02's suite ported to entries, plus
    `index_is_newest_first_per_workspace`, `search_finds_a_word_in_a_tool_result_preview`,
    `second_writer_is_refused`, `page_walks_back_to_the_start`,
    `blob_is_stored_once_and_dropped_with_its_session`,
    `delete_leaves_the_neighbour` (kept from plan 02).
- A **JSONL store** in `orrery-session/tests/jsonl_store.rs` (one file per
  session, no index, default `index`/`search`) runs the whole conformance
  suite. It is the DX example and the proof the seam holds.
- Move `StopReason` to `orrery-proto`; `TurnView` to `orrery-proto`.

### 2 · SQLite v2 (`orrery-ext-session-sqlite`)

Files: `src/{schema,writer,read,convert,lib}.rs`, new `src/{search,blobs,writers}.rs`.
Hotspots: `lib.rs:286-294` (`materialise` → `context` from the actor's
`ContextState`), `read.rs:175-180` (listing → `sessions` index row),
`writer.rs:300-369` (`insert_turn`/`insert_event` → one `append` txn),
`schema.rs` (DDL above, `SCHEMA_VERSION = 2`).

- **Failing tests first** (`cargo test -p orrery-ext-session-sqlite`):
  - `conformance::sqlite_passes` — step 1's suite.
  - `sqlite::index_row_is_in_the_append_txn` — kill between statements is
    impossible to observe: a failed FTS insert rolls back the entry.
  - `sqlite::branches_session_is_indexed` — `EXPLAIN QUERY PLAN` uses it.
  - `crash::loses_at_most_the_in_flight_message` — plan 02's killed child,
    now appending entries.
  - `sqlite::search_ranks_title_above_body`.
- **Perf** (`tests/perf.rs`, `#[ignore]`, run with
  `cargo test -p orrery-ext-session-sqlite --release --test perf -- --ignored`):
  a seeded generator builds the corpora below; each budget is asserted.

### 3 · Location and migration (`orrery-harness`, `orrery-cli`, `orrery-config`, `orrery-audit`)

Hotspots: `orrery-cli/src/cmd/session.rs:45-66` (`state_dir`, `store`),
`orrery-cli/src/cmd/mod.rs:188-191`, `orrery-harness/src/features.rs:440-461`
(`named_store`, `open_store`), `orrery-ext-session-sqlite/src/lib.rs:396`
(`sessions.db` path), `orrery-cli/src/session.rs:786-800` (audit dir).

- The store opens `sessions.path` (default `~/.orrery/sessions/`);
  `--state-dir` still wins, for tests. Audit files move to
  `<sessions.path>/audit/<session>.jsonl`.
- **Migration**, `orrery-ext-session-sqlite/src/migrate.rs`:
  - v1 rows → entries: `User` → `user.input`; `Assistant` → `model.message`
    plus one `tool.call` per `ToolUse` block (`decision: migrated`);
    `ToolResult` → `tool.result`; `Summary` → `compaction`; `Recalled` →
    `recall`; `BranchResult` → `branch.result`; a `turn.end{done}` after each
    assistant turn with no pending call; `session.start{migrated_from}` first.
  - Same session ids; `workspace_key` from the v1 `workspace` column.
  - **When:** lazily, the first time any `orrery` command resolves a workspace
    whose `.orrery/sessions.db` exists without `meta.migrated_to`; and
    explicitly with `orrery sessions migrate [<dir>…] [--dry-run]`.
  - **Safety:** one transaction per source session; on success the source is
    renamed `.orrery/sessions.v1.db` and a `meta.migrated_to` row is written
    first, so a crash mid-way re-runs idempotently (existing ids are skipped).
    Never deleted. Audit files are moved, not copied.
- **Tests:**
  - `migrate::v1_fixture_round_trips` — a committed v1 database
    (`tests/fixtures/v1.db`, from today's binary) migrates; `context` equals
    v1 `materialise` for every branch.
  - `migrate::is_idempotent_after_a_crash` — kill mid-migration, re-run.
  - `migrate::dry_run_writes_nothing`.
  - CLI: `session::old_workspace_db_is_migrated_on_first_list` (sandboxed
    home) and `sessions migrate --json` reports counts.
  - `-p`: `run -p` in a workspace with a v1 db continues with `--continue`.

### 4 · Writer lease (`orrery-ext-session-sqlite`, `orrery-cli`)

- `claim` inserts into `writers` or takes over a row whose `pid` is not alive
  on this host or whose `heartbeat_at` is older than 30 s. Heartbeat every
  10 s from the writer actor. Released on drop and on clean exit. **Never
  kills a holder.**
- `serve` records its endpoint; interactive and `run` record none.
- **Tests:**
  - `writers::second_claim_is_refused_with_the_holder`.
  - `writers::dead_holder_is_taken_over` — a child process claims and is
    terminated by its own PID handle.
  - CLI, two real processes: `serve --resume <id>` holds; `run -p "hi"
    --resume <id>` routes through its endpoint and the turn lands in the
    same session (`serve::run_resume_routes_through_the_holder`); with an
    interactive holder, `run -p --resume` exits 6 naming the pid
    (`session::busy_session_is_refused_by_name`).

### 5 · The kernel and host write entries

Hotspots: `orrery-kernel/src/turn.rs:694`, `938`, `1646`, `1666` (the four
`append` sites), `turn.rs:1195-1215` (the context read per pass),
`orrery-harness/src/build.rs:432-443` (always `create`),
`orrery-harness/src/steps.rs:199`, `orrery-cli/src/session.rs:828-880`
(`Recording`), `session.rs:794-797` (`SessionAudit::bind` once),
`session.rs:1072` (`Hub::new(&setup.profile)`),
`orrery-cli/src/flows/commands.rs:26-48` (`Command`).

- **Kernel:** `model.message` at message end, or on cancel with
  `partial: true`; `tool.call` after the policy decision, `tool.result`
  (blob above 32 KiB), `consent`, `turn.end{status, duration}`, `recall`,
  `compaction`, `branch.result`. The pass calls `store.context(..)`; nothing
  re-reads ancestry.
- **Harness:** `HarnessConfig.session: SessionChoice::{New, Resume(SessionId), Continue}`;
  `Resume` opens, claims, rebuilds `ContextState`, writes `setting.change` if
  the model differs from the last recorded one.
- **Host:** `session.start`; `Command::record() -> Record { Hidden | Context | Off }`
  (default `Hidden`; `commands."<name>".record` overrides); the host writes
  `command` before `run` and `command.result` after, with the config keys the
  flow saved (as the `orrery-config/src/edit.rs` setters report them) and never a masked value;
  `/name <title>` writes `title{user}`; `/new` claims a new session,
  `SessionAudit::rebind`s, and the hub's `threadId` is the session id.
- **Extensions:** `ext.state` / `ext.message` through the broker under a
  `session.write` aspect (plan 07); denied by default for third-party
  extensions, as a value.
- **Tests:**
  - `cargo test -p orrery-kernel --test cancel` — a cancelled turn leaves
    `model.message{partial}` then `turn.end{cancelled}`.
  - `orrery-kernel` `context_is_not_reread_per_pass` — a counting store sees
    zero `entries` reads after the first pass.
  - `orrery-cli` `commands::every_command_is_recorded_hidden_by_default`,
    `commands::record_off_writes_nothing`,
    `commands::a_secret_answer_is_never_in_the_log` (grep the db bytes),
    `commands::config_record_key_overrides_the_command`.
  - ConPTY: `/model x` then quit; `sessions show --json` has `command` and
    `command.result` with `config_changed = ["providers.default"]`.
  - `-p`: `run -p "hi" --json` then `sessions show <id> --json` lists
    `session.start, user.input, model.message, turn.end`.

### 6 · The wire (`orrery-transport`, `orrery-agui`, `orrery-cli`)

Hotspots: `orrery-transport/src/lib.rs:266-280` (`resync_ui` broadcasts and
pushes into the ring), `lib.rs:385` (`attach`), `listener/pipe.rs:125-145`
(no replay/live dedupe), `listener/http.rs:296-305` (has it),
`orrery-agui/src/encode.rs:100-112` (tool output twice),
`orrery-agui/src/drift.rs:88`, `orrery-cli/src/control.rs:251-257` (`query`).

- Frames carry `log`; the ring is keyed by it. `attach(since)`: ring hit →
  replay; miss → catch-up snapshot **to that client**, never `fan_out`, never
  into the ring.
- The pipe listener drops frames with `seq <= last replayed`, as HTTP does.
- `TOOL_CALL_RESULT` carries the preview once; `tool.output` fetches the rest.
- `query` handles `history.page`, `tool.output`, `sessions.list`,
  `sessions.search`; `session.resume` is an intent.
- **Tests:**
  - `orrery-transport`: `attach::late_client_snapshot_is_private` (the other
    client receives nothing), `attach::snapshot_is_not_in_the_ring`,
    `pipe::replay_and_live_do_not_overlap`, `attach::since_older_than_ring_uses_the_log`.
  - `orrery-agui`: `agui::tool_output_is_on_the_wire_once`,
    `agui::messages_snapshot_encodes_turns`.
  - Conformance fixtures (Rust **and** sdk-ts, same files):
    `resume-snapshot.jsonl`, `history-page.jsonl`, `tool-output-preview.jsonl`,
    `late-client-private-snapshot.jsonl`.
  - Wire: `serve::attach_after_ring_eviction_resumes_from_the_log` — 5 000
    entries through a fixture, a client attaches with `since` = 10.

### 7 · Clients hold a window (`orrery-client`, `clients/{ratatui,ink,sdk-ts,json}`)

Hotspots: `orrery-client/src/store.rs:585-605` (UI patch by re-serialising
the document), `store.rs:680-715` (surface patch likewise), the ratatui
thread (`clients/ratatui/src/app/fullscreen.rs`), `sdk-ts/src/store.ts`.

- The store keeps at most `keepTurns` turns (the `thread` node's `keep` prop,
  host-declared from the key); on scroll past the first it sends
  `history.page` and prepends, anchoring scroll to the item in view.
- Patches apply in place: the UI document is held as `serde_json::Value` and
  patched by pointer; typed node views are decoded per node and cached,
  invalidated by path prefix. Surfaces likewise. No whole-tree round trip.
- A tool result shows its preview; opening it (Enter / click on the fold)
  fetches `tool.output` once and caches it for the window's life.
- json client: unchanged pass-through, plus `--history all` to page the whole
  session on attach for scripts.
- **Tests:**
  - `orrery-client` `store::patch_does_not_reserialise` (a counting
    serializer stays at zero), `store::window_is_bounded`,
    `store::page_prepends_and_keeps_the_anchor`.
  - `sdk-ts` (`pnpm -C harness/clients/sdk-ts exec vitest run src/store`):
    the same three.
  - ConPTY: resume a 5 000-entry fixture session, PgUp to the top, PgDn back;
    no blank frame, no jump (snapshot diff), RSS under budget.

### 8 · CLI and the picker (`orrery-cli`)

Hotspots: `orrery-cli/src/args.rs:88-130` (`Command`, `Session`),
`cmd/session.rs`, `cmd/run.rs`, `cmd/serve.rs`, `cmd/interactive.rs`,
`flows/commands.rs:68-78` (`builtin`).

- Global `--resume [<id|prefix>]` (`-r`) and `--continue` (`-c`); on `run` and
  `serve` too. Bare `--resume` in a tty opens the picker; in `run -p` it is
  usage (exit 2) naming `orrery sessions list`.
- `orrery sessions list [--all] [--limit N] [--json]`,
  `search <q> [--all] [--json]`, `show <id>`, `rm <id> --yes`,
  `name <id> <title>`, `describe <id>`, `export <id> [-o file] [--blobs inline|omit]`,
  `import <file>`, `migrate`, `config [<key> [<value>]]`. `session` stays an alias.
- `/sessions` settings page (see Config keys); `sessions::config_page_saves_only_keys`
  and `sessions::hand_written_keys_match_the_page`.
- `/resume` (picker in the dock, decision 0004) and `/name <title>` in the
  command registry; `/resume <prefix>` skips the picker.
- Export format: line 1 `{"orrery":"session","v":2,…index row}`, then one
  entry per line as stored; `import` of an export re-exports byte-identical.
- **Tests:**
  - `cli::resume_prefix_ambiguous_lists_candidates` (exit 2),
    `cli::resume_unknown_names_the_list_command`.
  - `sessions::list_is_scoped_to_the_workspace_and_all_widens`,
    `sessions::search_finds_content`, `sessions::export_import_round_trips`,
    `json::sessions_list_stdout_is_jsonl`.
  - `-p`: `run -p "one"` then `run -p "two" --continue --json` — the second
    request the fixture provider captures contains the first turn.
  - ConPTY: `orrery --continue` shows the last turns and the resumed divider;
    `/resume`, type a word, Enter switches session; Tab widens; Esc restores;
    at 80 and 40 columns; with `NO_COLOR`.

### 9 · Description (`orrery-cli`, `orrery-harness`)

- On session end (`/new`, `/quit`, Ctrl+D, end of `run -p`, `serve` stop) with
  `sessions.describe = true`: one call to `describeModel` with the first
  prompt, the title if any and the last turns' text, capped at 2 000 input
  and 80 output tokens, 10 s timeout; writes `title{auto}` with a title
  (≤ 60 chars) and a one-line description. Esc / Ctrl+D during it skips it.
  A failure is one stderr line, never a non-zero exit.
- `orrery sessions describe <id>` does the same later (the other route).
- **Tests:** fixture provider scripted to return a title:
  `describe::writes_title_auto`, `describe::user_title_wins`,
  `describe::off_by_default_makes_no_call`, `describe::timeout_does_not_block_exit`;
  ConPTY quit with the key on; `-p` with the key on.

### 10 · Replay reads entries (plan 17 task 8)

Hotspot: `orrery-cli/src/cmd/replay.rs`.

- `orrery replay <id>` re-encodes entries through the `Publisher`, now
  including commands, consent and cancellations.
- **Tests:** `replay::renders_a_past_session` (kept, now over entries),
  `replay::shows_commands_and_cancel`.

### 11 · Verify in the real thing

- Build once, `rtk cargo test -p <crate>` per step touched (never the
  workspace), perf suite in release, ConPTY runs at 80/40 columns, a `serve`
  + two attaches with one late client. Update plan 02/08/17 notes and this
  plan's State.

---

## Performance budgets

Release build, warm cache, the developer's SSD; asserted by `tests/perf.rs`.

| What | Corpus | Budget |
| --- | --- | --- |
| `sessions list` (this workspace, first 50) | 10 000 sessions, 50 workspaces | < 20 ms |
| `sessions list --all --json` (all rows) | 10 000 sessions | < 50 ms |
| `sessions search <word>` top 20 with snippets | 10 000 sessions, 2 M entries | < 100 ms |
| resume: claim + rebuild context + first page | one session, 5 000 entries, one compaction | < 200 ms |
| append (entry + index + FTS, one txn) | any | p99 < 5 ms |
| `context()` per pass after the first | 5 000-entry branch | < 1 ms, zero reads |
| `history.page` (50 turns) | 5 000 entries | < 30 ms |
| client store memory | 5 000-entry session, `keepTurns = 200` | < 30 MB RSS growth, flat when paging back and forth |
| database size | 2 M entries, previews only | ≤ 1.5 × the JSONL export |

---

## Done when

- Every step's tests are green, per crate; the perf suite meets the table.
- `orrery --continue`, `/resume`, `run -p --resume --json` and
  `sessions list|search --json` work against a migrated real workspace.
- A 5 000-entry session resumes without a visible wait and scrolls to its
  first turn without a jump.
- A late `attach` changes nothing on another client's screen.
- The JSONL test store passes the same conformance suite as SQLite.

## Open questions

Those in decision 0006, plus:

1. **Blob storage.** In-database (`blobs` table) keeps one file and one
   transaction; a content-addressed directory keeps the database small. This
   plan picks the table; revisit if a session store passes a few GB.
2. **FTS for other scripts.** `unicode61` does not segment CJK; a trigram
   tokenizer doubles the index. Decide when someone needs it.
3. **Heartbeat cost on battery.** A 10 s heartbeat write per open session;
   acceptable, measured in step 4.

## State

**Not started.** Docs only (step 0) on 2026-09-24.
