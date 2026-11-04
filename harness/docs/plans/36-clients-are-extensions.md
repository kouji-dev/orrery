# 36 · Clients are extensions

**Goal.** One system extends a harness. A package declares `clients`,
`elements`, tools and commands in one `orrery.toml`; `orrery install` pins,
grants and contains it. ratatui is such a package, installed by default; Ink is
another; a third party ships a terminal UI the same way. The kernel keeps only
its json output. `--ui`, `[ui] default` and the role decide which client runs;
a client declares what it draws, and what it lacks falls back safely and is
reported. Decisions
[0037](../decisions/0037-a-client-is-an-extension.md),
[0038](../decisions/0038-the-client-role-on-the-wire.md),
[0039](../decisions/0039-extensions-provide-elements.md),
[0040](../decisions/0040-choosing-a-client-and-what-it-must-draw.md),
[0041](../decisions/0041-consent-as-built-and-who-answers.md),
[0042](../decisions/0042-required-elements-no-fallback.md) (every Tier 1 element required; no fallback).

**Covers.** vision §1 (one mechanism), §2 rows *UI* and *Extensions*; plan 19 §C
finished; plan 27's "UI-element registry".

**Crates.** `orrery-ext-api` (manifest `clients`, `elements`, `[grants] client`,
`orrery-client/1` types), `orrery-host-rpc` (the client role), `orrery-client-host`
(adapters, catalog fed by the registry, resolution order), `orrery-harness`
(stops registering clients), `orrery-cli` (`--ui`, `[ui] default`, install,
json output), `clients/ratatui` and `clients/ink` (packages), `clients/json`
(folded into the kernel's output), `orrery-client-spec` (removed).

**Depends on.** [Plan 37](37-consent-flow.md) for task 9 only (built).

## Impact check

| | |
|---|---|
| Levels | UI, Extensions, Config |
| Invariants | 2 and 12 clarified by 0037 §7 (no loosening); 1 (grants), 4, 9, 10 kept |
| Decisions amended | 0002 §2/§5 and 0037 §3 (by 0040); 0007 (by 0039); 0016 (by 0037, 0038); plan 19 §C |
| Breaks one? | No. The changed rules are changed by the decisions that name them |

**UX check.**
- Unchanged for ratatui and Ink: same frames, same cells, same keys.
- `--ui x` not installed, or `[ui] default` not installed, quits with
  `client "x" is not installed — orrery install <source>`.
- No client at a terminal quits with `no client installed — orrery install
  ratatui, or set [ui] default`.
- Several clients fit: one line names the pick and how to change it.
- A client missing any Tier 1 element is refused at install and at attach,
  the error naming it and saying to implement it (scope change 2026-09-30,
  see State; this replaced one line at attach and the safe default).
- Verified in the real TUI, ratatui and Ink, before done.

**DX check.**
- `orrery ext show <id>` lists clients, elements, grants and what a client
  does not draw.
- The name `clients` matches `tools`.
- A `[ui.<id>]` table fails with the fix: "declare it in an extension: see
  extensions/README.md".
- `extensions/examples/` gains a client + tools package (Node) with its
  fixtures (`node-client`). It draws every required element; the error for a
  missing one is shown by a test fixture copy, not the tutorial.
- An element's fallback is data, not code.

**Both modes.**
- Interactive: bare `orrery` (ratatui chosen as the first `human` client),
  `--ui ink`, `[ui] default = "ink"`, through ConPTY.
- Non-interactive: `run -p`, `--json` with no client installed (kernel json),
  `serve` + `attach`.
- Config both routes: `[ui] default` written by hand does what `--ui` does.

## Tasks

Each begins with a failing test.

1. **Manifest.** `provides.clients` (id, label, role, entry, the element ids
   drawn), `provides.elements`, `[grants] client` (`draw`, `consent`, `tty`);
   validation errors that name the fix.
2. **Client role in the host.** Spawn per role, `tty` inherited, channel on
   `ORRERY_ENDPOINT`; `client/attach`, `client/frames`, `control/*`,
   `state/watch` (0038); a method outside the grant is refused naming it.
3. **Linked clients.** In-process channel with the same messages; `Frames` and
   `Control` become adapters.
4. **json into the kernel.** `orrery-client-json` becomes the kernel's machine
   output with no manifest; `--json` and `run -p` work with no extension
   installed (0040 §3).
5. **Choosing a client.** `ClientCatalog` reads registered `clients`; the order
   of 0040 §2 (`--ui` → `[ui] default` → first by id of the fitting role →
   error); the notice when several fit; `[ui.<id>]` errors. Tests for each
   step, and that the file alone reproduces `--ui`.
6. **ratatui and Ink as packages.** `native` and `node`; `client.toml` becomes
   `orrery.toml`; ratatui installed by default on first run and by the
   installer; the facade registers nothing by hand.
7. **What a client draws.** Required-to-run set refused at install and
   attach; capability elements checked against fixtures; the warning at
   install, the line at attach, the safe defaults of 0040 §4 (`trust`,
   `exit`, `toast`, `notify`, `retry`, `update`, `mode`).
8. **Elements.** Registry, element ids in `client/attach`, fallback path,
   refusal of Tier 1 ids (0039); conformance runner at install.
9. **Consent for clients.** After plan 37: only a client drawing `consent`
   and holding the grant may answer (0041 §2); none able → immediate denial
   naming why (0041 §3); the managed clamp can refuse the grant.
10. **SDKs.** `defineClient` in `@getorrery/ext`; `@getorrery/client` on
    `orrery-client/1`; typegen.
11. **Example.** The client + tools package under `extensions/examples/`, in
    the tutorial.
12. **Verify.** ConPTY ratatui and Ink at 100 and 40 columns, mono; `run -p`,
    `--json`, `serve` + `attach`; a Node client killed → the kernel lives and
    the child is gone; the example client's warnings; docs (`vision.md` §2,
    `plans/00-overview`, `README`, `manual-testing` checklists).

