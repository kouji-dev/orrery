# 58 · The desktop client: the old ADE's features on Native Shell

**Status.** Started 2026-12-02; updated 2026-12-03. Built, on Windows, uncommitted: the crate and the shell on the
real node in the boards' look (top bar, rail, session, panes, status bar, Needs you, Go to, plain terminals and
splits, the update chip); the dialogs (New agent, confirm, Commands, Keys, migrate) and the screens (Add-ons,
Machines, Add machine, Settings, with Appearance); OS notifications; the light and system themes; the kit's desktop components; Rust views told the surface; the
catalog's desktop drawing; Cursor and Copilot launchers; every shipped view with a desktop drawing, and the
editor, git, search, worktree, pull request, cost and backlog depth of Waves 4, 6 and 8; the Windows installer
(built, never run) and the updater (never run against a release); key presets and per-command chords; New agent's
project, branch, new worktree and first prompt; context menus; Projects' clone and new; Welcome and What's new;
views moved between panes (menu, drag, the Layout dialog); rename an agent (its menu, a double press on its tab);
model and effort in New agent (from the launcher); Review's feedback queue across agents, with the top bar's
Feedback count; direct chords caught by the window whichever view or terminal has the keys; code intelligence in
the `lsp` extension's Editor (hover, definition, references, outline, project symbols, diagnostics, the server's
state). Not built: nsh's `DockArea` (free docking), macOS (never compiled), the nsh
bump, Wave 7's library sources, per-language extensions and idle reaping.
Tests run 2026-12-03, all passing: the terminal's 19 headless frames, the catalog (8, desktop cases included),
`orrery-desktop` (53), the host's and the node's new groups, every view's specs, the shell's `node --test` files.
`orrery-desktop` holds 53 tests (`cargo test -p orrery-desktop`): the shell, its chrome, the rail's
menus, New agent, Go to, the chords, the plain terminals and every screen pressed and typed through nsh's headless
driver over a fake node (`tests/common`), with what reaches the node read off the fake; plus the updater's pure
parts. Their first run found five bugs, fixed the same day: Enter did nothing in Commands and Go to (the focused
field took it), a direct chord never fired while an agent's terminal had the keys (the window catches it now, as
it catches the leader), Welcome came back after Skip, What's new never opened by itself, and Add-ons' Remove
asked nothing.
Seen in the dev window: both modes, both themes, every screen. The real window was then driven with posted
clicks and keys (no focus taken): Commands with typing and Enter, the mode switch, New agent and Cancel, the bell,
Go to, a row's native menu, the Files tree and a file's tab all react. That run found two more bugs, fixed: the
palette's field did not have the keys when it opened, and lost them after an Enter that ran nothing; and Settings
was not in Commands. Not provable by posted input: drags (the splitters, a tab onto another pane), the wheel, and
chords with ctrl or shift (the window reads the real key state). Never pressed by a person.
The Windows installer was run on 2026-12-03 in files-only mode (`/FILESONLY`, into a new folder): the two
binaries ran from it, its uninstaller removed them, and an installed Orrery's registry keys, shortcut and folder
were unchanged. A full install (it removes the old ADE's per-user package) was not run. The updater's whole path
short of running the setup is tested against a local feed with a test key (`tests/update_e2e.rs`, 8 cases).
`orrery-desktop` holds 79 tests now. Drags, the wheel and the chords' spelling got their own (`tests/drag.rs`,
`wheel.rs`, `app/tests/chords.rs`), and found that no drag worked: a splitter read the gesture where nsh does not
put it, and each splitter was mounted anew by the size it changes. Fixed; the side pane's splitter was then
dragged in the real window with posted mouse messages. A chord's key is now named without shift, on any layout.
The board's remaining gaps were closed where the app has the data: the rail's changed-lines counts, time running,
filter and fold; the theme button; the Needs-you row's menu; in Orrery's own tab the file picker (`@`), "open
changes" and the review card; Add-ons' kind, tag and sort. Then Pause / Run all (`ui/pause.ts`, `tests/pause.rs`) and
Add-ons' role cards were built too; the Loaded switch stays out (no command loads or unloads an extension). The
review card's Send and Discard, the `@` list's Escape and arrows got headless cases (catalog 15), which found
that the composer, drawn again with the tab's state, reopened the list Escape had closed. Every new board section
was compared with the real window and corrected; `orrery-desktop` holds 82 tests.
Then, in the real window with posted input (no keyboard taken): Escape, the leader, `ctrl+p` and `ctrl+shift+p`
(a chord with a terminal focused too), the rail's wheel, Pause and Run all. That run found and fixed: Commands'
and Go to's arrows, Enter and Escape never fired while their field had the focus; Run all reopened an agent as the
saved one of the same folder whatever its CLI; and the `@` list held Orrery's tab for ten seconds on a folder of
4 000 files, because the composer, a plain child among parts drawn again, was built eight times and every copy
stayed alive and sorted the whole listing at each read. The composer is now made once, the match is one pass over
a listing ordered once. The Add-ons switch writes `[extensions.<id>] enabled`; a view's question to a shell that
started again fails at once instead of after 30 s. `orrery-desktop` holds 86 tests, the catalog 15.
Typing in the `@` list was then proved in the real window too (open, type, Down, Escape, type on, Backspace),
after two more causes were found: the paperclip, a focus stop, took the keyboard from the message when pressed
(it is no stop now), and each typed letter drew the composer's parts again, the message field with them (the
list now reads what it shows where it draws it). Not provable without a hand on the mouse: the wheel over a
view's own window (posted, it scrolls the rail and not the Files tree).
macOS from Windows: a type-check for `aarch64-apple-darwin` (the target is installed) gets past `ring` with a
stand-in C compiler (a check links nothing) and stops at Native Shell's JS engine (`quickjs-jit-sys`), whose
bindings are generated with libclang against the macOS SDK's headers. It cannot be checked without a Mac or that
SDK: the macOS code is still never compiled.
**Decision.** [0163](../decisions/0163-the-desktop-client.md) (amends
[0152](../decisions/0152-the-window-ships-with-orrery.md) §1 and §4,
[0158](../decisions/0158-orrery-components-wrap-nsh.md), 0141 §1). Still to write: what a view knows about its
surface beyond `desktop` ([0143](../decisions/0143-the-client-runtime-getorrery-app.md)), and the items under Open.

