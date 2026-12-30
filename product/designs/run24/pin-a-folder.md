# Pin a folder: it stays open and in place

Item: `Fmya7qojpodoq` (feature, P1, desktop). Run 1 of 3 of the feature the user calls "places" (group `Gmya84610`).
Runs 2 (`Fmya7qopelltm`, an extension's own folder, Browser first) and 3 (`Fmya7qoyf9ddn`, an extension runs once) are
not designed here. §6.9 says what this run leaves open for them.

Paths are under `harness/` unless they start with `docs-site/`, `design/`, `docs/` or `product/`. Code was read on
2026-12-30 in the worktree `improvements` (branch `orrery-loop`, with run 23 uncommitted in it). Nothing was run or built.

The idea's line numbers are older than the tree. The ones below are today's: the list of folders is built at
`clients/app/src/sessions.rs:1611` (the idea says 1466), `change()` starts at `:621` (the idea says 614).

## 1. Problem

| Who | Today | Done means |
|---|---|---|
| A person with 2 or 3 folders they return to all day | The top bar lists the open folders in the file's order (`clients/desktop/ui/tabs.ts:81`). Opening a folder listed above Shop moves Shop's tab to the right | A pinned folder's tab is first in the bar. Opening or closing any other folder does not move it |
| The same person | The ✕ sits in the tab, 2 points from its right edge (`clients/desktop/ui/topbar.tsx:176`). One slip closes it | A pinned tab has no ✕. Closing takes two chosen steps: Unpin, then close (or one menu item that says both) |
| The same person, after a restart | Open folders come back (`[[folders]] open`), closed ones stay closed | Pinned means open: it is in the bar after every start |
| Later commands for folders (none exists: run 23 added `orrery.session.*` only) | Nothing says which folder is the person's alone | The host refuses to close or delete a pinned folder, whoever asks, with the fix in the words |

What a folder is today, from the code:

| Fact | Where |
|---|---|
| `[[folders]]` has three keys: `name` (unique), `open` (`Option<bool>`), `shown` (bool, one folder at most) | `core/crates/orrery-config/src/ade.rs:367-376`, `:1476-1481`, `:1565` |
| The file's order is the sidebar's and the top bar's | `clients/app/src/sessions.rs:2`, `clients/desktop/ui/tabs.ts:81` |
| The host answers each folder as `{ name, open?: true, shown?: true }`, built by hand | `clients/app/src/sessions.rs:1611-1620` |
| Calls: `folderSave`, `folderRemove`, `folderMove`, `folderOpen`. Only the shell can make them (`core.shell.handle`) | `clients/app/src/sessions.rs:30-43`, `:60` |
| A rename copies every other key of the row | `clients/app/src/sessions.rs:715-722` |
| `folderOpen` is shown before the host answers, and a refusal does not put the tab back | `clients/desktop/ui/sessions.ts:120-123` |
| Drag order: the sidebar's rows only, pointer based, `folderMove { name, before }` | `clients/desktop/ui/rail.tsx:170-215`, `sessions.ts:118` |
| The first folder of the file takes sessions and tabs that name none | `sessions.ts:128`, `tabs.ts:78`, `raildata.ts:32`, `screens/new-agent.tsx:132` |
| A workspace's `[[folders]]`, when it has any, replaces the person's; the window cannot change it | `ade.rs:1212`, `sessions.rs:985-988` |
| A hand edit to `[[folders]]` needs a restart | `docs-site/reference/config-keys.md:509-510`, `clients/desktop/ui/config-sync.ts:54-66` |
| There is no "close all folders" and no keyboard way to a folder's menu. F2 renames, j / k walk, Enter shows | `rail.tsx:419-429`, `:510-514` |

Limits: config is the setup (0003). No poll, no timer, no work per frame. A file with no pin is not rewritten.

## 2. Patterns found (checked 2026-12-30)

| Candidate | What it does | Fits |
|---|---|---|
| What we have | `open` and `shown` on the row; `closeFolder`; a rename that keeps a row's keys | Yes: one more boolean on the same row, one more call beside the four. Chosen as the base |
| [VS Code pinned tabs](https://code.visualstudio.com/docs/configure/custom-layout), page opened | "Pinned tabs always appear first before non-pinned tabs", "do not scroll out of view", "do not close when using … Close Others or Close All". Pin from the context menu or a command. `pinnedTabSizing: compact` "will only show as icon or first letter" | Yes: first in the bar, never scrolled away, compact when crowded, a command for the keyboard. Not taken: "Unpin an editor by clicking on the pin icon", see §5 |
| [VS Code issue 214527](https://github.com/microsoft/vscode/issues/214527), page opened | Opened 6 Jun 2024, closed as not planned 30 Aug 2024. The ✕ on a pinned tab "can't be hidden, so it's still quite accident prone" | Yes, as the thing to avoid: our pinned tab has no ✕ |
| [Chrome](https://support.google.com/chrome/answer/2391819), page opened (it served the Android text) | "Pinned tabs are on the left most side of the tab strip." Pin and Unpin are in the tab's menu | Yes: the menu holds both words |
| [cmux changelog](https://cmux.com/docs/changelog.md), first 100,000 characters read | 0.65.0, 5 Oct 2026: "pinned workspaces still ask" before they close; reordering stays "within their pinned or unpinned section" | Partly. We refuse and name the fix where cmux asks: an ask can be answered by a slip too |
| [Linear favorites](https://linear.app/docs/favorites), page opened | A second list in the sidebar, `Alt F` toggles, `X` on hover removes | No: a second list moves the row, and the user said "it remains in its own place in its order" |

Not opened by this design: the Firefox help page (it did not load), Slack, the Cursor forum thread, the JetBrains plugin
and cmux 0.61.0 (past the part read). The last three are the ideator's links.

Choice: what we have, with VS Code's rules for where a pinned tab sits and how it shrinks.
What would change it: the user wanting the sidebar row to move too. Then the row moves in the file and §6.2 goes.

## 3. Impact

| Area | What changes |
|---|---|
| Config | `[[folders]]` gains `pinned` (bool, written only when true). `[keys.bind]` gains the command `pin-folder` |
| Host (Rust) | `orrery.folderPin`. `folderOpen` with `open: false` and `folderRemove` refuse a pinned folder. `list` answers `pinned`, and `open` for a pinned one |
| Shell (TS) | The top bar's order, the tab, the row, the folder's menu, one command. Two pure functions in a new file with its test |
| Views' SDK, CLI, node, wire, manifest | Nothing. `[app]` is not in the manifest today (`core/crates/orrery-ext-api/src/manifest.rs` has no such table) and this run adds nothing there |
| Decisions | A proposed one, next free number (0208 today, check when building): amends 0179 §1 and §5, and 0164 §9. No invariant moves |
| Platforms | Desktop only: folders exist nowhere else (0164). The TUI has nothing to draw |
| Old versions | 0.30.21 and 0.30.22 ignore `pinned` and say one line. Older ones: see §10 |
| Clip | None: the desktop app is not recordable yet (CLAUDE.md, "Every demoable feature has a clip"). A row in plan 20 says so |

## 4. Options

Where a pinned folder sits:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| A. The row stays; only the top bar draws pinned ones first | 5 | 5 | 5 | 5 | 4 | 5 | **29** |
| B. Pin moves the row to the top of the file | 4 | 3 | 5 | 5 | 4 | 2 | 23: it changes the first folder, which takes loose sessions (`sessions.ts:128`); Unpin cannot put the row back |
| C. A second list, "Pinned", in the sidebar | 3 | 2 | 5 | 5 | 2 | 4 | 21: a second kind of thing; the user said the row keeps its place |

What holds the pin:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| A. The host refuses close and delete; the shell checks first and shows no ✕ | 5 | 5 | 5 | 5 | 4 | 5 | **29** |
| B. The shell alone hides the ✕ | 3 | 5 | 5 | 2 | 5 | 5 | 25: the next caller of `folderOpen` closes it |
| C. Closing a pinned folder asks first (cmux) | 3 | 4 | 5 | 3 | 3 | 5 | 23: a new question, and Enter answers it |

## 5. Decision

| # | Choice | Why | What we give up |
|---|---|---|---|
| 1 | `pinned = true` on the folder's row, and one call `folderPin { name, pinned }`. Pinning writes `open = true` in the same write | One boolean beside `open` and `shown`; by hand it does the same (0003) | A pinned folder cannot be closed. That is the point |
| 2 | The sidebar's row does not move. The top bar draws pinned folders first; both groups keep the file's order | The bar is the only place where others' opening and closing shifts a tab | The bar's order and the sidebar's differ once something is pinned |
| 3 | A pinned tab shows a pin mark where the ✕ was. The mark is not a button | A slip on a button that unpins would move the tab back: the jump this feature removes | Unpin costs a right-click and a press, or the command. VS Code unpins on a press of the icon |
| 4 | The host refuses `folderOpen { open: false }` and `folderRemove` on a pinned folder, with the fix. Rename and drag stay | "Whoever asks": `change()` does not know the caller (`sessions.rs:621`) | A later command that moves or renames a folder must refuse a pinned one by itself |
| 5 | Crowded bar: pinned tabs go to 48 points (initial and pin) and never scroll away; the others scroll in what is left | VS Code's `compact`; the initial is the sidebar's own plate (`rail.tsx:262`) | Two pinned folders with the same initial look alike until the tooltip |
| 6 | Keyboard: a command `pin-folder`, "Pin or unpin the folder in front", in Commands and `[keys.bind]`, with no chord of its own | No folder menu is reachable by key today; a default `ctrl+alt` chord would be taken from every terminal | A key needs one line in the file, or two presses through Commands |
| 7 | No `orrery.folder.pin` action in this run or later, and no `pinned` in `desk.folders()` yet | The pin says the person decides. An action that unpins ends that; one that only pins gives any program a way to hold the person's bar. No folder action exists for a caller to need the flag (`clients/desktop/src/session_actions.rs:36` lists four, all for sessions) | Extensions cannot tell a pinned folder. Run 2 adds it with the first folder an extension owns |
| 8 | Unpin uses the `pin` icon, "Unpin and close" the `close` icon | The app's icons have `pin` and no `pin-off` (`clients/app/ui/sdk/ui.tsx:524`). A new one is an icon every view may name: an SDK change nobody asked for | The card draws `pin-off` |

## 6. Design

### 6.1 The key and the calls

| Thing | Shape | Rule |
|---|---|---|
| `[[folders]] pinned` | `bool`, `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`, after `shown` (`ade.rs:375`) | Never written `false`: Unpin removes the key |
| `orrery.folderPin` | `{ name: string, pinned: boolean }`, answers the whole list as every call does | `pinned: true` writes `pinned = true` and `open = true`. `false` removes `pinned` and leaves `open` |
| The folder in `list` | `{ name, open?: true, shown?: true, pinned?: true }` | A pinned folder is answered `open: true` whatever the file says. A folder from a workspace's file is never answered pinned |
| `Folder` in the shell | gains `pinned?: boolean` (`clients/desktop/ui/sessions.ts:64`) | Read only from the host's answer |

The host's words (each goes through `say` with `✗` in front):

| When | Words |
|---|---|
| `folderOpen { open: false }` on a pinned folder | `` `payments` is pinned, so its tab stays in the top bar: right-click it and press Unpin, then close it `` |
| `folderRemove` on a pinned folder | `` `payments` is pinned, so it is not deleted: right-click it and press Unpin, then delete it `` |
| `folderPin` with no boolean | `` `folderPin` needs `pinned`: true or false `` |
| `folderPin` on a name the person's file lacks | the words of `gone("folder", name)` (`sessions.rs:985`), which name the workspace's file |

A pin by hand with `open = false` on the same row is not an error: the app must open (0200), and pinned wins.

### 6.2 Order

One pure function, `pinnedFirst(list)`: the pinned ones, then the others, each in the order given. Two passes, no sort.

`openFolders()` (`tabs.ts:81`) becomes `pinnedFirst(folders().filter((f) => f.open)).map((f) => f.name)`. Everything
that reads the bar's order follows with no other change:

| Reader | Where | Effect |
|---|---|---|
| The strip | `topbar.tsx:120` | Pinned first |
| Next and previous folder | `tabs.ts:166-171` | They walk the bar as it is drawn |
| The folder in front when none is picked | `tabs.ts:86-88` | The first pinned one |
| The folder shown after a close | `tabs.ts:156-158` | The neighbour in the bar |
| Go to, the sidebar, "the first folder" | `screens/goto.tsx:108`, `raildata.ts:30-33`, `sessions.ts:128` | Unchanged: they read `folders()`, the file's order |

### 6.3 On screen

The card's three screens (in `idea-Fmya7qojpodoq.md`, beside this file) are the mockup to build from. What they do not say:

| Place | Not pinned (today) | Pinned |
|---|---|---|
| Top-bar tab (`topbar.tsx:161-177`) | folder icon, name, count, state mark, ✕ | The same, with `<Icon name="pin" size={12} tone="d" />` in a 24-point box where the ✕ was, so the tab's width does not change. Label `Folder payments, pinned`. Tooltip of the mark: `Pinned · right-click to unpin` |
| Sidebar row (`rail.tsx:292-335`) | plate, name, count, ⋯ on hover | A 12-point pin between the name and the count. Label `Folder payments, pinned`. The row does not move |
| Icons-only rail (`rail.tsx:361-378`) | plate; tooltip `payments\n3 sessions` | Tooltip `payments\n3 sessions · pinned`; label `Folder payments, pinned`. No mark: the plate is 20 by 18 |
| Agent mode | no folder tabs (`topbar.tsx:255`) | The sidebar's mark and the menu only |
| Go to | `folder · 3 sessions` | Unchanged |

The folder's menu (`menus.ts:146`, used by the row, its ⋯ and the tab):

| Not pinned | Pinned |
|---|---|
| New session here… | New session here… |
| Rename `F2` | Rename `F2` |
| **Pin** (icon `pin`, id `pin`) | **Unpin** (`pin`, id `unpin`), **Unpin and close** (`close`, id `unpin-close`) |
| Remove duplicate sessions | Remove duplicate sessions |
| Delete folder | Delete folder, disabled, with `unpin first` in the dim text at the right (the `keys` slot, as `stopped` uses it at `menus.ts:106`) |

`folderMenu(folder?, pinned?)`. What extensions add to `app.folder` follows as today; its subject does not change.

What each press does:

| Press | Calls | Then |
|---|---|---|
| Pin | `folderPin { name, pinned: true }` | The list comes back; the tab is in the pinned group (it appears if the folder was closed). The folder in front stays in front. `✓ payments is pinned: it stays open, first in the top bar` |
| Unpin | `folderPin { name, pinned: false }` | The tab goes back to its place in the file's order and gets its ✕. `✓ payments is unpinned` |
| Unpin and close | `folderPin { …false }`, then `closeFolder(name)` when it answered | Two writes, in order (one worker: `sessions.rs:49-51`) |
| `pin-folder` | Pin or Unpin on `shownFolder()` | No folder in front: `✗ No folder is in front: press one in the sidebar, then try again.` |

Pin and Unpin wait for the host's answer before anything moves: one move, no flicker, and nothing to take back on a
refusal. While the file does not read, `saveRefusal()` (`trouble.ts:15`) is said and nothing changes.

No animation: a tab that changes group jumps, as a dragged row does today. The `✓` line says why.

### 6.4 A crowded bar

Today: when `tabs × 96 > room`, only the tabs that fit are drawn from `first`, and a button lists them all
(`topbar.tsx:119-125`, `:183-195`). A pinned tab would scroll away with the rest.

`stripFit(room, pinned, rest, first)`, pure, beside `pinnedFirst`:

| Case | Rule |
|---|---|
| Not crowded: `(pinned + rest) × 96 <= room` | Every tab at its full width, as today |
| Crowded | Pinned tabs are 48 points each (`PIN_W`): the plate with its state mark, and the pin. Tooltip `payments · 3 sessions · pinned` |
| How many pinned are drawn | `min(pinned, floor((room - 44 - keep) / 48))`, `keep` being 96 when there is an unpinned tab, else 0 |
| How many of the others | `max(1, floor((room - 44 - drawn × 48) / 96))` when there is one, from `first`, which the wheel and the folder in front move as today |
| A pinned folder that is not drawn | It is in the Every folder list, with a pin as its icon (`overflowMenu` gains the kind `pinned`). If it is the one in front, it takes the last pinned place |
| Crowded or not | Decided from the full widths, as `squeeze` is (`topbar.tsx:109`), so the bar does not flip between two forms |

No limit on how many folders are pinned. Narrow window (`W < 900`, `shell.ts:90`): the same rules on less room.

### 6.5 Who can do what

| Act | Not pinned | Pinned |
|---|---|---|
| Close its tab | ✕, as today | No ✕. `closeFolder` and `setFolderOpen(name, false)` return with the host's words before they hide anything; the host refuses too |
| Delete | Menu, with Undo | Disabled in the menu; the host refuses |
| Rename | F2, double press, menu | The same; the pin stays (`sessions.rs:719`) |
| Reorder | Drag the row | The same; the bar follows inside each group |
| New session here, Remove duplicates, extensions' items | As today | The same |
| Its sessions and tabs | Close as today | The same: the pin holds the folder, not what is in it. The folder stays when its last session leaves |
| An agent or an extension | No folder call exists | No folder call exists. `orrery.session.*` does not close or delete folders |

`setFolderOpen` also reads the list again when the host refuses, then throws as before. Today a refused close leaves
the tab hidden until the next start. With a pin written by hand while the app is open, that would hide a pinned tab.

### 6.6 Keyboard and screen reader

| Need | How |
|---|---|
| Pin or unpin by key | Commands (`ctrl+space`, then the list) or Go to with `>`: "Pin or unpin the folder in front". A chord: `[keys.bind] pin-folder = "ctrl+alt+home"` or Settings › Keys |
| Know it is pinned without sight | The tab's and the row's label end in `, pinned`. The menu's words are text |
| Know it without colour | The pin is a shape; a pinned tab has no ✕ |
| After Pin | The `✓` line in the footer |

`pin-folder` is listed in Commands without a chord, as Back and Forward are (`screens/palette.tsx:29`), and run by
`runOwn` (`keybind.ts:108`).

### 6.7 Failure paths

| Case | What happens |
|---|---|
| The file does not read | Pin and Unpin say `saveRefusal()`. Pins of the last good setup still hold: every change is refused then (0200) |
| The file cannot be written | The host's error is said; nothing moved, since nothing moved before the answer |
| A crash between the two writes of Unpin and close | The folder is unpinned and open: the safe side |
| Pinned by hand while the app is open | The window shows a ✕ until restart (`[[folders]]` needs one). A press: the host refuses, the list is read again, the pin shows |
| Another writer at the same time | One locked read-modify-write (`ade::edit`, `sessions.rs:259`) |
| The folder was deleted elsewhere | `gone("folder", name)` |
| A workspace's own list of folders | Its pins are ignored: the window cannot change that list, so it could never unpin |
| 1,000 folders, all pinned | Two passes over the list per read of the order; the bar draws what fits |
| A name 200 characters long | Ellipsis as today; the tooltip has it whole |
| The last open folder, Unpin and close | The window is empty until one is opened, as today (`docs-site/use/desktop.md:264`) |
| `home` | Pins like any folder. Not deleted while pinned; the rule that makes it again is untouched |

### 6.8 Security

| | |
|---|---|
| Trusted | The person's `config-ade.toml`, and the shell |
| Not trusted | A workspace's file (trusted folders only, and its pins are ignored); views and agents (they have no folder call) |
| Where they meet | `change()` in the host. The refusal is by the row's `pinned`, read under the file's lock, not by what the shell believes |
| Not a lock | A program that can write the person's files can remove the key. Said in Limits |

### 6.9 What stays open for runs 2 and 3

| Their need | Left open how |
|---|---|
| A folder of an extension, pinned from its first day | `folderPin` and the refusals go by `name` and `pinned`, not by what the folder holds. Run 2 writes its row with `pinned = true` and gets the tab, the mark and "unpin, then close" with no new rule |
| "Turn off" where others have Delete folder | `folderMenu` takes one more argument then. The disabled Delete is one item |
| An icon for an extension's folder | The compact tab draws the sidebar's `Plate`. Run 2 gives it an icon in one place |
| Its folder can be first in the bar | From this run on, the first tab is the first pinned folder. Every "home for a session" reads `folders()`, not `openFolders()` (§6.2), and this run keeps that. Run 2's split, "the folders of sessions", is the ideator's first step there: `tabs.ts:78`, `sessions.ts:128`, `raildata.ts:32`, `new-agent.tsx:132`, and "the folder in front" in `tabs.ts:97-108`, `main.tsx:89` |
| `view`, `state` and an id on the row | `pinned` is one more key; nothing reads a row by position |
| `[app]` in the manifest | Untouched |
| Extensions read `pinned` | Not added here (§5, 7). Run 2 adds it to `deskOf` (`clients/desktop/ui/arrange.ts:519`) and `DeskFolder` (`clients/app-sdk-ts/src/index.ts:220`) |

## 7. Shared patterns

| Pattern | Change | Every place that must use it |
|---|---|---|
| New, in `product/patterns.md`: "A pinned folder is closed and deleted by the person only" | What: the host refuses by the row's `pinned`, with the fix. When: any call or command that closes, deletes, moves or renames a folder for someone else | `folderOpen`, `folderRemove` now. A later `orrery.folder.*` |
| "A no holds while the file cannot be read" | Used as it is | Pin and Unpin |
| `pinnedFirst` | New, one copy | `openFolders()` only; every reader goes through it |

## 8. Tasks

Three parts, at the same time, sharing no file. The wire is fixed in §6.1, so no part waits for another.
Each part writes and compiles its tests and runs none. The main agent runs them at the end, one runner at a time.

| Part | Files | Steps, in order |
|---|---|---|
| A. Host and config (Rust) | `core/crates/orrery-config/src/ade.rs`, `clients/app/src/sessions.rs` | 1. `Folder.pinned`, the module's example (`ade.rs:85`), `"pin-folder"` in `KEY_COMMANDS` (`:608`), the test's `Folder { … }` (`:2484`). 2. `"folderPin"` in `CALLS` and in `change()`. 3. The two refusals. 4. `list`: `pinned`, `open` for a pinned one, nothing for a workspace's list (`layers` says whose the folders are, as it does for sessions at `:1520`). 5. Tests of §9 |
| B. Shell (TS) and its window tests | `clients/desktop/ui/pins.ts` and `pins.test.ts` (new), `sessions.ts`, `tabs.ts`, `topbar.tsx`, `rail.tsx`, `menus.ts`, `menus.test.ts`, `keys.ts`, `keys.test.ts`, `keybind.ts`, `screens/palette.tsx`, `clients/desktop/tests/folders.rs` | 1. `pins.ts`: `pinnedFirst`, `stripFit`, with the test. 2. `sessions.ts`: `pinned`, `setFolderPinned`, the check and the reread in `setFolderOpen`. 3. `tabs.ts`: `openFolders`, the check in `closeFolder`, `togglePin`. 4. `menus.ts` and `rail.tsx`: the menu, the row, `Plate` exported. 5. `topbar.tsx`: the tab, the compact form, the list. 6. `keys.ts`, `keybind.ts`, `palette.tsx`: `pin-folder`. 7. Window tests |
| C. Paper | `harness/docs/decisions/0208-a-pinned-folder-stays-open-and-first.md` (new, proposed), `harness/docs/vision.md` (its row), `design/desktop/desktop.dc.html`, `design/design-system/components/bundle.js`, `docs-site/use/desktop.md`, `docs-site/reference/config-keys.md`, `clients/desktop/CHANGELOG.md`, `product/patterns.md`, `docs/plans/20-videos-pipeline.md` | 1. The boards (§12), marked "not built" until B is in. 2. The decision. 3. The docs with their Limits (§11). 4. The changelog lines under the section not yet released. 5. The pattern. 6. The plan's row: no clip, the desktop is not recordable. 7. `node scripts/site/build-docs.mjs` |

## 9. Targets

| Target | Today | With it | Checked by |
|---|---|---|---|
| A pinned tab's place when another folder opens or closes | Moves by one | Does not move | `folders.rs` |
| Presses to close a folder by a slip | 1 | None on a pinned one: no ✕ | `folders.rs` |
| Writes for Pin, Unpin, Unpin and close | - | 1, 1, 2 | `sessions.rs` tests |
| A file with no pin, after a start | Not rewritten | Byte for byte the same | `sessions.rs` test |
| Calls at start | 1 (`sessions`) | 1 | Reading `load()` |
| Work while idle | None | None: no timer, no poll, no new effect | Review |
| Room 500, 3 pinned, 6 others | 4 of 9 drawn, any of them | 3 pinned at 48 and 3 others: 6 of 9 | `pins.test.ts` |
| Room 300, 8 pinned, 2 others | 2 of 10 | 3 pinned and 1 other; 6 in the list | `pins.test.ts` |
| Room 2000, 3 pinned, 6 others | All at full width | The same, pinned first | `pins.test.ts` |
| Every refusal | - | Names the folder and the next press | `sessions.rs` tests |

Tests that must exist:

| Where | Name |
|---|---|
| `ade.rs` | `a_folders_pin_parses_and_is_written_only_when_set` |
| `ade.rs` | `a_folders_unknown_key_is_ignored_and_named` (what this app does with the next key, as 0.30.21 does with `pinned`) |
| `sessions.rs` | `a_pin_is_written_with_open_and_unpin_leaves_the_folder_open` |
| `sessions.rs` | `a_pinned_folder_refuses_close_and_delete_with_the_fix` |
| `sessions.rs` | `a_pin_survives_a_rename_and_a_move_and_the_row_keeps_its_place` |
| `sessions.rs` | `a_pin_written_by_hand_reads_as_open_and_the_file_alone_does_the_same` (0003: both routes) |
| `sessions.rs` | `a_workspaces_pin_is_ignored` |
| `sessions.rs` | `a_file_with_no_pin_is_not_rewritten` |
| `pins.test.ts` | pinned first, each group in the file's order; the three rooms above; the pinned one in front is always drawn |
| `menus.test.ts` | the ids of a pinned and an unpinned folder's menu; Delete disabled with `unpin first` |
| `keys.test.ts` | `pin-folder` has no chord in any preset and takes one from `[keys.bind]` |
| `tests/folders.rs` | `pinning_a_folder_puts_its_tab_first_and_leaves_its_row_in_place` (it pins the second folder; a session that names no folder still shows under the first) |
| `tests/folders.rs` | `a_pinned_tab_has_no_close_and_its_menu_unpins_and_closes` |
| `tests/folders.rs` | `a_pin_is_there_after_a_second_start_even_from_a_file_that_says_closed` |
| `tests/folders.rs` | `pin_folder_from_commands_pins_the_folder_in_front` |

Both modes (CLAUDE.md, Testing): the window tests are the interactive one. `orrery` itself changes nothing, so
`run -p` and `serve` have nothing to refuse. The file route is the by-hand test.

## 10. Way back

| From | To | What happens |
|---|---|---|
| A file with no `pinned` | This version | Nothing is pinned. No migration, nothing written |
| A file with `pinned` | 0.30.21 or 0.30.22 | The key is ignored and named once in the footer: "Orrery ignores a line of config-ade.toml: folders.0.pinned. The rest applies." (`ui/notices.ts:102`, `ade.rs:1245`). The folder has its ✕ and can be closed or deleted. A rename, a move and a close keep the key (`sessions.rs:719`, `:756`, `:745`), so the pin is back in the newer app. Nothing refuses a folder: `odd` checks sessions and shells only (`sessions.rs:1565-1568`), unlike run 23's `id` |
| A file with `pinned` | Before 0.30.21 | Read from the changelog ("always opens" is 0.30.21's) and commit 956a58fb, not run: an unknown key stops the start. Remove the `pinned` lines first |
| Switch it off | - | Unpin each folder, or delete the `pinned` lines and restart. With the code reverted, the key is an ignored line |

## 11. Known limits (for the docs pages' Limits)

- The pin holds the folder. Its sessions and its tabs close as before.
- A pin is a rule of the app, not a lock on the file: a program that can write your files can remove it.
- Orrery 0.30.21 and 0.30.22 ignore `pinned` and can close or delete the folder. Older versions do not start with it.
- A pin written by hand shows after a restart. Until then a close is refused and the pin appears.
- Pins in a workspace's own `config-ade.toml` are ignored.
- Agent mode has no folder tabs: the pin shows in the sidebar only.
- In a crowded bar a pinned tab is its folder's initial. Two with the same initial differ by their tooltip.
- Pinned folders that do not fit, even small, are in the Every folder list.
- The top bar's order differs from the sidebar's once a folder is pinned. Next and previous folder follow the bar.
- A pinned folder is not deleted: unpin it first. Delete has no Undo for the pin (the folder comes back unpinned).
- `pin-folder` has no key until you bind one.
- No agent and no extension can pin, unpin, or see that a folder is pinned.
- Cost: one boolean a folder, and two passes over the open folders each time the order is read.

## 12. Mockups and docs

Boards, in `design/desktop/desktop.dc.html` (the prototype's markup is in `design/design-system/components/bundle.js`,
folders at `:7398`, the menu at `:7476`). No new board file.

| Section | Change |
|---|---|
| `#folders-as-tabs` (`:322`) | A pinned folder: the pin for the ✕ on its tab, the pin on its row, pinned tabs first. A second still: the crowded bar with three 48-point pinned tabs. The note's list gains the rule |
| `#session-folder-menu` (`:415`) | Pin. A second still for a pinned folder: Unpin, Unpin and close, Delete folder disabled with `unpin first`. The icons are the app's (§5, 8) |
| `#session-compact-rail` (`:742`) | The tooltip of a pinned folder |

Docs:

| Page | Change |
|---|---|
| `docs-site/use/desktop.md` | The Top bar and Rail rows (`:39`, `:41`); a "Pin a folder" point with the actions at `:253-270`; `:264` and `:326` (closing a folder's tab) say a pinned one has no ✕; `:329` (next and previous follow the bar); `:345` (what comes back); a **Limits** list from §11 |
| `docs-site/reference/config-keys.md` | `:389`: `pinned`, and "The file's order is the top bar's" becomes "…the sidebar's; in the top bar pinned folders come first". `:369`: `pin-folder`. The example at `:473`. `:509`: a hand edit needs a restart, said for `pinned` |
| `clients/desktop/CHANGELOG.md` | What the person can do, and the line about going back to an older version |
| Not touched | `reference/cli.md`, `reference/environment.md`, `extend/views.md`: no command, variable or SDK call changes |

## 13. The attack on the design

Done by the author of this file, not by a fresh subagent: a subagent starts none (CLAUDE.md).

| Attack | Answer |
|---|---|
| The pin mark looks like a button and does nothing | Its tooltip says "right-click to unpin". Open question 1 |
| `openFolders()` in a new order breaks who takes loose sessions | No: those read `folders()` (§6.2). A test pins the second folder and checks a loose session still shows under the first |
| A pinned folder closed by an older app comes back open | Yes, by design: pinned means open. Said in Limits |
| Unpin and close is two writes | A crash between leaves it open and unpinned. One call with two flags would be a second way to close |
| The host refuses, but `tabsSave` could drop `shown` | It only moves `shown` (`sessions.rs:560-578`); it never writes `open` |
| `migrate_open` runs on a hand file with `pinned` and no `open` | It opens the folders the tabs use, as before; the pinned one is answered open anyway |
| The command has no key, so nobody finds it | It is in Commands and in Settings › Keys. A default chord is open question 2 |
| Compact tabs at 48 points cannot show a count | The count is in the tooltip and on the sidebar's row |
| Simpler: no compact form, let pinned tabs scroll | Then a pinned tab leaves the bar when the folder in front is far right: not "in place" |

## 14. Not verified

- Nothing was built or run. Every claim about behaviour is from reading the code.
- That an app before 0.30.21 refuses an unknown key: from the changelog and a commit's title.
- How `ui/*.test.ts` are run: the command was not found.
- Whether the window tests (`Headless`) can set the window's width. If not, the crowded bar is proved by `pins.test.ts` and by eye.
- Whether a `say` line is read out by a screen reader, and whether a folder's tab is reached with the Tab key.
- The exact lines of the folder tab in `bundle.js`; only the folders' rows and the menu were found.
- Firefox, Slack, the Cursor thread, the JetBrains plugin and cmux 0.61.0 were not opened by this design.
- 0208 is the next decision number today; another run may take it first.

## Open questions for the user

1. The pin mark is not a button (Unpin is in the menu and the command). VS Code unpins on a press of the icon. Keep ours?
2. `pin-folder` has no default key. Give it one in every preset (which)?
3. No `orrery.folder.pin` action, ever, and `pinned` reaches extensions only in run 2. Agreed?
4. Unpin reuses the `pin` icon, since the app has no `pin-off`. Add one to the app's icons instead?
5. Pins in a workspace's file are ignored. Agreed?
