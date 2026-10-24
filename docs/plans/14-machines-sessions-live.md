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
- [ ] Cloud: unique `(account_id, public_key)`. A pairing or token join from an enrolled key returns
      that machine and issues a new node token. Test in `cloud/server/tests/production.rs`.
- [ ] Host fingerprint (OS machine id + home path, salted per account), sent at join and heartbeat.
      New key with the same fingerprint offers take-over (automatic in dev builds). The same key from
      another fingerprint is refused while the first is online. The relay refuses a second
      connection for one machine id.
- [ ] One machine per home, with a suffix for a second home (`VECTORGP66 (dev)`).
- [ ] Hosts (0026): a `hosts` table (kind, host fingerprint, `instance_id`), `machines.host_id`. The
      node sends the host and home parts of its fingerprint apart. The Machines page groups by host.
      Power controls name the machines they stop.
- [ ] Instance with many machines: user data installs `orrery-node@<name>`, booking creates
      `default`. **Add a machine** and **Remove** on an instance. Limits are shared, with an optional
      per-machine cap (0009).
- [ ] Instances: the host's `instance_id`. A rebuild keeps the machine. Check that the image and the
      user data carry no node key and regenerate `/etc/machine-id`.
- [ ] Node: `node join` with a valid enrolment for the same Cloud prints "already joined as
      \<name\>" and exits 0. `--force` pairs again. `--json` says `{already: true}`. Test in
      `tests/cloud.rs`.
- [ ] Join installs autostart by default, with `--no-autostart` to skip it (0023 §3).

### 2 · The ADE joins its computer (0023 §1)
- [ ] Cloud: `POST /machines/join-token` (person or signed-in client token), one-time, short-lived,
      audited.
- [ ] ADE: after sign-in, ask once ("Use this computer as a machine in Cloud"). On yes, get a token,
      write the env file, run `orrery node join --env-file` on the ADE's node home, remove the file,
      and restart the node so it dials the relay. Settings → Orrery Cloud toggle.
- [ ] Dev build: yes without the prompt.
- [ ] E2E: `ade/e2e` sign-in → joined → machine online once. Restart the ADE: same machine, still
      online.

### 3 · Dev runs with zero touch
- [ ] `dev:stack` keeps its DB (as today). The ADE dev build does the join (step 2) against it.
      Running it again joins nothing new.
- [ ] `stack.py up --keep` skips the join when `cloud.json` is valid.
- [ ] `harness/docs/running-locally.md` and `docs/stack-walkthrough.md`: the two commands, nothing
      else.

### 4 · Config syncs automatically (0022)
- [ ] Node: upload a local change as soon as the 2 s look sees it. Removed means deleted. Join
      uploads the machine's keys (machine wins). Offline changes queue, and are sent on reconnect.
- [ ] Cloud: last write wins in receive order. A history per key (who, where, when, previous value
      masked) with **Restore**. The automatic upload writes the key's current layer, else account.
- [ ] Node: a delivered config applies to the next new session without a restart.
- [ ] Web: replace the Sync to Cloud / Use Cloud's rows with the history and Restore. The join
      screen says joining sends this machine's configuration, keys included.
- [ ] Tests: `tests/cloud.rs` (hand edit → Cloud → second node, offline edit sent on reconnect),
      `production.rs` (order, history, restore), web `e2e/config-sync.spec.ts` rewritten.

### 5 · Cloud pushes state (0024)
- [ ] Cloud: `GET /api/v1/events` (SSE), account-scoped, `Last-Event-ID`, `reset`. Bus: in-process
      (SQLite), `LISTEN/NOTIFY` (Postgres).
- [ ] Node: immediate heartbeat on session start, end or state change, or a local config change
      (1 s debounce).
- [ ] Web store and ADE fleet service subscribe. Polling only while the stream is down. Remove the
      8-watcher cap where events cover it.
- [ ] Tests: server event test per kind; web e2e (session started from the ADE shows in the web
      within 2 s, and the other way).

### 6 · The ADE shows and keeps the Cloud link
- [ ] One Cloud connection state: signed out / connecting / connected / unreachable (with next
      retry) / sign in again. Status bar item, with click → Settings → Orrery Cloud.
- [ ] Backoff 1 s → 30 s on the event stream and on attaches.
- [ ] Open chat reattaches by itself, with the cursor (`resumeFrom`, 0013 §6, 0018). Drop partial
      frames when the epoch changed.
- [ ] Picker opens an offline session's kept view instead of greying it out. The local list refreshes
      on events.

### 7 · Continue a session whose machine is off (0023 §4)
- [ ] **Start & continue** on an instance that is off: power on, wait for online, attach.
- [ ] **Move to…** lists every online machine (own computers too) in the web and the ADE.
      `orrery handoff --to <machine>` already takes any machine. Check it.
- [ ] Own computer off: "Start Orrery on \<machine\>" with the command.

### 8 · Mockups, docs, both modes
- [ ] Mockups (`design/` and the canvas): ADE prototype status bar item and join prompt;
      `CloudApp-03-Session` Start & continue and Move to…; machine page config history.
- [ ] `docs-site/`: `use/cloud` (join once, autostart, continue offline sessions),
      `ade/` (Cloud status, "Use this computer"), `reference/cli.md` (`--force`,
      `--no-autostart`), config sync page rewritten for 0022.
- [ ] Both modes: TUI and `run -p` unchanged when not joined. `node join` twice in a script is
      idempotent (`--json`).

## Depends on

Plans 10, 11 and 12 (built).

## Done when

Every box above with the fixture provider. Then live on the dev stack: restart everything, and
VECTORGP66 is online once with its sessions. A session started in the web shows in the ADE within
2 s and the other way round. A hand edit on the node shows in Cloud and reaches a second machine. A
session of a stopped machine moves to another machine and continues.