## State

**Scope change, 2026-09-30 (from the user, after tasks 1-10 landed).** It
overrides what 0039 §2, 0040 §4-5 and the task 7/8 notes below describe; it is
now [decision 0042](../decisions/0042-required-elements-no-fallback.md).

- **No element fallbacks.** Nothing sends a provided element's `fallback` to a
  client that does not draw it. `[[provides.elements]]` still declares one (a
  core element id, validated at install) and `ElementRegistry::fallback_for`
  still answers, as data; the host does not act on it. The fallback sending
  that gap 1 would have added was **not built** (started, then reverted).
- **Every Tier 1 element is required of a client**, `consent` included:
  `layout`, `banner`, `thread`, `message`, `dock`, `input`, `footer`,
  `status`, `overlay`, `dock`, `consent`, `trust`, `toast`, `retry`, `update`,
  `exit`, `notify`, `mode` (**decision 0042**, 17 elements; `fullscreen` stays
  chrome an extension may not provide, but is not required). One missing is an
  error at install, registration and attach: `client "x" does not draw
  <ids> — implement them (see extensions/README.md, "Writing a client")`. The
  capability tier, the safe defaults, the install warning for
  them, `AttachResult.missing` and the attach line are deleted
  (`elements::CAPABILITY`, `safe_default`, `attach_line`).
- **Tier 2 extension elements are as they were**: a claim nothing defines, or
  one failing its fixture, counts as not drawn and is warned; no fallback is
  sent.
- **ratatui and Ink** now declare 18 elements (`banner`, `dock`, `overlay`
  added to the 15); their suites prove each from the design's props fixtures
  (`layout`, `fullscreen`, `overlay` have no props).
- **Gap 4 (the attach notice) is moot** and removed: nothing is left to say
  (`client/notice`, `onNotice` and their tests were built, then deleted).
- **Kept:** choosing a client when none is named (first installed by id of the
  fitting role, 0040 §2).

