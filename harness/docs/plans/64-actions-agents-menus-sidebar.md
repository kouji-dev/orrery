# 64 · Actions, agents that run them, menus and the sidebar (decisions 0186 to 0191)

**Status.** In progress (started 2026-12-16). The decisions were accepted on 2026-12-16.
Paths are under `harness/` unless they start with `docs-site/` or `design/`.

## Impact check

- **Levels:** the manifest (`orrery-ext-api`), the view SDKs (`@getorrery/app`, the Rust view SDK), the app host
  (routing, placing), the node (ids, the relay), the CLI (`command`, `node default`, `skills install`), the desktop shell (menus, the sidebar, the first-start dialog).
- **Decisions:** 0186 to 0191 (new). 0091 holds (extensions compose, one fallback order). 0099 holds (the policy
  and consent stay host code). 0003 holds (the default node and the skills answer are config keys).
- **Breaks:** nothing existing. A command with no descriptor, `ORRERY_TERMINAL` and one node per machine work as
  today.
- **UX:** an added menu item looks like any other, in its own group; a refused call says the fix; the first-start
  dialog is one question with a default. 80 and 40 columns: the terminal ADE gets the palette and `pane.left`
  fallbacks, no new screen.
- **DX:** one descriptor in code or TOML; a wrong input names the field; `orrery command list` is the discovery;
  the test double answers described commands; a fixture per fallback.

## Steps

Each step ends with its tests in both modes where a mode applies, its docs page and, where something is seen, its
mockup first.

### 1 · Described actions (0186)

- [x] `orrery-ext-api`: `[action.<id>]` in the manifest (title, description, input, returns, exposed); a mistake
      names the key and the fix.
- [x] `@getorrery/app`: `command(action, handler)` with the descriptor; `run` resolves to the result; the caller
      passed to the handler. The undescribed form unchanged.
- [x] Rust view SDK: the same descriptor and handler.
- [x] Host: the registry of actions (manifest ones before any view loads), the input check, the result's return,
      loading a view on a call, code and manifest disagreeing refused at load.
- [x] The SDK's test double answers described commands.
- [x] Docs: `docs-site/extend/views.md`, `extend/manifest.md`.

### 2 · Session and node ids (0187)

- [x] The node gets a stable id; `ORRERY_SESSION` and `ORRERY_NODE_ID` set in every session terminal.
- [x] `orrery node list`.
- [ ] Several nodes on one machine: not built (the fallback under Risks). A node is one per home; a second node needs
      its own `ORRERY_HOME`. Left: the node's folder, port and pipe per id.
- [x] `orrery node default [<id>]` and its key in `config.toml`; the first node started is the default.
- [x] The resolution order (`--node`, the variable, the default; `--session`, the variable) in one place the CLI
      uses, each refusal with its fix.
- [x] Docs: `reference/environment.md`, `reference/cli.md`, `reference/config-keys.md`.

### 3 · `orrery command` (0188)

- [x] The node relays an action call to the app holding its handler; no window: refused at once.
- [x] `orrery command list [--json]`, `show <id>`, `run <id> [--input]`; non-zero exit and the fix on a refusal.
- [x] `exposed = true | false` (default false): only exposed actions are listed, shown and run; the app checks it.
      No permission question, switch or log: de-scoped (decision 0188 §5).
- [x] E2E through the real binary, `--json` and readable output, against a real node and a stand-in window speaking the
      relay (`orrery-cli/tests/command.rs`); the real app's checks in `clients/app/src/host.rs`.
- [ ] No ConPTY run: the command has no interactive screen. No test drives a real window end to end.
- [x] Docs: `reference/cli.md`, a page on what agents can do in the app.

### 4 · The skill (0189)

- [x] The skill's text and the marked block; one adapter per agent CLI (its skills folder, its instructions file).
- [x] `orrery skills install [--agent]… [--yes]` (asks which agents unless told), `update`, `uninstall`: repeatable, never outside the markers, a
      changed skill kept and said.
- [x] The key in `config.toml` (`skills.install`); a start of the desktop app installs what the key names and lacks.
      A start of the CLI does not.
