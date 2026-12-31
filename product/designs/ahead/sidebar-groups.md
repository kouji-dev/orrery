# Groups in the sidebar: Pinned, Places, Others

Asked by the user, 2026-12-31: "rework the sidebar grouping: where we display pinned folders, generate session description
using agent, and having a specific group for Places".

Paths are under `harness/` unless they start with `docs-site/`, `design/` or `product/`. The code was read on 2026-12-31 in
the worktree `improvements`, with other runs' uncommitted changes in it. Nothing was built and no test was run. The mockup
was looked at in Chromium, dark and light.

## 1. Problem

| Who | Today | Done means |
|---|---|---|
| Someone with 24 folders who pinned 2 | A pin moves the tab in the top bar only. The two rows stay between the 22 others (`clients/desktop/ui/rail.tsx`, `List`) | Pinned folders are the first rows |
| Someone with Browser's own folder | It is one more row, wherever the file has it, with the word "Extension" under it | Places have a group with their name |
| Someone who wants a description without typing it | The feature is there and off. Only Settings, Your agent turns it on, and the folder's menu says nothing until then (`folderMenuOf`: the items need `writes()`). The user did not find it | The item is in the menu where one already looks: beside **Description…** |

Two earlier choices are taken back by the user's words:

- 0208: "The sidebar's rows do not move". Run 24 chose it from "it remains in its own place in its order", and wrote what
  would change it: "the user wanting the sidebar row to move too".
- 0213, open question: "nothing in the app proposes it" until Anthropic's terms are clear. **See §9, question 1.**

## 2. Options

Scores 1 to 5: solves, fits, speed, security, simple, undo.

**What a group is**

| | | |
|---|---|---|
| **A. Three groups with a name, made from `pinned` and `view`, in one list** | 5 5 5 5 5 5 | **30, chosen** |
| B. Pinned and Places as boxes over the list, like an extension's sections (0191) | 4 3 4 5 2 4 | 22. Each needs a height and a scroll of its own; the list loses its place |
| C. Groups the person names | 3 2 4 5 1 2 | 17. A new table in the file. Nobody asked |
| D. Only sort: pinned first, no name | 3 5 5 5 5 5 | 28. Places have no group, which was asked for |

**Where a pinned place goes.** The app pins an extension's first folder by itself (0215).

| | | |
|---|---|---|
| **A. In Places, always, with a pin mark on its row** | 5 5 5 5 5 5 | **30, chosen** |
| B. In Pinned | 2 4 5 5 5 5 | 26. Every new place is pinned, so Places would be empty for everybody |
| C. In both | 2 1 5 5 3 3 | 19. One folder, two rows: which one is in front? |

**The order of the groups.** Pinned, Places, Others. Not Places first: the top bar needs all its pinned tabs side by side,
since they stay while the others scroll (`stripFit` in `pins.ts`). With this order, and pinned places before the other
places, one order serves the sidebar and the top bar.

**The last group's name.** "Others". The title over the list already says FOLDERS 24 and counts them all, so a second
"Folders" would say two things with one word. Google Keep calls the same pair Pinned and Others.

## 3. Decision

Proposed, next free number: `docs/decisions/NNNN-the-sidebar-has-groups.md`. Amends 0208 (rows and order), 0215 (a place's
row), 0213 (where it is offered, and the When choice), 0210 §3 (the word "line" in menus). No invariant moves.

1. **Three groups, in this order:** Pinned (folders of sessions with `pinned = true`), Places (folders an extension fills,
   pinned or not), Others. Each folder is in one group.
2. **A group with no row has no name.** With nothing pinned and no place, there is no name at all: the list of today.
3. **One order everywhere:** pinned folders, pinned places, other places, others; inside each, the file's order.
4. **Where you drop a folder says whether it is pinned.** Into Pinned pins, out to Others unpins, in one write.
5. **Groups do not fold.** Pinned is short by choice, 12 places is the most one extension may have, and Others is the list
   itself. `/` and Go to find a folder faster. What would change it: people with more than about 15 rows over Others.
6. **Describe it with your agent** is in a folder's and in a session's menu. Before the yes it opens the one question of
   0213. No line in the footer, no box, no dot ever proposes it.
