# Design: a folder an extension fills ("place"), Browser first; and an extension that runs once

Written ahead of its run, 2026-12-31. Nothing is built. Paths are under `harness/` unless they start with `product/`,
`design/` or `docs-site/`. Line numbers are of `ce4b725a` (run 24 is in it: pinned folders, decision 0208). Run 25 is
being built on top as this is written (`product/designs/run25.md`): it moves lines in `sessions.rs`, `ade.rs` and
`rail.tsx`, gives a folder a `description`, and lets an extension open its own kind of file. Go by the names, not the numbers.

| Idea | Here |
|---|---|
| `Fmya7qopelltm` An extension can have a folder of its own, and still open beside a session. Browser first | **Run A**, sections 1 to 14 |
| `Fmya7qoyf9ddn` An extension runs once, for its folder and every session | **Run B**, section 15. Designed, **not to build yet**: its own measured verdict is "not now" |

## 0. Where the brief, the card and the code disagree

| Said | What the code or a decision says | Taken here |
|---|---|---|
| Brief: a place sits in the list "without a `[[folders]]` row of the person" | Order, name, pin, open and the folder in front all live on that row (`core/crates/orrery-config/src/ade.rs:368-380`) and follow a rename, a move and a pin (`clients/app/src/sessions.rs:715-783`) | The person never **writes** it: the app does, marked `view = …`. Section 4 scores both ways |
| Card: a "Pinned" part in the sidebar | 0208: pinned folders keep their row in the sidebar; only the top bar puts them first (`clients/desktop/ui/tabs.ts:81-82`) | 0208. The row has the extension's icon and the pin |
| Card: Browser comes with the app, so its folder is there after an update | A shipped extension that has `[requires]` does not run until the person installs it (`clients/app/src/extensions.rs:97-117`), and Browser has `web` and `ui` (`extensions/views/browser/orrery.toml:16-20`) | The folder is there for whoever installed Browser, never before the approval |
| Idea 2: a view past its memory limit stops "and nothing says so"; repair that first | True: `Surface::failed` has a default answer and nothing calls it (`clients/app/src/pass.rs:42-45`); neither window implements it (`window.rs:312-348`, `:685-728`). Native Shell 0.6.1 hands the error to a handler only in its `dev` builds, and privately (`nsh-platform-windows-0.6.1/src/surface.rs:600-604`) | It is not a one-line repair. Run B, first part |

## 1. Problem

| Who | Today |
|---|---|
| A person who wants one web page always at hand | A page is a pane beside a session (`extensions/views/browser/views/actions.ts:147-154`). It goes when its tab is closed, it sits among one session's tabs, and it has the shell's header above Browser's own bar |
| An extension's author (a board, a list of issues) | There is nowhere to live that is not beside a session: a pane, a sidebar section, a dialog, a tab |
| An agent | It can open a page beside its session only |

**Done** means: installing an extension that has a folder puts that folder in the sidebar and in the top bar, pinned; a
press on it shows the extension, full size, with nothing of a session around it; it is there at the next start, as it
was left; only the person takes it away.

## 2. Patterns found

| Pattern | Where it is already | Used for |
|---|---|---|
| A mark on a config row, written by the app or by hand | `[[folders]] pinned` (0208) | `[[folders]] view` |
| A pane's saved state is one string in `[[tabs]]` | `browser:page https://…` (`ade.rs:297-312`, `page.tsx:66-73`) | A place is one ordinary tab with one ordinary pane: same copy, same keys, same Reload, same saving |
| One door for every move of tabs | `apply` (`tabs.ts:95-136`) | One guard there keeps a place whole |
| A caller's line never covers the person's Undo | `showsOver` (`session-acts.ts:77-85`) | "Browser made a folder" |
| The manifest is the grant | 0194; `check_tabs` (`core/crates/orrery-policy/src/view.rs:212-282`) | `openFolder` |
| Outside: VS Code's view containers, Chrome's pinned tabs, Arc's favourites | Known from use; not looked up again for this design | An owner's icon, no close button, order kept by the person |

## 3. Impact

| Level | Change |
|---|---|
| Config | `[[folders]] view`. Written by hand it does the same (0003) |
| Manifest | One new table, `[app.folder]` |
| Wire | One key in the folder list, one in `paneKinds`, one in `panes`; one new `tabs` ask |
| SDK | `desk.openFolder`, `DeskFolder.view`, `SelfPane.place` |
| Desktop | Sidebar row, top-bar tab, icons only, folder menu, Go to, the centre |
| TUI, Cloud, phone | None: folders are Orrery Desktop's only (0208) |
| Decisions | A new one, **proposed: 0211** (or the next free number: run 25 takes 0210 and has two more items). It amends 0184 §5 (the asks) and 0208 (the app now pins a folder it makes) |
| Invariants | None moves. A view still does only what its `[requires]` says |
| Breaks | Nothing for an extension without `[app.folder]`. Older apps: section 6.9 |
| UX first sight | One line in the footer, "Browser has a folder now · Open". What the person looks at stays in front |
| DX | Three lines in `orrery.toml` around a pane that already works. A wrong `pane` is refused with the names that exist |

