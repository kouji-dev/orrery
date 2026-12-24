# Plan 53 · One product on Native Shell: the app, views, terminals

**Ended by decision [0195](../decisions/0195-the-desktop-app-replaces-orrery-ade.md) (2026-12-23):** `orrery --ade`, its window and `conpty/ade*.py` are
removed; the library they ran on is what Orrery Desktop uses. What follows is the record of the build.

**Status.** Written 2026-11-22. Waves 0–3 built and tested 2026-11-22; F2 done (Ink retired, decision 0154). Notes on each step.
**Tested.** Rust: policy, ext-api, proto 396; node terminals 5; transport 75; config, registry, xtask 319;
cli-core 234; cli `ext` 38; ratatui and cells 394 (no snapshot changed by ratatui 0.30); app 18 headless and unit.
TypeScript: `@getorrery/app` 8, `changes` 9, `ci-board` 8. End to end on the real binaries
(`harness/core/crates/orrery-cli/tests/conpty/ade.py`): 23 of 23, `node --stdio` and `orrery --ade` at 120 and 80
columns.
**Goal.** `orrery --ade` opens one app (the ADE; `orrery` alone stays the harness), in a terminal or a window, that runs any agent CLI in tabs on this computer or
another, and shows extensions' views beside them. An author writes a view in JSX, links its folder, and sees it
reload on save. Everything else the ADE did is rebuilt as extensions.
**Covers.** Decisions [0140](../decisions/0140-one-product-the-agent-workspace.md) (one product),
[0141](../decisions/0141-one-client-on-native-shell.md) (one client on nsh),
[0142](../decisions/0142-an-extension-view-draws-and-runs-its-logic.md) (views),
[0143](../decisions/0143-the-client-runtime-getorrery-app.md) (`@getorrery/app`),
[0144](../decisions/0144-two-kinds-of-extension-one-list.md) (two kinds),
[0145](../decisions/0145-the-node-hosts-terminals.md) (terminals),
[0146](../decisions/0146-the-app-shell-tabs-layout-keys-machines.md) (the shell),
[0147](../decisions/0147-extensions-in-development.md) (dev links),
[0148](../decisions/0148-every-agent-cli-comes-from-an-extension.md) and [0149](../decisions/0149-one-extension-per-agent-product.md) (launchers); platform decision
[0040](../../../docs/decisions/0040-the-ade-is-the-orrery-app.md).
**Mockups.** `design/ade-terminal/ade-terminal.dc.html`, every screen, marked "designed · not built". The
architecture: `harness/docs/research/one-product-architecture.html`.

## Wave 0 · Paper and toolchain

- [x] W0.1 Decisions 0140–0148 and platform 0040; `vision.md` §1, §4 (invariant 12) and §5; `CLAUDE.md`.
- [x] W0.2 The screens (`design/ade-terminal/`) and the architecture page.
- [x] W0.3 Rust 1.97.0 in `rust-toolchain.toml` and `.github/workflows/harness-release.yml` (step C1 does it).

## Wave 1 · The runtime, the extension model, the app, the SDK (four streams, one owner each)

### A · Runtime: terminals and view calls (owner: `orrery-node`, `orrery-transport/src/node.rs`, `orrery-proto`, `orrery-policy`)

- [x] A1 Terminals (decision 0145): a terminal table in the node on `portable-pty`; `terminal.open`, `.input`,
  `.resize`, `.close`, `.list`, `.attach`; frames `terminal.output` (base64, `seq`) and `terminal.exit`; 256 KiB
  kept per terminal; a bell sets `needs-you` until the next input.
- [x] A2 View calls (decision 0143): `view.exec`, `view.read`, `view.write`, `view.list`, `view.watch` (and
  `view.unwatch`), each with `ext` and `surface`; checked by `orrery_policy::check_view_call(manifest, call)`
  against `[requires]` (`spawn`, `read`, `write`); a refusal is `{ok:false, refused:{why, fix}}`; `exec` output
  capped at 4 MiB; `watch` frames `{"t":"view.changed","watch":…,"path":…}`.
- [x] A3 Node over stdio: `orrery node --stdio` serves one connection on stdin and stdout, for SSH (decision 0146 §5).