7. **Nothing new in the file.** No key, no table, no moved row.

## 4. What the person sees

Mockup: `sidebar-groups.html` and `sidebar-groups.png`, in the scratchpad of this session (`designs/`).

```text
┌ FOLDERS (24)        ⌕ + ⌄ ┐
│ Pinned                    │
│ [P] lantern             2 │
│ [O] orrery              5 │
│ Places                    │
│ [◍] Browser             ⚲ │
│ Others                    │
│ [H] home                1 │
│ [P] atlas               1 │
│ [C] harbor              3 │
```

| Part | Rule |
|---|---|
| Title | As today: FOLDERS and the number of all folders. The groups carry no number: two rows need no count, and a number there would sit over the rows' numbers of sessions |
| A group's name | 24 points high, 14 from the edge, 11 points, weight 600, `palette.d`: the look of Go to's group names (`screens/goto.tsx`). It is text: no press, no hover, no key |
| Pin mark | Gone from the rows of Pinned, where the group says it: 22 more points for the name (144, was 122, in the narrowest sidebar, one figure at the end). It stays on a pinned place |
| Second line of a place | "Extension" goes. Its description, else the extension's name when the folder has another name ("Shop, live" · Browser), else nothing, and the name is in the middle of the row |
| A place with no number | No empty text at the end of the row: the pin lines up with the numbers |
| **Icons only** | A thin line between two groups (1 high, 20 wide, `ds.hair2`). No words; the tooltip has the name and `pinned` |
| **Narrow** | The app's narrowest sidebar is 220 points, not 200 (`railFullW`). At 200 the header's caret does not fit; that is one more reason to leave 220 |
| **Filter** | Rows stay in their group. A group with no match has no name. The number in the filter's field counts them all, as today |
| **New folder** | Its field is last, under Others. The name "Others" shows with it when that group was empty |
| **200 folders** | Pinned and Places are the first rows. The names scroll with the list. No virtual list, as today |
| **Several machines** | Nothing changes: a machine belongs to a session, not to a folder. The folder's line names it (`mac-mini · /home/me/code`) |
| **A repository's own folder list** | It pins nothing and shows no place, so it has no groups |
| No colour | Words and lines tell the groups apart, never colour |

### Keys and screen reader

- `j` / `k` and the arrows walk the rows from top to bottom and jump over the names. `Enter`, `/`, `F2`: as today.
- Pin and unpin with no mouse: `pin-folder`. After it, the ring stays on the same folder, in its new place.
- The reader says a group's name with its number: `Pinned, 2 folders`. A row says the same as today, with `pinned` or
  `extension`. Native Shell takes roles as text; its list has no proof that "heading" reaches Windows' reader, so the name is
  a label and no role is promised.

### Dragging

| From | Over | On release | The ghost says |
|---|---|---|---|
| Any row | A row of its own group | Moves there | move here |
| Others | Pinned | Pins it there | pin here |
| Pinned | Others | Unpins it there | unpin here |
| A place | Places pinned as it is | Moves there | move here |
| A place, or a folder over Places | Anything else | Nothing | nothing |

The line that shows where it lands is now also drawn **under** the last row of a group (today a drop at the end has no
line). A group with no row takes no drop: its first pin comes from the menu. A drag does not scroll the list, as today, so
from far down in 200 folders one uses the menu.

### One order, place by place

| Where | Today | After |
|---|---|---|
| Sidebar, full and icons | The file's | Pinned, places, others |
| Top bar, and its list of every folder | Pinned first, places mixed in | The same as the sidebar |
| Next and previous folder | The top bar's | The top bar's |
| Go to, `#` with no word typed | The file's | The same; with a word, best match first, as today |
| Session switcher, New session's Folder, Move to folder | The file's | The same, without places |
| What views and agents read (`desk.folders`, `orrery.session.list`) | The file's | **The file's.** The new order would tell them what is pinned, which 0208 forbids |
| "The first folder", where a session with no folder goes | The file's | The file's |

### A description by your agent

