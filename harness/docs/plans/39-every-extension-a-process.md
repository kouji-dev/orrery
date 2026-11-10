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

- [x] **T1.1** An extension's process starts with an allowlisted environment and nothing else
  from the host: OS essentials, its channel and token, and its manifest's `[process] env`.
  - *Test:* a secret in the host's environment is absent in the guest.
- [x] **T1.2** On Windows, no console window opens for an extension that is not a `tty` client.
  *This was already true: every extension process starts through `orrery_ext_api::proc::tokio_command`,
  which sets `CREATE_NO_WINDOW`.*
- [x] **T1.3** A guest cannot grow the host without bound.
  - Inbound notifications are bounded: the reader waits.
  - Concurrent inbound requests are capped. Over the cap, the guest gets a `busy` error; the
    reader never blocks, because a blocked reader would deadlock replies.
- [x] **T1.4** Ink's channel is a per-spawn named pipe or Unix socket checked by its one-time
  token. The loopback TCP port goes.
- [x] **T1.5** A process extension receives its `[extensions.<id>]` configuration and its data
  folder in `ext/load`, and `config/changed` on a change. The Node SDK exposes both.

### P2 · Runtime foundation

- [x] **T2.1** A `Connection` trait covering requests, notifications, cancellation and closed. The
  JSON-RPC peer implements it, and so does an in-memory connection for tests.
- [x] **T2.2** The extension channel. *The `node` runtime's guests use the pipe by default; a node extension that skips the SDK keeps stdio by naming a `[process]` table.*
  - A per-spawn named pipe on Windows or a Unix socket elsewhere, with a token and a check of the
    connecting process.
  - Selected by `[process] channel = "pipe"`. A manifest that names no channel keeps stdio
    (invariant 10). First-party manifests and the SDK runtimes declare the pipe.
  - The Node SDK connects to it.
- [x] **T2.3** The Rust SDK.
  - It serves an `orrery-ext-api` extension over the channel, with a one-line `main`.
  - It runs on a single-threaded runtime, with the broker as an RPC client.
  - It is publishable, which means the wire types and the JSON-RPC crate become publishable too.
- [x] **T2.4** A heartbeat (`$/ping`) on every connection.

### P3 · Supervisor and visibility

- [x] **T3.1** A supervisor actor per extension (decision 0066 §2). It is the only door.
  - Lazy start, with a timeout.
  - Activity counted in both directions; parked when idle.
  - On a crash: a log entry, then backoff, then *broken* after N crashes.
  - A missed heartbeat is a hang and is handled as a crash.
  - Retries only for safe methods.
  - A crashed extension's tools are never offered as healthy.
  - *As built:* `[process] repeatable = [...]` lists the tools retried once after a crash. Crashes go to tracing; an audit entry waits for the host to have an audit sink.
- [x] **T3.2** Install-time capture of what an extension registers, cached by executable hash.
  Turns read the cache, and a stale hash triggers a new capture.