The wire, exactly (one JSON object per line, as `sessions.*` today):

```json
{"t":"terminal.open","id":"r1","command":"claude","args":[],"cwd":"C:/p/shop","cols":120,"rows":30,"name":"claude · shop"}
{"t":"reply","id":"r1","ok":true,"value":{"terminal":"t-01"}}
{"t":"terminal.attach","id":"r2","terminal":"t-01"}
{"t":"terminal.output","terminal":"t-01","seq":1,"data":"G1sxbQ=="}
{"t":"terminal.exit","terminal":"t-01","code":0}
{"t":"view.exec","id":"r3","ext":"changes","surface":"panel","cmd":"git","args":["status","--porcelain=v1","-z"],"cwd":"C:/p/shop"}
{"t":"reply","id":"r3","ok":true,"value":{"code":0,"stdout":"…","stderr":"","truncated":false}}
{"t":"reply","id":"r4","ok":false,"refused":{"why":"`changes` may not run `gh`: its [requires] spawn lists git only","fix":"add \"gh\" to [requires] spawn in its orrery.toml"}}
```

The reply envelope is whatever `orrery_transport::reply::Reply` writes today; `refused` is added beside `error`.

### B · Extension model, commands and `config-ade.toml` (owner: `orrery-ext-api`, `orrery-registry`, `orrery-config` (its new `ade` module only), `orrery-cli-core`, `orrery-cli`, `xtask`)

- [x] B1 `[surface.<id>]` takes `entry` (a `.jsx`/`.tsx` path inside the package), `place`
  (`pane.left|pane.right|below|tab`, default `pane.right`) and `title`; exactly one of `path` and `entry`; refusals
  name the fix (decision 0142).
- [x] B2 `Manifest::kinds() -> {workspace: bool, agent: bool}` (decision 0144); `cargo xtask list-entries` writes
  `groups` (decision 0150 §2); `orrery ext browse` and `orrery ext list` group by kind with the fixed sentences.
- [x] B3 `orrery ext dev <path>` and `orrery ext dev --off <id>` (decision 0147): validate, consent, record
  `{ id, path, dev: true }`; a linked extension is loaded from its folder and listed `dev`.
- [x] B4 `orrery --ade [--window]` launches the `orrery-app` binary found beside `orrery` (as clients are found
  today), passing the home and the node address; a clear error with the fix when it is missing. The bare `orrery`
  is unchanged.
- [x] B5 `config-ade.toml` (decision 0146 §2): `~/.orrery/config-ade.toml` and `<workspace>/.orrery/config-ade.toml`,
  layered as `config.toml`; typed `[layout]`, `[layout.size]`, `[keys] leader`, `[machines.<name>] ssh`; unknown
  keys refused with the fix; read and written by `orrery_config` (a new `ade` module), never by the harness's loader.
- [x] B6 `[[provides.launchers]]` (decision 0148): `id`, `title`, `command`, `args`, `detect`, `install`; listed in
  the Workspace group; packaged by the release like any extension; `Manifest::launchers()`.

### C · The app (owner: `harness/clients/app`, root `Cargo.toml` workspace entries for nsh, `rust-toolchain.toml`, the release workflow's toolchain pin)

- [x] C1 Toolchain to 1.97.0; nsh crates pinned `=0.6.1` in `[workspace.dependencies]`; `harness/clients/app` a
  member that builds with `cargo build -p orrery-app`.
- [x] C2 Rust host: starts nsh on the terminal target (window with `--window`), connects to the local node
  (starts it when missing, as `orrery attach` does), and exposes a native module `orrery` to JSX: `request(json)`
  → Promise, `subscribe(kind, id, cb)` for `terminal.output`/`terminal.exit`/`view.changed`.
- [x] C3 The shell, in TSX under `harness/clients/app/ui/` (decision 0141 §2), as drawn in
  `design/ade-terminal/`: title bar (mark, tabs with status, New agent, Extensions, Machines), the tab header, the
  key bar, first run, New agent (agent, where, folder), a terminal tab (nsh `Terminal` fed by `terminal.attach`; New agent lists the installed launchers whose `detect`
  succeeds, plus "Other command…";
  input sent with `terminal.input`, resize), close and quit dialogs, commands, keys, leader `ctrl+space`.
