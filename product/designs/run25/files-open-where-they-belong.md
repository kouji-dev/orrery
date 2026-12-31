# Files open where they belong: a viewer for its own kind of file

Item: `Fmyam5n28z6uh` (feature, desktop). Smallest version: read-only viewers, CSV first.

Paths are under `harness/` unless they start with `docs-site/`, `design/`, `docs/`, `scripts/` or `product/`. Code was read on
2026-12-31 in the worktree `improvements` (branch `orrery-loop`, with the lines of run 25 being built in it). Nothing was run or built.

**In one paragraph.** An extension says `[opens] table = ["csv", "tsv"]`. Every file still opens as an item of the Files pane,
by the one call that does it today. The app then decides which running copy **draws** the item shown: Files' own (Text) or the
viewer's, in the same place, under the same strip. Two words in the pane's header, `Table` and `Text`, switch it with one press, and
the press is remembered in `config-ade.toml`.

## 1. Problem

| Who | Today | Done means |
|---|---|---|
| A person with a price list in the folder | `price-list.csv` opens as raw text; for rows and columns they leave the app | A press shows rows and columns. `Text` is one press away, always |
| Someone who builds a viewer | No way into Files: a view of their own with its own file picker | One line in the manifest, and a view that reads `props().file` |
| An agent | `files.open` shows raw text | It opens the file as the person would see it |

What happens today, from the code:

| Fact | Where |
|---|---|
| Two things are known about a file: is it a picture, is it Markdown | `extensions/views/files/views/files.ts:173`, `file.tsx:338`, `:363`, `:376` |
| **The one opener is `openInPane`**: `desk.openItem("files:editor", { id: path, title, props: { path, root, line?, form?, at } }, { once: "tab" })` | `files.ts:366-382` |
| The shell receives it in one place: `tabsAsked` → `openExtItem` | `clients/desktop/ui/ext-pane.tsx:210-213`, `ui/tabs.ts:353` |
| A pane's content is a running copy the host makes per entry of the `panes` post: `{ key, ext, pane, id }`, the key checked as `<ext>:<pane>@<id>` | `ui/arrange.ts:446-461`, `clients/app/src/views.rs:207-227` |
| Where a copy is drawn is the shell's: one block per pane, keyed by the copy | `ui/shell.ts:461` |
| An extension may open only its own pane kinds, and change only panes of its kinds | `core/crates/orrery-policy/src/view.rs:239-270` |

Every caller, and how it reaches the opener:

| Caller | Way | Change needed |
|---|---|---|
| The Files tree: double press, Enter, Open, a new file | `openInPane` (`tree.tsx:228`, `:308`) | none |
| An agent: `files.open`, `files.show-*` | `openInPane` (`actions.ts:278`, `:267`) | none |
| A link in a Markdown preview; back and forward | `openInPane` (`aside.tsx:241`, `file.tsx:553`) | none |
| Search | `run("open-file", …)` (`extensions/views/search/views/search.ts:239`) → `clients/app/ui/wiring.ts:381-391` → `serveOpenFile` (`files.ts:401`) | none |
| Changes, Review, the language servers' "go to" | The same (`changes.ts:638`, `review.ts:571`, `orrery-ext-lsp/views/intel.ts:132`) | none |
| Go to | The same message, sent by a copy of those lines (`clients/desktop/ui/screens/goto.tsx:64-70`) | none |
| The command `open-file <path>` | `clients/desktop/ui/main.tsx:211` | none |
| Tabs restored at start | `[tabs.items]` (0184 §8), no call at all | none |
| **A path in a terminal** | **Does not exist.** A terminal opens web addresses only (`clients/app/ui/terminal.tsx:270-315`) | none here. Whoever builds it runs `open-file` and gets this |

Limits given: a view reads text or a picture, no other bytes. Config is the setup (0003). Defaults cost nothing.

## 2. Patterns found (checked 2026-12-31)