**Gaps closed, 2026-09-30 (plan-36 follow-up).**

1. *Fallback* - dropped by the scope change above.
2. *Install-time conformance.* A `[[provides.clients]]` may set
   `fixtures = "<dir>"` (one `<element>.json` per claim, `{base, states}` or
   `{props}`). `orrery install` places and verifies the package, then - through
   a new `PackageHooks::probe_clients`, run only after verification like
   `post_install` - starts each such client in **probe mode**
   (`ORRERY_CONFORMANCE=1`, stdio) and sends one JSON line per case; the client
   answers `{element, case, ok, error?}` (`defineClient({ draw })` does it in
   Node). A failed claim on a required element refuses the install and takes
   the package back out; any other failed claim installs with a warning and is
   recorded in `<layer>/registry/conformance/<id>.json`, which attach reads
   (`ui::register_declared_at`) so the claim is not held. A claim with no
   fixture is not run; a client that never answers is refused (20 s, or
   `ORRERY_PROBE_TIMEOUT_MS`); the client's stderr tail is in the message.
   First-party clients carry no `fixtures` (their suites prove them); a
   `native` package has nothing to spawn. Code: `orrery_ext_api::elements`
   (`probe_cases`, `judge`, `proven_draws`, `Proof`),
   `orrery_harness::client::probe_client`, `orrery_registry::Installer`,
   `orrery-cli` `ClientProbe`. Tests: `orrery-ext-api --test elements` and
   `--test manifest`, `orrery-cli --test client_draws` (real node client), the
   SDK `client.test.mjs` (probe mode).
3. *`serve` + `attach` HTTP clients.* **Route chosen: declare at attach on the
   event subscription**, `GET /events?client=<name>&draws=<id>,<id>,...` (the
   HTTP equivalent of `client/attach`; its life is the subscription's, so the
   entry on the consent board leaves when the stream drops), not a separate
   control message. `orrery-transport`'s `HttpConfig.gate: AttachGate`;
   `orrery-cli` `ui::HttpGate`. A declared client is held to the required set
   (403 naming the elements) and put on the consent board (able only if not
   refused by a managed `refuse_grants`). **One that declares nothing is
   allowed as a view-only watcher and cannot answer consent** (the json
   attach, curl): `serve`'s prompter denies at once, naming that nothing
   declared `consent`. `@getorrery/client`'s `AguiSession.declare(client, draws)`
   sends it; Ink does so over HTTP (`src/draws.ts`, checked equal to its
   manifest). `serve` no longer fails on a retired `[ui.<id>]` table
   (`ui::known_elements`). Tests: `orrery-cli --test consent_serve`,
   `clients/sdk-ts` `declare.test.ts`, Ink `draws.test.tsx`.