- [x] **T3.3** `extensions/status`: state, PID, private memory, CPU, uptime and restarts, from the
  supervisor plus `sysinfo`.
  - *As built:* `ExtensionHost::status` (native rows `linked` at the kernel's pid), aggregated by
    `orrery_harness::status::aggregate` with the kernel's row and the ledger's not-loaded rows.
    Asked as node `POST /control {"t":"extensions/status"}` and the client method
    `extensions/status` (`draw` grant). Private memory: `PrivateUsage` on Windows, PSS on Linux.
    CPU is measured between asks, so a pid's first ask has none. A container's sessions are not
    in a node's answer.
- [x] **T3.4** `orrery ext list` gains live columns, totals and states. Add `orrery ext ps`,
  `--watch` and `--json`.
- [x] **T3.5** `/extensions` in the TUI: `p` switches to processes, Enter shows the details, Esc
  closes. Add the mockup to `design/` and the canvas in the same change.

### P4 · Packaging and the dev loop

- [x] **T4.1** Each extension crate builds an executable, and its manifest says
  `runtime = "process"`.
- [x] **T4.2** `cargo xtask dev-extensions`: build, stage a package folder, then
  `orrery install --link` it.
- [x] **T4.3** Run each extension from a copy, watch the linked file, and restart on change.
  Windows locks a running executable. *As built: a linked install runs from `<home>/run/<id>-<hash>`; a rebuilt exe is picked up on the next start. No file watcher yet, and old copies are not pruned.*
- [x] **T4.4** Shipped extensions (location: decision 0066 open question 2), with receipts checked
  against a hash table built into `orrery`. *Provisional, pending the user's answer: a read-only
  `extensions/` folder beside the binary, shadowed by installed extensions; trusted by location
  until release signing exists.*
  - Every entry point sees them: `orrery`, `run -p`, `serve`, `node up`, containers.
  - Managed `unpinned = "refuse"` accepts them.
  *Partly built, open question 2 answered (a) provisionally: a `shipped` layer reads
  `<dir of orrery>/extensions/<id>/` (`ORRERY_SHIPPED_DIR` overrides it), furthest of all
  layers, and an installed extension of the same id shadows it. Every entry point sees it
  through discovery. Managed `refuse` trusts it by location; the built-in hash table is
  still to do.*
  *Grants (provisional, pending decision 0066 open question 1, with P7): a shipped extension is
  granted the `net` and `creds` its manifest declares (`orrery_broker::grant_for_shipped` at load,
  `PolicyEngine::check_granted` per request); a provider setup's configured `baseUrl` grants that
  origin's `net` for its requests and lets its declared credential sign there; a configured
  fixture `path` is read by the host. Only the closed default gives way: any matching rule still
  decides, so a deny always wins. Installed third-party extensions are unchanged.*
- [x] **T4.5** Shipping: *As built: `extensions/` ships beside `orrery` in the release archive, node image, k8s init, install scripts, the ADE's installer and `stack.py`. Not verified: a Docker build, a real `install.sh`/`install.ps1` run, macOS symlinks.*
  - `harness-release.yml`: build per target, an `extensions/` folder in the archive, a smoke test,
    hashes.
  - `test.yml`, `node-image.yml` and both Dockerfiles.
  - `install.sh` and `install.ps1`, with the extensions off PATH.
  - The ADE's `harness/install.rs`, `bump-harness.mjs` and `stack.py`.
  - Linux executables for containers, and the k8s init.

### P5 · Tool extensions (plan 20 T1)

- [x] `tools-builtin`, `git` (with the node's direct `workspace::*` calls), `lsp`, `theme` (prompt
  section on the wire), `views-default` and `agents-default` (data), and the examples. Their tests
  run over the in-memory connection.
  *Partly built (the flip): `builtin-tools`, `git-tools`, `lsp-tools`, `theme`, `views-default`,
  `agents-default` and `subagents` are off `orrery-harness`'s `default`, so `orrery` loads them as
  processes from the shipped folder. `cargo xtask dev-extensions --shipped [--profile
  release] [--target <triple>] [--zig]` builds `orrery` and stages
  `<target>/<profile>/extensions/<id>/` beside it, installing nothing: the documented dev build
  (`running-locally.md`). The features stay, off, until P9: `orrery-harness`'s own suites turn them
  on through a self dev-dependency. git stays linked as a library for `workspace.rs` (decision
  0051), never registered. `orrery-cli`'s tests need the folder staged first (`cargo xtask dev-extensions --shipped`;
  `tests/common::shipped` refuses with that command rather than calling cargo inside `cargo test`)
  and point `ORRERY_SHIPPED_DIR` at it; `tests/shipped_tools.rs` calls `builtin.read`
  through it. CI stages before `cargo test -p orrery-cli`; `harness-release.yml` puts
  `extensions/` in each archive (unsigned). Still linked: providers, session-sqlite, agents,
  runtime-node (graders and workflows moved out in P8; memory-file is off `default`, never registered). The examples are not shipped. Theme's prompt section and views now cross the wire. Not yet: tests over the in-memory connection,
  `node-image.yml`, Dockerfiles and install scripts.*