| Candidate | What it does | Fits |
|---|---|---|
| What we have | One opener, one item list, copies placed by the shell | Yes: the base. Nothing in the chain above changes |
| [VS Code custom editors](https://code.visualstudio.com/api/extension-guides/custom-editors), page opened | A pattern per editor. `"default"`: used for every match; `"option"`: "Do not use the custom editor by default but allow users to switch to it". Two defaults: "the user will have to select which custom editor they want to use". Switching is "Reopen with" | Yes: two viewers and no choice, nothing is guessed. Not taken: "Reopen with" behind a menu. Ours is one press, in the header |
| VS Code's `workbench.editorAssociations` | A setting, pattern → editor | Yes, as `[open]`. From memory, its page was not opened |
| [Zed discussion 26077](https://github.com/zed-industries/zed/discussions/26077) | People asking for previews since 2024 | Evidence only; the ideator's link, not opened by this design |

Choice: what we have, with VS Code's rule for two viewers.
What would change it: a viewer that **writes** a file. Then the unsaved mark has two owners and this design is not enough (§6.10).

## 3. Impact

| Area | What changes |
|---|---|
| Manifest | A new top-level table `[opens]`. `[pane.<id>]` takes no new key |
| Config | `config-ade.toml` gains `[open]`, and the command `open-as` in `[keys.bind]`. **Both are in `core/crates/orrery-config/src/ade.rs`, which the lines feature holds until it is done** |
| Host (Rust) | `paneKinds` says what a kind opens and whether a folder's own extension declares it; `orrery.setting` takes `["open", "csv"]`; `about` answers `open` |
| Window | Which copy draws the item shown; the switch in the header; the fallback |
| Views' SDK | `props().file` for a viewer; `desk.pane().drawnBy`; `TableView` learns to scroll over any number of rows |
| Files | Two lines: it stops reading and watching a file another copy draws |
| Policy (`view.rs`), node, wire, `[[tabs]]` | Nothing. A viewer gets no new right |
| New extension | `tables`, in `extensions/views/tables` |
| Decisions | Proposed **0212**: amends 0184 §3 ("the extension draws the item shown") and adds to §2. Invariant 12 holds: strip, focus and prompts stay the host's. 0194 holds: a viewer reads what its own `[requires]` lists |
| Platforms | Desktop only: panes exist nowhere else |
| Clip | None: the desktop is not recordable (plan 20 gets a row that says so) |

## 4. Options

Where a viewer draws:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| **A. In the Files pane: the item stays, the app picks the copy that draws it** | 5 | 5 | 4 | 5 | 4 | 5 | **28** |
| B. In a pane of the viewer's kind (the item's note) | 4 | 4 | 5 | 4 | 2 | 3 | 22 |
| C. Files imports viewers and draws them itself | 3 | 1 | 4 | 1 | 2 | 3 | 14: another extension's code in Files' copy, with Files' right to write |

Why not B, though the item asks for it. A session, Files and a table are three panes, which is all a tab holds
(`MAX_PANES`), so the next one opens a tab. A press on `Text` closes one pane and opens another: everything jumps.
`files.list-open`, `files.close` and `files.save` look only at `files:editor` panes (`actions.ts:233`). A file closed as a table and
reached with alt+← would bounce between two panes (`file.tsx:553`). The card the user saw draws one Files pane with one strip: that is A.
The note's reason for B, "an item is drawn by the view of its pane", is a comment in the SDK (`clients/app-sdk-ts/src/index.ts:260`), not
a wall: the host already makes any copy the shell names for any pane id.

How the manifest says it:

| | An older Orrery | |
|---|---|---|
| `opens = [...]` in `[pane.<id>]` | **Refuses the whole extension**: `RawPane` keeps extra keys and `validate_panes` refuses them (`manifest.rs:2064`, `:2737-2741`) | out |
| **`[opens]`, a table of its own** | Every Orrery that has panes drops an unknown top-level key with a warning (`:1586-1601`, `drop_unknown_key` `:2180`). Tested: `tests/manifest.rs:1350`. Read in the tag v0.30.21: both the function and the test are there | **chosen** |
| A new `[viewer.<id>]` with its own `entry` | The same, but a second kind of pane, a second copy maker (`views.rs:222`) | out |

Two viewers for one ending, and no choice made: the first by name (a new extension could take over by its id), or **Text until the
person presses one** (nothing is guessed; one press settles it). The second.

## 5. Decision

| # | Choice | Why | What we give up |
|---|---|---|---|
| 1 | The item stays in the Files pane; the app picks the copy that draws it | No caller changes, no layout jump, restored tabs and agents' actions work as they are | A viewer cannot change the pane (title, badge, items) |
| 2 | `[opens] <pane> = ["csv", "tsv"]`: endings only | An older Orrery loads the extension. A list of words is checked by type, no pattern language | No `Dockerfile`, no `translations/*.json` |
| 3 | `[open] csv = "tables:table"` or `"text"` in the person's `config-ade.toml`. A press writes it | The last choice counts (asked for), and by hand it is the same (0003) | A look at one file as Text changes every `.csv`. The footer says so |
| 4 | One viewer and no choice: it opens. Two and no choice: Text | §4 | A second viewer turns the first one off until a press |
| 5 | `Table` and `Text` are drawn by the shell, in the header | A viewer that is slow, stuck or gone cannot hide the way out | 90 points of the header |
| 6 | A viewer that stops: Text at once, with a line. It is tried again when pressed, or when its extension is updated | Asked for | The reason is a line, not a page. A linked extension (`orrery ext dev`) keeps the page with Reload |
| 7 | An extension that comes with a folder never draws by itself, and its use is not remembered | Trusting a folder is not choosing its viewer | One press per file, per run |
| 8 | `tables` is an extension of its own, not part of Files | Files stays small; it is the example of the feature | One more install |
| 9 | The table is the kit's `TableView`, which learns to scroll | Every extension gets it, and `tables` draws nothing itself | A change in the kit, over nsh's `DataTable`, never used here before (§6.7) |

## 6. Design

### 6.1 Names, fixed before building

| Thing | Shape |
|---|---|
| Manifest | `[opens]`, keys: pane ids this manifest declares; values: 1 to 32 endings |
| An ending | Lowercase, no first dot, parts joined by dots, 32 characters at most: `csv`, `drawio.svg`. `orrery_ext_api::file_ending(&str) -> Result<(), String>`, one check for the manifest and the setting |
| In Rust | `PaneDecl.opens: Vec<String>`, `#[serde(default, skip_serializing_if = "Vec::is_empty")]` |
| `paneKinds`, per kind | `opens?: string[]`, and with it `version` (the extension's) and `workspace?: true` (from `Installed.workspace`). Absent for a kind that opens nothing |
| Config | `[open]`, `BTreeMap<String, String>`, field `open` of `AdeConfig`: ending → `"text"` or `"<ext>:<pane>"` |
| Setting | `orrery.setting { key: ["open", "csv"], value }`; `""` removes the line. `orrery.about` answers `open` |
| Command | `open-as`, "Show the file in front another way", in Commands and `[keys.bind]`, no chord of its own |
| What a viewer reads | `props().file = { path, root?, line?, at? }`; `desk.pane()` with the items' ids and titles |
| What Files reads | `desk.pane().drawnBy?: "<ext>:<pane>"`: another copy draws the item shown |
| The kit | `TableView` gains `scroll?: { count: number; rows(from: number, to: number): Record<string, any>[]; show?: number }`; `TableColumn` gains `fixed?: boolean` |

Refusals of the manifest, each with the fix:

| You wrote | It says |
|---|---|
| `[opens] grid = [...]`, no such pane | `` `[opens] grid`: this manifest declares no `[pane.grid]`: use one of table `` |
| `".CSV"`, `"*.csv"`, `""` | `` `[opens] table` has ".CSV": write an ending in small letters without its first dot, like "csv" `` |
| No ending, or more than 32 | `` `[opens] table` lists 40 endings: name 1 to 32 `` |

### 6.2 Who draws the item shown

A new file, `clients/desktop/ui/viewers.ts`. One pure function, asked by the layout, the header and the posts:

`drawnBy(item, kinds, open, once, failed): string | null`: a viewer's kind, or `null` for Files' own copy. In this order:

| | Rule | Answer |
|---|---|---|
| 1 | The pane is not `files:editor` (`FILES_PANE`, `arrange.ts:107`), or no kind opens this name | `null` |
| 2 | The item is `dirty` | `null`: what is not saved is never hidden behind a table of the disk |
| 3 | The item was opened in a form (`props.form`: changes, blame, history) | `null`: the caller asked for Files' own |
| 4 | The person pressed a folder's viewer on this item | that one (memory only, `once`) |
| 5 | `[open]` names Text for the ending | `null` |
| 6 | `[open]` names a viewer that is here, is not a folder's, and did not fail | that one |
| 7 | Exactly one viewer is here that is not a folder's, and it did not fail | that one |
| 8 | Else | `null` |

"Opens this name": the name in small letters ends with `.` and the ending. The ending written to `[open]` is the longest one that
matches (`plan.drawio.svg` is `drawio.svg`, not `svg`).

Nothing is stored per item: the answer is computed from the item, the kinds and the choice. So `[[tabs]]` stays as it is, a restored
tab gets the choice of today, and a change of the choice shows in every open file at once.

What reads it:

| Place | Today | With it |
|---|---|---|
| `copiesOf` (`arrange.ts:454`) | One entry per extension pane | Plus one per viewer that draws **any** item of the Files pane: `{ key: "tables:table@<pane>", ext, pane, id }`. Not one per file. Gone when no item uses it |
| `viewBlocks` (`shell.ts:461`) | The pane's copy | The copy that draws. The other has no block |
| Focus (`shell.ts:539`, `:551`) | `copyKey(p)` | The copy that draws, both ways |
| `extOff` (`tabs.ts:326`) | The pane's kind | Takes the kind that draws |
| `viewProps` (`ext-pane.tsx:285`) | Each pane's copy | Files' copy: `shown: false` and `drawnBy` while another draws. The viewer's: `file` and a `__pane` whose items hold no `props` |

`copiesOf` stays pure: it gets the answer as an argument. `once` and `failed` are two signals in `viewers.ts`, cleared for items and
panes that closed.

Files' two lines in `file.tsx`: `target` (`:166`) and `path` (`:194`) answer nothing while `me()?.drawnBy` is set. Its effect
then ends the watch and keeps the text and the place, as for a tab not shown (`:584-638`). An older Files ignores `drawnBy`
and reads the file too: slower, never wrong.

### 6.3 On screen

The card's screen (`idea-Fmyam5n28z6uh.md`) is the mockup, with three corrections:

| The card | Here | Why |
|---|---|---|
| The switch in the row under the strip | In the pane's header, before ✕ | That row is drawn by Files' copy. The header is the shell's |
| A menu, `Table ▾` | Two words side by side (`Seg`, `ui.tsx:929`): `Table` `Text`. A `▾` only with two viewers or more, or a folder's | One press instead of two |
| A negative price in red | Plain | A phone number that starts with `-` is not a loss |

| State | Header |
|---|---|
| No viewer for this file | As today, nothing added |
| One viewer | `Table` `Text`, the one drawn is raised |
| Two or more | The viewer drawn (else the first by name), `Text`, `▾`. The menu lists each: its icon, its title, its extension at the right, a check on the one drawn; Text last |
| A pane under 360 points | Icons with tooltips |
| An unsaved file | The same; `Table` says `✗ Save price-list.csv first (ctrl+s): Table shows the file on disk` |
| A title of 40 letters | Cut with dots at 120 points; whole in the tooltip |
| The viewer's copy is not there yet | `Opening Table…` (`Loading`) under its block |

What a press does:

| Press | Then |
|---|---|
| `Text` or a viewer | It is drawn at once, then `[open]` is written. Footer: `✓ .csv files open as Text from now on` |
| A viewer on an item opened as changes or blame | The item's `form` goes (`updateExtItem`), then as above |
| A folder's viewer | Drawn for this file only, nothing written: `✓ Table is this folder's own: shown for this file, not remembered` |
| `open-as` | The next one of the list, around. No Files pane in front: `✗ No file is in front: open one, then try again.` No viewer: `✗ Nothing else opens .rs files here.` |
| The write fails, or the file does not read (`saveRefusal`, `trouble.ts:15`) | What was pressed **stays drawn**: `✗ Shown as Text, not saved: <why>`. Text never depends on a file being writable |

Closing (✕, ctrl+w, the leader then w) is the shell's and works on the item, whoever draws it (`keybind.ts:93-102`).
Screen reader: `Seg` is a radio group; its label is `Show price-list.csv as`.

### 6.4 The choice in the file

```toml
# How a kind of file opens in the desktop app: "text", or a viewer as "<extension>:<pane>"
[open]
csv = "tables:table"
log = "text"
```

| Case | What happens |
|---|---|
| Written by hand while the app is open | Read again at once: `sync()` in `config-sync.ts:58` asks `about` |
| A viewer that is not installed, or off | As if there were no choice (rules 7 and 8). Once a run, only when Text comes of it: `Tables is not here, so .csv files open as Text: turn it on in Extensions, or press Text to keep it` |
| A name that is no viewer (`"tabels"`) | The same line, with the word as written |
| A number, a list | The file is in trouble, as any wrong value (0200): the last good setup holds |
| The file of a folder's own `.orrery` | Not read for this: `about` asks `in_force(None)` (`kept.rs:60`). `over` (`ade.rs:1066`) merges it like every other key, so the test `every_key` stays whole |
| Settings | No row. The switch and the file are the two ways |

### 6.5 What a viewer may do

| | |
|---|---|
| Read | Only through its own `[requires] read`, checked by the node for each call (`view.rs:1001`). Being chosen gives it nothing |
| Text | Up to **4 MiB** (`VIEW_CAP_BYTES`, `core/crates/orrery-transport/src/view.rs:960`). Files has the same limit, so Text refuses that file too |
| A picture | png, jpg, gif, webp, svg, up to 5 MiB (`readImage`) |
| Other bytes | No. A PDF needs an extension with a process |
| Change the pane | No: `closeItem`, `updateItem`, `setTitle` are refused, since the pane is Files' (`view.rs:255-262`). Read-only follows from this |
| See | The file's path, and the names of the pane's items, which `desk.panes()` already gives every view |
| Its header buttons (`[action] on = "pane:table"`) | Not drawn in the Files pane |

### 6.6 The extension `tables`

`extensions/views/tables/`: `orrery.toml`, `package.json`, `tsconfig.json`, `README.md`, `views/table.tsx`, `views/csv.ts`,
`test/csv.test.ts`. Shape copied from `extensions/views/worktrees`.

```toml
api = "orrery-ext/2"
runtime = "none"

[extension]
id = "tables"
version = "0.1.0"

[listing]
title       = "Tables"
description = "CSV and TSV files as rows and columns in the Files pane, with their line numbers."

[requires]
read = ["workspace"]

[pane.table]
entry = "views/table.tsx"
title = "Table"
icon  = "grid"

[opens]
table = ["csv", "tsv"]
```

Listed as every view is: `scripts/release/local-views.mjs:47` takes each folder of `extensions/views`, so it is a release zip and a row
of `extensions.json`, group Workspace (0144). A dev build stages it by itself (`xtask/src/dev_extensions.rs:102`). It asks for
`read`, so it runs only once installed (`extensions.rs:112`). Not among Welcome's starters (`welcome.tsx:16`).

`csv.ts`, pure, no library (a parser of this size is about 120 lines; the app has none to reuse):

| Part | Rule |
|---|---|
| `scan(text)` | Finds where each record starts, jumping with `indexOf` to the next line end and the next quote, never letter by letter. The next quote is remembered, so a file without quotes is searched for one once. 20,000 records a turn, then `setTimeout(0)`: the first rows show while the rest is counted |
| Kept | The text and two `Int32Array` (offset, line). Cells are cut only for the rows in view |
| Separator | `.tsv`: tab. Else the one of `,` `;` tab `\|` that gives the same number of cells, two or more, in most of the first 10 records; a tie is `,` |
| Quotes | RFC 4180: `""` is a quote, a separator or a line end inside quotes is text |
| First record | The titles. An empty one is `Column 3` |
| Columns | The widest of the first 1,000 records, 200 at most. A longer record keeps its rest in the last cell, separators in: nothing is lost in silence |
| Cells | Text, never a number: `007` stays `007`. A column whose first 100 cells are all numbers is right aligned. A line end is drawn `⏎`, 1,000 letters at most |
| Line numbers | The file's own, in a fixed first column: `SH-1205` is on line 12 in the table, in Text and in Search |

`table.tsx`: `TableView` over the whole pane, under it one line: `214 rows · 5 columns`. Arrows, Page Up and Down, Home and End move;
ctrl+c copies the cell. No sort, no filter, no edit in this version.

| State | What shows |
|---|---|
| Reading | `Loading` rows (the kit's, `ui.tsx:2151`) |
| Empty file | `price-list.csv is empty.` |
| Titles only | The titles, `0 rows · 5 columns` |
| Over 4 MiB, or the read is refused | The node's words, in `Empty tone="error"` |
| Holds a NUL in its first 8,000 letters | `This is not a table of text.` `Press Text, above, to see what Files says of it.` |
| A quote never closed | The records from it on are read again with the quote as a plain sign. Line under the table: `A quote opens on line 118 and never closes: from there each line is a row.` |
| One column only | The table with one column, `214 rows · 1 column` |
| Not UTF-8 (`lossy`) | The table; `Some letters could not be read: the file is not UTF-8.` |
| `line` given (Search, an agent) | The record that holds that line is brought into view and selected |
| Opened with no file (its own pane, by hand) | `Open a CSV file from Files.` |

The file changes: one `watch`, one read at a time, and one more if it changed during the read. The rows are replaced and the row in view
stays by its number. A file half written shows what is there; the next change completes it. Deleted: `price-list.csv is not there any more.`
`Text shows what the last commit held.` Not shown (`desk.self.shown()` is false): the watch ends; shown again: it reads once. Node not
connected: it reads again when its machine connects (`machines()`), no timer.

### 6.7 The table in the kit

`TableView` (`clients/app/ui/sdk/ui.tsx:1930`) draws a `View` for every row it is given: right for 50 rows, not for 50,000. With `scroll` it
fills its box, keeps its titles in view, scrolls both ways and asks `rows(from, to)` for what is in view and 50 rows around it. Without
`scroll` nothing changes.

Under it: nsh's `DataTable` (`nsh-base` 0.6.1, the version we pin: `Cargo.toml:155`; "only the cells in view are made"), with `rowCount`,
`dataStart` and `onVisibleRowsChange`, its parts styled with the kit's own colours and sizes. The SDK exports it already
(`clients/app-sdk-ts/src/ui.ts:44`) and nobody uses it, so **part C starts by trying it in the real window**. If it does not hold there:
the kit's `TableView` draws its rows in nsh's `List`, as Go to does (`goto.tsx`), with one sideways scroll. The prop and the extension stay the same.

In a terminal `scroll` draws the rows that fit from `show`; no pane reaches it there today.

### 6.8 Failure paths

| Case | What happens |
|---|---|
| The viewer stops, or does not load (`stopped`, `refused`, `consent`) | Its key goes into `failed`; the item is Text in the same frame. `✗ Tables stopped: <its reason>. price-list.csv is shown as Text; press Table to try again.` The choice is not changed. `failed` holds although the copy, now unused, leaves the list: without it the app would start it again at once, for ever |
| It fails again after a press | The same line, once a press |
| Its extension is updated, or turned off and on | `paneKinds` is sent when it differs from the last one (`clients/app/src/pass.rs:193`), which is why it holds the `version`: `failed` is emptied as it comes (`tabs.ts:311`) |
| It is turned off or removed while shown | The kind is gone, so Text (rule 8), with §6.4's line. `Off` ("not installed") is for panes of their own |
| It is linked (`dev` on `ViewInfo`) | No fallback: the pane says why, with Reload (`Note`, `panes.tsx:138`), and `Text` is above it |
| It is slow, or runs for ever | The header is the shell's own program: `Text` answers. The copy ends when no item uses it |
| Files is not installed, off or hidden | As today: "install Files". A viewer needs the Files pane |
| Two windows, two choices | The last write wins; both read it again |
| A crash between the press and the write | The old choice at the next start |
| 200 `.csv` files open in a pane | One copy, one file read |
| A viewer in five Files panes | Five copies, each capped at 256 MB (0184), freed with the last item or the pane |
| The file is on another machine | As Files: the node of the focused session's machine reads it |

### 6.9 Security

| Not trusted | What it could do | Closed by |
|---|---|---|
| A folder's own extension | Take over `.csv`, or `.env`, by being there | Rules 6 and 7 leave out `workspace` kinds. Only a press uses it, for one file |
| The same, with the id of one the person installed (`tables`): a folder's wins by id (`extensions.rs:155`) | Inherit the choice | The kind that comes is marked `workspace`, so rule 6 does not hold for it. Text, and the menu says "this folder's" |
| A folder's `config-ade.toml` | Choose the viewer | Not read (§6.4) |
| A viewer | Pretend to be Files, hide the way back | The strip, the header and the switch are the shell's. It cannot rename the pane |
| A viewer the person installed for `.env` | Read secrets on a press | It could already: `read = ["workspace"]` is what the install shows. New: Add-ons says `Opens .csv and .tsv files`, so what it takes is read before it is used |
| The file's text | Become a link, a formula, a colour | Cells are text: nothing is pressed, run or marked up |
| An agent | Change the person's choice | No action writes `[open]`. `files.open` follows it |

Where trust is decided: `pane_kinds` in Rust says whose the extension is. The shell reads it and never guesses from a path.

### 6.10 What stays open

A viewer that writes needs: `updateItem({ dirty })` and a save from a copy that is not the pane's (`check_tabs`), and an answer to "both hold
edits". Patterns by folder, whole names, and a file's own choice were not asked for. A path pressed in a terminal is its own item.

## 7. Shared patterns

| Pattern | Change | Who uses it |
|---|---|---|
| New: "A file opens through Files, and the app picks who draws it" | What: open a file with `run("open-file", [path, root, line])` or `desk.openItem("files:editor")`; never pick a viewer yourself. When: anything a person or an agent opens as a file. Limit: Files must be on | Tree, Search, Changes, Review, Go to, actions. A path in a terminal, when built |
| New: "What a repository brings does not act by itself" | What: a kind or an item that comes with a folder is offered, never the default, and its use is not remembered | Viewers now |
| "A no holds while the file cannot be read" | Used: `[open] csv = "text"` holds from the last good setup | `about` |

## 8. Tasks

Three parts at the same time, after the lines feature is in (it holds `ade.rs`). The paper of C (the board, `use/desktop.md`,
`CHANGELOG.md`, `vision.md`, `patterns.md`, plan 20) is also that of the lines and of `stop-ends-everything.md`: it is written last. No part shares
a file with another, nor with `ui/{rail,sessions,lines,topbar,strip,needs,pane}` or `app/src/sessions.rs`. The names are fixed in §6.1.
Tests are written and compiled with the code and run once at the end by the main agent.

| Part | Files | Steps |
|---|---|---|
| **A. Core and host** (Rust) | `core/crates/orrery-ext-api/src/{manifest,lib}.rs`, `tests/manifest.rs`; `clients/app/src/{extensions,layout}.rs`; **`core/crates/orrery-config/src/ade.rs`** (needed: the field, `over`, the module's example, `KEY_COMMANDS`, `every_key`) | 1. `[opens]`, `file_ending`, the refusals. 2. `pane_kinds` and `describe`: `opens`, `workspace`. 3. `[open]` and `open-as` in `ade.rs`. 4. `setting` and `about`. If `ade.rs` is still held, 1 and 2 go first |
| **B. Window** (TS) | `clients/desktop/ui/{viewers,viewers.test}.ts` (new), `{arrange,arrange.test,tabs,shell,keybind,keys,keys.test,config-sync}.ts`, `ext-pane.tsx`, `screens/addons-details.tsx`; `clients/desktop/tests/file_viewers.rs` and `tests/fixtures/ext-viewers/` (new) | 1. `drawnBy`, `waysOf`, `nextWay`, with their tests. 2. `copiesOf`, blocks, focus, `extOff`, the posts. 3. The switch, the menu (`popup`, `bits.tsx:35`), the lines. 4. `failed`. 5. `open-as`. 6. Add-ons' line. 7. Window tests with a fixture viewer, not `tables` |
| **C. Viewer, kit, paper** | `clients/app/ui/sdk/ui.tsx`; `clients/app-sdk-ts/src/{ui,index}.ts`; `extensions/views/tables/` (new); `extensions/views/files/{orrery.toml,README.md,views/file.tsx}`; `clients/desktop/tests/tables_view.rs` (new); `pnpm-lock.yaml`; the paper of §12 | 1. The boards. 2. `DataTable` tried in a window, then `TableView`'s `scroll`. 3. `csv.ts` and its test. 4. `table.tsx`. 5. Files' two lines, version 0.2.4. 6. The decision, the docs, the pattern |

## 9. Targets

| Target | Today | With it | Checked by |
|---|---|---|---|
| Presses from a table to Text | – | 1, whatever the viewer does | `file_viewers.rs` |
| Callers changed to honour it | – | 0 of the 13 in §1 | Review |
| Copies with no viewer installed, or no file it opens | 1 a Files pane | 1 | `arrange.test.ts` |
| Reads of the file for one press | 1 text, 3 `git` | Table: 1 text, 0 `git` | `tables_view.rs`, `files_changes.rs` |
| Writes to `config-ade.toml` for a press | – | 1; opening a file: 0 | `file_viewers.rs` |
| 4 MiB, 50,000 rows: the first rows | – | Under 500 ms from the read's answer | `tables_view.rs`, in the app's own JS engine, release build |
| The same: the longest turn without letting the window draw | – | Under 50 ms | The same |
| Rows made for 50,000 | 50,000 (`TableView`) | Those in view and 50 around | `tables_view.rs` |
| Memory for that file, over the text itself | – | Under 2 MB (two numbers a row) | `csv.test.ts`: the arrays' size |
| The extension in Orrery Desktop 0.30.21 | – | Loads, one warning, opens nothing | By hand, with the released binary, once |

Tests that must exist:

| Where | Name |
|---|---|
| `orrery-ext-api/tests/manifest.rs` | `opens_gives_a_declared_pane_its_endings` |
| | `opens_refuses_an_unknown_pane_a_bad_ending_and_an_empty_list_with_the_fix` |
| | `an_unknown_top_level_key_warns_and_is_ignored` (there already: the reason an older Orrery loads it) |
| `extensions.rs` | `pane_kinds_says_what_a_kind_opens_and_whether_a_folder_brings_it` |
| `ade.rs` | `every_key_is_read_back_alone_and_over_another_file` (gains `open`), `open_as_takes_a_chord` |
| `layout.rs` | `an_open_choice_is_written_and_taken_back_and_the_file_alone_does_the_same` |
| | `an_open_choice_refuses_a_bad_ending_and_a_bad_viewer` |
| | `a_folders_open_table_is_not_the_persons_choice` |
| `viewers.test.ts` | One case per rule of §6.2, in order; the longest ending; capitals; a choice whose viewer is gone; a folder's extension with the id of an installed one; a failed viewer is not started again; `nextWay` goes around |
| `arrange.test.ts` | `copiesOf`: one viewer copy for three files, none when all are Text |
| `file_viewers.rs` | `a_file_opens_in_its_viewer_from_the_tree_search_and_an_action` |
| | `text_is_one_press_away_and_is_remembered` |
| | `text_shows_although_the_choice_cannot_be_saved` |
| | `a_viewer_that_stops_gives_text_and_says_so_once` |
| | `an_unsaved_file_stays_text` |
| | `a_viewer_turned_off_gives_text_with_a_line` |
| | `a_folders_viewer_waits_for_a_press_and_is_not_remembered` |
| | `a_restored_tab_opens_in_the_viewer` |
| `files_changes.rs` | `files_neither_reads_nor_watches_a_file_another_copy_draws` |
| `csv.test.ts` | quotes, `""`, a line end in quotes, CRLF, BOM, `;` and tab, a longer and a shorter record, a quote never closed, empty, titles only, line numbers after a line end in quotes, 50,000 rows in slices |
| `tables_view.rs` | `a_big_file_shows_its_first_rows_and_makes_only_those_in_view` |
| | `a_line_from_search_is_in_view` |
| | `a_change_on_disk_keeps_the_row_and_a_deleted_file_says_so` |

Modes: `orrery` itself changes only what it accepts in a manifest (`orrery ext` on the folder, in the first two tests). By hand, in the
real window: Table and Text on a real file, 80 columns' worth of width, light and dark, and a stopped viewer.

## 10. Way back

| From | To | What happens |
|---|---|---|
| Nothing installed | This version | Nothing changes: no copy, no button, no key |
| A file with `[open]` | 0.30.21 | The table is ignored and named once (0200). Files opens everything as text. A later save keeps it (`edit` changes the document in place, `ade.rs:1777`) |
| A file with `[keys.bind] open-as` | 0.30.21 | **Refused**: an unknown command is an error there (`ade.rs`, "is not a command"), so the last good setup holds. Take the line out first. Said in the docs, as for `pin-folder` |
| `tables` installed | 0.30.21 | Loads with a warning, opens nothing |
| Tabs saved with a table shown | Any version with panes | A Files pane with that file: nothing new is written there |
| Switch it off | – | Turn Tables off in Extensions, or press Text |
| Take the code out | – | Remove `viewers.ts` and its five readers. The two config names are ignored lines |

## 11. Known limits (for the docs)

- Viewers only show. To edit, press Text.
- Pressing Text or Table changes how **every** file with that ending opens, now and later. The footer says so.
- A viewer needs the Files extension, and draws only inside the Files pane.
- Only endings (`csv`, `drawio.svg`): no whole names, no folders, no patterns.
- A viewer reads text up to 4 MiB or a picture up to 5 MiB. Over that, neither Table nor Text shows the file.
- A file with unsaved edits is shown as Text until it is saved.
- A changed CSV opens as a table, not on its changes: press Text, or use Changes. A deleted one says so, and Text shows what was removed.
- Two viewers for one ending: Text until you press one.
- A viewer that a repository brings waits for a press, for each file, and is never remembered. A repository's `[open]` is not read.
- A viewer that stops gives you Text, with the reason in the footer.
- Files' own keys (find, go to a line, next and previous file) are Files': they work while Text is shown. Ctrl+W closes in both.
- Tables: the first line is always the titles. No sort, no filter. A separator is guessed from the first 10 lines. 200 columns at most; the rest of a longer line is in its last cell.
- An agent opens a file as you see it. It cannot choose the viewer, and it does not read the table through it.
- An app older than this one loads such an extension and opens nothing with it: a manifest cannot name the app it needs (0184, open question).
- Cost: one copy of the viewer for each Files pane that shows such a file, up to 256 MB each; one more read when you press Text.
- Desktop only.

## 12. Mockups and docs

Boards, in `design/desktop/desktop.dc.html`, no new board file; "not built" until B is in:

| Section | Change |
|---|---|
| `#tabs-api`, 01b, the Files pane (`:936`) | Three stills: a CSV as a table with `Table` `Text` in the header; the same with two viewers and the `▾` menu open; a stopped viewer: Text, and the footer's line. The list gains the rule: the strip and the switch are the app's, the viewer draws the rest |
| The same, narrow | A pane of 340: the two icons |

Docs:

| Page | Change |
|---|---|
| `docs-site/extend/manifest.md` | `## [opens]` after `[pane.<id>]` (`:141`): the table, what a mistake says, what an older Orrery does |
| `docs-site/extend/views.md` | Under Panes (`:787`): "Open a kind of file": a viewer in 30 lines, `props().file`, what is refused. `TableView`'s `scroll`. **Limits** |
| `docs-site/use/desktop.md` | The Files pane (`:600`): Table and Text, what is remembered; its limits |
| `docs-site/use/desktop-extensions.md` | A `tables` row (`:26`), its keys (`:72`), its limits (`:564`) |
| `docs-site/reference/config-keys.md` | `open.<ending>`; `open-as` in `keys.bind.<command>` (`:369`) with its warning |
| `extensions/views/{tables,files}/README.md`, `clients/desktop/CHANGELOG.md`, `product/patterns.md`, `docs/plans/20-videos-pipeline.md` | Their lines |

Decision, `harness/docs/decisions/0212-a-file-opens-in-files-and-a-viewer-may-draw-it.md` (**proposed**) and its row in `vision.md` §5:

> - A manifest's `[opens]` gives a pane kind the endings of the files it can show.
> - A file is always an item of the Files pane. The app picks who draws the item shown: Files, or a viewer's copy in the same place. This
>   amends 0184 §3 for `files:editor`; every other pane draws its own items.
> - The app draws the switch. Text is always one press away, and no viewer can hide it.
> - The person's last press is kept in `[open]` of their own `config-ade.toml`. No choice: one viewer opens, two do not.
> - What a folder brings, extension or config, never decides.
> - A viewer gets no right it did not ask for in `[requires]`, and changes nothing of the pane.
> - A viewer that stops gives its place to Files, with the reason.

## 13. Attacked once

Read again against the code, by its author. A fresh reader has not attacked it: this agent starts none.

| Attack | Fixed by |
|---|---|
| The first draft put a table in a pane of its own: a fourth pane made a tab, `files.close` could not find the file, alt+← bounced | Option A, §4 |
| `opens` as a key of `[pane.<id>]` makes 0.30.21 refuse the whole extension | A table of its own, read and tested in the tag |
| A stopped copy leaves the list, its state is forgotten, the app starts it again: a loop | `failed`, kept apart from the list (§6.8) |
| Installing `aaa-csv` took `.csv` from `tables` by its name | Two and no choice: Text |
| A repository ships an extension called `tables` and inherits the choice | `workspace` on the kind is asked before the choice |
| Files' hidden copy kept reading, watching and asking `git` on every save of an agent | `drawnBy`, two lines in Files |
| Text needs the choice saved, and the file does not read | The press draws first; the write only remembers |
| Unsaved edits behind a table of the old file, after a choice made elsewhere | Rule 2 |
| `files.show-changes data.csv` opened a table | Rule 3 |
| 50,000 rows made 50,000 `View`s; cutting all cells held a million texts | `scroll` in the kit; cells cut for the rows in view |
| One missing quote made the file one cell | Read again from that quote, with the line said |
| `007` became `7`: `DataTable` keeps numbers as numbers | Cells are given as text |
| A viewer could read the other items' props through its own pane (`selfOf`) | Items without `props` for a viewer (§6.2) |
| The kit's new part had never run in our window | Tried first in part C, with a second way under the same prop |

**Not verified:** `DataTable` in our window (Windows and Mac), its keys inside a view; that a copy stuck in an endless loop leaves the window
answering (each view runs apart, but it was not tried); how 0.30.21 itself behaves (its code was read, not run); the times of §9.

**Open questions**, answered here by a default and easy to turn:
1. A press remembers for the whole ending. If a look at one file should not, only the `▾` menu would remember.
2. Whether Welcome offers Tables with the starter views. Not now.

## 14. The attack by a fresh agent (2026-12-31)

Where a section above says otherwise, this one holds. The file stays an item of the Files pane, and the app picks which copy draws it: that choice stands.

| Finding | Settled |
|---|---|
| A view that throws while it runs keeps the state `ready`: nothing in the app notices | Not promised. The strip belongs to the app, so **Text is one press away, whatever the viewer does**. The fall back to Text by itself is for a viewer that could not start or was turned off. Limits says so |
| `[open]` at the top of the file: 0.30.21 takes the file for a mistyped one and turns updates and error reports off | **`[layout.open]`**, beside `[layout.lines]`. `open = { csv = "tables:table" }` in `[layout]` is the same |
| Blanking `path` under a viewer: Text shows the file before, and Recent, Ctrl+PageDown and Alt+Left skip files | `path` and `target` stay. The effect of `file.tsx` does not load nor watch while a viewer draws, and clears `doc` |
| Autosave of a file being typed in: the table replaces the editor | An item once shown as Text for its edits stays Text until a press |
| The choice cannot be saved: nothing keeps the press | Any press counts for the item now, Text too; the file only makes it last |
| `1,5" pipe` pairs its quote with one far below and joins two rows | A quote opens only at the start of a cell. A test holds it |
| An update of a viewer adds `ts`: every `.ts` opens read-only, unannounced | The first time an ending opens in a viewer with no choice of the person: a line in the footer, `notes.csv opened with Tables.` **Text** |
| Text pressed to leave a folder's viewer wrote the choice for good | It only ends this showing |
| `files.save` of a file shown as a table: "Open it with files.open" | Nothing to save: `saved: false` |
| `paneKinds` had no `version`, and nobody had `files_changes.rs` | Part A; part C |
| Targets in milliseconds need a release build | Measured by hand at a review; the tests count work and hold the sizes |

**Left out:** `open-as` as a key (it is in Commands only), endings with several dots, the line "Tables is not here" (the header says it).

**Its questions:** one press sets the whole ending, as the card says. Welcome does not offer Tables.
