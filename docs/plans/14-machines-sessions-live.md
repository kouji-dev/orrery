# 14 · Machines come back, sessions continue, every screen stays in step

Decisions [0022](../decisions/0022-config-syncs-automatically.md),
[0023](../decisions/0023-the-ade-joins-its-computer.md),
[0024](../decisions/0024-cloud-pushes-state.md),
[0025](../decisions/0025-a-machine-has-one-identity.md) and
[0026](../decisions/0026-hosts-machines-sessions.md), settled with the owner on 2026-10-24.

## Target

- Start the dev stack, then the ADE, and the one dev machine is online with its old sessions. No
  join, no reattach.
- Cloud web and the ADE list every machine the account ever joined, each once, with its state.
- A session on a machine that is off can be read and continued: start the machine, or move the
  session to another machine.
- The ADE shows whether Cloud is connected, and reconnects on its own. An open chat picks up where
  it was.
- A change on any screen or machine (a session, a machine, a config key) shows on every other within
  about a second.

## Today (2026-10-24)

- Dev: `pnpm -C cloud/web dev:stack` runs cloud and relay only (`cloud/web/scripts/dev-stack.mjs`).
  The ADE dev build starts a node in `.dev/orrery-home` and never joins it
  (`ade/src-tauri/src/harness/mod.rs`). `scripts/stack/stack.py up` joins a throwaway
  `.stack/home` again on every run, `--keep` too (`stack.py:540`).
- Join: `pair.rs:279` inserts a new machine on every approval. `cmd/cloud.rs` `join` doesn't check
  `cloud.json`. `--env-file` with a one-time token exists (instances).
- Offline: machines and their sessions are listed. Sessions are read-only from `GET
  /sessions/:id/log`. "Move to cloud" offers online instances only (`session.page.ts:332`).
  Instances have Power on.
- Live: all polling (web 10 s, ADE 4 s / 15 s, node heartbeat 30 s). ADE relay watchers capped at 8
  (`harness-fleet.service.ts:61`).
- ADE Cloud state: signed in or not (`sign-in.json`). No indicator, no backoff. An open chat needs
  Retry. `resumeFrom` (`sdk-ts/src/kept.ts:50`) has no caller, so a reattach replays from scratch.
- Config: per-key answers (plan 11). A running node doesn't take a provider delivered later (plan 10).

## Work

### 1 · A join happens once; a machine has one identity (0023 §2, 0025)
- [x] Cloud: unique `(account_id, public_key)`. A pairing or token join from an enrolled key returns
      that machine and issues a new node token. Test in `cloud/server/tests/production.rs`.
- [x] Host fingerprint (OS machine id + home path, salted per account), sent at join and heartbeat.
      New key with the same fingerprint offers take-over (automatic in dev builds). The same key from
      another fingerprint is refused while the first is online. The relay refuses a second
      connection for one machine id.
- [x] One machine per home, with a suffix for a second home (`VECTORGP66 (dev)`).
- [x] Hosts (0026): a `hosts` table (kind, host fingerprint, `instance_id`), `machines.host_id`. The
      node sends the host and home parts of its fingerprint apart. The Machines page groups by host.
      Power controls name the machines they stop.
- [x] Instance with many machines: user data installs `orrery-node@<name>`, booking creates
      `default`. **Add a machine** and **Remove** on an instance. Limits are shared, with an optional
      per-machine cap (0009).
- [x] Instances: the host's `instance_id`. A rebuild keeps the machine. Check that the image and the
      user data carry no node key and regenerate `/etc/machine-id`.
- [x] Node: `node join` with a valid enrolment for the same Cloud prints "already joined as
      \<name\>" and exits 0. `--force` pairs again. `--json` says `{already: true}`. Test in
      `tests/cloud.rs`.
- [x] Join installs autostart by default, with `--no-autostart` to skip it (0023 §3).

### 2 · The ADE joins its computer (0023 §1)
- [x] Cloud: `POST /machines/join-token` (person or signed-in client token), one-time, short-lived,
      audited.
- [x] ADE: after sign-in, ask once ("Use this computer as a machine in Cloud"). On yes, get a token,
      write the env file, run `orrery node join --env-file` on the ADE's node home, remove the file,
      and restart the node so it dials the relay. Settings → Orrery Cloud toggle.
- [x] Dev build: yes without the prompt.
- [ ] E2E: `ade/e2e` sign-in → joined → machine online once. Restart the ADE: same machine, still
      online.

### 3 · Dev runs with zero touch
- [x] `dev:stack` keeps its DB (as today). The ADE dev build does the join (step 2) against it.
      Running it again joins nothing new.
- [x] `stack.py up --keep` skips the join when `cloud.json` is valid.
- [ ] `harness/docs/running-locally.md` and `docs/stack-walkthrough.md`: the two commands, nothing
      else.

### 4 · Config syncs automatically (0022)
- [x] Node: upload a local change as soon as the 2 s look sees it. Removed means deleted. Join
      uploads the machine's keys (machine wins). Offline changes queue, and are sent on reconnect.
- [x] Cloud: last write wins in receive order. A history per key (who, where, when, previous value
      masked) with **Restore**. The automatic upload writes the key's current layer, else account.
