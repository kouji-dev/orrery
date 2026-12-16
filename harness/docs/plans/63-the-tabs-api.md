# 63 · The tabs API: panes from extensions (decision 0184)

**Status.** Steps 1 to 5 built 2026-12-15 on Windows, uncommitted, waiting for review; Rust views (step 5's last box)
not built. Specs pass: the manifest, the config, the policy, the host, the SDK double, the shell's self-checks, and the
desktop's `ext_panes`, `web_page`, `pane`, `tabs`, `keys`, `view_tabs`, `files_changes`, `goto`, `drag`, `folders`
(`strip::at_1024_wide…` fails as it does on 0.30.15). Seen in the dev window: two files as sub-tabs of one Files pane
right of the session, each with its file icon; `web https://example.com` as a `browser:page` pane loading the page inside
the extension's own window; saved as `panes = ["improvements", "browser:page https://example.com/", "files:editor"]` with
`[tabs.items]`, and restored after a restart. That run found: a Files pane restored while the node restarts said "not
connected" and stayed so (fixed: the read is tried again).

Not checked: macOS (a web view in a child NSView is read from the code only); presses on the strip, the unsaved
question and the globe in the real window (headless specs only); a local file or folder in the web pane in the real
window; a press inside a page focusing its pane; the hand-edited `protocol.d.ts` / `protocol.schema.json` against
their generator. Not built: `openPane`'s `side`; Rust views; a minimum app version for an extension (an older app
ignores `[pane]`, so Files 0.2.0 opens no file in an app before this); `http` or `https` alone grants both. At a
release: `web` needs its entry in `extensions.json`, and Files 0.2.0, Changes 0.2.0 and the app go out together.
Board: `design/desktop/desktop.dc.html#tabs-api`. Paths are under `harness/`.

## Impact check

- **Levels:** the manifest (ext-api), the desktop's config (`[[tabs]]`), the app host (view instances, the bridge),
  the SDK (`@getorrery/app`), the desktop shell, three extensions (web, files, changes).
- **Decisions:** 0184 (new) amends 0167 §3 §7, 0178 §5 §6, 0142 §4. Invariant 12 holds: strips, focus and prompts
  are the host's. Consent: `[requires] web` is new and asked at install; a view's other grants do not widen.
- **UX:** a file opens as a sub-tab of one Files pane beside its session, with its file icon; the globe still adds
  one pane. Loading, failed and missing-extension states keep the pane's frame. Differs from VS Code (editor groups
  hold files only): a pane here is any extension's.
- **DX:** one call for the common case (`openItem`), a manifest table per pane kind, the test double answers the
  new calls, a mistake fails with the fix (an unknown kind names the kinds the extension declares).
- **Risks:** one VM per open pane (memory); `<WebView>` inside a view's child window is unproven on both systems;
  the view list exists twice (`clients/app/src/views.rs`, `pass.rs`) and the wasm state builds its own shape
  (`wasm_views.rs:816`); saved tabs of older versions must still open.

## What exists (mapped 2026-12-15)

- Model: `Pane {id, session, web?, title?}`, `DeskTab {…, panes, file?, view?}`, `MAX_PANES = 3`
  (`clients/desktop/ui/arrange.ts:171-212`). A web pane is `session = "web:<id>"`; kinds are told apart by
  `web !== undefined`. File and view tabs are paneless tabs (`FILE_VIEW = "files:file"`).
- State and saving: `clients/desktop/ui/tabs.ts` (`apply`, `loadTabs`, `watchTabs` → `tabsSave`); host
  `clients/app/src/sessions.rs:212`; config `core/crates/orrery-config/src/ade.rs` (`DeskTab` :244, `check_tabs`
  :1096, `open_tabs` :1123: an unknown pane string is dropped as a gone session).
- Operations: pure functions in `arrange.ts` (`webIn` :318 is the n + 1 rule), wrapped in `tabs.ts`.
- Rendering: `Panes` (`session.tsx:32`) has two branches (web, session); `PaneHead` (`pane.tsx:168`); view blocks
  from `viewBlocks` (`shell.ts:435`), one block per view key.
- Views: one VM per `ext:surface`, made at scan (`clients/app/src/pass.rs:82-171`, `views.rs:98-179`); placed by
  `orrery.blocks`; a view with no block is hidden and keeps running. Bridge ops in `Core::view_app`
  (`host.rs:762-859`); `run`/`openTab` go to the shell as `view.ask` (`ui/wiring.ts:221-442`). State:
  `app_state()` (`host.rs:1037`), mapped in `ui/sdk/app.ts:80-90`; types `clients/app-sdk-ts/src/index.ts`, double
  `testing.ts`.
- Manifest: `RawSurface`/`validate_surfaces` (`core/crates/orrery-ext-api/src/manifest.rs:1571, 2006`),
  `ViewPlace` :676; `[requires] ui` checks in `core/crates/orrery-policy/src/view.rs:91-150`.
- Files opens a file with `setShared("open")` + `openTab("file")` (`extensions/views/files/views/files.ts:333`),
  and serves `open-file` (:357); the shell's side is `shell.ts:573-596`.