- [x] C4 Views (decision 0142) *(built; the window draws them as child windows since F4; npm imports refused, decision 0150)*: for each installed or linked extension with `entry` surfaces, bundle the entry with
  nsh's JSX compiler and run it in its own VM with only the `host` capability; place it per `[layout]` in `config-ade.toml` or its
  `place`; a `tab` view opens as its own tab; load errors show in its block; a linked view reloads on save
  (decision 0147).
- [x] C5 The `@getorrery/app` bridge inside the app: state, commands, machine calls to `view.*` with `ext` and
  `surface` filled in by the host (a view cannot claim another's id), `shared`, `notify`.
- [x] C6 The extensions screen *(built: install runs `orrery install <id> --yes` after the ADE's own consent)*: the list in two groups with the fixed sentences (decision 0144), installed and
  updates, install with the consent drawn by the app.
- [x] C7 Headless tests (`nsh-testing`): first run, a terminal tab showing a command's output, a linked view
  rendering, a refused call shown in the view's block, 80 and 40 columns, no colour.

### D · SDK, examples, launchers, docs (owner: `harness/clients/app-sdk-ts`, `harness/extensions/launchers/`, `harness/extensions/examples/changes`, `harness/extensions/examples/ci-board`, `docs-site/`, `docs/plans/20-videos-pipeline.md` clip rows)

- [x] D1 `@getorrery/app` (npm, `harness/clients/app-sdk-ts`): types for every call in decision 0143, the
  `@getorrery/app/ui` re-export, and `@getorrery/app/testing` (a double that records calls and answers from a table).
- [x] D2 `examples/changes`: a Workspace extension with one `pane.right` view that runs `git status` and
  `git diff --numstat` through `exec`, lists staged and unstaged files, and stages a file on a key; `[requires]
  spawn = ["git"]`, `read = ["workspace"]`. Tested with the double.
- [x] D3 `examples/ci-board`: a `tab` view that runs `gh run list --json` and shows the runs with their state; a
  refusal when `gh` is missing says so.
- [x] D4 Docs: `docs-site/use/ade.md` (the ADE: `orrery --ade`, tabs, keys, layout, machines, `config-ade.toml`), `docs-site/extend/views.md` (write a
  view, link it, see it reload, the calls, Limits), rows in `reference/cli.md` (`orrery --ade`, `orrery ext dev`),
  `reference/config-keys.md` (a `config-ade.toml` section: `[layout]`, `[keys]`, `[machines.<name>]`); `node scripts/site/build-docs.mjs`
  passes.
- [x] D6 The launcher extensions (decisions 0148, 0149): `codex`, `pi`, `orrery` (the harness itself) in
  `harness/extensions/launchers/`; `claude-code` and `gemini` as `[[provides.launchers]]` in their provider's manifest; each one `orrery.toml` with `runtime = "none"`, its listing and its
  `[requires] spawn`.
- [x] D5 Clip rows in plan 20 for the app and for writing a view, marked `to render`.

## Wave 2 · End to end (the main session; one runner at a time)

- [x] E1 `cargo test -p orrery-node --test terminals`, `-p orrery-transport` (the node tests), `-p orrery-policy`,
  `-p orrery-ext-api`, `-p orrery-cli --test ext`, `-p orrery-app`; `pnpm -C harness/clients/app-sdk-ts test`.
- [x] E2 The real binaries, both modes: `orrery --ade` driven through ConPTY in a dev home with the fixture provider
  (first run → a terminal tab running a fixture command → its output; `orrery ext dev examples/changes` → the panel
  lists a temp repo's changes; a refused `gh` call shows its fix); non-interactive: `terminal.*` and `view.*` over
  `orrery node` from a test client.
- [x] E3 Fixes from E1–E2; the mockups' "not built" marks move for what is built.

## Wave 3 · After the first ship

- [x] F1 Machines over SSH in the app (A3 + the Machines screen and Add a machine). *Built 2026-11-22: list, add,
  remove, `orrery machine …`, reconnect with backoff, remote tabs `@machine`; tested headless, in `ade.py` with an
  unreachable address, and over real SSH in `conpty/ade_ssh.py` (a Linux machine in a Docker container running
  `sshd`: `orrery machine add`, the node over `ssh … node --stdio`, a terminal on Linux, the Machines screen shows
  it connected; 9 of 9). That run found and fixed the version check reading the wrong line.*
- [x] F2 The catalog drawn on nsh: Orrery's own agent as a native tab; the 69 conformance scenarios pass; Ink retired.
  *Built 2026-11-22: all 33 components in JSX; 69 of 69 scenarios pass, each checked against ratatui's snapshot
  (`tests/catalog.rs`; the seven whose text the line rule cannot pick have `CHECKS`). The host keeps settled turns
  as ratatui's scrollback writes them and groups extension segments (`session.rs` `Thread`). Ink retired by
  decision 0154.*
- [x] F3 Orrery's own agent drawn natively in its ADE tab (follows F2); the bare `orrery` stays the harness.
  *Built 2026-11-22: on this computer New agent → Orrery opens a session tab, no terminal (`ade.py`); on another
  machine it runs in a terminal tab.*
- [x] F4 The window: `--window` packaging, installer, updater (`nsh-updater`), tray; ADE users pointed here.
  *Built 2026-11-22 (decision 0152): views as child windows, nsh's tray, updates by the harness installer (no
  `nsh-updater`), `orrery-app.exe` in the Windows archive. Opened for real in `conpty/ade_window.py` on an invisible desktop of
  its own (never the person's screen): the window appears titled, sized 1216×839, stays up and closes on
  WM_CLOSE, and UI Automation (as a screen reader reads it) finds the shell inside: the first run's question and
  the New agent, Extensions and Machines buttons (12 of 12). That check found the window empty at first: nsh's
  window backends default to `nsh/base`'s core components only, so the shell mounted nothing; the app now sets
  the whole of `nsh/base` on Windows, macOS and Linux (the last two not compiled here: their backends need their
  own systems). Pixels are not compared: DirectComposition is not composed on an invisible desktop.*
- [x] F5 The ADE's features as extensions: files, review, editor with language servers, git graph, pull requests,
  search, worktrees; per-CLI state (Claude Code's hooks).
  *Built 2026-11-22: files, review, git-graph, pull-requests, search, worktrees in `harness/extensions/views/`;
  the Editor inside `lsp` with diagnostics (decision 0149); per-CLI state from bell, OSC or hooks (0151); sending
  to an agent asks first (0153).*
- [x] F6 JSON surfaces (decision 0124) drawn by the app. *Built 2026-11-22. Feeds through the node (`view.read`,
  `view.watch`, `view.fetch` against `[requires] net`), rules and presses run by the app, drawn by the shell so a
  surface never takes the keys (decision 0155); credentials in a feed are refused there for now.*

## Risks

- **nsh's API moves every minor.** Pinned `=0.6.1`; the app owns every nsh import, views reach it only through
  `@getorrery/app/ui`.
- **nsh on Windows is young** (an open text-scale bug; no maturity label). The terminal surface ships first.
- **Unknowns checked in C1–C4:** several VMs in one app, the `Terminal` component's speed with a busy CLI, the JSX
  compiler at run time without the `bundle` feature, inline (non-fullscreen) terminal drawing.
- **The toolchain move** rebuilds the shared target once (about 140 GB cleared on 2026-11-22, so the cost is the
  build time).
- **Four streams in one worktree** compile against each other's half-finished code; each owns its files and the
  contracts above are fixed, so a stream codes against the contract, not the other's code.
- **Not in wave 1:** SSH, the window's packaging, the catalog on nsh, the ADE's features beyond Changes.

## Open

- [x] **The title bar's tabs** (design: every board of `design/ade-terminal/ade-terminal.dc.html`, described on
  "Agents and tabs"). Every tab is its own box, one row tall like the buttons: a top edge `▁` at the foot of a row
  above the bar and a right edge `▕`, dim; the shown tab's edges are in the accent, it sits on the accent's tint
  and its name is bold in the accent.
  *Built 2026-11-29: `ui/chrome.tsx` (`TitleBar`), and `TOP` is 4 in `ui/geometry.ts`: every screen gives up one
  row to the edges. The tint goes in as `bgAc`'s hue and the last pass draws it over the bar (`tui::graphite`, as
  a badge's). Proved in `tests/headless.rs` (the edges, their colour, the tint) and in a terminal
  (`conpty/ade.py` `keys`). The window was not looked at.*
- [x] **Inside a file, and a file's changes** (design: page "Files and changes", part `file-nav`). The File tab
  finds (`ctrl+f`) and goes to a line (`ctrl+g`) over nsh's `Editor` (`search`, `findNext`, `setSelections`); a
  changed file opens on its changes in nsh's `DiffView` (unified), `f7` / `shift+f7` between them, `f8` to the
  file and back. `DiffView` binds no key: the tab binds them.
  *Built 2026-11-29 in `harness/extensions/views/files` (`views/file.tsx`, helpers and their tests in
  `views/files.ts`, `test/files.test.ts`); Changes (JSX and Rust) opens a deleted file too. Proved in a terminal
  (`conpty/ade.py` `changes-file`: 34 checks). Fixed the same day, found by opening this repo's own mockup
  (`design/ade-terminal/ade-terminal.dc.html`, lines of 120,000 characters): with syntax colours on, a file whose
  changed lines are that long left the tab empty for every file opened after it, in both forms (nsh's highlighter
  did not come back; lines of 10,000 were fine, 40,000 were not, and the same file named `.txt` was fine), so a
  file with a line over 10,000 characters is shown plain; and the changes of a second file opened in the tab were
  not placed on their first change. Found on the way: nsh runs a child expression twice and mounts one
  of the two results, so a ref kept from the other (the Editor's, the DiffView's) answers nothing: the tab's body
  is a `computed`, made once per change, and it reads the file's path, not the shared object the app sends anew
  with every state; a field that must keep the keys after enter
  needs `submitBehavior="submit"` (nsh's Input gives them up by default, and a focus asked for again did not
  always come back); selecting a change's lines in the `DiffView` draws a grey over the row's own tint, so the
  header's count says which change it is on, not a mark on the rows. Not there in a terminal: the words changed
  inside a row, an editor decoration's own colour (two tints came out the same grey) and its gutter and
  overview-ruler marks, so the file itself has no marks of its changed lines; without colour a search's matches
  have no mark; the match the caret is on is on nsh's gray, a fill of ours there has no effect; a field that has
  the keys is drawn in the terminal's blue, and so is a filled box that holds one (the find row has no fill).
  Not built: replace, side by side. The window was not tried.*

- [ ] **A linked launcher missing from New agent's first list**, seen once in three full `conpty/ade.py` runs
  (2026-11-23), in the scenario that also links a Rust view; alone it does not happen. **Look again** lists it,
  and the test presses it and says so. What the failing screen showed: the launcher was in neither list (found,
  or "not installed"), so the scan (`extensions::read`) never saw its folder. Ruled out by reading the code:
  - `detect` running out of its 2 seconds: it would be listed "not installed";
  - a rebuild at start: `Rebuild` runs only after a source file changes, and `--rebuild` relinks nothing;
  - the home changing under the scan: `ORRERY_HOME` is set before any thread starts;
  - another writer in the folder at start: after a run the sandbox's `extensions/` holds only the two links,
    made before the app starts (nothing of Orrery's own is installed there).

  Still unknown: what made `<home>/extensions/echo-agent/orrery.toml` unreadable through its link for one
  scan (`is_file()` answers false for any error, and says nothing). The test now prints that folder's entries
  when it happens (`choose(..., home=)`). Not reproduced since.

  2026-11-24: the scan no longer hides it. A manifest that is there but cannot be read is tried once more after
  50 ms, then listed on Extensions as not loading, with the error and the file. The cause is still unknown, so the
  box stays open: the next time it happens the Extensions screen says which error it was. A folder that cannot be
  listed at all is still silent: the code warns through `log`, and `orrery-app` installs no logger, so no warning
  of the ADE's is written anywhere. Four more runs of that scenario the same day did not show it.

- **Checked against the decisions and the docs, 2026-11-24** (three read-only passes over decisions 0140 to
  0160 and the ADE's pages: about 125 rules, 108 held). Fixed and tested since: the Extensions screen listed no
  extension that was not installed and no update (it read `kinds` for `groups`); its consent said one group's
  sentence for an extension in both; its filters had no key; a view's `machines()` named this computer only and
  `settings()` was empty; a view started later did not read what was shared; the leader did nothing in a window;
  the key bar printed `ctrl+space` whatever the leader; Quit's second button had no key; a CLI that reports no
  state was stopped without asking; pressed twice, the leader left the key bar pending; after the leader the key
  bar wrapped onto a second row at 120 columns; install printed `read(processes)` for the sentence of decision
  0160 §9; fourteen stale or missing statements in the docs. Tests: `tests/extensions_screen.rs`,
  `tests/view_state.rs`, `tests/wave3.rs`, `conpty/ade.py --only keys` (14 checks), `conpty/ade_window.py --keys`.
  Then: the installer makes the "Orrery ADE" Start-menu shortcut (decision 0152 §6; `harness/install/test/
  fake-release.ps1` checks it in a fake Start menu); a linked extension's process starts again on the next call
  after its files change (decision 0147 §3; `orrery-node`'s `ext_calls` tests, as pure checks: no real process
  was restarted by a test); and in a window `esc` closes the screens with no field of their own (Extensions,
  Machines, Quit): the hidden agent terminal kept the keys there, and an unseen focusable element takes them
  while a screen is open (`conpty/ade_window.py --keys`, which also types to the agent afterwards).
  Not fixed: the boxes below.

- **A burst of agent output held gigabytes, 2026-11-24.** Asked why the ADE showed 500 MB, its process was
  sampled four times a second through 30,000-line bursts: about 1 GB more each second of output, a peak working
  set of 9.7 GB (10.1 GB committed), one to four frames drawn a second, and memory back near 130 MB only once the
  output stopped. Not the shell's JS (its heap stayed at 1.9 MB, its nodes at 315) and not the scrollback (1,000
  lines): each chunk was written to nsh's Terminal on its own, each write redraws the rows shown, and nsh frees
  what a redraw replaced only when the app is idle. The shell now writes an agent's output once a frame
  (`ui/main.tsx`, `AgentTerminal`): the same bursts peak at 44 MB, finish in 4 s where they took 20 to 30, and
  draw 37 frames a second. `conpty/ade.py --only burst` holds it (20,000 lines in order, under a minute, the
  ADE's peak under 400 MB; it reads 5,024 MB on the build before). What a session left behind went with it: over
  240,000 lines with idle gaps the ADE went from 33 MB to about 140 MB before the fix, and stays between 44 and
  47 MB after it. Not measured: several agents at once, hours of a real CLI, and the window. The views' own
  share is not shown (decision 0160: a view has a frame's time only). `ORRERY_ADE_STATS` now also writes the
  shell's JS heap and node counts.

- [ ] **The first screen offers "Browse extensions", not the starter set by name.** Decision 0140 §4 says Changes
  and Files are offered on that screen. The board draws the general button, so a change starts with the board.
  Orrery's own views are not in the release list yet either, so the list that button opens does not hold them.
  The maintainer, 2026-11-24: keep Browse extensions. Changes exists only as an example (never published) and
  neither it nor `files` ships with Orrery or is in the release list, so a name on the first screen would have
  nothing to install. This line stays open until they are in the release list.

- **Decision 0152's limit "a linked view reloads from its block's Reload in the window, not on save" no longer
  holds**: plan 54 made the window reload on save, as the terminal does (`window.rs`, the 500 ms poll). No rule of
  the decision changed, a limit it listed was lifted: recorded here and in `docs-site/use/ade-window.md`, with no
  new decision.

- [ ] **macOS compile of `orrery-app`, on a Mac.** Not checkable from Windows or a Linux container: `ring` and
  nsh's JS engine cross-compile with zig, but `nsh-platform-apple` needs `os/log.h` from Apple's SDK. Run
  `cargo check -p orrery-app` on the Mac (2026-11-23: Windows build and tests, and the Linux compile on Debian
  trixie with GTK 4.18, pass).