| | Folder's menu | Session tab's menu |
|---|---|---|
| Typed | **Description…** | **Description…** (was **Line…**) |
| No yes yet, and an agent here can do it | **Describe it with your agent…** opens the question | the same |
| After the yes | **Describe it with your agent** writes it now (was **Write it again**) · **Descriptions by your agent** ✓ (was **Lines by your agent**) | **Describe it with your agent** |
| No agent here can do it | No item | No item |
| Off, with why | `set by the repository` · `off here` · `you described it` | the same, and `not running` |
| A shell, Orrery's own agent, a place | – | No item |

- **The question** is 0213's dialog with one more field: **When**, with *When an agent finishes or asks*, *When a session
  starts*, *Only when I ask* (was *Never*). Today the yes does not say when text will be sent, and it starts sending at
  every finish. From a menu it starts on *Only when I ask*, since the person pressed for one thing. From Settings it
  starts on what the file says.
- **Title:** "Let Claude Code describe folders and sessions?" "These lines" pointed at nothing when it opens from a menu.
- After **Use Claude Code**, the description that was asked for is written with no second press. **Cancel**, `esc` and ✕ write
  nothing and send nothing.
- Settings, Your agent keeps its page. Its words follow: "Descriptions of folders and sessions", "When it writes them".
- Config keys keep their names (`lines`, `ask`, `[layout.lines]`).

## 5. `config-ade.toml`

| | |
|---|---|
| Written | `pinned = true` and `open = true` on the row; a move moves the row. A drag into Pinned does both in one save |
| Order of `[[folders]]` | The person's. The app does not sort the file into groups: a pinned folder may be the last row. It is only drawn first |
| Unpin | The folder goes back to where the file has it among the others |
| By hand | `pinned = true` does the same, at the next start, as today |
| The yes from a menu | `[new-session.ask] lines = "never"`, `agent`, then `on = true` last |
| Older versions | 0.30.21 shows one flat list in the file's order. Nothing to undo before going back |

## 6. Files and functions

**A. Data** (`clients/desktop/ui`)

| File | Change |
|---|---|
| `pins.ts` | `pinnedFirst` becomes `inOrder(list)`: `rankOf(f)` is 0 pinned folder, 1 pinned place, 2 place, 3 other; stable inside each. `groupsOf(list)` gives `{ name: "Pinned" \| "Places" \| "Others" \| "", folders }[]`, only those with a row; one group named `""` when nothing is pinned and there is no place |
| `sessions.ts` | `shownFolders = computed(() => inOrder(drawnFolders()))`. `drawnFolders` stays in the file's order for `ext-pane.tsx` and the counts. `moveFolder(name, before, pinned?)` |
| `raildata.ts` | `keep(folders, sessions, query, folderOf)`: **it must stop finding the first folder by itself**, since the list it gets is no longer in the file's order. `Spot` gains `rank`. `dropFolder` answers `{ before, pinned?, over, below } \| undefined`: only rows of the same rank, or 0 and 3 between them; `before` is the next row of that rank, or null |
| `sidebardata.ts` | `GROUP_HEAD = 24` |
| `tabs.ts` | `openFolders` from `shownFolders`. `pinFolder(name, pinned, at?: { before })`: with `at`, one `moveFolder`; the checks, the folder in front and the message stay written once |
| `screens/goto.tsx`, `switcher.tsx`, `screens/new-agent.tsx`, `sessionEntries` in `session-menu.tsx` | The new order: `shownFolders()`, or `inOrder(sessionFolders())` |

**B. Host** (`clients/app/src`)

| File | Change |
|---|---|
| `sessions.rs` | `folderMove` takes `pinned?`: a bool, else refused as `folderPin` does. The body of `folderPin` becomes one function both call. Refused before the row is taken out |
| `extensions.rs`, `launchers_probing` | Each row gains `asks: true` when its launcher has `ask`. No program runs for it |
| `agent_lines.rs` | The words: "Turn on Descriptions by your agent in the folder's menu"; "its agent did not say what it was asked. Type a description from its tab's menu" |

**C. Drawing**

| File | Change |
|---|---|
| `rail.tsx` | `groups` (a computed over `keep`), `lists` = its rows flat, for `walk` and `step`. `GroupHead`. `List` and `IconList` draw by group. `Line` above or below a row. `Ghost`'s words. `FolderRow`: pin on places only, a place's second line, no empty number. `Draggable`'s release: `pinFolder` when `pinned` is given, else `moveFolder`. `folderMenuOf`: what D needs |
| `sidebar.tsx` | `sections`: the list keeps `GROUP_HEAD` more when it has groups, so three rows still show (0191) |