- [x] Node: a delivered config applies to the next new session without a restart.
- [x] Web: replace the Sync to Cloud / Use Cloud's rows with the history and Restore. The join
      screen says joining sends this machine's configuration, keys included.
- [x] Tests: `tests/cloud.rs` (hand edit → Cloud → second node, offline edit sent on reconnect),
      `production.rs` (order, history, restore), web `e2e/config-sync.spec.ts` rewritten.

### 5 · Cloud pushes state (0024)
- [x] Cloud: `GET /api/v1/events` (SSE), account-scoped, `Last-Event-ID`, `reset`. Bus: in-process
      (SQLite), `LISTEN/NOTIFY` (Postgres).
- [x] Node: immediate heartbeat on session start, end or state change, or a local config change
      (1 s debounce).
- [x] Web store and ADE fleet service subscribe. Polling only while the stream is down. Remove the
      8-watcher cap where events cover it.
- [x] Tests: server event test per kind; web e2e (session started from the ADE shows in the web
      within 2 s, and the other way).

### 6 · The ADE shows and keeps the Cloud link
- [x] One Cloud connection state: signed out / connecting / connected / unreachable (with next
      retry) / sign in again. Status bar item, with click → Settings → Orrery Cloud.
- [x] Backoff 1 s → 30 s on the event stream and on attaches.
- [x] Open chat reattaches by itself, with the cursor (`resumeFrom`, 0013 §6, 0018). Drop partial
      frames when the epoch changed.
- [x] Picker opens an offline session's kept view instead of greying it out. The local list refreshes
      on events.

### 7 · Continue a session whose machine is off (0023 §4)
- [x] **Start & continue** on an instance that is off: power on, wait for online, attach.
- [x] **Move to…** lists every online machine (own computers too) in the web and the ADE.
      `orrery handoff --to <machine>` already takes any machine. Check it.
- [x] Own computer off: "Start Orrery on \<machine\>" with the command.

### 8 · Mockups, docs, both modes
- [x] Mockups (`design/` and the canvas): ADE prototype status bar item and join prompt;
      `CloudApp-03-Session` Start & continue and Move to…; machine page config history.
- [x] `docs-site/`: `use/cloud` (join once, autostart, continue offline sessions),
      `ade/` (Cloud status, "Use this computer"), `reference/cli.md` (`--force`,
      `--no-autostart`), config sync page rewritten for 0022.
- [x] Both modes: TUI and `run -p` unchanged when not joined. `node join` twice in a script is
      idempotent (`--json`).

## Built (2026-10-24), and what is left

All boxes below with a tick are built and their specs pass (cloud `identity`, `production`, `api`,
`handoffs`, `sessions_sync`, `relay_pool`, `jobs`; relay; orrery-config; orrery-cli `cloud`,
`node_workspace`, `handoff_two_nodes`, `node_sessions`, `node`, `cmd::` units; sdk-ts, chat-angular,
ADE and Cloud web units; Cloud web e2e `config-sync`, `hosts`, `continue`, `events`, `move-to`; ADE e2e
`cloud-link`, `landing-*`). Left:
- The live run on the dev stack ("Done when").
- 0025 §3 "ask which computer keeps the machine" for a copied key while its machine is offline: the
  machine moves to the new host without asking.
- Per-machine limits (`PUT /machines/:id/limits`) are stored, not yet delivered or enforced.
- `add_home`'s one-time join token sits in clear in the queued command's `args` (10 min, one use).
- "Already joined" checks the local `cloud.json` only, not whether Cloud still knows the token.

## Wire (the contract every part builds against)

All under `/api/v1`. Migrations: `cloud/server/migrations/0019_hosts_identity.sql`, `0020_config_history.sql`
and their `postgres/` twins.

**Identity (0025, 0026)**
- Fingerprint, computed by the node: `host = sha256_hex(os_machine_id)`, `home = sha256_hex(canonical
  node home path)`. Both are sent as hex, and Cloud salts them per account before storing (`sha256(account_salt ‖ value)`).
  OS machine id: Windows `HKLM\SOFTWARE\Microsoft\Cryptography\MachineGuid`, Linux `/etc/machine-id`
  (else `/var/lib/dbus/machine-id`), macOS `IOPlatformUUID`. If unreadable: `host = sha256_hex("unknown:" +
  hostname)`.
- Every join body (`POST /pair/start` for kind `node`, `POST /instances/join`, `POST /machines/join`) gains
  `fingerprint: { host, home }`. Every heartbeat gains the same `fingerprint`.
- Tables: `hosts (id, account_id, kind 'computer'|'instance', host_fp, name, instance_id NULL, created_at)`.
  `machines` gains `host_id`, `home_fp`, a unique `(account_id, public_key)` and `revoked_at`. Existing
  rows are backfilled with one host each.