- [x] Mockup: the first-start dialog and the Settings rows (`design/desktop/desktop.dc.html`).
- [x] Desktop: the dialog on first start asks only for whom (all agents found, or the ticked ones) and installs.
- [x] Settings: a row per agent found (installed or not) with Install, Update and Remove, and one button for all,
      at any time.
- [x] Docs: `reference/cli.md`, `reference/config-keys.md`, `docs-site/use/desktop.md`.

### 5 · Menus (0190)

- [x] Mockup: an app menu with an added group, and a long one that scrolls.
- [x] The app's six menus named, built through one registry (`clients/desktop/ui/menus.ts`).
- [x] `[[menu]]` in the manifest; `app.*` checked against each menu's subject; `*` refused.
- [x] The added group in the shell; the stopped-extension case; the terminal ADE's palette fallback (`app.tab` items
      only) and its fixture.
- [x] The kit's call for a view to publish a menu; Files publishes its file menu.
- [x] Docs: `extend/manifest.md`, `extend/views.md`, the list of menu names.

### 6 · The sidebar's places (0191)

- [x] Mockup: a section at the top and at the bottom, folded and open, several stacked.
- [x] `sidebar.top` and `sidebar.bottom` in the manifest and `[layout]`.
- [x] `height` on the view (`%` or `px`, default `25%`) and its override in `[layout]`; a wrong value is refused with the fix.
- [x] Host placing and the shell's sections (fold, set height, the view scrolls inside, sessions fill the middle and keep three rows, hidden with the sidebar).
- [x] The terminal ADE's `pane.left` fallback, with a Rust test (`clients/app/src/pass.rs`); no conformance fixture:
      `ui-placements.jsonl` covers the harness's placements, not the ADE's views.
- [x] Docs: `extend/views.md` (Places, Limits), `extend/manifest.md`, `docs-site/use/desktop.md`.

### 7 · The docs, whole

- [x] Every page that names commands, menus, places, the node or skills reads true after steps 1 to 6:
      `docs-site/extend/` (overview, views, manifest, launchers), `docs-site/use/` (desktop, ade, ade-extensions),
      `docs-site/reference/` (cli, config-keys, environment), `docs-site/automate/`.
- [x] `node scripts/site/build-docs.mjs` passes.
- [x] Clips: `orrery command` and `orrery skills install` are terminal flows, so each gets a script and a row in
      plan 20's Clip coverage (`docs/plans/20-videos-pipeline.md`); marked `to render` if it cannot be rendered.
      Both scripts written (`command-run`, `skills-install`), both `to render`.

## Left open after the build (2026-12-16)

- Several nodes on one machine (step 2).
- The Layout dialog cannot move a view into the sidebar; a hand edit to `[layout]` needs a restart.
- Go to may open a sidebar view elsewhere (`desktop/ui/goto.tsx`, not checked).
- A section's own count in its header (drawn on the board) has no API.
- Cursor has no adapter (no confirmed user-level place); agent override variables are ignored.
- Menu items are 24 px as every app menu, not the board's 28; the Files tree's own menu does not scroll.
- Nothing was checked in a real window or on a Mac; the two clips are not rendered.
- `orrery ext check` compiles views: needs the compiler without nsh-bundler's editor/highlight/term features (about 120 crates today); descoped 2026-12-18.

## Order and what can run side by side

1 and 2 first, side by side (different crates). Then 3. Then 4 and 5 side by side. 6 at any time after its mockup.
7 last. At most 5 subagents at once, each on its own files; the main agent runs the tests, one runner at a time.

## Risks

- **An agent told by untrusted text to run an action.** Held only by `exposed = false` as the default: nothing
  asks the person before an exposed action runs (the permission layer is de-scoped).
- **Several nodes on one machine** is the largest unknown: today's node is "this machine's". If it proves too
  large, step 2 ships the ids and the default with one node, and several nodes move to their own plan.
- **Writing into other tools' files** (step 4): a wrong marker match could damage a person's instructions file.
  The uninstall and the "never outside the markers" rule get their own tests.
- **A view loaded by a call** adds memory nobody asked for by opening it.
- **An action is a contract with no version rule yet:** changing one's input breaks callers silently until the
  check refuses them.
- **Mac:** every step is built and tested on Windows first; the Mac is read from the code until a build runs there.