**The rule this plan is held to** (decision 0163 §2 and §3). The desktop client reuses what `orrery --ade` runs on:
the node, every extension and launcher, each view's logic file, `@getorrery/app`, `config-ade.toml`, and
`orrery-app` as a library. Nothing is copied. A feature is one extension, written once, shown in both clients.
**Boards.** `design/ade/ade.dc.html` and `design/ade/ade-components.dc.html`: the old ADE's screens (Agent and IDE
mode, Needs you, Placements, Add-ons, Worktrees, Feedback, Dev console, the macOS bars). They are the target look.
**Not built** in this client: IDE mode's docks, the Dev console, the macOS bars.

**Goal.** A desktop app for Windows and macOS, installed and updated on its own as `orrery-ade` is today, that does
what the old ADE (`kouji-dev/orrery-ade`, Tauri and Angular) does. It runs on Native Shell, on the same node, the
same extensions and the same `@getorrery/app/ui` components as `orrery --ade`. A view is written once: the terminal
draws it on cells, the desktop draws it with real type, padding, icons and shadows.

## Impact

- **Levels touched:** a new client crate; `@getorrery/app/ui` (a second drawing of each component);
  `@getorrery/app` (`theme()` says which surface); the release (an installer and an updater); new extensions for
  what the old ADE has and this repository lacks. The node, the policy engine, consent and trust do not move.