## Steps

### 1 · The contract (built 2026-12-15, tests pass)
- [x] Manifest: `[pane.<id>]` (`entry`, `title`, `icon`, `items`, `once`) and `[action.<id>]` (`on`, `icon`,
      `title`, `when`, `run`) parsed and validated, each mistake with the fix; listed in the extension's info.
- [x] Config: a pane string `"<kind>"` / `"<kind> <state>"`, `[tabs.items]`, `[tabs.item]`; `open_tabs` keeps a
      pane whose kind is `<ext>:<id>`; `file = …` tabs read as a Files pane. Tests: parse, round trip, old files.
- [x] Shell model (`arrange.ts`): `Pane.kind`, `items`, `item`, `state`; pure `openPaneIn` (beside / tab / once),
      `openItemIn`, `closeItemIn`, `showItemIn`, `fromSaved` / `toSaved`; self-checks.

### 2 · Hosting and the bridge

**The wire, fixed before building** (shell = the desktop's JSX; host = `clients/app/src`; view = an extension's VM):

- **A pane's copy.** Key `<ext>:<pane>@<paneId>`. The shell posts `panes`: `[{ key, ext, pane, id }]`, every open
  extension pane of every tab. The host makes a view copy for each key it does not have (the bundle of the pane's
  `entry`, as `bundles::view` builds a surface's) and drops the copies no longer named. A copy is placed by
  `blocks` under its key, as a view is; with no block it is hidden.
- **What a copy knows of itself.** The shell posts `viewProps { key, props }` (the existing route) with
  `props.__pane = { id, tab, kind, title, icon?, badge?, state?, items, item, shown }` each time one of them
  changes. `pane()` with no id reads it.
- **The model.** The shell's `focus` post gains `desk: { folders, tabs, panes, sessions, folder, tab }` (`folder`
  and `tab`: the ids in front), shapes as decision 0184 §4; the host keeps it and `app_state()` carries `desk`.
- **The calls.** One new op of `orrery.app`: `{ op: "tabs", ask, args }`. `ask` is one of `openPane`, `openItem`,
  `closePane`, `focusPane`, `movePane`, `closeItem`, `showItem`, `setPane`, `updateItem`. The host refuses, with
  the fix, a `kind` that is not `<caller's ext>:<a pane it declares>` (openPane, openItem) and a `pane` that is
  not the caller's own kind (the rest; `setPane` and `updateItem` only the caller's own copy), then sends the
  shell `view.ask { key, ext, ask: "tabs", id, what: ask, args }`; the shell acts and answers through
  `orrery.answer` (`{ pane }` for the two opens, `{}` for the rest, or `{ error }`).
- **Kinds and buttons.** The host sends the shell `paneKinds`: `{ kinds: [{ kind, ext, pane, title, icon?, items,
  once? }], actions: [{ id, ext, on, icon, title, when, run }] }` at start and when the extensions change.
- **Dirty items.** No veto: `updateItem(id, { dirty })` marks it; the shell asks before closing a dirty item.
- **The terminal app** (`orrery --ade`): the `tabs` op is refused ("panes are the desktop app's").
- [x] A view copy per open pane: key `ext:pane@<paneId>`, made when the shell names it, gone with its pane
      (`pass.rs`); hidden with no block.
- [x] State to views: `folders`, `tabs`, `panes`, `sessions` in `app_state`; `self` for a pane's own copy.
- [x] Calls: `openPane`, `openItem`, `closePane`, `focusPane`, `movePane`, `closeItem`, `showItem`, and the pane's
      own (`setTitle`, `setIcon`, `setBadge`, `updateItem`, `save`, close-item veto, shown / hidden), checked
      against the caller's own kinds.
- [x] SDK: `app.ts`, `index.ts`, `testing.ts` (the double), docs.
- [x] Shell: an extension pane drawn in a group (header: icon, title, close; the sub-tab strip with file icons and
      the unsaved dot); `[action]` buttons in a pane's header by `when`; missing / failed states.
- [x] Specs: a fixture extension with a pane and items, headless (`clients/desktop/tests`).

### 3 · Files and Changes
- [x] Files: `[pane.editor]`; a double press and `open-file` call `openItem`; unsaved changes refuse a close.
- [x] Changes: one press on a file shows it in the tab's Files pane.
- [x] Old `file` tabs restored as items; the `file` surface goes.

### 4 · The web page
- [x] `<WebView>` for a view granted `[requires] web`; proved in a child window on Windows and macOS first.
- [x] The `browser` extension: today's `web.tsx` as `[pane.page]`, the globe as its `[action]`; saved addresses kept.

### 5 · Around it
- [x] Mockups: the Files pane with icon sub-tabs, the pane states, on the existing boards.
- [x] Docs: `extend/views.md` (panes, items, the model, actions), `extend/manifest.md`, `reference/config-keys.md`,
      `use/desktop.md`; plan 20's clip row.
- [ ] Rust views: the WIT world and `orrery-view` (after the JSX API holds).