- Join resolution, the same in all three joins, answered on the join's success body as
  `resolution: "new"|"same"|"took_over"` plus `machine_id` and `machine_name`:
  - known `public_key` → `same` (new node token, name updated if one is given);
  - else a machine with the same `(host_fp, home_fp)` that is offline → `took_over` (key swapped, old
    tokens revoked). In a pairing it needs the person's tick on the approve page (`take_over: true`). A
    token join (the ADE's) takes over when the token was issued with `take_over: true`. Dev (`CLOUD_DEV=1`):
    always.
  - else → `new`. A second home on a known host gets the name `"<host name> (<suffix>)"`, where the suffix
    is the join's `name`, else `dev` when the home path ends in `.dev/orrery-home`, else `2`, `3`…
- Same key, different `host_fp`, while the existing machine is online: heartbeat and relay connect →
  409 `key_in_use` `{ message: "this key is in use on another computer; run `orrery node join --force` here to make it a new machine" }`.
  The relay asks Cloud (its existing node-auth call) and refuses a second live connection for one
  machine id.

**Join with a token (0023 §1)**
- `POST /machines/join-token` (person or client token) `{ name?, take_over?: bool }` →
  `{ join_token, cloud_url, relay_url, expires_at }`. One use, 10 min, audited.
- `POST /machines/join` (no auth) `{ join_token, public_key, os, node_version, name?, fingerprint }` →
  `{ access_token, scope: "node", account_id, machine_id, machine_name, resolution }`.
- Node: `orrery node join --env-file <f>` accepts `ORRERY_JOIN_KIND=machine` (default `instance`, as
  today), which calls `/machines/join`. It removes the file after success.
- `orrery node join` with a valid `cloud.json` for the same Cloud → exit 0, "already joined as <name>";
  `--json` → `{ "already": true, "machine_id", "machine_name" }`. `--force` → pair again (new key).
- Join installs autostart (`node up --install`) unless `--no-autostart` or `ORRERY_NO_AUTOSTART=1`
  (tests and the ADE dev build set it; the ADE starts its node itself).

**Hosts and instances (0026)**
- `GET /hosts` → `{ hosts: [{ id, kind, name, instance_id?, power?: "on"|"off", machines: [<machine as
  GET /machines>] }] }`. `GET /machines` is unchanged and adds `host_id`.
- `POST /instances/:id/machines` `{ name }` → `{ machine_id?, pending_command_id }`. It queues a node command
  `add_home { name, join_token }` to the instance's `default` machine, which writes
  `/var/lib/orrery/homes/<name>` and starts `orrery-node@<name>`. `DELETE /machines/:id` on an instance
  machine that isn't `default` queues `remove_home { name }`.
- Power endpoints are unchanged. Their responses add `machines: [names]`.
- Limits: machine `cap` optional (`PUT /machines/:id/limits { cpu?, memory_mb? }`). It is unset by default.

**Config, last write wins (0022)**
- Node → `POST /node/config/push` `{ changes: [{ key, value: <JSON>|null, origin: "hand"|"flow"|"join",
  seen_at }] }` → `{ applied: [key], version }`. No answer is needed. Secrets are sealed. `null` deletes the key.
  It writes the key's current layer (machine layer if the key lives there for this machine, else account),
  then hints every affected machine.
- Order: Cloud applies in receive order (a server-side sequence). `GET /node/config` adds `version`.
- History: `config_history (id, account_id, layer, machine_id NULL, key, prev_shown, new_shown, secret,
  origin, by_machine_id NULL, by_client NULL, at)`. `GET /config/history?key=&machine=` →
  `{ entries: [...] }`. `POST /config/history/:id/restore` → writes `prev` back (a new history row,
  origin `restore`).
- `local_changes` on the heartbeat and `/machines/:id/changes*` stay for older nodes. A new node no longer
  sends them; it pushes instead.

**Events (0024)**
- `GET /events` (SSE; person or client token in `Authorization: Bearer`, never in the query; `Last-Event-ID`
  header). Clients read it with `fetch` streaming, not `EventSource` (headers), and parse `text/event-stream`. Each event: `id: <seq>`, `event: <kind>`,
  `data: { ids…, version }`. Kinds: `machine { machine_id, host_id }`, `host { host_id }`,
  `session { session_id, machine_id, change: "started"|"state"|"title"|"ended"|"deleted" }`,
  `lease { session_id, machine_id, epoch, handoff_id? }`, `config { keys: [names], machine_id? }`, `reset {}`.
  A heartbeat comment `: ping` is sent every 20 s.
- Node: immediate heartbeat (1 s debounce) on session start, end or state change and on a local config
  change.

**Continue (0023 §4)**
- `POST /sessions/:id/continue` (person or client) →
  `{ action: "attach"|"powering_on"|"start_node", machine_id, instance_id?, command? }`: an online
  machine → `attach`; an off instance → power on, `powering_on`; an offline computer → `start_node` with the
  command to run.
- Move to…: `GET /node/machines` and the web's machine picker list every online machine of the account,
  instances and computers alike. The handoff routes are unchanged.

## Depends on

Plans 10, 11 and 12 (built).

## Done when

Every box above with the fixture provider. Then live on the dev stack: restart everything, and
VECTORGP66 is online once with its sessions. A session started in the web shows in the ADE within
2 s and the other way round. A hand edit on the node shows in Cloud and reaches a second machine. A
session of a stopped machine moves to another machine and continues.
