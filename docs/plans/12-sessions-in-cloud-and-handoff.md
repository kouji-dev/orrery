# 12 · Sessions kept in Cloud, moved between machines, answered by their asker, run with a profile

Decisions [0013](../decisions/0013-cloud-keeps-every-session.md),
[0014](../decisions/0014-a-session-moves-between-machines.md),
[0016](../decisions/0016-the-requester-answers.md), [0017](../decisions/0017-profiles-sync.md);
harness [0058](../../harness/docs/decisions/0058-requests-carry-who-sent-them.md),
[0059](../../harness/docs/decisions/0059-cloud-is-a-cli-feature.md),
[0060](../../harness/docs/decisions/0060-profiles-carry-env.md). Settled with the owner on 2026-10-17.

## Target

- Standalone `orrery` is unchanged.
- A joined machine's sessions are kept in Cloud in full. They can be read from any screen while the
  machine is off, and moved to another of the account's machines (or back) with their uncommitted
  work.
- A question opened on one screen is answered there. Consent is answered only by a client holding
  the grant.
- A session runs a named profile, synced like the rest of the configuration.

## Today

- History lives only in the node's `<workspace>/.orrery/sessions.db`
  (`orrery-ext-session-sqlite`). Cloud keeps a summary in `machine_sessions` and a log tail in
  `session_logs`.
- The writer lease is a local pid with a heartbeat (`writer.rs`), and `record()` never checks it.
- The cursor is a frame `seq` from the node's `SeqAuthority`, which is process-local.
- `consent.answer` and flow `intent` carry no sender (`orrery-cli/src/control.rs`, `flows.rs`).
- Config sync carries `providers`, `extensions`, `agents` and `permissions` only.
- `[profile.<name>]` has no `env`. There is no `default` profile.

## Work (MVP: steps 1–3, on the VPS tier)

1. **Identity (harness 0058).**
   - [x] Add `ConnId` at admission and pass a `Sender` to `Control::control`
     (`ControlHandler::control_from` / `detached`; `HelloAck.conn`; HTTP `x-orrery-conn`).
   - [x] Refuse `consent.answer` without the `consent` element and grant (`consent_not_granted`).
   - [x] Put a `requester` prop on flow surfaces, and refuse other senders in `Flows::intent`
     (`not_requester`). A requester detaching cancels its flow.
   - [x] The relay stamps `user` and `account` on the forwarded `Hello`. The container bridge
     forwards the sender. (`/relay/verify` returns `user_id` for a person's token — the account id
     while an account is one person, `vision.md` §6.5 — so both arrive. The bridge's `from` is
     taken only on the connection whose `Hello.bridge` carries the secret the node started the
     container's `serve` with (`ORRERY_BRIDGE_SECRET`). A `serve` started with that secret lets in
     no other connection at all, whoever reaches its port: `/ws` without it is refused, HTTP is
     refused (`Sessions::bridge_only`; `orrery-transport --test node
     a_containers_serve_admits_only_its_nodes_bridge`).
     A prompt queued while the container comes up keeps its sender.)
   - [x] Clients draw the read-only "\<client\> is choosing…" state, with a conformance fixture
     (`question-foreign-requester`): `@getorrery/chat`, the ADE, ratatui, Ink. Mockups not yet
     updated (H1-Content-20/21/22, H2-Context-20-models, CloudApp-00, App-00-Agent-mode).
   - [x] Tests: two clients on a node's pipe (`tests/node.rs`), consent over HTTP
     (`tests/consent_serve.rs`), the TUI through ConPTY (by hand, two `orrery attach`), and the
     fixture provider. A container session's bridge: a real `serve` started with the bridge
     secret refuses a forwarded sender without the grant and takes one with it
     (`consent_serve.rs through_the_bridge_the_forwarded_sender_is_who_answers_consent`); the
     node's own forwarding inside Docker is not covered (needs Docker).