**D. The agent's item**

| File | Change |
|---|---|
| `menus.ts` | `folderMenu`: `agent?: { first, off, own }` in place of `lines`. `sessionMenu`: `agent?: { first, why? }`. One `describeItem` for both |
| `session-menu.tsx` | `agentOffer()`: `{ first: false }` when `writes()`, `{ first: true }` when a launcher has `asks` and `found` and is not a repository's, else undefined. `writeAgain` becomes `describe(at)` for a folder or a session. `askFirst(then)`: `ask.status { check: false }`, then the dialog, then `{ check: true }` as Settings does |
| `agent-ask.ts` | `consent`'s title; `WHEN`'s last label; `turnOn(status, agent, when)` puts `linesWhen(when)` first |
| `screens/agent-ask-first.tsx` | The When field; `when` as its start |
| `main.tsx` | The dialog, drawn beside `Feedback`, with the same `overlay()` and `escCloses` |
| `screens/settings.tsx`, `app/ui/panels.tsx` | The words; `asks?: true` on `Launcher` |

After the yes, `about` is read and given to `takeWrites` **before** `describe`: `write` throws an answer away while `writes()`
is null.

**E. Paper.** The decision and its row in `docs/vision.md` §5; `product/patterns.md`, "A pinned folder reads as open
everywhere…" (`inOrder`; what views read stays in the file's order); docs, changelog and boards (§8).

## 7. When it goes wrong

| What happens | Then |
|---|---|
| The save is refused (file in trouble, disk full) | No row moves before the host's answer. The footer says why, with the fix |
| The app closes during a drag into Pinned | One write: the folder is pinned and moved, or neither |
| A folder is deleted or renamed by an agent during a drag | The host says "no such folder"; the list is the host's |
| An extension is turned off while its place is dragged or listed | The row goes; an empty Places loses its name |
| Two places have the same name as a folder | Cannot be: names are unique in the file |
| The CLI was removed since the list was read | The dialog has nobody to offer: it does not open, and the footer says "No agent here can describe it: install Claude Code, or type a description" |
| Signed out, plan used up, offline, no answer | The words of 0213, in the footer. What was there stays |
| The session's agent does not tell what was asked (all but Claude Code) | The footer says so, and to type a description |
| The folder has no readme and no prompt | The host's words of today: "Type a description from its menu" |
| Two presses at once | The second is ignored while the first waits (`writing`) |

## 8. Tasks

At most 5 agents; each file has one owner. A and B first, together; then C and D; E with them.

| Owner | Files | Done when |
|---|---|---|
| A | `pins.ts`, `raildata.ts`, `sidebardata.ts`, `sessions.ts`, `tabs.ts`, `goto.tsx`, `switcher.tsx`, `new-agent.tsx`, and their `.test.ts` | Types pass; the unit tests of §8.2 are written |
| B | `sessions.rs`, `extensions.rs`, `agent_lines.rs`, `panels.tsx` | `cargo check -p orrery-app --tests` |
| C | `rail.tsx`, `sidebar.tsx`, `tests/folders.rs`, `tests/sessions_rail.rs`, `tests/places.rs`, `tests/folder_lines.rs` | The mockup and the window are side by side the same |
| D | `menus.ts`, `session-menu.tsx`, `agent-ask.ts`, `agent-ask-first.tsx`, `main.tsx`, `settings.tsx`, `tests/written_lines.rs`, `tests/settings_agent.rs`, `tests/menu.rs`, `tests/session_lines.rs` | The same |
| E | Decision, `vision.md`, `patterns.md`, docs, changelog, `design/` | `node scripts/site/build-docs.mjs` passes |

### 8.1 Targets

| What | Number |
|---|---|
| Nothing pinned, no place | Every row at the same height as before; no text "Others" |
| Pin from the menu | 1 host call; the row and the tab move in one frame; the row is within the first 4 + 24 + 28 × (pinned folders) points |
| Drag into Pinned | Exactly 1 `folderMove`, 0 `folderPin` |
| Cost in height | 24 a group, 72 at most: 2.6 rows of 28 |
| Order of 200 folders | Under 1 ms in node |
| Programs started, and `lineWrite` calls, before a yes | 0, with the menu opened and the dialog cancelled |
| Presses to the first description | 3 (right-click, item, Use Claude Code). Today: 6, through Settings |