- **Invariants:** none moves. Invariant 12 (the chrome is the host's) holds: the desktop shell is host code.
- **Decisions touched:** 0152 §1, §4, §6 (reversed for the desktop: its own binary, installer, updater, shortcut);
  0158 (two drawings); 0143 (surface in `theme()`); 0146 §2 (`[layout.size]` stays in columns: one column is 8
  points on the desktop); 0091 rule 1 (the terminal first) holds: every component and view lands in the terminal in
  the same change. Platform [0040](../../../docs/decisions/0040-the-ade-is-the-orrery-app.md) §2 only if old ADE
  code is reused (Open 3).
- **UX:** first seen: the window of the boards, Agent mode, with the person's projects and saved agents. Keys: the
  leader and its letters as in the terminal, plus the old ADE's keymap presets. Loading, failure and empty states
  per screen come from the boards. Narrow: under 600 points a side view becomes an inner tab, as under 100 columns.
  No colour does not apply to a window; high contrast and reduced motion follow the system.
- **DX:** an author changes nothing to get the desktop look. One who wants more branches with
  `platform.select({ terminal, desktop })` over the same logic file. A view that still does cell arithmetic draws
  on the desktop, but aligned on 8-point steps: the docs say how to move off it.

## Where the code goes

| What | Where | Note |
|---|---|---|
| The desktop host and shell | `harness/clients/desktop` (crate `orrery-desktop`, a GUI-subsystem binary) | Host code, never published |
| What both clients share | `harness/clients/app` as a library: `host`, `node`, `session`, `machines`, `extensions`, `saved`, `layout`, `surfaces`, `bundles`, `compile`, `wasm_views` | `main.rs`'s startup becomes a library function |
| The window code of today | `window.rs`, `tray.rs`, `update.rs` stay in `app`; `window::run_as(Look)` runs either window | Moving them out waits until the cell-drawn window goes (Open 2) |
| The shell's logic | `harness/clients/app/ui/wiring.ts`, `terminal.tsx`, `state.ts`, `panels.tsx`...; the desktop imports them as `app/<file>.js` | One copy: the desktop bundle carries the app's compiled modules |
| Components | `harness/clients/app/ui/sdk/ui.tsx` keeps the names; each gets a desktop drawing picked by `platform.idiom` | Types in `harness/clients/app-sdk-ts` |
| Features | Extensions under `harness/extensions/views/` and `harness/extensions/launchers/` | Released as zips, as today |

## How one view gets two looks

1. **Components.** `Button`, `IconButton`, `Kbd`, `Badge`, `Chip`, `Tabs`, `Toggle`, `Row`, `Section`, `StatusMark`,
   `Notice`, `Field`, `Divider`, `Tree` draw the board's desktop form when `platform.idiom` is not `"terminal"`.
   A view made only of them changes nothing.
2. **Layout.** New pieces replace cell arithmetic: `Stack`, `Columns`, `Spacer`, `Table` (nsh's `DataTable`),
   `Icon`, `Menu`, `Dialog`, `Tooltip`, `Dock`. The shipped views stop using `CW`, `CH`, `padEnd` and repeated
   glyphs.
3. **Its own desktop drawing.** A view may branch with `platform.select`. No new manifest field.
4. **Rust views** send component names, so 1 and 2 cover them; `theme().surface` tells them which they draw on.

## Every feature of the old ADE, and where it lands

"Here" is what this repository has today. Wave is when the desktop gets it.

### The shell (host code, `harness/clients/desktop`)

| Old ADE feature | Here | To do | Wave |
|---|---|---|---|
| Window, title bar (Windows, macOS bars), top bar | Cell-drawn window | Frameless title bar from the boards, per OS | 2 |
| Agent mode: the deck, the rail of sessions, next and previous session | Tabs | The rail and the deck from the boards | 2 |
| IDE mode: panes, tabs, splits, tool windows, Toggle Sidebar | `[layout]` blocks | nsh `DockArea` over the same `[layout]` keys | 4 |
| Spawn Agent (tool, model, effort, branch, worktree) | New agent dialog | The board's dialog; model and effort from the launcher | 2 |
| Stop, remove, resume an agent; auto-resume once per start | Saved agents (0159, 0162) | Draw them; auto-resume as a `config-ade.toml` key | 2 |
| Agent state (working, needs you, done) | Decision 0151, the tray | The rail's dot, the tab's mark | 2 |
| Needs you: every prompt waiting, answered in place | Permission and secret prompts | The queue across agents; "work the queue one by one" | 3 |
| Agent terminals; search, links, clipboard, image paste | nsh `Terminal` in a tab | Search, links, paste; check mouse reporting and images | 2 |
| Plain terminals; split right and down | None | A terminal tab without an agent; splits through the dock | 4 |
| Command palette (about 48 commands), Show All Commands | `ctrl+space :` | nsh `Command`, fed by `command()` of the shell and of views | 3 |
| Keymap presets (VS Code, IntelliJ), remapping | `[keys] leader` | `[keys]` grows a preset and per-command chords | 3 |
| Settings (updates, agent defaults, keymap, permissions, notifications) | `config-ade.toml`, no screen | A screen that writes the same keys (decision 0003) | 3 |
| Tweaks: theme, light and dark, layout, motion | One dark palette | Light palette, follow the system, reduced motion | 3 |
| Context menus, icon then text | None | nsh `ContextMenu` with `Icon` | 2 |
| Status bar, metrics | Footer and popup (0160) | Draw the footer place on the desktop | 3 |
| Notifications, per-event toggles, sound | Tray states | OS notifications (needs an AppUserModelID on Windows), sound | 3 |
| Tray, hide to tray, tray panel | Tray menu on Windows | Keep; add macOS; the panel from the boards | 5 |
| Add-ons screen | Extensions screen, two groups (0144) | The board's screen | 3 |
| Machines | SSH and relay (0161) | The board's screen | 3 |
| Projects: add, clone, init | Projects view; import from the old ADE (0159) | Add, clone and init in the Projects view | 2 |
| First run, loading, what's new | Bare first screen (0140 §4) | The starter set offered by name; what's new after an update | 5 |
| Updater (check, install, stable and beta, auto or notify) | Tray runs the installer | nsh's updater on a signed `latest.json` | 5 |
| Defender exclusion offer, harness install | Not needed: the harness is in the installer | Keep the Defender offer if checkout speed needs it | 5 |
| Orrery Cloud sign-in, machines, handoff | Parked with Cloud | Not in this plan | none |

### Extensions (workspace group unless said)

| Old ADE feature | Here | To do | Wave |
|---|---|---|---|
| File tree: lazy, git marks, create, rename, delete, reveal | `files` (tree, marks) | Create, rename, delete, reveal; drag to move | 4 |
| Editor: syntax, folding, find, go to line, save | `files` (one file at a time, no replace) | Many files in tabs, replace, Save All, Recent Files, Back and Forward | 4 |
| Hunk gutter with revert, inline blame | `files` (changed lines, no revert) | Gutter marks, revert a hunk, blame | 6 |
| Changes and diff | `changes`, `files` (unified) | Split diff with changed words (nsh `DiffView` draws them in a window) | 2 |
| Review: comment on lines, send to the agent, queued feedback | `review` | The Feedback board's queue | 3 |
| Commit chosen paths, discard, push, fetch, pull | None | A `git` view: commit, discard, sync, each through `exec` | 4 |
| Branches and remotes, merge, conflict resolve | None | In the same `git` view | 6 |
| Commit graph, file history | `git-graph` | File history | 6 |
| Pull requests through `gh`, create one | `pull-requests` (read) | Create pull request | 6 |
| Worktrees: list, make, delete | `worktrees` (list, make) | Delete | 4 |
| Find in Files, with replace | `search` (find) | Replace | 4 |
| Search Everywhere (files, symbols, commands), Go to File | None | A `go-to` view on the palette | 4 |
| Go to Symbol, definition, hover, references, outline | None | `symbols` extension (tree-sitter index) feeding the editor's hooks | 7 |
| Language servers, per project, idle reaping | None | One extension per language (0144), a process each | 7 |
| Library sources (JDK, crates, jars) | None | With the language's extension | 7 |
| Grammar and language packs from a registry | `extensions.json` | They are ordinary extensions; no second registry | 7 |
| Local history | None | `local-history` extension | 6 |
| Markdown preview, Mermaid | None | nsh `TextView` in the File tab; Mermaid not drawn | 6 |
| Performance and process tree, dev console | `performance` | Draw it on the desktop | 3 |
| Backlog and tickets | None | `backlog` extension | 8 |
| Cost (ccusage) | None | `cost` extension, a footer item | 8 |
| Chat with Orrery's agent, session rail, changes | `orrery` launcher; the catalog on cells | The catalog's desktop drawing (Orrery agent group) | 5 |
| Agent CLIs: Claude Code, Codex, Gemini, pi, Orrery | Launchers for all five | None | 2 |
| Agent CLIs: Cursor agent, Copilot | None | Two launcher extensions | 4 |

## Waves

Each wave ends with its docs pages, its board marked built, and its tests. One runner at a time.

### Wave 0 · Proof and paper
- [x] One window with a top bar, a rail, a Files tree and a split diff, in proportional type, drawn only with
      `@getorrery/app/ui` (`harness/clients/desktop/ui/main.tsx`, sample content). Kept, not thrown away: it is the
      crate's first shell. Text quality judged good on Windows (DirectWrite, Segoe UI and Cascadia Mono).
- [x] `pnpm desktop:dev`: the window on the checkout's sources, loading the shell again when a file of its UI is
      saved (`orrery-desktop --dev <checkout>`; Windows only, state lost on a reload). Proved by an edit and its
      revert showing in the open window.
- [x] Judged with real views in child windows: a menu cannot cross a view's window, so the shell hides the views
      while a menu, a dialog or the Needs-you list is open (`overlay()` in `desktop/ui/shell.ts`); a rail row's menu
      is the system's (`onContextMenu`), drawn over them.
- [ ] Measure memory per view and focus moving between views.
- [ ] Bump nsh 0.6.1 to the current line (0.8.0 on 2026-12-02), its own change, the app's tests run.
- [ ] Spike: package the custom host. Try `nsh package` with the host's Rust as a native module; else package our
      own binary with Inno Setup and a `.app`, using `nsh-updater` as a library.
- [x] Decision 0163 for what the user settled (the client, its reuse of the app's parts, its own installer); its
      row in `vision.md` §5.
- [ ] The decisions for the items still under Open, once settled.

### Wave 1 · Foundations
- [x] `orrery-app` exposes its startup as a library function (`orrery_app::start`) and its window runner takes
      what differs (`window::run_as(Look)`: title, app id, block unit, shell bundle, reload stamp). The desktop
      binary is those two calls.
- [x] The terminal shell's logic is apart from its drawing (`ui/wiring.ts`, `ui/terminal.tsx`); the desktop shell
      imports it. The terminal's 19 headless frames unchanged.
- [x] Dropped: `orrery --ade --window` is removed (decision [0195](../decisions/0195-the-desktop-app-replaces-orrery-ade.md)).
- [x] `Block` and the shell's `orrery.blocks` post carry points on the desktop (`Look.unit`); the terminal keeps
      cells.
- [x] The desktop shell on the real node: tabs from `terminal.list`, an agent's terminal in points, saved agents,
      views as child windows in the rail, the side pane, the bottom pane, a tab, the footer and the popup; every
      screen of the terminal ADE reachable (drawn on cells until its desktop drawing lands).
- [x] `--dev`'s command file: a state of the window reached with no key and no click, for checks.
- [x] `theme()` says the surface as its `name` (`"desktop"`, `"terminal"`) beside `dark`; typed in `app-sdk-ts`;
      Rust views read it with `orrery_view::desktop()`.
- [x] Desktop drawing of every 0158 component (`ui/sdk/ui.tsx`, behind `desktop`). The terminal's headless frames
      unchanged (`tests/headless.rs`, 19 of 19); the desktop shell mounts headless (`desktop/tests/shell.rs`).
- [x] The layout pieces of "How one view gets two looks" §2, in both drawings: `Stack`, `Columns`, `Spacer`,
      `TableView`, `Icon`, `MenuList`/`MenuRow`, `Modal`, `Tip`, plus `Pick`, `OnOff`, `Check`, `Empty`, `Loading`,
      `SearchField`, `Splitter`, `AgentIcon` and `clamp` (`app/ui/sdk/ui.tsx`, `app-sdk-ts/src/ui.ts`).
- [ ] `Dock` (nsh `DockArea`): with IDE mode, Wave 4.
- [x] Real icons in place of glyphs: the kit's vector `Icon`.
- [x] Inter, JetBrains Mono and Space Grotesk built into the client (`desktop/src/fonts.rs`, about 0.8 MB; Space Grotesk fixed at 600),
      registered for the process before any window; the kit's `ds.ui`, `ds.mono`, `ds.brand` name them first.
- [x] The shipped views and both Changes examples draw their own desktop form (a `desktop.tsx` beside each
      logic module; Files, Performance and `changes-rs` branch on `desktop` in place).
- [x] A way to test the shell: nsh's headless driver over a fake node (`desktop/tests/shell.rs`). The window
      itself is looked at through `--dev`'s command file and a capture; UI Automation is not wired.
- [ ] Boards: the components page gains each component's desktop form beside its terminal form.

### Wave 2 · Agent mode
- [x] Shell rows marked 2: rail and deck, New agent, saved agents, agent state, agent terminals, context menus on
      rail rows and in Files, Projects' Add project.
- [x] Projects' clone and new; New agent's project, branch, new worktree and first prompt (`orrery.git`: four git
      commands and no other, this computer only); context menus on the rail, the tabs and the panes' tabs.
- [x] The boards' title bar (plan 59's Status: nsh 0.6.1's `frame: "none"`, `windowDrag` and `windowControl`).
- [x] New agent's model and effort, offered when the launcher lists them; nothing picked adds nothing; not kept
      with a saved agent.
- [x] Rename in the agent's menu and by a double press on its tab (`terminal.rename`): the node holds the name
      while the agent runs; a saved agent's name in `config-ade.toml` does not change.
- [x] Split diff in Changes (Split or Unified).
- [ ] Split diff in the File tab (unified only); changed words not checked.
- [x] Views in their blocks as child views on Windows, laid out in points.

### Wave 3 · Working in it all day
- [x] Needs you, the palette (Commands and Keys), Settings, the footer and status bar, OS notifications
      (`[notifications]`), Add-ons, Machines.
- [x] Tweaks: dark, light or the system's theme (Settings → Appearance, `[look] theme`).
- [x] Key presets (VS Code, IntelliJ) and a chord per command (`[keys] preset`, `[keys.bind]`).
- [ ] Reduced motion: nothing to switch (the kit and the shell animate nothing; nsh has no setter).
- [x] Review's feedback queue; Performance on the desktop.
- [x] The queue across agents (`views/review/views/review.ts`): Feedback lists every agent's comments, OK sends
      each agent its own as one message (50 at most), a refusal keeps that agent's; the top bar counts them.
- [x] Direct chords through the window (`app/src/window.rs`, the message loop): caught whichever view or terminal
      has the keys, never while a screen or a shell layer is open (`desktop/ui/keybind.ts`).
- [x] The UI tests: `desktop/tests/*.rs`, 53 tests over a fake node (see Status).

### Wave 4 · IDE mode
- [x] Views moved between the left, right and bottom panes, reordered and hidden: the … menu, a drag onto a tab
      row, the Layout dialog; saved as layout mode saves.
- [ ] nsh `DockArea` (free docking, floating tool windows).
- [x] Plain terminals and splits (`desktop/ui/terminals.tsx`; this computer only).
- [x] Files: new, rename, delete, copy path, reveal; many files in tabs, Save All, Recent Files, Back and Forward.
      Replace across files is Search's.
- [ ] Files: drag to move.
- [x] Git: commit, amend, discard, stage and unstage (files and hunks), push, pull, fetch, branches, stashes, in
      `examples/changes` (no separate `git` view); worktree delete (desktop); search and replace; Go to
      (`desktop/ui/screens/goto.tsx`, the top bar's button); Cursor and Copilot launchers.
- [x] Go to's own key (leader `f`; `ctrl+p` in the VS Code preset).

### Wave 5 · Ship it
- [ ] macOS: the host compiles on a Mac, views embed as child views, the macOS bars, the tray. The `.app` and
      `.dmg` packaging is written (`desktop/packaging/macos`), never built.
- [x] Windows installer (`desktop/packaging/windows/installer.nsi`, `scripts/release/desktop-*.mjs`, the
      `desktop-release` workflow): built once, with the harness inside.
- [x] The Windows installer run in files-only mode: install, the binaries run, uninstall, nothing else touched.
- [x] A release from the owner's PC and Mac, without the workflow: `pnpm release:desktop:local build` on each
      (package, sign, upload into the draft `vX.Y.Z` on `orrery-releases`), `status`, then `publish` (latest.json,
      the latest release, `ade-mac-latest.json`); `build --dry-run` packages the working tree only
      (`scripts/release/local-desktop.mjs`). The Mac may join a published release later. The dry run was run on
      Windows; `build`, `publish` and anything on a Mac were never run.
- [ ] A full install on a clean machine, and an update from an installed old ADE.
- [x] Updates: Tauri's `latest.json` on `orrery-releases` checked with the old ADE's minisign key, `[updates] mode`
      and `channel`, the update chip (`desktop/src/update.rs`, `desktop/ui/update.tsx`).
- [x] What's new: the notes the updater saved before installing, shown once (`[welcome] version`).
- [ ] Updates proved against a real release.
- [x] `install.ps1` ships no `orrery-app.exe` and removes an older one with its Start-menu shortcut (decision 0195).
- [ ] The old ADE's last release points to the new installer.
- [x] The catalog's desktop drawing (`app/ui/catalog/desktop.tsx`).
- [x] The catalog's desktop cases run (`tests/catalog.rs`: consent, the composer, a tool row and a question).
- [ ] Every ratatui conformance scenario drawn on the desktop too (the terminal's 69 are; the desktop has 3).
- [x] First run with the starter set by name (Welcome, `[welcome] seen`).
- [ ] Import from the old ADE (0159) checked on a real old install.
- [x] `docs-site/use/desktop.md` written; `ade-window.md` and `ade.md` are removed (decision 0195).
- [ ] `docs-site/ade/` points to it; the install pages.

### Wave 6 · Git and editor depth
- [x] Hunk revert (Changes' discard per hunk), blame, file history, branches, create pull request, local history
      (`.orrery/history`), Markdown preview: in `files`, `examples/changes` and `pull-requests`.
- [ ] Merge and conflicts; a hunk gutter with revert in the File tab.

### Wave 7 · Code intelligence
- [x] Definition, hover, references, outline, project symbols and diagnostics in the Editor, through this
      repository's `lsp` extension (`harness/extensions/crates/orrery-ext-lsp`, views `editor.ts`, `intel.ts`,
      `panel.tsx`, `desktop.tsx`): one process holding a server per program, chosen by file extension
      (rust-analyzer, typescript-language-server, pyright built in; `[extensions.lsp.servers.<ext>]` for others).
- [ ] A `symbols` index (tree-sitter): the server's own search is used instead.
- [ ] Library sources (JDK, crates, jars).
- [ ] One extension per language: today one `lsp` extension serves them all from a table.
- [ ] Idle reaping: a server is kept until the extension's process stops.

### Wave 8 · The rest
- [x] Backlog and tickets (`views/backlog`); cost (`views/cost`, a pane, not a footer item).

## Tests

- Components and views: the terminal's headless frames stay as they are (120, 80, 40 columns, with and without
  colour). The desktop adds one check per component and per view through Wave 1's window test.
- Each view's logic keeps its vitest file; no logic moves.
- The installer and the updater: a fake release, as `harness/install/test/fake-release.ps1` does for the harness.
- Both modes of the real binary still hold for the harness; the desktop client is interactive only and says so
  when started with `-p` or `--json`.

## Risks

- **nsh changes every minor.** Two breaking minors separate our pin from today's. Each bump is its own change.
- **One child window per view.** A shadow, a menu or a drag cannot cross from one view to the next; a click moves
  the keys. Wave 0 decides whether this is acceptable or the shell must own menus and popups for views.
- **macOS has never built the app**, and embeds no view. Wave 5 may be larger than it reads.
- **nsh's editor is not Monaco:** the language-server glue is ours (`lsp`'s `intel.ts`), large files unmeasured,
  syntax colours off above 10,000 characters a line.
- **nsh's terminal is not xterm.js:** mouse reporting and inline images were not found in 0.6.1.
- **The packager assumes nsh's own runner.** Ours is a custom host with one VM per view.
- **Two updaters sign differently** (Tauri's minisign, nsh's Ed25519): the old ADE cannot update into the new one.
- **Size.** The old ADE is about 70,000 lines of Angular and 64,000 of Rust. Waves 6 to 8 are most of the Rust.

## Limits

- Corrected 2026-12-05: nsh 0.6.1 offers a frameless window that keeps its resize borders, shadow and snapping
  (`currentWindow().set({ frame: "none" })`, `desktop={{ windowDrag }}`, `desktop={{ windowControl }}`); the
  desktop's title bar is built on it (plan 59's Status).
- A screen with no desktop drawing yet shows the terminal's panel on cells (`desktop/ui/screens/cells.tsx`).
- A link in the File tab's Markdown preview does not open: views have no `openUrl`.
- Plain terminals run on this computer only, never on another machine.
- macOS was never built: the window, the views, the installer and the updater are untried there.
- The Windows installer was built and never run.
- Code intelligence asks one server per program, kept until the extension's process stops; no index of its own,
  no library sources. A file over 2 MB is not sent to the server.

- Windows and macOS only. Linux gets the terminal ADE; a Linux desktop build is not planned here.
- macOS: Apple silicon only, as the old ADE.
- Orrery Cloud, handoff and the phone are out: Cloud is parked.
- Not carried over: Mermaid diagrams, the rich-text editor, HTML drag and drop between views, the web view's CSS
  effects (blur and glow are redrawn only where the boards need them).
- A third party's view that does cell arithmetic looks aligned to a grid on the desktop until its author moves it.
- No signing certificate is assumed: Windows SmartScreen warns on the installer and macOS needs the ad-hoc
  signature opened by hand, as the old ADE does today.
- The desktop client does not use kouji-ui (decision 0141 §7 stands).

## Open

1. Settled: its own crate, binary, installer and updater (decision 0163).
2. **The desktop client replaces the cell-drawn window.** Proposed: `--window` opens the desktop client and the
   cell-drawn window goes when Wave 2 lands. Not settled.
3. **Reusing the old ADE's Rust** (symbols, library sources: about 11,000 lines, mostly free of Tauri) as
   extension processes. Platform 0040 §2 says its code is not copied. Code intelligence no longer waits for it: it
   builds on `orrery-ext-lsp`. Still open: whether the tree-sitter index and library sources come from that code or
   are written anew.
4. **Agent mode before IDE mode** (Waves 2 and 4 in that order). Proposed, not settled.
5. **Signing:** a Windows certificate and an Apple Developer ID, or ship unsigned as today.
6. **Clips:** the pipeline does not record the ADE yet (plan 20); these features get clip rows marked "not
   recordable yet" when they land.