2. **Sessions in Cloud (0013, harness 0059).**
   - [x] Add the `cloud` feature on `orrery-cli`, and an error naming the feature in a build without
     it. (On by default, `default = ["cloud"]`; `--no-default-features` is the standalone build and
     compiles. `cmd/cloud.rs`, `cloud_sync.rs` and `kept.rs` are behind it, and so is the relay
     link in `node run`; `node join`, `login`, `logout`, `machines`, `sessions` and `attach
     <m>/<s>` without it say "this build has no `cloud` feature; install the release build" and
     exit 2. `orrery-relay` stays linked for its heartbeat types.)
   - [x] Cloud: tables for sessions, the lease (`epoch`, CAS, server clock), received entries
     (`session, epoch, seq`, hash) and blobs. A per-account session key. (`cloud/server`
     migration `0013_sessions_sync`, `routes/sessions.rs`; the session key is wrapped by the master
     key under its own scope and re-wrapped by `rotate-key`.)
   - [x] Node: an outbox replicating `turns`, `entries`, `events` and blobs in order, which survives
     a restart and resends from the `409 expected=N`. (`orrery-ext-session-sqlite::outbox`, in the
     session's own `sessions.db`; `orrery-node/src/sync.rs` (the protocol) and `orrery-cli/src/cmd/cloud_sync.rs` (which sessions, and the loop). A container session's
     `serve` keeps its store in the session's own mount, `<node dir>/container-state/<id>` at
     `/orrery-state` (`RunnerConfig::session_state`), which the node replicates like a host
     session's; a container made before that mount keeps it inside and is not replicated. A pod's
     store is on its volume: while its `serve` is up the node drives its outbox over the bridge
     (`bridge.outbox`, harness decision 0064), so it replicates turn by turn too. The
     heartbeat reports each session's backlog as `unsynced`. Blobs: the route is there, but the
     local store keeps none of its own; a row too big for a push is sent as one (below). Session pushes take up to 32 MiB
     (`CLOUD_MAX_SESSION_BODY`), so a turn with the most attachments a message may carry
     (10 MiB, about 13.4 MiB as base64) passes. A single row over 24 MiB (a huge tool output)
     goes whole as a blob first (`PUT /node/sessions/:id/blobs/:hash`, up to 256 MiB,
     `CLOUD_MAX_BUNDLE_BODY`), and its entry goes with its longest strings replaced by a note of
     their size and names the blob (`whole_blob`), so it never holds back the rows after it. A
     person's read gets the short row; a node's read (taking the session over) gets the whole one
     back (`outbox::fit`, `MAX_ROW_BYTES`, `routes::sessions::whole_rows`; tests
     `cloud_sync a_row_too_big_for_a_push_goes_whole_as_a_blob_its_entry_names`,
     `sessions_sync a_row_too_big_for_a_push_comes_back_whole_to_the_node`). Before that, the known secret patterns (provider and
     GitHub keys, AWS access keys, Slack tokens, private keys) are replaced in every row, as
     decision 0013 asks of a first version (`outbox::redact`). A machine that loses power can
     forget rows Cloud already has (`synchronous=NORMAL`) and number new ones the same: Cloud
     answers `hash_mismatch`, and the node keeps its rows as its fork, as after a lost lease,
     never merged and never lost (`cloud_sync::tests
     rows_renumbered_after_a_power_loss_are_kept_as_a_fork`). `FULL` on the outbox, which would
     prevent it, locked the store out on Windows.)
   - [x] Node: a Cloud lease client. A lost lease writes to a fork branch, and Cloud keeps that
     branch. (The fork is recorded in the outbox, from the first unconfirmed row on, not as a row
     in `branches`: a branch with no turns would be read back by resume and listing as a real one.
     Once forked, a session stays forked on that node; taking the log back is a handoff.)
   - [x] Clients: the cursor `(epoch, entry_seq, frame_seq)`, and reading from Cloud when the
     machine is offline (Cloud web, the ADE, `orrery attach`). (`@getorrery/client` `kept.ts`:
     `resumeFrom`, `readKept` — pages after `<epoch>,<seq>`, each `(epoch, seq)` once — and
     `keptTranscript`; `@getorrery/chat` `orrery-kept-session` draws the log with the chat's own
     items, read-only. Cloud web and the ADE read an offline machine's session from Cloud (the ADE
     through `cloud_session_log`); `orrery attach <m>/<s>` does too (`cmd/kept.rs`: the TUI with
     the input off, or `--json` frames led by `orrery.kept`). As built, an epoch change on a live
     session drops the partial frames and re-attaches from the start, and the node's own replay
     is the history: it holds the whole log after a restart or a handoff. Cloud's log is read
     while the node is unreachable. Merging the two at entry level needs live frames tagged with
     their entry `seq`, which they are not.)
   - [x] Cloud web: the "Node offline since … · Move to cloud" state and the "n not synced" state.
     (`unsynced` from the heartbeat, migration `0015_session_unsynced`; `offline_since` on
     `/sessions/kept`. "Move to cloud" names `session.handoff` and says it is not there yet until
     step 3 lands. Mockups: CloudApp-00, PhoneApp-00, App-00-Agent-mode.)
   - [x] Deletion and retention (`[cloud.retention] days`). The privacy page states server-side
     encryption. (`DELETE /sessions/:id` + tombstone; account closure deletes the session key;
     an hourly sweep reads `cloud.retention.days` from the account's user layer. Config sync
     admits `cloud.retention.days` and no other `cloud.*` key: user layer only, whole days 1 to
     3650, delivered to nodes and offered from a hand edit (`routes/config.rs`, `SYNCED_SECTIONS`).
     TODO: Cloud web has no sessions settings section to draw a field in; `PUT /config` sets it.)
   - [x] Tests: kill node A and read from B and from the web; split-brain produces a fork branch;
     the outbox survives a restart. (The real binary: `orrery-cli --test cloud
     a_dead_nodes_session_is_read_from_cloud_by_attach` — a joined `node run` replicates a turn,
     is killed, and the transcript is read with the client token and by `attach <m>/<s> --json`;
     ConPTY: `tests/conpty/kept_attach.py`, 80 and 40 columns. Web: `e2e/kept-session.spec.ts`;
     ADE: `harness-chat/kept-session.spec.ts`.) *At the API level: `orrery-cloud --test sessions_sync` (7: CAS,
     stale epoch, gap, replay, fork, the dead node read by web and client token, isolation, blobs,
     deletion, retention, closure); `orrery-ext-session-sqlite --test outbox`; `orrery-cli`
     `cloud_sync` unit tests against a mock control plane (resend from `expected`, restart, fork).
     TODO: the real binary through `tests/cloud.rs`, and B reading through `orrery attach`.*