## 4. Options (1 to 5, more is better)

### 4.1 How a place sits in the list

| Option | Small | Order, name, pin | Off and back | Older app | By hand | Total |
|---|---|---|---|---|---|---|
| A. No row: drawn from the installed manifests, the rest in a new `[[places]]` list | 2: two lists to merge in the sidebar, the top bar, move, rename, `shown` | 2: a move between the two lists has no meaning | 5 | 5: never sees them | 3 | 17 |
| **B. A `[[folders]]` row the app writes, with `view = "<ext>:<pane>"`** | 5 | 5: all of it exists | 4: the row must be hidden, not deleted | 3: shows a plain folder with the page in it | 5 | **22** |
| C. A new kind of thing beside folders | 1 | 1 | 5 | 5 | 3 | 15 |

B. C is also the "second kind of thing" the user turned down.

### 4.2 What is inside a place

| Option | Result |
|---|---|
| A view drawn on its own channel, its state on the folder's row | Out: second lifecycle for load, reload, keys, crash and saving |
| **One ordinary tab with one ordinary pane, drawn without the strip and without the header** | Taken |

### 4.3 Where an author says it

| Option | Result |
|---|---|
| `[pane.page] folder = true` | Out: an unknown key in a pane refuses the whole extension on every app out today (`manifest.rs:2737-2741`) |
| **A new top table `[app.folder]`** | Taken: an older app skips one unknown top table with a warning and runs the rest (`manifest.rs:1588-1602`). Only **one**: with two unknown to it, `remove_in` removes neither and the manifest is refused (`:2212-2219`). So everything new for places goes under `[app]`, and if run 25 adds a top table for files, Browser does not take both in one version while apps that know neither are in use |

## 5. Decision

A place is a `[[folders]]` row that names a pane kind. The app adds the row when an installed extension of the person's
declares `[app.folder]`, pins it, and shows the pane full size. Everything else is what panes and folders do already.

## 6. Design, run A

### 6.1 The author's side

```toml
[app.folder]
pane = "page"     # a [pane.<id>] of this manifest
many = true       # more than one folder; default false
```

| Rule | On a mistake |
|---|---|
| `pane` is needed and names a declared pane | Refused: "`[app.folder] pane = \"pages\"` is no pane of this manifest: use one of page" |
| Any other key in `[app.folder]` or `[app]` | Skipped with a warning, as every unknown key (0104 §10) |
| Needs `api = "orrery-ext/2"`, as the pane does | The pane's own refusal |
| Name: `[listing] title`. Icon: the pane's `icon`, else `panel` | No key for either |

### 6.2 The row

```toml
[[folders]]
name = "Browser"
open = true
pinned = true
view = "browser:page"

[[tabs]]
folder = "Browser"
panes = ["browser:page https://example.com"]
```

| Rule | Where |
|---|---|
| `view` is read with `pane_kind` (`ade.rs:300-312`). A value that is no `<ext>:<pane>` is named in the notes and the row is an ordinary folder: the app always opens (0200) | `ade.rs`, `Folder::place()` |
| A repository's `[[folders]]` never makes a place: `view` is not answered for it, as `pinned` is not | `sessions.rs:1709-1726` |
| No session lives in a place. One that names it moves to `home` (added if missing) | `normalize`, `sessions.rs:374-404`: `have` leaves places out |
| `sessionSave`, `sessionMove` into a place: refused, "`Browser` is the folder of an extension: pick a folder of sessions" | `no_such_folder`, `sessions.rs:996` |

### 6.3 Who makes it, and when

The host, in `steps`, after `normalize`, `import_once` and `migrate_open` (`sessions.rs:359-370`), for every
`orrery.sessions*` and `orrery.folder*` call. It adds a row for each running extension that has `[app.folder]`, is the
person's own (`Installed.workspace` false, `extensions.rs:20-22`) and has no row with that `view`.

| Point | Rule |
|---|---|
| After `migrate_open` | A row with `open` before it would stop that migration (`sessions.rs:408-414`) |
| Name taken | "Browser-2", never another folder's name |
| Never touched again | A rename, a move, an unpin are the person's. An update changes none of them |
| Nothing to add | Nothing is written (`answer` writes only when the text differs, `sessions.rs:250-258`) |
| File does not read | No row is made; the next good read makes it |
| When the shell asks | At start as today, and on `extensions.changed` (`host.rs:365-368`): install, removal, Loaded switch, `orrery install` in a session |
| The extensions list | `core.installed()`, kept in memory (`host.rs:320-324`), read on the sessions thread, not the UI's |

The answer to that one call has `added: ["Browser"]`. The shell says it with `offerUndo(…, "Open", by "caller")`:
"Browser has a folder now". Several at once: "3 extensions have a folder now", with no button.

### 6.4 On, off, gone