4. *Attach notice inside the UI* - moot (scope change); removed.
5. *Bare `orrery` piped, machine role, nothing to do.* With no client named
   (`--ui`, `[ui] default`, `--json`), a pipe picks the machine role (the
   kernel's json, 0040 §2.3); if it then renders nothing - stdin empty - it
   exits **2** with `no prompt on stdin: ... orrery run -p`, stdout untouched.
   With a prompt on stdin it prints the kernel json as before. Tests:
   `orrery-cli --test clients` (2 new).

Also fixed on the way: **`@getorrery/ext` vendored without `client.mjs`** -
`index.mjs` re-exports it, so every node extension installed through the
binary failed `ERR_MODULE_NOT_FOUND` (test `every_module_of_the_sdk_is_carried`
in `orrery-ext-runtime-node`); a client exiting non-zero (killed, or failed)
is now said, `client "x" exited (<status>); the session is kept`, even for a
`tty` client with no stderr.

**Task 11, done.** `extensions/examples/node-client/`: one package - a client
(`client.mjs`, `defineClient`, draws all 18 Tier 1 elements + `example.note`,
answers an ask by key), two tools (`word_count`, `slug`, `defineExtension`),
one element (`example.note`, fallback `text`), `fixtures/`, a README; the
tutorial is `extensions/README.md` "A client, and an element" (the
`[ui.<id>]` retired message points at it). Tests: `node --test
test/example.test.mjs` and `orrery-cli --test example_client` (real binary:
install passes its fixtures, `ext show`, a turn, an ask answered, a copy
missing `mode` refused naming it, a failing fixture refused).

**Task 12, verified** (fixture provider; ConPTY via pywinpty + pyte; the
debug binary): see the numbers in `.claude/skills/manual-testing/LOG.md`
(2026-09-30). `consent.py --ui both` and `sub_agents.py --ui both`, each at 100
columns and at 40 mono (ratatui and Ink); `run -p`, `run -p --json` (no client
installed), bare piped `orrery` (nothing on stdin exits 2 with the message; a
prompt prints the kernel json), `serve` + `attach` over the pipe; a Node client
killed by PID (`orrery` exits non-zero and says `client "example" exited
(...)`, no child left) and the kernel killed by PID (the client is gone). HTTP
attach and declared clients are `orrery-cli --test serve` and `--test
consent_serve`. Docs: `vision.md` §2 UI and Extensions rows, `plans/00-overview`
State, `docs/README` index, the manual-testing checklists and `LOG.md`.

**Environment note.** `orrery-cli`'s `serve` tests read the real `~/.orrery`
when a test passes no home; a leftover `[ui.ink]` table there (retired by task
6) fails every `attach` with `[ui.ink] is retired`. Run them with a clean
`HOME`/`USERPROFILE`/`ProgramData`, or delete the table.

**Decisions still to write (the executor does not write decisions).** 0042
took the scope change and the required set. Open: (1) the manifest key
`fixtures` and the install-time probe (`orrery-conformance/1`:
`ORRERY_CONFORMANCE=1`, JSON lines over the client's stdio, the record in
`<layer>/registry/conformance/<id>.json`); (2) `GET /events?client=&draws=` as
the HTTP client's attach, and whether a client that declares nothing may watch
(built: yes, view-only, never answers consent); (3) 0041 §2-3's "no consent
screen" denial is now unreachable for a declared client (only the missing
grant, a managed refusal, or an undeclared HTTP client denies); (4) Tier 2
extension elements (0042's open question, unchanged: nothing sends a
fallback); (5) `vision.md`'s decision index rows for 0039 and 0040 still carry
the capability tier, and 0042 has no row.

**Earlier State (tasks 1-10), kept as the record; where it describes
fallbacks, safe defaults, the capability tier, the attach line or
`AttachResult.missing`, the scope change above supersedes it.**

**Done (tasks 1, 2, 3, 4, 5), 2026-09-30.**

- **1 Manifest.** `[[provides.clients]]` (`id`, `label`, `role`, `entry`,
  `draws`), `[[provides.elements]]` (`id`, `props`, `fallback`, `fixture`),
  `[grants] client` (`draw`, `consent`, `tty`) in `orrery-ext-api::manifest`;
  `ManifestError::Invalid` names the entry and the fix. Tests:
  `orrery-ext-api/tests/manifest.rs`.
- **4 json in the kernel.** `orrery-client-json` is a non-optional dependency
  of `orrery-harness`, registered unconditionally and marked `builtin`;
  the `client-json` feature is gone. Test: `orrery-harness/tests/kernel_json.rs`.
- **5 Choosing.** `ClientCatalog::resolve` (0040 §2) with `Picked.notice`,
  `ResolveError`; `orrery-cli/src/ui.rs` fills the catalog from installed
  manifests and reads `[ui] default`. Tests: `orrery-client-host` lib,
  `orrery-cli` `ui::` unit tests, `orrery-cli/tests/clients.rs`.
  ratatui is registered by the facade through the same catalog path, no
  special case.