3. **Handoff (0014).**
   - [x] Cloud: the handoff state machine on a durable job table, with rollback on timeout.
     (`cloud/server` migration `0014_handoffs`, `routes/handoffs.rs`; `expire` runs in every
     handoff route and a 15 s loop; the lease route answers a source `handing_off` / `handed_off`
     instead of `stale_epoch`, so a move is never taken for a fork.)
   - [x] Node: build the bundle (temporary index, `base..snapshot`), refusals (secrets, 100 MB,
     submodule, LFS), the untracked-file consent, encrypted upload, and claim.
     (`orrery-cli/src/cmd/handoff.rs`, behind `cloud`; the system `git`, as the node's worktrees
     already use: gitoxide writes no bundle. The target rebuilds the store from Cloud's log with
     `Outbox::import`, every row confirmed under `epoch + 1`, and writes the audited `handoff`
     entry. The source's worktree is kept, detached, for the move back.)
   - [x] The `session.handoff` request, `moved { machine, epoch }`, and clients re-attaching.
     (`moved` is the AG-UI `CUSTOM` event `orrery.moved`, so every transport carries it unchanged.
     Re-attach: `orrery attach` (the TUI follows through the relay), `@getorrery/chat`'s
     `sessionConnection(…, follow)`, the ADE (a relay ticket for the new machine), Cloud web (the
     page follows the lease). The move needs the `handoff` client grant, held by every declared
     client unless a managed layer refuses it.)
   - [x] `/handoff` in the TUI, `orrery handoff <session> --to <machine> [--json]`, and "Move to…"
     in the ADE and Cloud web. Mockups updated in the same change. (`flows/handoff.rs`; the ADE's
     Agent mode toolbar, `orrery-chat`'s header `moveTargets`, the web page; mockups
     `CloudApp-00-Prototype` (so `CloudApp-03-Session`), `PhoneApp-00-Prototype`,
     `App-00-Agent-mode-prototype`. The TUI has no artboard of its own for the moved line: it is
     the setup block's `node · handoff` row.)
   - [x] Tests: two nodes on a fake relay and a fake Cloud. The tree is identical and so is the
     history. A crash rolls back. `.env.local` is blocked. The move back is refused when the local
     tree changed. (`orrery-cli` `cmd::handoff::tests` (two nodes, a fake Cloud, no relay: the
     node's half does not use it), `orrery-cloud --test handoffs` (the state machine, rollback,
     authz, offline take-over), `orrery-ext-session-sqlite --test outbox` (the rebuilt store),
     `orrery-cli --test handoff_cli` (`--json`), `tests/conpty/handoff_flow.py` (80 and 40
     columns), `@getorrery/client` `handoff.test.ts`, `@getorrery/chat` `moved.spec.ts`. Two real
     `orrery node` processes through the real relay: the last box below. A container session (Docker's or a
     pod's) moves too, harness decision 0063 §5–§6: the node gives it stopped, its clone (or its
     pod's workspace copied out) and its `serve`'s store; landing on a container node it becomes a
     clone of its own; `/handoff` in one is the node's (no picker: `/handoff <machine>`). Tests:
     `cmd::handoff::tests::a_container_session_moves_from_its_clone_and_its_serves_store`,
     `cmd::node_sessions::runner_tests` (record, adopt, release over a mocked runner).)
   - [x] A prompt or a command sent to the source while it moves is refused, code `moving`
     ("this session is moving to \<machine\>; it continues there", also a note on its screen),
     never forked. Cancelling the turn, answering a question and attaching still work. A turn
     waiting on consent counts as running: the move waits for its boundary. (`control.rs`,
     `Node::moving_to`.) `orrery attach … -p` over a pipe ends on a refused submit instead of
     waiting for a run that never starts.
   - [x] After `orrery.moved` the source drops the kernel (out of `Hosting::kept`, its runtime
     dropped on a thread of its own once nothing holds it) and keeps a stub: no kernel, a hub that
     replays the move (a late client follows too), every request refused `moved`, naming where to
     attach. Listed `moved`, left out of the heartbeat; gone with the process.
   - [x] The TUI (ratatui and Ink, both behind `orrery attach`'s `Live`) re-attaching after a move
     skips what the new machine replays up to its `last_seq` (the transcript already on screen)
     and keeps the declared screen: the history is drawn once.
   - [x] An offline source taken over (`via = "none"`): Cloud puts the repository and branch the
     source last reported in the job's `meta`; the target starts from the session's branch as
     last pushed (`origin/agent/<session>`), else the repository's base, else an empty
     directory, and says which as a step and on the session's screen ("workspace not moved:
     \<machine\> was offline; its last pushed state is on branch …"). When Cloud keeps a
     hibernated session's snapshot (plan 13), the job is `via = "snapshot"` and the target starts
     from it instead ("\<machine\> was offline: starting from its workspace as snapshotted 3 h
     ago, kept in Cloud"), falling back to the above when it does not apply there.
   - [x] The worktree a source keeps detached for the move back is removed after
     `node.retain_days` (an hourly sweep in `cmd/handoff.rs`) or when its `moved` stub is ended
     (`sessions.end`), never while it holds work done since it left (`docs/limits.md`).
   - [x] A target that claimed a session renews the lease Cloud moved to it rather than saying
     `restart`, which moved the epoch again and failed a move back asked meanwhile
     (`lease_moved`; found by the two-node test).
   - [x] Tests: "Move to…" in the ADE (`harness-chat/move-to.spec.ts`: `session.handoff` on the
     session's connection, then the relay re-attach on `orrery.moved`) and in Cloud web
     (`e2e/move-to.spec.ts`: the untracked files' question, the steps, the page following the
     session; a refusal naming the file). Two real nodes: `orrery-cli --test handoff_two_nodes --
     --ignored` after `cargo build -p orrery-cloud -p orrery-relay` (the real servers' binaries;
     `pc` and `vps` joined with device codes; `orrery handoff --json` pc→vps while vps is down, a
     prompt on pc refused `moving`; vps comes up and claims; the same tree and history; `attach
     vps/<s> -p` runs a turn; pc's stub refuses `moved` and evicts the kernel; back to pc with
     vps's change, onto the worktree it left). Unit: `cmd::handoff` (moving, the left worktree's
     retention, the offline start), `cmd::attach` (history drawn once). Not covered: the two
     nodes share one repository on one disk (`file://` is refused as a repo URL); the TUI
     re-attach was not driven through ConPTY.
4. **Profiles (0017, harness 0060).**
   - [x] `env` on `[profile.*]`, `default` as the empty profile, and `orrery profile list|show`.
     A container session gets its profile's `env` as variables, never in its file; locally
     the `env` reaches MCP servers (not yet the builtin tools' processes).
   - [x] `/profile new|edit|use` (`flows/manage.rs`; ConPTY: `tests/conpty/profile_flow.py`).
     `use` writes `[profiles] default` (harness 0061); `orrery profile list` marks the one in use.
     A running session keeps the profile it started with.
   - [x] Install and remove wired to the host's disposer. The kernel's registry is swappable
     (`Kernel::set_registry`); `Harness::reload_tools` unloads a removed extension
     (`ExtensionTable::unload`), loads a new one and rebuilds the registry over the MCP servers
     declared now. `/mcp add|remove` call it, so the next turn sees the change
     (`orrery-cli --test mcp_turn mcp_add_and_remove_mid_session_reach_the_next_turn`).
   - [x] An extension installed or removed by **another process** (`orrery install|remove`,
     Cloud's `install_extension`, which runs the node's own `orrery install`) reaches every
     running session on the machine at its next turn: each session's flows resolve the layers
     again before a turn and every 2 s (`Flows::pick_up_tools`); `Harness::reload_tools` does
     nothing when the set is the one it was built from. Its slash commands follow (the input's
     command list is redrawn). A node session resolves its own profile. On Windows `orrery
     remove` takes the manifest first, so a session holding the guest's directory unloads it and
     lets go (a directory without `orrery.toml` is no extension). Tests: `orrery-cli --test
     node_extensions an_extension_installed_by_another_process_reaches_the_next_turn`,
     `--features cloud --test cloud a_cloud_install_reaches_the_running_sessions_next_turn`,
     `tests/conpty/install_reload.py` (80 and 40 columns). Not covered: an installed extension
     cannot contribute a prompt section (only a compiled-in one can, through `ExtCtx`). A
     container session gets the node's installed extensions by hash (Docker mounts
     `<node dir>/extension-cache`, a pod its cache volume), and an install or a removal on the
     node reaches a running one: the node refills the cache and sends its `serve`
     `bridge.extensions` (the hash and its configuration rendered again), and its tools poll
     reloads them (harness decision 0064; `runner_tests
     an_install_on_the_node_reaches_a_running_container_sessions_serve`).
   - [x] Sync gains `profile`, `mcp_servers` and `skills`. A literal `env` value is refused.
   - [x] Cloud web: a profile picker on New session (`design/CloudApp-00`, `PhoneApp-00`).
   - [x] The picked profile reaches the node: `profile` on `POST /sessions` (checked as a profile
     name) rides `start_session`'s args into `sessions.new { agent }`, and the node resolves the
     session with it (`Hosting::refresh`: its rules, provider and MCP servers; an unknown name
     fails the start with `NoSuchProfile`'s advice). A container session renders that profile's
     `env` and names it as `[profiles] default` in its file. `[profiles] default` syncs too.

## Wire (step 2: sessions kept in Cloud)

All under `/api/v1` on the control plane, JSON, errors `{error, message, ...}`. The relay is not
involved. Server: `cloud/server/src/routes/sessions.rs`; node: `orrery-node/src/sync.rs`, started from `orrery-cli/src/cmd/cloud_sync.rs`.

**Node to Cloud** (node token; the account and machine come from the token, never the body):

- `POST /node/sessions/:id/lease` `{ epoch: int|null, restart?: bool, ttl_secs: 10..600, title? }`
  → `{ session_id, machine_id, epoch, expires_at, next_seq }`. `:id` is the node's session id
  (what the heartbeat and the relay name). Compare-and-swap in one transaction, on Cloud's clock:
  no row → epoch 1; this machine with its `epoch` → renewed (expired or not, since nobody else
  took it), and `restart: true` moves it to `epoch + 1`; this machine without it → `epoch + 1`;
  another machine's, with an `epoch` → 409 `stale_epoch {epoch, machine_id}`; without one → 409
  `lease_held {machine_id, expires_at}` until it expires, then taken at `epoch + 1`. 410
  `session_deleted`. The node renews every `ttl/3` (TTL 90 s) and says `restart` on its first
  lease of a process.
- `POST /node/sessions/:id/entries` `{ epoch, fork?: bool, entries: [{ seq, kind, key, hash, body,
  blobs?: [hash] }] }` → `{ stored, next_seq, fork }`. `seq` is session-wide and contiguous across
  epochs, one-based, strictly ordered inside a batch (at most 500 entries and 8 MiB). `body` is JSON
  text, `hash` its SHA-256 hex. A seq already stored with the same hash is skipped (a replay is
  idempotent); another hash → 409 `hash_mismatch {seq}`; a seq past the next → 409 `gap
  {expected}`, with `expected=N` in the message: resend from N. Wrong machine or epoch → 409
  `stale_epoch`. `fork: true` keeps the batch under `(machine, epoch)` as that machine's fork, with
  the same order and replay rules. A blob named in `blobs` must be uploaded first (409
  `missing_blob {hash}`). 409 `no_lease` before a lease; 410 `session_deleted`. The batch is all
  or nothing.
- `PUT /node/sessions/:id/blobs/:hash` (raw bytes; `hash` is their SHA-256 hex) → 204.
- What the node sends: one entry per local row of the session's `sessions.db`, numbered once in
  the order first seen. `kind` `branch` (`{id, parent_branch, forked_at_turn, label}`), `turn`
  (`{id, branch, seq, kind, created_at, payload}`), `entry` (`{seq, kind, at, payload}`), `event`
  (`{seq, payload}`); `payload` is the stored row byte for byte; `key` is `<kind>:<id or seq>`.

**Any screen to Cloud** (web session or client token):

- `GET /sessions/kept` → `{ sessions: [{ id, machine_id, machine_name, presence:
  "online"|"offline"|"needs"|"removed", epoch, lease: "held"|"expired", expires_at, title,
  entries, last: {epoch, seq}|null, created_at, updated_at, forks: [{ machine_id, machine_name,
  epoch, entries, from_seq, updated_at, label: "unsynced work from <machine>", fork:
  "<machine_id>,<epoch>" }], offline_since: int|null, unsynced: int|null }] }`. A session
  whose machine is offline is listed; `offline_since` is when Cloud last heard from it, and
  `unsynced` what its node's last heartbeat said was not pushed yet (`sessions[].unsynced`).
- `GET /sessions/:id/log?after=<epoch>,<seq>&limit=<1..1000, default 200>` → `{ session_id,
  machine_id, epoch, lease, fork: null, entries: [{ epoch, seq, kind, key, hash, at, body }],
  next: {epoch, seq}|null }`, decrypted, ordered by `seq`. `after` is the client cursor's `(epoch,
  entry_seq)`; `next` is set while more remain. `&fork=<machine_id>,<epoch>` reads that fork
  instead (by `seq` after `after`'s seq). 404 for a session not on the account.
- `GET /sessions/:id/blobs/:hash` → the bytes. `DELETE /sessions/:id` → 204 (rows deleted, the
  node answered 410 from then on).

**The client's cursor** `(epoch, entry_seq, frame_seq)`: within one epoch, resume from the node's
ring by `frame_seq`; when the epoch differs from the one held, drop partial frames and read
`/sessions/:id/log?after=<epoch>,<entry_seq>` until `next` is null, then join the live stream,
deduplicating on `(epoch, seq)`.

## Wire (step 3: handoff)

Server: `cloud/server/src/routes/handoffs.rs`; node: `orrery-cli/src/cmd/handoff.rs`; the routes
are listed in `cloud/server/README.md` ("Handoffs").

- **The job.** `asked` → `ready` → `claimed` → `done`, or `failed {code, error, detail.files}`.
  `step` is the line a person reads (`asking pc`, `finishing the turn`, `snapshot: 3 files ·
  1.2 KB`, `uploading 4.1 KB`, `vps is claiming it`, `checking out the workspace`, `attached on
  vps`). Deadlines: `asked` 600 s, `ready` 300 s, `claimed` 300 s; a claimed one fails back to
  `(source, epoch + 2)`.
- **Who asks.** A person: `POST /sessions/:id/handoff {to, untracked?, client?}` (web, `orrery
  handoff`). A client on the source: `session.handoff {session, to, untracked?, turn?}` on the
  node's wire (needs the `handoff` grant; `turn: "wait" | "cancel"`, else `turn_running`), which
  runs the session's `/handoff` flow, which asks `POST /node/sessions/:id/handoff`.
- **The source** (`GET /node/handoffs`, state `asked`): at a turn boundary, refusals first
  (`secret_file`, `refused`, `untracked_ask {files}` under `[handoff] untracked = "ask"`), then
  its outbox until `ready`'s `last_seq` is in Cloud, the bundle (`PUT …/bundle`), `POST …/ready
  {via, last_seq, meta: {repo, remote, agent, model, snapshot, parent, base, files, bytes}}`. Its
  worktree is detached (the branch name is the target's) until the job ends.
- **The target** (state `ready`): `POST …/claim` → `{epoch, next_seq, meta, via}`, `GET
  …/bundle`, `GET /node/sessions/:id/log` (pages), its store rebuilt, `POST …/done`; or `POST
  …/fail {code: "tree_changed", detail.files}` when a worktree it left changed since.
- **The clients.** The source publishes the `node · handoff` setup lines, then `orrery.moved
  {session, machine, machine_name, epoch, by, at}` (AG-UI `CUSTOM`), and lets the session go. A
  client re-attaches to the same session id on `machine`. While the job is open, `turn.submit`,
  `run.send`, `command` and `session.handoff` on the source are refused `moving`; afterwards the
  source's stub replays the `orrery.moved` frame to an attach and refuses every request `moved`.
- **An offline source** (`via = "none"`): the job's `meta` is `{repo, branch}` as the source last
  reported them (`machine_sessions`); the target starts from `origin/agent/<session>` when the
  remote has it. When Cloud keeps a snapshot of the session (`PUT /node/sessions/:id/snapshot?meta=<json>`
  by its lease holder, plan 13), the job is `via = "snapshot"`, its `meta` the snapshot's
  (`snapshot`, `parent`, `base`, `repo`, `remote`, `agent`) plus `branch` and `snapshot_at`; the
  claim checks it opens, and the target reads `GET /node/sessions/:id/snapshot`.
- **Keys.** `[handoff] untracked = "ask" | "include" | "skip"` (default `ask`), `[handoff] via =
  "bundle" | "ref"` (default `bundle`), read from the session workspace's layers when the move
  starts; `orrery handoff --include-untracked | --skip-untracked` and `/handoff <machine> include |
  skip` answer `ask` for one move.

## Depends on

Plans 01, 02 and 03 (the node, the relay, Cloud) and 11 (config sync), as built.

## Done when

Each step is checked in both modes, with the fixture provider and no paid API:
- interactive: the TUI through ConPTY;
- non-interactive: `run -p`, `--json`, `serve` + `attach`.

## Not here

- The pooled k8s tier (decision 0015), which is plan 13, later.
- Prompt queueing (`vision.md` §6.3).
- End-to-end encryption.
