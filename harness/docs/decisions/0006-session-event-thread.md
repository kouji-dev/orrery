# 0006 · A session is an append-only event thread; everything else is a projection; sessions resume, list and search

> **Amended by [decision 0011](0011-agent-tree-bounded-and-resumable.md):** adds run and agent entry kinds (§3 there) and resume of every agent in a run.

**Status.** proposed — the user settled storage, location, command recording and description on 2026-09-24; the rest awaits review
**Date.** 2026-09-24
**Amends.** `plans/02-session-store.md` (the turn table, `events`, `materialise`, `list_sessions`, where the database lives); `plans/08-protocol-transport.md` open question 3 (which `seq` is the cursor, how cold replay works); `plans/17-cli.md` (the command tree's `session` noun, Task 7, Task 8 `replay`); `orrery-agui` drift list (`MESSAGES_SNAPSHOT` no longer unemitted); decision [0004](0004-prompt-dock-and-caret.md) (the dock gains the `/resume` picker, no new node)

> **Amended by decisions [0076](0076-every-message-says-who-produced-it.md) (an origin on every message), [0079](0079-sessions-through-the-host.md) (`ext.message` is built, through `session.append`) and [0080](0080-context-compaction-and-memory-defaults-and-overrides.md) (a `context.edit` entry).**

## Context

A session today is a turn tree in `<workspace>/.orrery/sessions.db` with six
`TurnKind`s (user, assistant, tool result, branch result, summary, recalled)
and a separate `events` table that stores exactly one `turn.settled` per turn.
That shape was right for "survive a crash and replay what the model saw", and
it leaves four gaps a person now hits:

- **A session cannot be continued.** `Harness::build` always calls
  `store.create` (`orrery-harness/src/build.rs:441`); there is no
  `--resume`, no `--continue`, no picker. `query` on the control wire is
  refused by name (`orrery-cli/src/control.rs:251-257`), so no client can ask
  "which sessions are there".
- **Most of what happened is not recorded.** Slash commands, their results,
  settings they changed, consent answers and how a turn ended live only on the
  wire or in the audit file. A resumed session could not show them, and
  `orrery replay` cannot re-draw them.
- **Every pass re-reads the whole history.** `materialise` walks the branch's
  ancestry from the database and re-renders it on every model call
  (`orrery-ext-session-sqlite/src/lib.rs:292`, called from
  `orrery-kernel/src/turn.rs:1205`). Cost grows with the session, per pass.
- **Two numbering spaces.** The `events` table's `seq` counts turns; a frame's
  `seq` counts AG-UI frames at the encoder. A client that falls behind the
  replay ring cannot resume from the store by `since`, because the store does
  not know frame numbers (plan 08 q3 amended to re-encode turn rows instead).

On the wire and in clients, four costs follow from the same shape: a late
client's snapshot is broadcast to every client and pushed into the ring
(`orrery-transport/src/lib.rs:271-280`); a tool's output travels twice
(`orrery-agui/src/encode.rs:106-110`, `content` and `outcome`); a client store
re-serialises a whole surface or UI document to apply one patch
(`orrery-client/src/store.rs:592-602`, `685-712`); a client holds every turn
of the session forever.

How others do it, and what we keep from each:

| | Storage | Tree | Listing | Search | Extension records |
| --- | --- | --- | --- | --- | --- |
| **Pi** | JSONL, one file per session | `id` / `parentId` on every entry | reads every file | none | `custom` (never to model) vs `custom_message` (to model) |
| **Claude Code** | JSONL per session, sub-agents in a `subagents/` folder | `parentUuid` | reads every file; metadata records repeated through the file | none (a 275 MB scan on a heavy machine) | — |
| **Orrery, today** | SQLite per workspace, turn rows + one event per turn | branches + ancestry | one query, but only this workspace | none | — |
| **Orrery, this decision** | SQLite, one user-level database, an append-only entry log | `id` / `parent` on every entry | an index row per session, written in the entry's transaction | FTS5 over entries and titles | `ext.state` (never to model) vs `ext.message` (to model) |

We keep Pi's entry-with-parent tree and its split between extension state and
extension messages, and a JSONL export anyone can read. We avoid both tools'
full scan: listing and search never open a session's entries.

## Decision

1. **A session is an append-only log of domain events.** Each entry has an
   `id`, a `parent` (the entry it follows on its thread), a `branch`, a
   session-wide `seq` (contiguous, one-based) and a `kind`. Branching and
   forking are an entry whose `parent` is not the previous one; no separate
   tree structure is needed to express them. Entries are never edited or
   deleted one at a time; a whole session is deleted, as before (plan 02 q2).
2. **The kinds are domain events, not UI state.** `session.start`,
   `user.input`, `command`, `command.result`, `model.message`, `tool.call`,
   `tool.result`, `consent`, `setting.change`, `turn.end`, `compaction`,
   `recall`, `branch.result`, `ext.state`, `ext.message`, `title`. The enum is
   `#[non_exhaustive]`; the full shape is in
   [`plans/25`](../plans/25-session-thread-resume.md).
   - **Deltas are never stored.** A `model.message` is written once, when the
     message ends — or when it is cancelled, with what was produced and
     `partial: true` (decision [0005](0005-reasoning-folded-and-instant-stop.md)).
     Reasoning is a content block of the message.
   - **Large tool output is a blob.** Above a threshold the entry keeps a
     preview and a content hash; the bytes are stored once, beside the log.
   - **`recall` is resolved content**, exactly as `TurnKind::Recalled` was
     (invariant 7).
3. **Everything else is a projection, updated as the entry is appended:**
   - **Model context** — what the next model call sees, per branch, kept by
     the store and extended by each model-visible entry, reset at a
     `compaction`. A pass no longer re-reads the branch.
   - **Session view** — the turns a client draws, derived from entries on
     demand, a page at a time. `TurnView` and AG-UI are wire shapes only;
     neither is stored.
   - **Index row** — title, description, first prompt, last activity and
     counts per session, plus the full-text index, written **in the same
     transaction** as the entry, so a listing is never stale and never scans.
4. **Slash commands are recorded, with their result.** Every command writes
   `command` and `command.result` (status, output, the config keys it
   changed). Recorded commands are **hidden from the model** unless the
   command opts in; a command may opt out of being recorded at all. A value
   typed into a masked input is never recorded; a setting marked secret is
   recorded by key only.
5. **Sessions live at the user level.** One database under
   `~/.orrery/sessions/`, rows keyed by workspace, replacing
   `<workspace>/.orrery/sessions.db`. The path is a config key
   (`sessions.path`). Existing workspace databases are migrated, keeping every
   session id; the old file is renamed, never deleted.
6. **One writer per session.** A process that appends to a session holds a
   **writer lease** on it (holder, pid, endpoint, heartbeat). Any other
   process reads it or attaches to the holder; none appends. A dead holder's
   lease is taken over, never killed.
7. **The log's `seq` is the one durable cursor.** `session.attach(since)` and
   every resume point name a log `seq`. A frame's own number is process-local
   (the ring and the coalescer's), never persisted, never a resume point. A
   client that is late or behind the ring is sent a snapshot **to itself
   only**: the last N turns as AG-UI `MESSAGES_SNAPSHOT`, the UI document as
   `STATE_SNAPSHOT`, and the live turn so far.
8. **Clients hold a window, not the session.** A client keeps the last N turns
   and asks for older ones as the person scrolls (`history.page`). A tool's
   output crosses the wire once, as a preview; the full output is fetched when
   the person opens it (`tool.output`). UI and surface patches apply in place,
   not by re-serialising the tree.
9. **Resume, continue, list, search are first-class, in both modes:**
   `orrery --resume [<id|prefix>]`, `orrery --continue` (latest in this
   workspace), `orrery run -p "…" --resume <id>` / `--continue`,
   `orrery sessions list [--all] [--json]`, `orrery sessions search <q>`,
   `orrery sessions export <id>` (JSONL), and a `/resume` picker in the dock
   with type-to-search over title, description and content.
10. **A session is described by its first prompt and `/name`.** Optionally, with
    `sessions.describe = true`, a configured model writes a title and a
    one-line description when the session ends (`title`, `source: auto`). A
    title a person set always wins.
11. **The store stays a seam.** `SessionStore` remains an extension singleton
    (decision [0001](0001-harness-creator-target.md)). The trait is written so
    a store without SQL can implement it: listing and search have correct
    default implementations (a scan), which a store overrides when it can do
    better. The conformance suite, not the SQLite backend, is the contract.

## Consequences

- **`orrery-session`** gains `Entry`, `EntryKind`, the projections as pure
  functions, trait v2 and a conformance suite over all of them; `TurnKind`
  survives only inside the v1 → v2 migration. A JSONL reference store lives in
  its tests, proving the seam.
- **`orrery-ext-session-sqlite`** moves to schema v2: `entries`, `blobs`, an
  index on `sessions`, FTS5, writer leases; the `events` table is gone
  (the log *is* the events). `branches.session` gets its index.
- **The kernel** writes entries, not turns, and reads its context from the
  projection.
- **The host** writes `session.start`, commands, settings and titles;
  `Harness::build` can open an existing session; the hub's `threadId` is the
  session id (today the profile, `orrery-cli/src/session.rs:1072`);
  `SessionAudit` re-binds after `/new` (today it binds once,
  `session.rs:794-797`).
- **The transport** keys replay by log `seq`, sends catch-up snapshots to one
  client, and the pipe listener drops replay/live overlap as HTTP already does
  (`listener/http.rs:303-305`).
- **Clients** (ratatui, Ink, json, sdk-ts) bound their memory, page on scroll
  and patch in place; conformance gains fixtures for the snapshot, paging and
  the tool-output preview.
- **The CLI** noun is `sessions` (plural, like `providers`); `session` stays an
  alias. `orrery replay` re-encodes entries, so a replay shows commands,
  consent and cancellations the turn-row replay could not.
- **The audit files** follow the sessions to `~/.orrery/sessions/audit/`, so
  `orrery ledger <session>` works from any directory, like `--resume`.
- **Ruled out:** storing AG-UI frames or deltas; a second per-workspace
  database; a listing that opens entries; two processes appending to one
  session; the model reading other sessions through the store (a tool that
  ever does so is a memory provider, under invariant 7).

### Impact check — invariants (`vision.md` §4)

| # | Invariant | Effect |
| --- | --- | --- |
| 1 | Capability rule | Kept. An extension writes `ext.state` / `ext.message` only through a policy-issued token for that call (a new `session.write` aspect). |
| 2 | Communication rules | Kept. `resume`, `history.page`, `tool.output`, `sessions.list/search` are intents and queries; the kernel still pushes; consent is still audited, and now also recorded in the thread. |
| 3 | Replaceable means declared | Kept. The store is still the declared `session` singleton. |
| 4 | No vendor names in core | Kept. The describe model is a configured instance name. |
| 5 | Dependency direction | Kept. SQL and FTS stay in the extension crate; core holds pure projections. |
| 6 | Every loop terminates | Kept. Describing a session is one bounded call with a timeout and a token cap. |
| 7 | Memory | Kept. `recall` is resolved content. One user-level database is not a memory scope: no tool gives the model another session. |
| 8 | Roles | Untouched. |
| 9 | No rendering backpressure | Strengthened. A late client's snapshot goes to that client only; clients hold a window. |
| 10 | Extension API stable | Kept for manifests (`[provides] session = "sqlite"` still valid, no `orrery-ext` bump). `orrery-session` takes a major bump: its trait changes, and no third-party store exists yet. `Command` gains a defaulted method. |
| 11 | Denial is a value | Kept. `turn.end` carries `done`, `cancelled` or `error` as values. |
| 12 | Chrome is the host's | Kept. The `/resume` picker is host-declared, in the dock. |

Decision [0003](0003-config-is-the-setup.md): kept. Sessions, titles and leases
are runtime state; every setting this adds is a key (`sessions.path`,
`sessions.describe`, `sessions.describeModel`, `sessions.keepTurns`,
`commands."<name>".record`).

### UX check

- **First frame on resume:** the banner, then the last N turns drawn from the
  snapshot, scrolled to the bottom, a divider `── resumed · <title> · 3 days
  ago ──`, the input focused. No spinner under 150 ms; above it, the status
  says `loading session…`.
- **Keys in the picker:** ↑/↓ move, typing filters (search), Tab toggles this
  workspace / all, Enter resumes, Esc closes and nothing changes.
- **Failure says what to do:** an unknown id names `orrery sessions list`; an
  ambiguous prefix lists the candidates; a session held by another process
  names its pid and, when it has one, the endpoint to `orrery attach`.
- **Empty:** `No sessions in <workspace> yet — Tab shows every workspace.`
- **80 / 40 columns:** title, age, turns and a match snippet at 80; title and
  age at 40. No colour: the selected row is marked `›`.
- **No jump:** an older page is prepended with the scroll anchored to the item
  in view; a resumed session never flashes an empty thread.
- **Against the best CLIs:** Claude Code, Codex and Pi have `--resume` /
  `--continue` and a picker; none searches content without a scan. Ours
  searches content and titles through the index, and spans workspaces on Tab.

### DX check

- A store author implements the trait, runs `run_conformance`, and gets
  listing and search for free (as a scan); the JSONL test store is the working
  example.
- A command author sets `record()` — `Hidden` (default), `Context` or `Off` —
  and the same key exists in config. A wrong value fails loudly with the
  valid ones listed.
- An extension author has two obvious names: `ext.state` (yours, never to the
  model) and `ext.message` (to the model).
- `orrery sessions export` gives anyone a readable JSONL of the thread.

### Interactive and non-interactive

- **Interactive:** `orrery --resume`, `--continue`, `/resume`, `/name`, paging
  on scroll, tool output opened on demand — driven through ConPTY.
- **Non-interactive:** `orrery run -p "…" --resume <id> [--json]`,
  `--continue`, `sessions list|search|show|export --json`, and on the wire
  `session.attach(since)`, `history.page`, `sessions.list/search` via `query`.
  `run -p --resume` of a session a live `serve` holds submits through that
  server; one held by an interactive process is refused with the holder named,
  never a hang.

## Open questions

- **Cross-session forks.** `--fork <id>` (a new session whose first entry's
  parent is in another session) is left out; a branch inside the session is
  the fork we have.
- **Should every writer listen?** Only `serve` publishes an endpoint in its
  lease. If the interactive TUI also listened on a local pipe, `run -p
  --resume` could always route through the holder instead of refusing.
- **`!` shell output in context.** Recorded and hidden by default like every
  command; whether `!` should opt into the model's context is the user's call.
- **Profile on resume.** Resume uses the session's recorded profile unless
  `--profile` is given; whether a mismatch should warn or refuse is open.
- **Retention.** Still a policy over `index` and `delete`, not decided here.
- **A persisted context checkpoint.** Resume rebuilds the context from the last
  `compaction`; whether a checkpoint row is worth it depends on the measured
  resume budget.
