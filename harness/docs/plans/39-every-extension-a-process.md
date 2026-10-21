# 39 · Every extension a process

**Goal.** No extension is compiled into `orrery`. Every extension (ours, a user's, any language)
runs in its own process:
- started on first use by a supervisor in core;
- reached only through that supervisor;
- shown with its state and memory by `orrery ext list`, `orrery ext ps` and `/extensions`.

[Decision 0066](../decisions/0066-every-extension-is-a-process.md).

**Takes over** [plan 20](20-every-kind-on-the-wire.md)'s tasks T1–T6.

**Crates.**
- Core: `orrery-jsonrpc`, `orrery-host-rpc`, `orrery-host`, `orrery-ext-api`, `orrery-broker`,
  `orrery-harness`, `orrery-cli`, `orrery-registry`, `orrery-config`, `orrery-runner`,
  `orrery-client-host`, a new Rust SDK.
- Extensions and clients: every `extensions/crates/*`, `clients/ratatui`, `clients/sdk-ts` and
  `clients/ink`, `extensions/node/ext-sdk`, `xtask`.
- Outside the crates: CI, the install scripts, the ADE's harness installer, node images.

**Working rules.** The root `CLAUDE.md`, section "Working on plan 39".

---

## Impact check

- **Levels.** Extensions, UI (clients become processes), Providers (phase 7).
- **Invariants.**
  - 1 and 2: stronger. No inherited environment, and secrets only through the context.
  - 5: the facade exception ends at phase 9, the session store aside.
  - 9: kept, with one coalescer per client.
  - 10: no API major bump, because `native` is already refused on disk.
  - 11: a crash ends calls as values.
  - 12: unchanged.
- **Decisions.**
  - [0010](../decisions/0010-extensions-register-at-runtime.md): registration is cached by exe hash
    so lazy start works.
  - [0037](../decisions/0037-a-client-is-an-extension.md) §3: amended.
  - [0040](../decisions/0040-choosing-a-client-and-what-it-must-draw.md) §3: kept, json in core.
  - [0064](../decisions/0064-the-bridge-carries-the-outbox-and-the-extensions.md): containers need
    Linux builds of ours.
- **UX.** `ext list`, `ext ps` and `/extensions`:
  - Rows are states in words, so they read the same without colour.
  - At 80 columns, all columns show. At 40, only ID, STATE and MEM.
  - Empty, the table names `orrery install`.
  - Outside a session, the table shows the installed list and a line naming how to get live
    numbers.
  - `--watch` redraws in place, with no scroll and no flicker.
  - A failed extension's row names `orrery ext show <id>`.
- **DX.**
  - A Rust extension's `main` is one line.
  - `cargo xtask dev-extensions` builds, stages and links every in-repo extension. A rebuild is
    picked up without restarting `orrery`.
  - Every refusal names the fix.

## Measured (2026-10-21, decision 0066 §Context)

| | Small call | 1 MB result | Streamed message |
| --- | --- | --- | --- |
| In process | 0.23 µs | no copy | — |
| Process over stdio | 110 µs | 4.5 ms | 46 µs |
| Process over a named pipe | 44 µs | 5.2 ms | 6.4 µs |
| Same process, in-memory pipe | 7 µs | 4.3 ms | 1.5 µs |

Start-up: 20 extensions in parallel take 62 ms. Idle private memory: Rust 1.4 MB, Node 15.5 MB.

## Phases

Each phase leaves `main` working. Extensions move one at a time, and `register_native` shrinks
until phase 9 deletes it.

### P1 · Safety

- [ ] **T1.1** An extension's process starts with an allowlisted environment and nothing else
  from the host: OS essentials, its channel and token, and its manifest's `[process] env`.
  - *Test:* a secret in the host's environment is absent in the guest.
- [x] **T1.2** On Windows, no console window opens for an extension that is not a `tty` client.
  *This was already true: every extension process starts through `orrery_ext_api::proc::tokio_command`,
  which sets `CREATE_NO_WINDOW`.*
- [ ] **T1.3** A guest cannot grow the host without bound.
  - Inbound notifications are bounded: the reader waits.
  - Concurrent inbound requests are capped. Over the cap, the guest gets a `busy` error; the
    reader never blocks, because a blocked reader would deadlock replies.
- [ ] **T1.4** Ink's channel is a per-spawn named pipe or Unix socket checked by its one-time
  token. The loopback TCP port goes.
- [ ] **T1.5** A process extension receives its `[extensions.<id>]` configuration and its data
  folder in `ext/load`, and `config/changed` on a change. The Node SDK exposes both.

### P2 · Runtime foundation

- [ ] **T2.1** A `Connection` trait covering requests, notifications, cancellation and closed. The
  JSON-RPC peer implements it, and so does an in-memory connection for tests.
- [ ] **T2.2** The extension channel.
  - A per-spawn named pipe on Windows or a Unix socket elsewhere, with a token and a check of the
    connecting process.
  - Selected by `[process] channel = "pipe"`. A manifest that names no channel keeps stdio
    (invariant 10). First-party manifests and the SDK runtimes declare the pipe.
  - The Node SDK connects to it.
- [ ] **T2.3** The Rust SDK.
  - It serves an `orrery-ext-api` extension over the channel, with a one-line `main`.
  - It runs on a single-threaded runtime, with the broker as an RPC client.
  - It is publishable, which means the wire types and the JSON-RPC crate become publishable too.
- [ ] **T2.4** A heartbeat (`$/ping`) on every connection.

### P3 · Supervisor and visibility

- [ ] **T3.1** A supervisor actor per extension (decision 0066 §2). It is the only door.
  - Lazy start, with a timeout.
  - Activity counted in both directions; parked when idle.
  - On a crash: a log entry, then backoff, then *broken* after N crashes.
  - A missed heartbeat is a hang and is handled as a crash.
  - Retries only for safe methods.
  - A crashed extension's tools are never offered as healthy.
- [ ] **T3.2** Install-time capture of what an extension registers, cached by executable hash.
  Turns read the cache, and a stale hash triggers a new capture.
- [ ] **T3.3** `extensions/status`: state, PID, private memory, CPU, uptime and restarts, from the
  supervisor plus `sysinfo`.
- [ ] **T3.4** `orrery ext list` gains live columns, totals and states. Add `orrery ext ps`,
  `--watch` and `--json`.
- [ ] **T3.5** `/extensions` in the TUI: `p` switches to processes, Enter shows the details, Esc
  closes. Add the mockup to `design/` and the canvas in the same change.

### P4 · Packaging and the dev loop

- [ ] **T4.1** Each extension crate builds an executable, and its manifest says
  `runtime = "process"`.
- [ ] **T4.2** `cargo xtask dev-extensions`: build, stage a package folder, then
  `orrery install --link` it.
- [ ] **T4.3** Run each extension from a copy, watch the linked file, and restart on change.
  Windows locks a running executable.
- [ ] **T4.4** Shipped extensions (location: decision 0066 open question 2), with receipts checked
  against a hash table built into `orrery`.
  - Every entry point sees them: `orrery`, `run -p`, `serve`, `node up`, containers.
  - Managed `unpinned = "refuse"` accepts them.
- [ ] **T4.5** Shipping:
  - `harness-release.yml`: build per target, an `extensions/` folder in the archive, a smoke test,
    hashes.
  - `test.yml`, `node-image.yml` and both Dockerfiles.
  - `install.sh` and `install.ps1`, with the extensions off PATH.
  - The ADE's `harness/install.rs`, `bump-harness.mjs` and `stack.py`.
  - Linux executables for containers, and the k8s init.

### P5 · Tool extensions (plan 20 T1)

- [ ] `tools-builtin`, `git` (with the node's direct `workspace::*` calls), `lsp`, `theme` (prompt
  section on the wire), `views-default` and `agents-default` (data), and the examples. Their tests
  run over the in-memory connection.

### P6 · Clients

- [ ] ratatui becomes its own executable.
- [ ] `attach`, `replay`, `kept`, the trust prompt and `run` start the client process.
- [ ] The default client comes from the installed ones.
- [ ] json is unchanged.

### P7 · Providers (plan 20 T2): waits on decision 0066 open question 1

- [ ] A provider on the wire: the `ModelEvent` stream, auth as Surfaces, capabilities as data.
- [ ] Network and keys as answered.
- [ ] Gemini's call ids survive a restart.
- [ ] ollama's environment variable becomes configuration.
- [ ] Prices and context windows come from manifests.
- [ ] Onboarding lists installed providers.
- [ ] The fixture provider is installed for tests.

### P8 · Hooks and data kinds (plan 20 T3)

- [ ] On the wire: subagents (spawn, join, list), the orchestrator (re-entrant step calls),
  lifecycle hooks and graders.
- [ ] Registration at runtime with disposers (decision 0010).
- [ ] `ctx.ui` during a call, `ask_person`, and calls between extensions.
- [ ] memory-file is wired or deleted.
- [ ] Policy and router hooks wait on decision 0066 open question 3.

### P9 · Delete built-in linking (plan 20 T5, T6)

- [ ] `register_native`, `NativeRegistry`, the facade's extension features, `DefaultPackage` and
  `fixture.rs` are deleted. The session store stays (see Later).
- [ ] `runtime = "native"` is retired.
- [ ] `deps-check`: the facade names no extension.
- [ ] An installed extension shadows a shipped one with the same id.

## Later

- **The session store** (decision 0066 §10). It stays linked and opens before every host. Later:
  - move it into core;
  - give extensions sessions only through a host API, graders and the orchestrator first;
  - route the CLI's direct SQLite calls (`cloud_sync`, `handoff`, `node_sessions`, `serve`)
    through that API;
  - make a lease name the kernel's PID, not the store's.
- Storage paths declared in a manifest, snapshotted and restored in Cloud.
- A memory ceiling per extension, as a job-wide limit or cgroup, set by a config key.
- Spawning suspended into the Job Object.
- Blob references and raw-byte frames for large payloads; a binary codec if measurements call for
  one.
- An OS sandbox per platform. The WASM host.
- A runtime hosting several extensions in one process (Node).
- Registry signing keys and code signing.

## Done when

- [ ] No extension crate is linked into `orrery` but the session store.
- [ ] Every first-party extension is installed, listed, removable and shadowable like a community
  one.
- [ ] Every flow passes with every extension out of process: bare `orrery`, `orrery run -p`,
  `--json`, and `serve` with `attach`.
- [ ] `orrery ext list`, `orrery ext ps` and `/extensions` show every extension's state and memory.