- **2 Client role in the host.** `orrery_ext_api::client` holds the
  `orrery-client/1` types, `required_grant` and `check` (a method outside the
  grant is refused naming it and the `[grants]` fix; code `-32001`).
  `orrery-host-rpc::client`: `client_command` (the runtime's launcher with the
  client's own `entry`, via `LaunchCtx::with_entry`) and `ClientProcess`
  (contained like any extension; `tty` inherits stdio, otherwise stdio is the
  channel). `orrery-client-host::wire::serve` is the host end. `orrery-cli`
  `interactive::packaged` starts a package client: with `tty` a loopback
  socket in `ORRERY_ENDPOINT` (`tcp://127.0.0.1:port`, proved by
  `ORRERY_TOKEN` in `client/attach`), else `ORRERY_ENDPOINT=stdio`. It
  replaces task 5's "starting a package client is task 2" exit. A package of
  clients alone is not loaded as an extension guest
  (`ExtensionManifest::is_client_only`, `build.rs`). `orrery-jsonrpc` now
  delivers notifications one at a time in order (a frame stream is a stream).
  Tests: `orrery-ext-api/tests/client_wire.rs`, `orrery-host-rpc/tests/client_process.rs`,
  `orrery-client-host/tests/wire.rs`, `orrery-jsonrpc/tests/client.rs`
  (`notifications_arrive_in_order`), `orrery-cli/tests/clients.rs` (a real
  node client over stdio and over the socket, refusal by grant, exit before
  attach). ConPTY: bare `orrery` (ratatui) and a `tty` package client drove a
  fixture turn; killing the kernel by PID removed the client.
- **3 Linked clients.** `wire::link` joins `serve` and `connect` with an
  in-memory pipe; `RemoteFrames` / `RemoteControl` are `Frames` / `Control`
  over the channel. Bare `orrery` draws ratatui through it (`interactive::linked`),
  the renderer unchanged. `attach`, `replay`, `run` and `ask` still hand a
  renderer `Frames` and `NoControl` directly (no control to carry).

**Done (tasks 7, 8, 9 and the cleanup), 2026-09-30.**

- **7 What a client draws.** `orrery_ext_api::elements`: `REQUIRED_TO_RUN`,
  `CAPABILITY` (each with its safe default, 0040 §4), `CORE`, `assess`
  (`Assessment::refusal` / `warning` / `attach_line`). A client's `draws` now
  lists **every** element it implements, the required set included.
  - *Install* (`orrery-registry` `Installer::install`, before anything is
    placed): `check_package` refuses a client missing a required element
    (`RegistryError::Rejected`, names the elements and the `draws` fix) and
    returns warnings for capability gaps, which `orrery install` prints
    (`client "x" does not draw consent (every ask is denied), …`); the package
    is installed either way.
  - *Attach*: `interactive::dispatch` calls `ui::admit` before anything
    starts (a refusal exits 2 naming the elements; capability gaps print one
    stderr line before the client opens). `wire::serve` holds the client to
    `ServeOpts::with_draws`: what `client/attach` declares in `capabilities`
    wins, else the manifest's; a required element missing is refused with
    `-32002` (`wire::REFUSED`); `AttachResult.missing` lists the capability
    elements not drawn.
  - *When it matters*: the safe default's message names the element (the
    consent denial names `consent`).
  - `ratatui` and Ink manifests declare the full set (15 ids). Proof:
    `clients/ratatui/tests/draws.rs` (each claim renders from its
    `conformance/design/props` fixture; `CORE` equals cells' `ELEMENTS`),
    `clients/ink/test/draws.test.tsx`, `defaults.rs`
    `a_shipped_client_draws_everything`.
- **8 Elements.** `ElementRegistry` (`provides.elements`; one owner per id,
  shadowing refused, the 0039 open-question default). A `[[provides.elements]]`
  on a Tier 1 id (chrome, incl. `consent`, `trust`, `toast`, …) is refused at
  manifest parse, naming the host rule (invariant 12). The conformance runner
  at install (`check_package`): the fallback is a `CORE` element; the fixture
  exists, parses and carries `{ "props": {…} }` (or a list of them); when
  `props` names a schema, the fixture fits its `required` and property
  `type`s. Element ids reach the host in `client/attach` (`capabilities`),
  which is how a claim on a provided element is known
  (`ServeOpts::with_known`, `ClientCatalog::known`); a claim nothing defines
  counts as not drawn and is warned.
- **9 Consent for clients.** `orrery_client_host::Answerers`: each attached
  client registers `consent_verdict` (draws `consent` **and** holds the
  grant). `HubPrompter` denies at once, naming why, when clients are attached
  and none can answer: `no attached client can answer consent (client "x" has
  no consent screen)` (or `… does not hold the consent grant …`). A
  `control/consent` from a client without the screen is refused at the wire
  (`-32002`) and never reaches the kernel. **Managed clamp:** `[ui]
  refuse_grants = ["consent"]` in the managed layer removes the grant from
  every client (`ui::managed_refused_grants`); a value in any other layer is
  ignored. It is a hand-written key only (no flow writes it: it is policy).
  `wire::link_as` puts the linked ratatui behind the same rules as a spawned
  client.
- **Cleanup.** `orrery-client-spec`, `ClientKind::External`,
  `ClientDef::spec`, `ClientCatalog::register_described`,
  `interactive::external` and `ui::{probe,spawn}_client` are deleted.
- **`orrery ext show <id>`** lists CLIENTS (id, role, entry, how many
  elements drawn, and a `does not draw …` line), ELEMENTS (fallback,
  fixture) and GRANTS.
- **Bug fixed: bare `orrery` with no terminal.** A drawing client
  (`human`/`named`, linked) with stdin not a terminal quits before building a
  session: `no terminal to draw in: stdin is not a terminal … Use orrery run
  -p "...", --json, or orrery serve and orrery attach` (exit 2). It waited
  forever before. Machine role (`--json`, piped bare `orrery`) is unchanged
  (exits 0, silent).
- **Tests.** `orrery-ext-api --test elements` (13), `orrery-client-host
  --test wire` (12, 6 new) and lib (6), `orrery-cli --test client_draws`
  (13, real binary, real node client), `--test clients` (12, 1 new and the
  fixtures given `draws`), `--bins` `ui::` (12, 2 new), `defaults::` (5, 1
  new), `session::` (12, 1 new); `clients/ratatui --test draws` (3), Ink
  `draws.test.tsx` (2).
- **Verified in the real thing** (fixture provider, ConPTY): `consent.py`
  ratatui and Ink at 100 columns (24 checks each) and at 40 mono (24 each);
  `sub_agents.py` both clients at 100 and at 40 mono (25 each); `run -p` and
  `run -p --json` with ratatui installed; `--ui ratatui` with stdin closed
  exits 2 with the message; Ink installed from `pkg/` (its manifest passes
  the install check silently). A test node client missing `consent` (in its
  manifest, or declared at attach) has its asks denied at once naming `client
  "acme" has no consent screen`; missing the grant, naming the grant; under a
  managed `refuse_grants`, naming `managed`.

**Gaps (tasks 7, 8, 9).**

- The host does not run a *client* against the fixtures: a Node client's
  claims are checked for being defined (core or provided), and the first-party
  claims by their own suites. "A claim that fails its fixture counts as not
  drawn" holds for undefined ids only.
- The attach line is printed to stderr before the client opens; a `tty`
  client's alternate screen hides it (it stays in scrollback on exit). A
  client that wants it live reads `AttachResult.missing`.
- `serve` + `attach` clients (agui over HTTP) have no manifest: any attached
  one still counts as able to answer (decision 0041 as before).
- The fallback path is data plus registry lookups: nothing yet *sends* a
  provided element's `fallback` to a client that does not draw it (no
  extension emits a provided element today; the Tier 2 `custom` fallback
  still covers unknown ids).