### 8.2 Tests to write (run once, at the end)

- `pins.test.ts`: the four ranks, stable; no pin and no place gives the list as it was; groups with no row are left out; 200 in time.
- `raildata.test.ts`: a filter over the new order still puts a session with no folder in **the file's** first folder. A drop:
  same group, first and last; Others to Pinned; Pinned to Others; a place over a folder and a folder over a place land
  nowhere; a place not pinned over a pinned one lands nowhere.
- `sessions.rs`: `folderMove` with `pinned` true, false and absent; a wrong type refused with the file as it was; a described
  and pinned row keeps its keys.
- `folders.rs`: a pin from the menu moves the row and the tab (the test that says "no row of the sidebar moved" is turned
  round); the folder in front stays; unpin puts it back; next and previous follow the sidebar.
- `sessions_rail.rs`: drag into Pinned and out, the ghost's words, `esc`; `j` / `k` jump over names; filter; New folder.
- `places.rs`: a pinned place is in Places only; its row has no "Extension"; what a view reads as `desk.folders` keeps the
  file's order after a pin.
- `written_lines.rs`: the item with no yes; cancel sends nothing; yes writes `lines`, `agent`, `on` in this order, then one
  `lineWrite` for that folder and for that session; no item without an agent.
- By eye, in the window: dark, light, icons only, 220 points, 125 % and 150 %, high contrast.

### 8.3 Docs, changelog, boards

- `docs-site/use/desktop.md`: the Rail row of the table; **Pin a folder** ("Its row keeps its place" and the limit "the top
  bar's order differs" go); a short **Groups in the sidebar** with its limits; **Lines your agent writes** ("nothing in the
  app offers it" goes; When); the folder an extension fills; the menus' lists. `reference/config-keys.md`: `[[folders]]` `name`,
  `ask`, `new-session.ask.lines`.
- Changelog, in 0.30.22, not released yet: change the lines for Pin, a line for a session and your agent, and add:
  - "The sidebar has groups: **Pinned** first, then **Places**, the folders extensions fill, then **Others**. Drag a folder
    into **Pinned** to pin it. With nothing pinned and no place, the list looks as before."
  - "**Describe it with your agent** is in the menu of a folder and of a session. The first press asks you, and says what is
    sent, to whom and when."
- Boards in `design/desktop/desktop.dc.html` (another agent has the file open now): `#folders-as-tabs` (the frames for a pinned
  folder, a crowded bar, a place and folder lines), `#session-folder-menu`, `#session-menu`, `#agent-ask-first`, the Your agent
  page, and one new frame for the drag into Pinned. The prototype behind them is in `design/design-system/components/bundle.js`
  (`ss-fold`, `askFirstHtml`), mirrored in `design/ds/orrery`.
- No clip: the desktop app cannot be recorded yet. Its row in plan 20 stays "not recordable".

## 9. Limits and questions

**Limits**

- No keyboard way to put a folder above another one; pinning has one. As today.
- The keyboard ring can leave the visible part of a long list. As today.
- A dropped folder that lands on a group's name lands nowhere.
- A pinned place and a pinned folder are in two groups, so "all that is pinned" is read in two spots; the top bar has them
  side by side.
- A described folder still makes every row 44 (0210).
- Only Claude Code can write a description. The sidebar still has no row and no line for a session: its description is in its
  header, its tab's tooltip, Go to and Needs you.
- The pin is a rule of the app, not a lock.

**For the user**

1. **Anthropic's terms (0213).** Their page does not let another company's app send requests through a plan's sign-in for its
   users. The menu item offers this to everybody. Build it, and hold the release of D until the user has decided; A to C do
   not wait for it.
2. A pinned Browser stays in **Places** and not in **Pinned**. Right?
3. From a menu the yes starts on **Only when I ask**. With *When an agent finishes or asks*, sessions describe themselves,
   and each finish sends text. Which one first?
4. **Line…** becomes **Description…** for a session. It is not released yet, so nobody has to learn it again.