| State | Row and tab in the file | Drawn |
|---|---|---|
| Running, the person's own, still declares `[app.folder]` | Kept | Yes |
| Turned off, uninstalled, missing during an update, replaced by a repository's extension of the same id | Kept, in place | No: not in the sidebar, top bar, Go to, counts or next/previous folder |
| It stops while it is in front | Kept | It stays in front and says so with the panes' own words (`Off`, `ext-pane.tsx:137-151`) until the person goes elsewhere |
| Turned on or installed again | Same row | Same place in the list, same page |

One test for "drawn", in the shell: `!f.view || !kindsKnown() || !!kindOf(f.view)?.folder`. The host puts `folder` on a
kind only for the person's own extension, so a trusted repository cannot fill a person's place.
**A scan never deletes a row.** An install swaps folders on disk, and a held file gives a scan without the extension
(`extensions.rs:203-215`); deleting on that would lose the person's pages.

### 6.5 What the person can do to it

| Place | Item | Note |
|---|---|---|
| Menu | Rename, Pin or Unpin | As any folder |
| Menu | **Delete folder**, when the extension has two or more | Same rule as today: unpin first. Undo puts back the row and its tab |
| Menu | **Turn off Browser**, when it is the only one | Deleting it would bring it back at once. It is Add-ons' Loaded switch (`enabled.rs:21-56`), so all of the extension stops. When it also has open panes or unsaved items it asks first: "Turn off Browser? 2 web pages beside your sessions close too." Else at once, with Undo |
| Menu | No New session here, no Remove duplicate sessions, no items other extensions add to `app.folder` | They are about sessions |
| Unpinned | It gets its ✕ in the top bar and stays in the sidebar | 0208, unchanged |
| Never | Closed, deleted, renamed, unpinned or brought to the front by the extension or an agent | No call does it |

### 6.6 What is drawn

| Part | A place |
|---|---|
| Sidebar row | The plate with the extension's icon in place of the initial, the name, the pin. No number |
| Icons only | The same plate; tooltip "Browser · extension · pinned" |
| Top bar | The extension's icon in place of the folder icon, no count, no state mark; crowded: plate and pin at 48 points, as today |
| Centre | No session strip (`shell.ts:306`), no pane card or header (`shell.ts:389-393`, `ext-pane.tsx:154-177`): the view has the whole centre. A pane with `items` keeps its strip of items |
| Loading | What a pane shows today: the view's own first frame |
| Empty | The view's own words. Browser: "No page yet", its address field focused (`page.tsx:199`, `:231`) |
| Failed to load, stopped, refused | `Off` or the Note with Reload, in the centre |
| Long name | One line with dots, the tooltip has it all, as any folder |
| Under 900 points | The sidebar is hidden; the top bar and Go to reach the place |
| Bottom dock | Stays if the person has it open |
| No folder of sessions at all | First start's screen shows while no place is in front. Its condition asks today for `deskTabs().length === 0` (`main.tsx:280`), so a place's tab would leave the centre blank: it counts session tabs only |
| Go to | "Browser", "folder · extension", in place of "0 sessions" (`goto.tsx:108`) |

### 6.7 Folders of sessions, one helper

Several places take `folders()` to mean "where sessions are". `sessions.ts` gets three names, and each reader takes the
right one:

| Name | Is | Readers that change |
|---|---|---|
| `folders()` | Every row, hidden places too | `tabFolder` only (`tabs.ts:74-80`): else a hidden place's tab would jump to the first folder |
| `drawnFolders()` | Rows of sessions and drawn places | `openFolders` (`tabs.ts:82`), `rail.tsx:58, 408, 483`, `topbar.tsx:127`, `goto.tsx:108`, `statusbar.tsx:192` |
| `sessionFolders()` | Rows with no `view` | `groupByFolder` first (`pins.ts:59-61`), `tabFolder`'s last fallback (`tabs.ts:79`), `shownFolder`'s fallback (`tabs.ts:88-90`: a place is never in front by default), `raildata.ts:32`, `new-agent.tsx:128, 386`, `session-actions.ts:308, 310, 345, 561`, `session-menu.tsx:77`, `rail.tsx:464`, `strip.tsx:201`, `main.tsx:90` |

### 6.8 One guard for the moves

`keepPlaces(was, next, isPlace, home)` in `arrange.ts` (pure, so node tests it), called once in `apply` (`tabs.ts:96`).