- `ElementRegistry` is built per catalog in `ui::catalog`; `Contribution`
  ledger rows for clients and elements (`orrery-proto`) are still not added.
- Machine-role bare `orrery` with no terminal exits 0 silently.

**Done (tasks 6, 10), 2026-09-30.**

- **6 ratatui and Ink as packages.**
  - ratatui: `clients/ratatui/orrery.toml` (`runtime = "native"`, client `ratatui`
    role `human`, grants `draw consent tty`), embedded as
    `orrery_client_ratatui::host::MANIFEST`. `entry = "ratatui"` names the
    renderer the binary links: `features::native_client(entry)`. A `native`
    client resolves to `ClientKind::Native(declared, factory)` and is drawn in
    process through `wire::link`, as before. `features::register_clients`
    registers only json; ratatui is no longer registered by hand.
  - Installed by default: `orrery-cli/src/defaults.rs`. `layers::clients_for_a_person`
    (bare `orrery`, `attach`, `replay`; never `run` or `--json`) writes
    `~/.orrery/extensions/ratatui/orrery.toml` on the first run and records it
    in `~/.orrery/defaults-installed`, so `orrery remove ratatui` sticks.
    `orrery install ratatui` (a bare name a shipped package answers to, before
    any registry) writes it into the layer on purpose. The "installer path" is
    this verb: there is no separate OS installer in the repo yet.
  - Ink: `clients/ink/client.toml` is now `clients/ink/orrery.toml` (`node`,
    client `ink` role `named`, entry `dist/index.js`, grants `draw consent tty`).
    Installed from `pkg/`: `pnpm -C harness/clients/ink run package` then
    `orrery install ./harness/clients/ink/pkg` (a directory install copies;
    `--link` needs symlink rights on Windows, and pnpm's `node_modules` is not
    copyable, so `pkg/` holds only the manifest, the bundle and `package.json`). Role `named`: installing Ink
    does not change what bare `orrery` opens.
  - `[ui.<id>]` is a hard error (exit 2) with the fix; `[ui] default` is a key
    and unaffected. Tests: `orrery-cli/tests/clients.rs`
    (`a_ui_table_is_an_error_with_the_fix`, `install_ratatui_writes_the_package`,
    `the_first_run_installs_ratatui_and_a_removal_sticks`,
    `ink_is_a_node_package_of_one_named_client`), `orrery-harness/tests/client_packages.rs`,
    unit tests in `ui.rs` and `defaults.rs`, `journey.rs`
    `the_ink_client_is_selected_by_its_package_and_reaches_the_kernel`.