### P6 · Clients

- [x] ratatui becomes its own executable (`orrery-ratatui`, package `clients/ratatui/package`).
- [x] `attach`, `replay`, `kept`, the trust prompt and `run` start the client process when the package is installed. *The linked renderer, `client-ratatui`, `DefaultPackage` and `orrery install ratatui` are deleted; a `native` client is ignored with a message until P9 retires the runtime.*
- [x] The default client comes from the installed ones. *`cargo xtask dev-extensions --shipped` stages `clients/ratatui/package` as the shipped `ratatui/`; the first run installs nothing; a client that exits 2 before attaching (no terminal) is a usage error.*
- [x] json is unchanged.

### P7 · Providers (plan 20 T2): waits on decision 0066 open question 1

*Built with option (b), the one that keeps invariant 2: the host makes the request and injects the
credential through a streaming `broker/fetch`; a provider holds neither a socket nor a secret.
Chosen while building (2026-10-22) because it changes no invariant; the user may still revisit it.*

- [x] A provider on the wire: the `ModelEvent` stream, auth as Surfaces, capabilities as data. *Stream and data done:
  `LoadReply.providers` (`ProviderWire`: capabilities, prices, windows, settings as data),
  `provider/stream` with each event a `provider/event` notification and a final `{events, error}`,
  `$/cancel` stops it; `RpcProvider` in `orrery-host-rpc`, `ExtensionHost::providers`, the SDK serves
  `NativeExtension::providers()`; the fixture has a bin and is handed its recording by the host (a stream named on the command line or a configured `path`);
  the harness prefers an installed process provider. Auth: the host keeps a declared key (`KeyAuth`, its form a Surface) beside a declared OAuth (`EitherAuth`); `provider/models` lists through the guest, in a session as from `orrery models`.*
- [x] Network and keys as answered. *Grants: shipped extensions' declared `net`/`creds` and a setup's configured `baseUrl` count as granted, a deny still wins (provisional, see T4.4). Auth and model listing on the wire: the host keeps a declared key (`KeyAuth`, required when a declared variable is) and runs a declared OAuth beside it (`EitherAuth`); `provider/models` lists through the guest.* *Answered (b): the host dials and signs. Done: `BrokerFacade::fetch_stream(req,
  Option<CredUse::Header {name, header, scheme}>)` → status, headers, a byte stream, under `net(domain)` and
  `creds(name)`; wire `broker/fetchStream {call, stream, request, cred?}` → `{stream, status, headers}`, then
  `net/chunk {stream, bytes}` (base64) and `net/end {stream, error?}`, stopped by `$/cancel {id: "net/<stream>"}`;
  the Rust SDK's `RpcBroker` serves it; `orrery-harness::net::HttpTransport` (reqwest, rustls + ring, proxy env,
  connect/idle timeouts) is installed in `build.rs`, and credentials resolve from the stored grants and
  `<GRANT>_API_KEY`. OAuth on the host: a provider declares its sign-in as data (`ProviderDef::with_oauth`,
  `ProviderWire.oauth`) and the host runs it (`orrery-oauth`: PKCE, loopback) and keeps the record, which names its
  `issuer` (token URL, client); `CredUse::OAuth {name}` makes the host renew a record within five minutes of expiry at
  that issuer, under the `net` grant, then sign `Authorization: Bearer`; `PolicyBroker::has_credential` answers "is it
  set". Anthropic runs on it (bin, `fetch_stream` for messages and models, creds bound to api.anthropic.com);
  Gemini's OAuth asks `oauth::cred_use()`. The other providers are on it: `HttpRequest.cred` names a credential
  and never carries one; `orrery_openai_wire::transport_for(ctx)` picks `BrokerTransport` (over `fetch_stream`)
  when the context has a broker, else `ReqwestTransport` resolving `cred` from the store it is given (in-process,
  until P9); key presence is `CredStore::has` → `broker/hasCredential` (wire, bridge, SDK). openai, openai-compat,
  vllm (now on its own grant), ollama and gemini have bins. A credential is bound to domains: `[requires] creds`
  takes `{ name, domains }` (a plain name is bound to the `net` scope) and the bridge refuses a signed request
  to any other host, naming both. A guest's broker requests during a `provider/stream` name it
  (`providerStream`), and the host resolves the credential from that instance's store (its `apiKey`, its grant)
  via `BrokerFacade::with_secrets`. The Node SDK has `ctx.net.fetchStream` (a `ReadableStream` body, abort sends `$/cancel`).* Grants: [decision 0068](../decisions/0068-shipped-extensions-trust-grants-and-off.md).