| A move that would | Becomes |
|---|---|
| Drop a place's tab (close tab, close pane, Close others, Close to the right, a view's `closePane`) | The tab stays. For a view: refused, "a folder's own page is not closed: the person turns it off or deletes the folder" |
| Put a second pane in it (split, open beside, `movePane`, an agent's page while a place is in front) | The new pane gets a tab of its own in the folder of sessions last in front, which comes to the front as the move asked |
| Put a new tab in its folder (`here` is the folder in front, `tabs.ts:103-106`) | The tab goes to that same folder of sessions |

A place with no tab (never opened) gets one in `showFolder` (`tabs.ts:138-150`). That is the only place that makes it.

### 6.9 Loading, cost, versions

Today every extension pane of every tab gets a VM at start (`ext-pane.tsx:265-273`, `copiesOf(deskTabs())`; idea 2 measured
2.8 to 16.5 MB each).

| Point | Rule |
|---|---|
| A place not opened in this run | No VM: `copiesOf` leaves it out until it is shown, or was just made by `openFolder`. A folder nobody opens costs one row |
| Shown once, then hidden | It stays loaded, as a pane in a hidden tab. `desk.self.shown()` is false (`app-sdk-ts/src/index.ts:367-372`), so a view that follows it does no work. Browser's page stays loaded and may play sound, as today |
| One copy per place | Two folders are two copies, and each pane beside a session is another. Sharing one is run B |
| Extension updated, or light and dark switched | The copy loads again (`views.rs:350-356`, `host.rs:977-981`) and starts from its saved string. Browser keeps the address and loses its History |
| Older app, 0.30.21 to today's | Names `folders.0.view`, ignores it (`ade.rs:2373-2376` tests that very key) and shows a pinned folder with the page as a tab. A session put there moves to `home` when the newer app opens |
| Older app before 0.30.21 | Does not start with the key, as with `pinned` (0208) |
| Older extension on the new app | No `[app.folder]`: nothing changes |
| New Browser on an older app | `[app]` is skipped with a warning; `desk.pane().place` is undefined, so the pin button is not drawn; `place = "folder"` answers "this Orrery Desktop has no folders for extensions: update it, or leave `place` out" |

### 6.10 What a view may do in its own folder

| In its folder it may | Needs |
|---|---|
| Draw, take keys, open its own dialogs | Nothing |
| `desk.self.setTitle`, `setIcon`, `setBadge`, `save` | Nothing. They never change the folder's name or the plate |
| Read `desk` | Nothing: ids and titles, as today. No session is "its own" |
| `desk.openFolder` for its own `[app.folder]` pane | `[app.folder]`. Without `many` it answers the folder there is |
| Run programs, read files, fetch, open links, show web pages, run another extension's action | Its `[requires]`, exactly as beside a session (0194) |

**No session means no borrowed session.** Today a call with no `cwd` gets the focused session's folder, and every call
goes to that session's machine (`host.rs:1159-1170`). For a copy posted with `place: true`, the host adds no `cwd` and
uses this computer's node. A `cwd` the view names must still be inside a folder a session works in
(`view.rs:795-819`). So a place works on this computer; what it shows never changes because another session was pressed.

### 6.11 Wire names, fixed

| Name | Shape | Both ends |
|---|---|---|
| `[[folders]] view` | `"<ext>:<pane>"` | `ade.rs` ↔ `sessions.rs` |
| `ExtensionManifest.app_folder` | `Option<AppFolder { pane: String, many: bool }>` | `manifest.rs` → policy, host |
| Folder in the `sessions` answer | `+ view?: string` | `sessions.rs` → `Folder.view` (`sessions.ts:72`) |
| Top of the same answer | `+ added?: string[]`, only when rows were made by that call | `sessions.rs` → `take` |
| `paneKinds` entry | `+ folder?: { many: boolean }`, on the declared pane of the person's own extension | `extensions.rs:277` → `PaneKind` |
| `panes` post entry | `+ place?: true` | `copiesOf` → `host.rs:992` |
| `folderSave` | `+ view?: string` with no `was`: makes the row with `open` and `pinned`. Refused past 12 made, and for a kind without `folder` | shell → `sessions.rs:715` |
| `folderRemove` | Refused for the last row of a running view: "turn the extension off" | `sessions.rs:768` |
| `tabs` ask `openFolder` | `{ kind, title?, state? }` → `{ folder, pane }` | SDK → `check_tabs` → `tabsAsked` |
| `DeskFolder.view?: string` | In `desk.folders()` | `deskOf` (`arrange.ts:503`) |
| `SelfPane.place: boolean` | `desk.pane()?.place`; absent on an older app | `selfOf` (`arrange.ts:475`) |

`openFolder`, in the shell: the name is `title` with control and direction characters out, cut at 64, else the kind's
title, made unique with `uniqueName` (`spawn.ts`). It saves the row, adds the tab with `state`, **behind** what is in front, and says
"Browser made the folder “Grafana”" with Open and Undo, as a caller's line. Undo unpins the row, then removes it with its tab. It resolves only once the row is written.
Cap: 12 made for one view in one run of the app, deleted ones counted. That stops a view that makes one each time the
person deletes it.

### 6.12 Browser

| Today | After |
|---|---|
| `[pane.page]` beside a session | Unchanged, plus `[app.folder] pane = "page", many = true`. Version 0.2.0 |
| The bar: back, forward, reload, address, History, Open in your browser | In a pane beside a session, one more button: pin, "Give this page a folder". It copies the address into a new folder named by the page's title. The pane stays and the session stays in front. In a folder the button is not drawn |
| `open-page { url, session? }` | `+ place?: "pane" \| "folder"`, default `pane`. With `folder`, `session` is refused: "a folder is beside no session: leave `session` out" |
| `pick()`: the page beside the caller, else the focused one, else the first (`actions.ts:100-110`) | A folder's page is never picked. It is reached only by its page id, so an agent that says "reload the page" cannot move the person's |
| `pages` | `+ place: "pane" \| "folder"`. A folder not opened yet in this run is not listed |
| `close` | Refuses a folder's page: "only the person closes a folder" |
| `history` text says "this pane" | "this page" in a folder |

The manifest and `actions.ts` say the same (`test/actions.test.ts`).

### 6.13 Failure paths

| What fails | What the person sees |
|---|---|
| The row cannot be written (file held, broken) | At start: nothing, tried again at the next change of the file, as `answer` does (`sessions.rs:235-258`). On the pin: "✗ No folder made: config-ade.toml does not read. Fix it, then press the pin again" |
| The app closes between the row and its tab | The folder is there and opens empty |
| `openFolder` past the cap | "Browser made 12 folders since Orrery opened: delete some, then restart Orrery" |
| The name is the one of a hidden place | "a folder `Browser` is kept for the extension browser, which is off: turn it on, or pick another name" |

### 6.14 Keyboard

No new key. Next and previous folder include places (`tabs.ts:194-199`); the window catches the shell's chords while a
view has the keys (`window.rs:363-365`). Showing a place gives its view the keys, as pressing a pane does. In the
sidebar: j, k, Enter, F2 and `/` as for any folder. Close tab and close pane on a place say "Browser stays: turn it off
from its menu". New session while a place is in front opens the dialog on the folder of sessions last in front.

## 7. Security

| Trusted | Not trusted | Where they meet |
|---|---|---|
| The host, the shell, the person's own config | An extension, an agent through its actions, a web page, a repository's files | `check_tabs`, `sessions.rs`, `paneKinds` |

| Attack | Stopped by |
|---|---|
| A trusted repository brings an extension with the id `browser` and takes the person's place and its address | `folder` is only on the person's own kinds; the place is hidden in that window |
| A repository's `config-ade.toml` lists `view = …` folders | `view` is not answered for a repository's list |
| An extension makes a folder for another's pane | `check_tabs`: `kind` must be its own `[app.folder]` pane |
| A folder called "home" or with hidden characters, made by an agent | Unique name, characters out; the plate has the extension's icon and the menu names the extension |
| An agent fills the top bar | 12 a run, one line each, with Undo; none comes to the front |
| A view in a place acts in the focused session's project | No borrowed `cwd` or machine (6.10) |

## 8. Shared patterns

| Pattern | Change to `product/patterns.md` |
|---|---|
| Marks on `[[folders]]` | Add: "a row an extension fills has `view`; a scan hides it and never deletes it" |
| One door for tab moves | Add `keepPlaces` to `apply`'s entry |
| "Folders of sessions" | New: `sessionFolders()`, `drawnFolders()`, `folders()`, and which to take |

## 9. Tasks

The names of 6.7, 6.8 and 6.11 are fixed, so wave 2 needs no other part's code to compile its own tests, except the Rust
types of 1A.

| Wave | Part | Files (each in one part only) |
|---|---|---|
| 1 | **1A Core** | `core/crates/orrery-ext-api/src/manifest.rs`, `core/crates/orrery-config/src/ade.rs`, `core/crates/orrery-policy/src/view.rs` |
| 1 ∥ | **1B Boards** | `design/desktop/desktop.dc.html` and its bundle |
| 2 | **2A Host** | `clients/app/src/{sessions,extensions,host}.rs` |
| 2 ∥ | **2B SDK and Browser** | `clients/app-sdk-ts/src/{index,testing}.ts` and `test/tabs.test.ts`; `extensions/views/browser/{orrery.toml,README.md,views/actions.ts,views/open.tsx,views/page.tsx,test/actions.test.ts}` |
| 2 ∥ | **2C Shell, state** | `clients/desktop/ui/{sessions,pins,arrange,tabs,raildata,session-actions}.ts`, `ext-pane.tsx`, their `*.test.ts`, `clients/desktop/tests/{ext_panes,folders}.rs` |
| 2 ∥ | **2D Shell, drawing** | `clients/desktop/ui/{rail,topbar,main,strip,statusbar,session-menu}.tsx`, `menus.ts`, `menus.test.ts`, `shell.ts`, `screens/{goto,new-agent}.tsx`, `clients/desktop/tests/{sessions_rail,web_page,goto}.rs` |
| 3 | **3 Paper** | Section 13 |

Order inside 2C: the three folder lists and their readers first, with no place in any file: today's tests must stay
green before anything else is written. Run 25 (lines) comes first: `FolderRow` is then 44 high, and a place
shows its `description` and has the same menu item, as any folder. Both runs change `rail.tsx`, `menus.ts`, `sessions.rs`
and `ade.rs`: start after run 25 is in.

## 10. Tests

| File | Names |
|---|---|
| `manifest.rs` | `an_app_folder_names_a_pane` · `an_app_folder_of_no_pane_is_refused_with_the_names` · `an_unknown_key_in_app_warns` · `one_unknown_top_table_leaves_the_rest_of_the_manifest` |
| `ade.rs` | `a_folders_view_parses_and_is_written_back` · `a_view_that_is_no_kind_leaves_an_ordinary_folder` · `a_folders_unknown_key_is_ignored_and_named` (takes another key than `view`) |
| `view.rs` | `open_folder_takes_only_the_extensions_own_app_folder` |
| `sessions.rs` | `an_extensions_folder_is_added_once_pinned_and_open` · `it_is_added_after_open_is_migrated` · `a_taken_name_gets_a_number` · `a_turned_off_extensions_folder_stays_in_the_file` · `a_missing_extension_never_deletes_its_folder` · `a_session_in_an_extensions_folder_goes_home` · `the_last_folder_of_a_running_extension_is_not_deleted` · `the_thirteenth_folder_of_a_run_is_refused` · `a_repositorys_folder_is_no_extensions` · `nothing_is_written_when_every_folder_is_there` · `no_folder_is_made_while_the_file_does_not_read` |
| `extensions.rs`, `host.rs` | `a_repositorys_extension_offers_no_folder` · `a_view_in_a_folder_borrows_no_session` · `it_asks_this_computers_node_whatever_is_focused` |
| `arrange.test.ts` | `a place's tab is never dropped` · `a second pane goes to a tab of its own in a folder of sessions` · `a new tab never lands in a place` |
| `pins.test.ts`, `raildata.test.ts` | `a place is never the folder of a session` · `a hidden place is not listed` |
| `menus.test.ts` | `a place offers Turn off when it is the only one, Delete when there are more` |
| `ext_panes.rs`, `folders.rs` | `a_folder_not_opened_has_no_copy` · `opened_it_gets_one_and_keeps_it` · `an_open_beside_leaves_the_place_whole` · `first_start_shows_with_only_an_extensions_folder` |
| `sessions_rail.rs`, `web_page.rs`, `goto.rs` | `a_place_has_its_icon_and_no_number` · `a_place_fills_the_centre` · `turn_off_asks_when_pages_are_open` · `go_to_opens_a_place` |
| `actions.test.ts` | `open-page with place folder makes a folder` · `no action takes a folder's page unless named` · `close refuses a folder's page` · `an older app is told to update` |
| By hand, in the running app | Install Browser; restart; pin a page; turn off and on; light and dark; a session on another machine in front; 800 points wide; `orrery command run browser.open-page` from a session |

## 11. Targets

| What | Today | Target |
|---|---|---|
| VMs for a place not opened in this run | 1 for each saved pane | 0 (entries in the `panes` post) |
| Writes at a start with nothing to add | 0 | 0 (same bytes, same date) |
| From the press on an opened place to its frame | A tab switch | The same path: no more than a tab switch, measured beside it |
| Hidden place, extension that follows `shown()` | – | 0 ms of its thread in 60 s |
| A place pushed out of its folder by any move of tabs | – | 0 in the `keepPlaces` tests |
| Steps to a page of your own that stays | Not possible | 1 press on the pin |
| Lines an author adds to a working pane | – | 2 or 3 |

## 12. Way back

Take the code out: each `view` is an unknown key, and the folder is an ordinary pinned folder with the page as a tab.
Nothing the person had is lost. Before a release, the row can be stopped alone: `steps` without the last part makes no
new place and the rest is inert. Browser 0.1.1 can be published again; its panes never changed.

## 13. Mockups, docs, clip

| Where | What |
|---|---|
| `design/desktop/desktop.dc.html` (no new file) | `folders-as-tabs` and `session-compact-rail`: a place's row, tab and plate. `session-folder-menu`: Turn off, Delete. `webbrowser-tab`: the pin. `webbrowser-states`: Browser in its folder, empty, failed, stopped |
| `docs/decisions/0211-an-extension-can-have-a-folder.md`, proposed, and its row in `docs/vision.md` §5 | Section 5, 6.4, 6.10 and Limits |
| `docs-site/extend/views.md`, `extend/manifest.md` | `[app.folder]`, `desk.openFolder`, what a view may do there, a full example |
| `docs-site/use/desktop.md`, `use/desktop-extensions.md` | The folder, the pin in Browser, Turn off |
| `docs-site/reference/config-keys.md` | `[[folders]] view` |
| `clients/desktop/CHANGELOG.md`, `product/patterns.md` | Their entries |
| `docs/plans/20-videos-pipeline.md` (platform) | A row: Orrery Desktop is not recordable yet |

## 14. Limits (for the docs)

- A folder of an extension holds no session, and nothing opens beside its page.
- While the extension runs, its only folder cannot be deleted: unpin and close it, or turn the extension off, which
  stops its panes too.
- It works on this computer, whatever machine the session last in front is on.
- Each folder and each pane is its own copy: memory adds up, and what one read the other reads again.
- Once opened, a folder keeps its page loaded until Orrery closes. A page may play sound while hidden.
- An update, or switching between light and dark, loads the page again from its saved address; its History goes.
- A repository's own list of folders replaces yours, so no extension's folder shows in that window.
- After an uninstall the row stays in `config-ade.toml`, unseen, so that installing again brings it back. Delete it by hand.
- An author who renames the pane's id makes a new folder; the old one is no longer shown.
- An extension makes at most 12 folders until Orrery is closed.
- `[action.<id>]` buttons on the pane's header do not show in a folder: draw them in the view's own bar.

## 15. Run B: an extension that runs once

**Gate.** Build it when a second extension asks the same thing from several panes. Measured for idea 2: 10 panes of 500
issues took 326 MB as copies and 302 MB with the work shared; the work 0.75 s against 0.5 to 0.8 s. Drawing 10 rows in
place of 500 took 39 MB: that is the better advice until then, and it goes in `docs-site/extend/views.md` in run A.

### 15.1 First part, useful alone: a view that stopped says so

Native Shell 0.6.1 does not tell the host in a release build (section 0), so the host asks.

| Point | Rule |
|---|---|
| Question | `view.ping { n }` on the view's channel when it is told it is shown (`tell_shown`, `views.rs:66-88`) |
| Answer | The bridge in `clients/app/ui/sdk/app.ts` sends `orrery.app { op: "pong", n }`. No author writes anything |
| No answer in 15 s | `Status::Stopped`: "Issues stopped: it used too much memory or did not answer. Press Reload". Idea 2 measured 2 s, and 10 s under load, before a loop is ended |
| A late answer | Back to `Ready`: a slow view is never killed by this |
| Cost | One message each time a view is shown. Nothing on a timer |
| Not covered | A view that stops while it is looked at says so the next time it is shown |
| Better | A public error handler in Native Shell; then `Surface::failed` gets its body and the ping goes |

### 15.2 The part that runs once

```toml
[app]
entry = "app.ts"    # beside [app.folder], or alone
```

| Point | Rule |
|---|---|
| Key | `<ext>:@app`: no surface or pane can have it (ids are lowercase words, `manifest.rs:2700-2704`). Left out of Go to, the layout and the `views` list, except when it stopped |
| Lives | From the first loaded view of its extension until none is left, or the extension is turned off |
| Talks | `setShared` and `shared`, which every view of the extension hears already (`host.rs:1418-1435`) |
| Bound | A value over 256 KB is refused with its size, and the caller's own copy is put back. Today there is no limit and the caller's copy changes first |
| Works while hidden | No. `desk.self.shown()` is true for it while any view of its extension is shown. So "nothing runs while hidden" needs no exception, and it cannot watch for news in the background |
| May not | Draw, take keys, open anything, start sessions. Its calls name no session: this computer, no borrowed folder (6.10) |
| Its rights | The extension's `[requires]`, checked by `check_view_call` (`view.rs:479`), which learns the new key |
| Stops | Each view of it shows "The shared part of Issues stopped" with Reload, by 15.1 |
| Light and dark | It is left out of the reload (`host.rs:977-981`) |
| JSX extensions only | A Rust view's timer waits by the view's own `shown` |

| Gate before release | Measured how |
|---|---|
| One question to the service in place of ten, with ten panes | Count at the fixture |
| Memory not above ten copies today; a refresh not slower | Same script as idea 2 |
| 0 ms while hidden 10 minutes; within 10 % of the start after 20 opens and closes | Its thread's time; its process's memory |
| Other views under 5 ms while it loops | Frame time of a second view |

| Part | Files |
|---|---|
| B1 | `manifest.rs`, `view.rs` |
| B2 ∥ | `clients/app/src/{views,host,pass,window}.rs` |
| B3 ∥ | `clients/app/ui/sdk/app.ts`, `clients/app-sdk-ts/src/{index,testing}.ts` |
| Paper | Decision **0212, proposed** (amends 0142), docs, changelog |

Tests: `a_view_that_stopped_says_so_with_reload` · `a_late_answer_brings_it_back` · `the_app_part_starts_with_the_first_view_and_ends_with_the_last` · `it_is_not_shown_while_every_view_is_hidden` · `a_shared_value_over_256_kb_is_refused_and_put_back` · `a_look_change_leaves_it_running` · `it_may_not_open_or_draw`.

**Way back:** the `[app] entry` line is one key; without it every view does its own work, as today.

## 16. One run or two

Two. They share only the `[app]` table. Run A gives the person something the same day and needs nothing from B. B is
gated by its own numbers, and its first part waits on a way to know that a view stopped. Run A's cost of not having B:
three Browser folders are three copies, which they would be anyway, since each shows another page.

## 17. The attack, and what it changed

### As an enemy

| Attack | Change |
|---|---|
| An update swaps the extension's folder, a scan misses it, and the person's pages are deleted with the row | A scan never deletes: 6.4 |
| A trusted repository ships its own `browser` and gets the person's place | `folder` only on the person's own kinds |
| A view makes a folder again each time the person deletes it | The cap counts deleted ones |
| An agent says "go to …" and moves the person's own page | `pick()` never takes a folder's page |
| A place's view runs `git` in whatever project was focused, on whatever machine | No borrowed session |
| Close others in another folder closes the place's tab: it works on all folders' tabs (`tabs.ts:236-237`) | `keepPlaces` in `apply` |
| Only a place exists: the centre is blank, since its tab counts as an open tab | 6.6, and a test |
| The place's tab jumps to the first folder when the extension is off | `tabFolder` reads all rows |
| Turning Browser off to be rid of the folder closes pages beside sessions | It asks and says how many |
| `Surface::failed` was to be "just implemented" | It cannot be: moved to run B as a ping |

### As someone who wants less

| Cut | Why it can go |
|---|---|
| `state`, an id and an `off` key on the row | The tab has the state; the kind says on or off |
| `title` and `icon` in `[app.folder]` | The listing and the pane have them |
| `pinned` in `desk.folders()` | Nobody needs it: 0208's open question is answered no |
| Telling the difference between "the main folder" and the others | "The last one" is enough |
| Dropping the row on uninstall | One hand edit, against a new way to lose pages |
| Hiding the bottom dock in a place | It is the person's |
| The stopped-view repair in run A | Places do not make it worse |
| An exception that lets the shared part work while hidden | Nothing asked for news in the background |
| Kept, though it is the largest part: `many`, `openFolder`, the pin | The user's own words: "you can open as much as you want" |

## 18. Not verified

- Nothing was run. The memory and time figures are idea 2's, not measured again.
- What agent mode draws when a place is picked there. Taken: the same as IDE mode, with no strip.
- What the `focus` post says when a tab with no session is in front (`clients/app/ui/panels.tsx:531-561`): 6.10 does not
  depend on it, but `focused()` read by other views does.
- Whether a web page in a folder shares cookies with one beside a session.
- A Mac: the same code, no window tried.
- Whether an extension can say the oldest Orrery Desktop it needs. Taken: it cannot, so Browser looks at `place`.
- The words of the board for "Turn off" were read from the card, not from a drawn board.

## Open questions for the user

1. **Turn off stops all of Browser**, pages beside sessions too. Is that right, or should a person be able to remove
   only the folder (`[extensions.browser] folder = false`, one more key)? Taken: turn off, as the card says.
2. **People who have Browser today** get a pinned folder in their top bar after the update, unasked, with one line that
   says so. Taken: yes, from "by default, they are pinned".
3. **An agent may make a pinned folder** (`open-page` with `place = "folder"`), without asking first, with Undo. Taken:
   yes, 12 a run at most.
4. Run B now or when a second extension asks? Taken: when it asks.

## The attack on the design (2026-12-31), and what it changed

A fresh agent attacked it. Where a section above says otherwise, this one holds. A folder that a view fills is a row the app writes: that choice stands.

| Finding | Settled |
|---|---|
| No part owned the file views call (`clients/app/ui/sdk/app.ts`), so `openFolder` would reach no view | Part 2B has it. Part 2C has `desktop/tests/common/sessions.rs` |
| A place's rule was checked when something moved, not at a start, after an older app, or at a delete: a page could land in a session's folder, a terminal in a place | It is a rule on the result: a place holds one tab with one pane of its kind. Applied in `restored()` too. A row that goes takes its tab along |
| `focusPane`, `showItem`, `openItem` and `movePane` could show or empty a place | Refused there; only the person or `openFolder` shows one |
| A closed place kept its page, with its sound | A closed place has no page; twenty opened ones are measured |
| A dialog of a place borrowed the last session's folder and machine | It borrows none, as the place itself |
| The card shows a number (Issues 10), the design had none | The pane's `badge` is drawn |
| While a repository's folder list is in force: "Browser has a folder now", and it is not there | Nothing is said, and a pin is refused with the reason |
| `view` written by hand on a folder with sessions moved them in silence | The footer says how many moved, and where |
| Agents read the full address of a page in a place, sign-in tokens included | Query and fragment are cut for a place's pages |
| `open-page` asked for `desk.pane()` in a popup, where there is none | It looks for `desk.openFolder` |
| An uninstalled extension: "turn it on" | "install it" |
| `one_unknown_top_table…` proved nothing | A test with a released older manifest reader's rules, and one with an uninstall |

**Its questions, answered:** Turn off stops all of an extension, its folder's page too (the card says so). People who have Browser get its folder, pinned, after the update (the user's own words). An agent may make a folder and never pin one (0208); a view's own button may pin. At most 12 places for one extension in all, not per run. Run B waits until a second extension needs it.

**Left out:** `SelfPane.place` (`desk.folderOf(id)?.view` says it). The three folder lists of section 6.7 land first, alone.