- **10 SDKs.** `@getorrery/ext` gains `defineClient` and `connect`
  (`extensions/node/ext-sdk/src/client.mjs`, types in `types/index.d.ts`,
  tests `test/client.test.mjs`): attach with the protocol, token, session and
  `draws` as capabilities; flat ordered `frames()`; `submit`, `cancel`,
  `consent`, `intent`, `uiIntent`, `command`, `reattach`, `watch`, `detach`;
  a refusal rejects with the host's sentence. `@getorrery/client` exports
  `connectClient` (`clients/sdk-ts/src/channel.ts`, typed with `Frame`; test
  `test/channel.test.ts`) over that one implementation. Ink's `main` uses it
  for `tcp://` and `stdio` endpoints (`channelConnection`, `endpointKind`;
  test `test/channel.test.tsx`) and keeps `AguiSession` for an `http://`
  endpoint (`orrery serve` by hand).

- **Found and fixed on the way (ConPTY).** (1) The packaged-client path
  (`interactive::packaged`) declared the screen before subscribing to the hub,
  so a package client such as Ink never got it and drew the older CONSENT box
  (plan 37's "Ink after plan 36" gap): it subscribes first now. (2) An
  installed client-only package (`native` ratatui) logged `an installed
  extension is skipped … no host for native` over the TUI's first frame:
  `orrery-harness::build` no longer applies the no-host skip to a package of
  clients alone (a managed refusal still skips it), and `ext list` shows it as
  `ok … client <id> (started when selected)`.
- **Verified in the real thing** (fixture provider, ConPTY, `sub_agents.py`
  and `consent.py`): ratatui at 100 columns and at 40 mono, Ink at 100 and at
  40 mono, all scenarios pass (25 checks per run; consent 24 per run, and the
  60 s expiry for Ink at 100). `run -p --json` with ratatui installed prints no
  "skipped" warning (`clients.rs`). The plan-36 check "conformance passes for ratatui and Ink
  as installed packages" is met for ratatui (`orrery-client-ratatui --test
  conformance`) and Ink (`test/conformance.test.tsx`), which run the store
  fixtures, not the install path.
- **Conformance.** `clients/conformance/ui-consent.jsonl` added (plan 37's
  missing fixture); `SCENARIO_COUNT` is 32 in `orrery-client` and
  `@getorrery/client`.

**Gaps (tasks 6, 10).**

- Typegen is still not done: the `orrery-client/1` types are hand-written in
  the SDK (`types/index.d.ts`), checked by the tests, not generated from
  `orrery-ext-api`.
- Done since (see tasks 7, 8, 9 above): deleting `orrery-client-spec` and
  its dead code, ratatui's `draws`, bare `orrery` with no terminal, and
  `ext show`.

**Gaps (task 2/3).**

- No typegen: `orrery-ext-api` has no schemars; the types are plain serde.
  Task 10 owns the SDK schemas.
- Unix `tty` clients: not in a process group of their own, because the kernel
  stops a background group at its first touch of the terminal (bare `orrery`
  hung on Linux and macOS). They stay in the host's foreground group, so ending
  one reaches the client alone; proved by `orrery-cli/tests/pty/bare_orrery.py`.
- The channel is a loopback TCP socket, not a named pipe / unix socket.
  *Amended by [decision 0066](../decisions/0066-every-extension-is-a-process.md) §4: it becomes
  a per-spawn named pipe or Unix socket, still checked by `ORRERY_TOKEN`
  ([plan 39](39-every-extension-a-process.md) T1.4).*
- `RemoteControl::watch` blocks its thread up to 5 s (Control is sync).
- The `client/attach` capability check is done (task 7); `since` in attach is
  forwarded as `reattach`, not a replay.

**Decisions taken (the executor's, per Open questions):**

- An element's `fallback` is a core element id (a string), so a manifest stays
  `Eq` and the fallback stays data. A richer fallback tree can replace it.
- `--json` names the kernel's own output by capability and ignores what is
  installed; an installed `machine` client wins only the automatic pick down a
  pipe (0040 §2.3) and `--ui` / `[ui] default`.
- At a terminal there is no fall back from `human` to a `machine` client (0040
  §2.4). Kernel json sorts after installed clients.
- `[ui.<id>]` was honoured with a stderr line until task 6; it is a hard error now (see below).
- A client of an installed package resolves to `ClientKind::Declared`
  (started by task 2).
- `ContributionKind` has no `Client`/`Element` yet (orrery-proto), so they are
  held and validated but not ledger rows; task 2.
- Not built: the `extensions/README.md` section the `[ui.<id>]` message points
  at. `[ui] refuse_grants` (managed) is documented in the task 9 note above.

## Done when

- `orrery` with nothing configured starts ratatui as an installed package.
- `orrery --ui ink` runs a package installed like any extension.
- `--json` and `run -p` work with no client installed.
- Deleting `orrery-client-spec` and `[ui.<id>]` breaks no test.
- One package ships a UI, tools and an element (`node-client`); a client
  missing a Tier 1 element is refused, naming it (scope change 2026-09-30,
  replacing the capability tier of 0040 §4).
- Conformance passes for ratatui and Ink as installed packages.

## Open questions

Decided by the executor, recorded here: whether `orrery-client/1` is its own
major (0038 default: yes); shadowing an element (0039 default: no); a person
marking a capability element required (0040 default: no).