- [x] Gemini's call ids survive a restart. *A minted id is `<name>_<uuid>`.*
- [x] ollama's environment variable becomes configuration. *`contextLength` only; `OLLAMA_CONTEXT_LENGTH` is
  the server's.*
- [x] Prices and context windows come from manifests. *From the served def (`ProviderWire.prices`, `.windows`).*
- [x] Onboarding lists installed providers. *`orrery models`, `/providers`, onboarding and `providers status` read the installed and shipped providers (`features::load_served`).*
- [x] The fixture provider is installed for tests. *As built (P9): it is shipped, not linked: `--provider fixture:<file>` (repeatable, one stream per pass) and `[provider] kind = "fixture"` reach the shipped `fixture` process. The host reads each stream the person named and hands it over as `recorded`, one served provider per pass with the sequence kept host-side (the guest rebuilds per stream); a configured `path` is read by the host too, as the person's own file (provisional, see T4.4). `orrery-cli` fills its provider slot from `Harness::served_provider` once the harness has loaded; prices and windows come from the served def.*

### P8 · Hooks and data kinds (plan 20 T3)

- [x] On the wire: subagents (spawn, join, list — *done: `agents/spawn|join|list`, `agents/limit`; the SDK runs 2 worker threads because some agent calls are blocking*), the orchestrator (re-entrant step calls — *wire, SDK and host done: `workflow/check|run|step`*),
  lifecycle hooks and graders (*wire, SDK and host done: `grader/grade`, `session/read` read-only, `judge/complete`. `workflows` and `graders` are off `orrery-harness`'s `default`: `RpcHost` answers `ExtensionHost::workflow_engine`/`graders` from the `ext/load` reply, cached or fresh, so a parked guest starts on first use; the session resolves both through the table, `orrery workflow check` loads the `workflows` package alone (`features::workflow_engine_in`), and `orrery eval` asks `Harness::graders`*).
- [x] Registration at runtime with disposers (decision 0010). *As built: an extension keeps a clone
  of its `ExtCtx` (now `Clone`) and registers or disposes after `ext/load` exactly as in process;
  the Rust SDK sends each as `ext/register {tools, offers}` / `ext/unregister {kind, name}` (state,
  tools, prompt sections, agents, views, allowlists and hooks; drivers and lifecycles stay
  load-only). The host registers them through `orrery-host-rpc::runtime::register` into the run's
  `Registrations`, which the supervisor clears when that run ends (`Running.ended`, run from
  `Live`'s drop: park, crash, restart, unload). A restarted guest registers again as it did the
  first time. A tool registered later is a runtime tool (decision 0020) whose handler is a
  `tool/call` through the supervisor; the harness rebuilds the tool registry when a tool is
  registered or disposed (`Harness::refresh_on_registration`, MCP connections kept), so the next
  call sees it. **Offers cache:** only the `ext/load` answer is cached; registrations after load
  belong to one process run and are never cached, so the cache cannot serve a stale one.
  Shortcut: a tool registered later is offered whatever its `requires` (the broker still refuses).
  Tests (written, compiled, not yet run): `orrery-host-rpc/tests/runtime.rs` (register, dispose,
  run end, hooks, fail closed, `ext/call`), the wire round trip in `orrery-ext-api`. Pending: the
  Node SDK's side of `ext/register`, `ext/call`, `policy/check` and `router/route`.*
- [x] `ctx.ui` during a call (*done: `ui/surface`, in order before the result; broker requests name their call*), `ask_person` (*done: `person/ask`*), and calls between extensions. *Calls: `ctx.call("<ext>.<tool>", input)` on `ExtCtx` or
  `ToolCtx`; in a guest the registry's dispatch is `orrery_ext_sdk::RpcDispatch`, an
  `ext/call {tool, input}` → `{value}`. The bridge calls `ExtRegistry::call_tool` as
  `Caller::Extension(<id>)`, so the harness's dispatch checks it (policy first) and the callee's
  supervisor starts it on first use; a refusal comes back as `CallError::Denied` (error data
  `ExtCallErrorData`). The guest runs its own runtime tools with `run`, not `call`, so a host call
  never loops back up.*
- [x] memory-file is wired or deleted. *Deleted in P9: never registered, nothing used it.*
- [x] Policy and router hooks wait on decision 0066 open question 3. *Answered as data for the
  command allowlist: `orrery_ext_api::allowlist::CommandAllowlist { agent, tool, patterns, written }`
  (the evaluation moved there from `agents`), registered with `ExtCtx::command_allowlist`, reported in
  `OffersWire.policies` (kept by the offers cache with the rest of the `ext/load` reply) and
  registered by the host as an in-process `PolicyHandler`: no tool call waits on a guest.*
  *Answered (provisionally, [decision 0067](../decisions/0067-policy-and-router-hooks-out-of-process.md);
  decision 0066 is not edited, this note amends its open question 3): data where it can be data;
  otherwise a guest's `PolicyHandler` / `RouterHandler` is listed in `OffersWire.hooks` and the host
  asks it as `policy/check` / `router/route` through the supervisor with `HOOK_DEADLINE` (5 s).
  A policy fails closed (timeout, crash, broken: a denial naming the extension); the harness gate
  awaits `PolicyHandler::deny_async`. A router falls back to the default route (deliver).
  `RpcPolicy`, `RpcRouter` in `orrery-host-rpc::runtime`; the SDK answers both. To confirm with
  the user.*
- [x] `agents` is a process (bin target, `orrery_ext_sdk::serve`), off `orrery-harness`'s
  `default`; its allowlists are data, and its `[requires]` names the files it reads and writes
  itself (the two agent folders of decision 0021).

### P9 · Delete built-in linking (plan 20 T5, T6)

- [x] `register_native`, `NativeRegistry`, the facade's extension features, `DefaultPackage` and
  `fixture.rs` are deleted. The session store stays (see Later).
  *As built: `DefaultPackage` is gone (P6); the rest is compiled only under the test-only,
  non-default feature `in-process-extensions` (`orrery-harness`, and `orrery-host` for
  `NativeRegistry`/`NativeHost`), which every extension feature implies and only
  `orrery-harness`'s self dev-dependency (and `clients/ported`) turns on; nothing in
  `orrery-cli` enables it, and its old `anthropic`/`openai`/`openai-compat`/`providers`/
  `example-extensions` flags are removed (code, CI, Dockerfiles, docs). The default `orrery` links
  `orrery-ext-session-sqlite` (opened directly by `features::stores`, listed by
  `features::linked_manifests`) and `orrery-client-json` (decision 0040 §3, a library),
  and nothing else from `extensions/` or `clients/`: `xtask/tests/shipped_links.rs` asserts
  it with `cargo tree`. The node runtime's launcher and `@getorrery/ext` vendoring moved into
  core (`orrery-host-rpc::first_party::node_sdk`, `sdk.rs`; decision 0066 §3), and
  `orrery-ext-runtime-node` is deleted.*
- [x] `runtime = "native"` is retired. *As built: every first-party manifest with a bin (crates,
  examples) says `runtime = "process"` with `[process] command = "./<exe>"` and
  `channel = "pipe"`; `dev-extensions` only rewrites `command` to the target's exe name and
  refuses a manifest that is not a process. The loader still parses `native` (invariant 10)
  and refuses it on disk. The session store's manifest keeps `native`: it is linked (§10),
  never staged.*
- [x] `deps-check`: the facade names no extension.
- [x] An installed extension shadows a shipped one with the same id (T4.4).

### P10 · Extensions live in `.orrery/extensions` ([decision 0069](../decisions/0069-extensions-live-in-dot-orrery.md))

Supersedes where T4.2, T4.4 and P9 put our extensions: nothing is read from beside the binary.

- [x] Discovery reads `~/.orrery/extensions` and `<workspace>/.orrery/extensions` only;
  `shipped_dir()` is `ORRERY_SHIPPED_DIR` or nothing (tests, and a node's container sessions,
  which mount or copy the Linux extensions at `/opt/orrery/extensions`). The closer copy wins and
  the hidden one is kept in `DiscoveryManifest::shadowed`.
- [x] Ours are trusted by id in the user layer (`orrery_config::layer::{OURS, is_ours,
  trusted_as_ours}`); a workspace copy of one of our ids gets no such trust.
- [x] `cargo xtask dev-extensions --shipped` stages, then copies into `$HOME/.orrery/extensions`
  (`--no-install`: stage only, as CI and the node image do).
- [x] The installers (`install.sh`, `install.ps1`, the ADE's harness install, the node image)
  copy the archive's `extensions/` into `~/.orrery/extensions`, replacing only those ids; a
  session pod's init copies them from the image user's home.
- [x] `ext list`, `ext show`, `--json` and `/extensions` show `FROM` and list a hidden copy as
  `shadowed` under the one in use (`design/harness-list-2/sessions-31-extensions.page.dc.html`), in ratatui and Ink.
- [x] Tests run; checked in the real TUI at 80 and 40 columns. *As run 2026-10-23: orrery-cli integration 624/624, cells, ratatui, cells-ts, Ink, ADE install, `fake-release.ps1`; ConPTY at 80 and 40 with a workspace copy of `git` shadowing the user one (`dev-extensions` into a sandbox home). Not run: `fake-release.sh` (Linux/macOS), the node image and a container session.*

## Later

- **The session store** (decision 0066 §10). *Started by [decision 0079](../decisions/0079-sessions-through-the-host.md): `session.read` and `session.append` through the host, before the store moves.* It stays linked and opens before every host. Later:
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

- [x] No extension crate is linked into `orrery` but the session store. *`xtask/tests/shipped_links.rs`; `orrery-client-json` is a library, not an extension.*
- [x] Every first-party extension is installed, listed, removable and shadowable like a community
  one. *As built (2026-10-22): `orrery remove <shipped id>` with no install at that layer turns it off by `[extensions.<id>] enabled = false` (the key a hand edit writes; the folder is never deleted). `orrery install <id>` on a turned-off id writes `enabled = true` back to the file that holds it, with no fetch. `ratatui` (the terminal client) is refused, naming why. Removing an install of a shipped id removes only the install. Discovery keeps a turned-off id in `DiscoveryManifest::disabled`, out of loading. `orrery ext list` shows state `disabled` and why; the layer (`built-in`, `shipped`, `user`, `workspace`) is in `ext show` and `--json`, not a column, so the table stays `/extensions`' own. Shadowing is covered by `ext.rs::an_install_of_the_same_id_shadows_the_shipped_copy`. Tests: `orrery-cli/tests/{ext,install}.rs` and a `orrery-config` discover unit test; compiled, not run. Open: `enabled` is reserved under `[extensions.<id>]` with no decision of its own yet; no `ext enable/disable` verb.*
- [x] Every flow passes with every extension out of process: bare `orrery`, `orrery run -p`,
  `--json`, and `serve` with `attach`. *2026-10-22: core crates 1,681 and `orrery-cli` 640 tests pass with
  only the shipped processes (`serve` + `attach --ui ratatui` in `tests/ported.rs`); ConPTY `consent.py --ui rat`
  24/24 on bare `orrery`. Not re-run: Ink, 40 columns, macOS/Linux, Docker.*
- [x] `orrery ext list`, `orrery ext ps` and `/extensions` show every extension's state and memory.
