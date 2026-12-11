# 61 · Tabs, panes, and a session's lifecycle (decision 0167)

**Status.** T1 to T5 built 2026-12-05/06 on Windows, uncommitted, waiting for the person's review. Scrollback search,
which decision 0164 left for later, is built (2026-12-06): Find in terminal counts and steps through the matches; it
cannot scroll to one (nsh's Terminal has no API for it). `orrery-desktop`'s
suite passes (one runner), with the app's library, headless frames and catalog, Files 89 and Changes' specs. Seen in
the real window: sessions started and opened each in its tab, the rail's dots and bars, the pane's header, tabs kept
across a reload. Not exercised in the real window: groups, drags, the switcher, Stop / Continue, the Changes dialog,
file tabs, the menus (headless tests only). Not built: `ctrl+w` in the default preset (it is the shell's
delete-word: leader `w` there), an outline Continue button, "Open in the system's app", a view's tab saved in
`[[tabs]]` (the host's list has no field for it). Built since: a view placed `tab` is a desk tab, as a file is. Found while checking, fixed: three views that ran while hidden kept most of a core busy in a session in
the home folder (Changes and its Rust twin watched all of it; Files read on every event; Performance's dialog drew
its table each second).
Added 2026-12-06 after a parity pass against the old ADE (headless tests only, none tried by hand yet): the mouse
inside a session's terminal (a program's clicks, hover and wheel; ctrl+click opens a web link), the Markdown preview
(scroll, the old ADE's sizes, page keys, local images through `readImage`), the old ADE's import as a dialog,
Create pull request in Changes, default keys for commit, push, the graph, Performance and split, the tray listing
sessions, `[layout] motion`. Open: a view cannot open a link (no capability; Markdown links do nothing), the PR
logic is a copy in Changes (`shortcut:`), the board's `changes-dialog` does not draw Create pull request, a tab
strip with many tabs clips its last tab under the bar's buttons.
Second parity round, same day (headless tests only; the tab strip seen in the real window): find in a terminal's
text, image paste and file drop into a session, Files' filter, drag to move, image tabs and autosave, Changes'
conflicts, merge or rebase from the default branch, Resolve with the agent and branch actions, the Git graph's
commit details, compare, menu and filter, the tab strip's overflow, `[notifications] sound`, Send feedback, the
Defender hint. Open: nsh's Terminal cannot scroll to or mark a match (a match off screen is counted, not shown);
a view cannot list a folder outside git (`view.files` is not exposed to views), so Files' filter needs a repository.
Checked in the real window 2026-12-06 (dev commands and posted input, no typing): a program that asks for the
mouse hears move, press, release and wheel; the Markdown preview draws every block, a local image and a missing
one's alt text, and scrolls; the import dialog lists the old ADE's real projects; Settings' new rows; the tab
strip's overflow. Three bugs found there and fixed: Settings › About lost its labels beside a long path; a session
started in a new pane could say "sized by another client" (the attach's answer landing after the size it asked
for); a session started again left its ended terminal in the node, which came back as a second tab of that name.
Seen, not fixed: a file tab adds about 400 MB to the debug window.
A second pass in the real window, same day: Changes on a repository stopped in a merge (the Conflicts section,
Ours on a hunk, Mark resolved, Continue made the merge commit) and the Git graph with a commit's details. Found
there and fixed: a view placed as a tab (Git graph, Pull requests, Review, Search, Worktrees, Backlog) never showed
since this plan's strip (it is a desk tab now, with Open view in the pane's menu); deleting or stopping a session
left its ended terminal in the node. Not reachable by a posted click, so not checked: the pane's … menu, find in a
terminal, anything that needs a held key.
Built 2026-12-06 (headless tests only): next session that needs you (`next-waiting`, leader `b`, `alt+n`) and
Back / Forward (`alt+shift+left` / `alt+shift+right`: alt+arrows stay the terminal's word moves, every preset), the old ADE's queue.peek and nav history.
A third pass (2026-12-06): `[new-session]` defaults (Settings › Terminals) seen in the window. Found and fixed: a
file's or a view's tab whose view is refused or stopped drew an empty centre (it says why now, with Reload; a file
outside every running session's folder is refused to Files by design); a shown file tab waits for Files to load.
Measured, cause not found: opening and closing one file tab four times left the debug window about 6 MB larger each
time (594 to 640 MB private). UI Automation sees 160 elements, 99 buttons, all named but a terminal's area.
Also seen there, run through a dev line: the find row over a terminal, Back and Forward between two tabs. A posted
click does not open a menu (the pane's …), so menus stay proved by the headless tests only. nsh 0.6.1's Terminal
has no call to scroll (its ref gives `reset` and `text`): find cannot bring a match into view until nsh has one.
A fourth round (2026-12-06), old-ADE rows that needed no decision: `[keys] terminal` (a command's chord left to the
program while a terminal has the keys; the switch in Settings › Keys), Backlog tags, tag filter and ticket page
(board `design/ade/ade.dc.html#backlog` updated), `logs/desktop.log` with Open the log file (Commands, Settings ›
About). Seen in the window: the switches, the About row, the log's start lines, the Backlog board, its filter and
a ticket's page. The log's first run shows a warning nobody saw before: each view asks nsh for something only the
application may do (14 lines a start, refused). Cause found: nsh 0.6.1 sends its own menu labels for the
locale from every engine in a window (`localize_menus`), and a view's engine has no `application` capability, by
design: harmless, not Orrery's call. The log writes a library's warning once a run.
The log's second find was a real bug: the shell had no `notifications` capability (`AppOptions { notifications:
true }` does not grant it), so nsh refused every system notification and the shell swallowed the refusal: none ever
showed in the window, here and in `orrery --ade`'s. Granted in both shells' capabilities, the refusal is said once
now, and the start's log is clean of it. A real toast is still to be seen by hand. Not built: comments on a Markdown preview (Files
cannot reach Review's queue: an extension writes only its own shared values; needs a decision), Mermaid (no page to
lay a diagram out in).
A fifth round (2026-12-06, decisions 0168 and 0169): built: a view opens a web or mail link (`openUrl`, `[requires]
ui = ["links"]`); a view runs another extension's command when its manifest names it (`ui = ["run:<name>"]`), and
Review serves `review.comment`; `ctrl+w` closes the focused pane by default, a terminal keeping it; Files on any
session in a repository; a file with a preview opens on it; wide tables and code blocks scroll sideways; the boot
screen and the new start order (the window first, then the node, the sessions, the terminals, the views); comments
the old ADE's way (Comment at a preview's selection, the + beside the line numbers, `alt+m`, the dialog); a restored
file tab takes the folder of the running session that holds it. Seen in the real window: a Markdown file opening on
its preview, the tables' sideways bars, the spacing between blocks, the boot screen's first frame on an empty home,
a restored tab's crumb starting at its session's folder, a press beside a line number opening the comment dialog.
Found on the way: nsh runs a child expression more than once and keeps one of the Editors it made, so the File tab
held a ref whose calls never answered (the + never came, and next-change after a find); the tab now takes the
Editor that answers, and makes its source side once. A file tab refused for want of a running session loads again
when one starts in its folder.
Not proven: a real link opening, a comment reaching Review in the window, the middle-button pan, `ctrl+w` in a file
tab, the + shown under a real pointer (a posted move is followed by a leave at once), the drag over lines, the boot
mark playing. Not built: the card under commented lines (nsh's Editor has nothing between lines), Mermaid, find
scrolling to a match.
Board: `design/desktop/desktop.dc.html` (sections `tabs`, `group`,
`drag-to-group`, `switcher`, `stopped`, `play-stop`, `states`, `files-panel`, `files-states`, `changes-dialog`,
`changes-states`, `file-tab`, `file-tab-markdown`, `settings-changes`, `compact-rail`, the menus).
A sixth round (2026-12-07), every row of the old-ADE audit read again from the code (96 rows: 71 present, 11
partial, 11 missing, 3 only the running app can tell; the first audit had 48 / 14 / 28 / 4). Built from it, headless
tests only: a file tab opens a file where it was left (scroll and selections per file, memory only, 200 files; a
handed-over line wins), Backlog's Start types the ticket into the view's session through `agent.send` (the person is
asked first; Start in a new session, `o`, is the old path; Copy prompt, `c`), `[new-session] model` and `effort`
(Settings › Terminals under Run, for an agent that lists them), the windowed lists of Changes and Review scroll to a
file picked from outside them, and `orrery ext dev --rebuild` builds from the folder behind the link (run through
the link, cargo looked for the crate's `path` dependencies beside the home's `extensions/`). Colours and fonts are
the old ADE's; sizes differ where decision 0165 says so. The three rows only the app could tell, read from nsh 0.6.1: several carets are there (`ctrl+d` the next occurrence,
`shift+alt+i` a caret a line); UI Automation names every control (third pass above); pictures inside a terminal
(the old ADE's xterm image add-on: sixel, iTerm) are not: nsh's Terminal draws none. Left, no decision needed, all
three waiting on nsh: Mermaid in the preview (no page to lay a diagram out in), a minimap (nsh's Editor has none),
pictures in a terminal. Built after it, same day: a sound of Orrery's own (`[notifications] cue`, five cues made in
the window, `volume`, Play in Settings › Notifications; System stays the default) and Trace events (`[log] trace`,
Settings › About: direction, name and size of every event and call, never what it carries, 20 MB a switch-on). Both
rows seen in the window; no cue was played there. Decided the same day: a language server in the editor with Go to symbol, the Agent mode grid, and permissions,
tool trust and a budget are left out of the desktop app ([0172](../decisions/0172-what-the-desktop-app-leaves-out-of-the-old-ade.md));
feedback is posted to Web3Forms ([0171](../decisions/0171-feedback-is-posted-to-web3forms.md); no key yet, so Send
opens the mail app). Asked again and answered: an answer to a permission from Needs you is built
([0173](../decisions/0173-a-permission-is-answered-from-needs-you.md): `orrery node notify --ask permission`, a
launcher's `answers`, `terminal.answer`, Allow and Deny on the row; Claude Code first; unit, node and headless tests,
seen in the real window against this build's node in a sandbox home: a stand-in CLI reported a permission, the row
showed its words with Allow and Deny, Allow typed `1` into it and the row left, Deny typed Esc, and a press on a question already replaced typed nothing
and said "The question is gone" (the strip cut that at "or the…": the directory now gives way to what is said); Claude Code's own hook line, run from its launcher with the JSON it documents on stdin, gave the row its message;
not seen with Claude Code itself: its
prompt needs a paid model call); a file opened in the system's
app, sessions started again after a restart and an agent's activity line are left out
([0175](../decisions/0175-three-more-old-ade-features-are-left-out.md)); feedback goes by the mail app
([0174](../decisions/0174-feedback-goes-by-the-mail-app.md)). Found in the window and fixed: six views said "No agent
open" where the desktop says session; beside a footer view the strip cut the keys hint off (Send feedback keeps its
arrow alone there, the folder's path gives way first).

## The contract every step builds against

Config (the desktop's file):

```toml
[[tabs]]
name = "payments"                 # optional: a group's name
split = "row"                     # "row" | "column"; unset with one pane
panes = ["stripe-retry", "api server"]   # session names, 1 to 3
shown = true                      # the tab in front (one tab)

[[tabs]]
file = "C:/code/payments/src/retry.ts"   # a file tab: no panes
from = "stripe-retry"             # the session it was opened from
```

Host calls (`harness/clients/app/src/sessions.rs`): `tabs` -> `{ tabs: [...] }`; `tabsSave { tabs: [...] }`
(the whole list; debounced by the shell). A launcher's manifest gains `continue = ["--continue"]` (the arguments
that resume its last conversation in the directory); `launchers` answers it as `continue`.

Shell modules, one concern each (`harness/clients/desktop/ui/`):

`tabs.ts` (the layout of what is open; knows nothing of terminals' lifetime):

```ts
export interface Pane { id: string; session: string }
export interface DeskTab { id: string; name?: string; split: "row" | "column"; panes: Pane[]; file?: { path: string; from?: string } }
export const deskTabs: Signal<DeskTab[]>;
export const shownTab: Signal<string | null>;      // a tab's id
export const focusedPane: Signal<string | null>;   // a pane's id
export function whereOpen(session: string): { tab: string; pane: string } | null;
export function openSession(session: string): void;          // its own new tab, or shows the tab that has it
export function openBeside(session: string): void;           // a pane beside the focused one (max 3)
export function splitPane(pane: string, dir: "row" | "column", session?: string): void; // no session: the switcher asks
export function swapPane(pane: string, session: string): void; // swaps when the session is shown elsewhere
export function closePane(pane: string): void;               // never stops the session
export function closeTab(tab: string): void; export function closeOthers(tab: string): void; export function closeRight(tab: string): void;
export function paneToNewTab(pane: string): void;
export function dropOnPane(what: { tab: string } | { session: string }, pane: string, edge: "left" | "right" | "top" | "bottom"): void;
export function renameTab(tab: string, name: string): void;
export function openFile(path: string, from?: string): void;  // a file tab; shows the one already open
```

`lifecycle.ts` (a session's terminal; knows nothing of tabs):

```ts
export type Run = "stopped" | "running" | "working" | "needs-you";
export function stateOf(session: string): Run;                 // reactive
export function start(session: string): Promise<void>;
export function canContinue(session: string): boolean;         // its launcher has `continue`
export function continueLast(session: string): Promise<void>;
export function stop(session: string): Promise<void>;          // asks first while its agent works
export function remove(session: string): Promise<void>;        // asks; stops; deletes the session
```

`openSession` starts a stopped session through `lifecycle.start`. Nothing else crosses between the two.

## Steps

- [x] **T1 · tabs and panes:** `tabs.ts`, the layout of panes in the centre (each pane a session's terminal, in
  both splits), the top bar's tab strip (no state on a tab), `ctrl+w`, `[[tabs]]` saved and restored, file tabs.
- [x] **T2 · lifecycle and the rail:** `lifecycle.ts`, the launcher's `continue`, the rail's states (and the
  icons-only rail's), the hover actions, the menus, Delete, a press opening a tab.
- [x] **T3 · the pane:** its header (the switcher, Start / Continue / Stop, the view buttons), the stopped
  placeholder, Split right / down, moving a pane to a tab, dragging a tab or a session onto a pane's edge, the
  pane's menu.
- [x] **T4 · the kit and Changes:** the checkbox, icon-only segmented switches, the tree row with git colours;
  the Changes dialog of the board; `[extensions.changes] list` and its Settings row.
- [x] **T5 · Files:** names and folders in git colours, one press / double press, the panel's states, the file tab
  (unsaved mark, find, Markdown preview, what cannot be shown).
- [x] **Migration · from the old ADE:** `orrery ade import --check --json` lists the old database's rows (`old`);
  `sessions.rs` plans them as folders and sessions (`migrationPreview`) and writes the picked ones
  (`migrationImport`, `[migration] old-ade = "imported"`); the dialog of the board's `migration` with a checkbox per
  project and session, what stays behind, Import / Not now / Don't ask again, the result; Settings → About and
  Commands open it again. Not built: the header's download icon (the kit's Modal has no icon slot); no `--from`
  in the dialog; the old ADE's layouts, settings, tickets, extensions and models are not carried over.
- [x] **Send feedback ([0170](../decisions/0170-feedback-goes-through-a-form-to-mail-service.md)):** the footer's entry, the dialog (`feedback-dialog.tsx`, state in `feedback.ts`), `orrery.feedback` posting to `[feedback] url` (`src/feedback.rs`); FormSubmit, the first service, answered 521 when tried; Web3Forms since [0171](../decisions/0171-feedback-is-posted-to-web3forms.md), with `[feedback] key`; no key yet, so the real service is not yet tried and Send opens the mail app.
- [ ] **Folders as the top tabs ([0179](../decisions/0179-folders-are-the-top-tabs-sessions-are-tabs-under-them.md)):**
  the model in `tabs.ts` (`tabFolder`, `shownFolder`, `showFolder`, `closeFolder`, a front tab per folder); the
  host (`sessions.rs`: sessions with no folder go to `home`, `[[folders]] open` / `shown`, `[[tabs]] folder`,
  `folderOpen`, imports into `home`); the sidebar as folders only (`rail.tsx`); the folders' tabs in the top bar
  and the session strip under it (`topbar.tsx`, `strip.tsx`, `session-menu.tsx`). Proved by `tests/folders.rs`
  and the rewritten specs, and seen in the dev window on Windows. Open: a Mac; in the real window, the
  `strip-more` menu and a folder tab's close; closing the last open folder reopens the folders with tabs at the
  next start.
- [ ] Integration: the suites, the real window, docs (`use/desktop.md`, `extend/launchers.md`,
  `reference/config-keys.md`), the board's "not built" marks.

## Risks

- A terminal's component must not be made again when its pane moves between tabs (a terminal made again redraws
  from a snapshot: correct since decision 0166, but it costs a flash).
- Drags are pointer-based; a drop over a view's own window is not seen.
- A session renamed while open must rename its panes in `[[tabs]]`.

## Why Changes is slow (measured 2026-12-06)

Measured headless, debug build, a fake repository of N changed files in folders (`changes_dialog.rs`,
`changes_rs_dialog.rs`), and from the 93 interrupted-script stacks in the dev window's log of that day.

| | 12 files | 60 files | 300 files |
|---|---|---|---|
| TypeScript dialog: views on screen / nodes made | 410 / 31,558 | 1,310 / 106,822 | stops (script past 2 s) |
| Rust dialog, before the bridge fix | 2.9 s | stops | stops |
| Rust dialog, after: views on screen / nodes made | 433 / 5,606 | 1,333 / 18,374 | 3,673 / 53,414, drawn in 0.8 s |

- **Cause 1, our kit's imports, fixed:** nsh's compiler makes a primitive (`View`, `Text`, `Scroll`, `List`,
  `Input`, `Dialog`, …) in place only when its tag is imported from its home module (`nsh`, `nsh/base`). Imported
  from anywhere else it is a component call, which evaluates its children twice, so a node under `d` such levels
  was made `2^d` times, static nesting included. Every view imports them through `@getorrery/app/ui`, which
  re-exports them. A probe on nsh alone counted 1 at every level; through a re-exporting module 1, 2, 4, 8, 16,
  32, 128. It is not an nsh bug. `compile.rs` (`primitives_from_home`) now points those imports at their home
  before compiling, for the shell and for every view: 60 files went from 2.3 s to 81 ms, 1,000 files draw in
  342 ms. A view author keeps importing from the kit.
- **Cause 2, the bridge (`app/ui/tree.tsx`), fixed:** each level made its list inside its children expression, so
  every level doubled. The list is made once in `Node` now. A two-file dialog went from 79,000 nodes to 700.
- **Cause 3, the Rust SDK, fixed:** one `null` in the app's state (a stopped session has no terminal) emptied the
  whole state: "Open a session…" on a session that was there. A null reads as missing now, and a state that cannot
  be read is said once in the footer and the log.
- **The dev window ran last night's `views/panel.wasm`:** a Rust view is built into the cargo target; only
  `orrery ext dev` (or a copy) puts it where the linked extension loads it.

Open, in order of what it buys:

- [x] The doubling: fixed where views are compiled (Cause 1). Limit: a primitive reached by name at run time
      (`ui[kind]`, as the Rust bridge does) is still a component call; the bridge wraps the four it draws.
- [x] The bridge sent the whole tree after every event, the 1 s tick included, changed or not, and every prop of
      every node was read again (45 of the 93 stacks were in `tree.js`). Now the host skips an equal tree, and
      `tree.tsx` keeps one signal per node and a prop's object while its value is equal. The idle Rust dialog of
      300 files made 6,000 nodes a second; it makes none (9,982 in all, was 59,608 after 7.5 s).
- [x] Review's desktop view counted every diff line of every file per row. Its list now comes from
      `git diff --numstat`, a file's patch is read when the file is shown, and the list is windowed: 300 files
      draw in 68 ms with 299 views and one patch read (`review_view.rs`).
- [ ] One read is five git calls in a row, each a round trip that blocks a Rust view: `status --porcelain=v2
      --branch` gives the branch, the upstream and the counts in one.
- [x] A long list was drawn whole. The TypeScript Changes dialog and Review use nsh's `List`: 50 files and
      10,000 files are both about 630 views on screen (47 ms and 382 ms, the rest is reading git's answer).
- [x] The Rust Changes dialog drew every row (3,673 views for 300 files). The bridge draws a node of kind
      `List` as nsh's `List`, and the dialog's file pane is one: 655 views, drawn in 175 ms.
- [x] Found in the window, not by any test: on a fresh start the Rust dialog stayed on "Reading git…", with no
      keys. A view asks for its keys and timers once, and two things lost them: `tree.tsx` not listening yet,
      and a timer asked for in `init` (`after(0, "work")`, the first read) firing before the instance took the
      events. The host now holds a starting instance's asks until it takes the events, keeps what was asked,
      and `tree.tsx` asks for it when it starts (`op: "asked"`). Three fresh starts in a row open loaded.

Seen in the dev window on 2026-12-07, on this worktree's 276 changed files: both dialogs open with the same
tree, counts and diff, the list scrolls, nothing in the log, 349 MB (it was 1.4 to 1.9 GB).

Limits of these numbers: a debug build (the dev window is one, 123 MB); a release build is not measured. The fake
repository answers at once: git's own time on a large tree is not in them.
