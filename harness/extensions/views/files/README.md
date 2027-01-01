# Files

The desktop app's file tree beside any session whose folder is in a git repository, a plain shell too (`tree`, `pane.left`) and the File tab (`file`) where a file is edited, shown
as its changes, or, for an image on the desktop, shown as the picture. How to use it:
[docs-site/use/desktop-extensions.md](../../../../docs-site/use/desktop-extensions.md#what-each-one-shows).

| File | What it holds |
| --- | --- |
| `views/tree.tsx` | The tree: rows, git colours, the row menu; on the desktop the filter row and drag to move. |
| `views/file.tsx` | The File tab: tabs, Editor, Changes, find, go to a line, images, autosave. |
| `views/image.tsx`, `picture.ts` | An image in the File tab, and the comments on a png or jpg. |
| `views/actions.ts` | The described actions an agent runs (`orrery command run files.<id>`), served by the tree. |
| `views/files.ts` | Listing, reading, saving, git status, the tree's changes (new, rename, move, delete), images. |
| `views/filter.ts` | The filter: git's list of the folder, the subsequence match, the filtered tree. |
| `views/autosave.ts` | `[extensions.files] autosave`: when a tab saves by itself. |
| `views/aside.tsx`, `history.ts`, `markdown.ts`, `session.ts`, `press.ts` | Blame, history, local history, the Markdown preview, the tabs, the desktop's presses. |

## The Markdown preview

- A Markdown file opens on its preview, also when it has uncommitted changes; Source, Both and Changes stay one
  press away (alt+p, f8). A file opened at a line (`open-file` with a line) opens on its text.
- A web or mail link (`http`, `https`, `mailto`) opens in the browser (`openUrl`, `[requires] ui = ["links"]`);
  a failure says why and what to do. A relative link to a file inside the session's folder opens it in a tab. Any
  other link does nothing.
- The middle button autoscrolls, as a browser's (`Preview` in `views/aside.tsx`, speeds in `autoSpeed` of
  `views/markdown.ts`): held and moved, or clicked then moved, the page goes the pointer's way from where it started,
  faster the farther; a table or code block it started on goes sideways. A mark shows where it started, over a cover
  that takes the next press. A release (held), any press, esc or the pointer leaving ends it. A 16 ms timer runs
  only while it does.
- A table or code block wider than the preview scrolls sideways in its own scroll view, at its content's width;
  its bar shows whenever it is wider than the view, none when it fits (shift+wheel, a trackpad, the bar).

## Commenting (`views/comment.tsx`, `views/review.ts`)

A comment is a thread of the session running in the file's folder, kept by the app (`threads`, decision 0217): the app's
box takes the words. The file is named from the repository's top (`git rev-parse --show-prefix`), as Review and Changes
name it. In an older app, with no `threads`, it goes into Review's queue instead, through the dialog here:
`run("review.comment", [session, path, "line 12" | "lines 12-14", text])` (`[requires] ui = ["run:review.comment"]`).

- Source, on the desktop: the pointer over the narrow column beside the line numbers shows + on its line. Press,
  drag over lines (they tint as it goes), release: the box for those lines.
- Preview: select text in a block; Comment shows at the selection's end. Press it: the box for the block's lines.
- Keys: alt+m comments on the caret's line or the selected lines, or on the preview's selection while it shows.
- A line with an open thread has a bar in its writer's colour; on the thread's last line the pointer shows its circle in
  the +'s place, and a press floats its words beside the line. A preview's block has the circle in its margin.
- "1 comment cannot be found here now", over the file: its text stands nowhere in it. A press opens the app's list.
- A png or jpg, on the desktop (`views/image.tsx`, rules in `views/picture.ts`): Comment in its header, or alt+m, then press
  a place. The box opens there, and the comment's number stays on the spot. The mode stays on for the next press; esc, Done
  or alt+m ends it. A press on a number floats its words. The app gives the picture (`threads.picture`), keeps it as it was
  and numbers the spots. Once the file changed its numbers are not drawn: the line above counts them, and Comments opens
  the picture as it was. The app runs `open-picture [path, folder, "comment"?]` to show one.
- Older app, the dialog: "Comment on <file> · <lines>", the quote, the note; enter or Add adds ("Added to Review"), esc or
  Cancel drops it. With no session in the folder nothing opens: a notice says to start one.
- Older app, after: a commented line keeps a bar in the Editor's gutter, a commented block a mark in the preview's margin (its
  notes on hover), while the view runs.

## The file menu (`files.file`)

The tree's row menu is published as `files.file` (decision 0190 §5): another extension adds items to it with
`[[menu]] on = "files.file"`. Its subject: `path` (string, the row's path), `folder` (boolean), `root` (string, the
session's folder). Added items sit last, under one rule, icon then text; a stopped extension's item says "stopped".
Limits: the items are read when the tree loads (reload the view after an install); no item shows with no row
selected; this menu does not scroll (the tree's own menu, not the app's); an app from before named menus shows the
tree's items alone.

## Actions (`views/actions.ts`)

An agent in a session runs these with `orrery command run files.<id> '<json>'` (decision 0188). Each is described in
`orrery.toml` (`[action.<id>]`) and word for word in code; `test/actions.test.ts` checks they agree. A path is
relative to the asking session's folder (`caller.session`; the focused session's when the call has none), or absolute
inside it; one outside it, or with a `..`, is refused. A refusal says what to do next.

| Id | Input | Returns | Does |
| --- | --- | --- | --- |
| `files.open` | `path`, `line?` | `{ path }` | Opens the file in the Files pane, the caret on `line` (from 1). |
| `files.reveal-in-tree` | `path` | `{ path }` | Selects the row in the tree and opens the folders above it. |
| `files.list-open` | none | `{ files: [{ path, unsaved }] }` | The files open in Files panes under this session's folder. |
| `files.close` | `path` | `{ path }` | Closes an open file; refused when it has unsaved edits. |
| `files.save` | `path` | `{ path, saved }` | Writes the pane's text; `saved` is false when nothing was unsaved. |
| `files.new-file` | `path` | `{ path }` | An empty file in an existing folder; a taken name is refused. |
| `files.new-folder` | `path` | `{ path }` | One folder in an existing folder; a taken name is refused. |
| `files.rename` | `path`, `name` | `{ path }` | Renames in place (`name` alone, no folder); the new path. |
| `files.delete` | `path`, `confirm` | `{ path }` | Deletes for good, a folder with all it holds; refused unless `confirm` is true. |
| `files.copy-path` | `path?` | `{ path }` | The absolute path on the clipboard; the session's folder when none. |
| `files.reveal-in-file-manager` | `path?` | `{ path }` | Shows it in the system's file manager; this computer only. |
| `files.show-changes` | `path` | `{ path, view }` | The file as its changes since the last commit. |
| `files.show-preview` | `path` | `{ path, view }` | A Markdown file as its preview. |
| `files.show-blame` | `path` | `{ path, view }` | The file with the blame panel beside it. |
| `files.show-history` | `path` | `{ path, view }` | The file with its commits beside it. |

The tree (always loaded) serves them. `files.save` asks the Files pane for the text with `files.pane-save`, which the
pane describes in code and does not expose; `show-*` hand the form to the pane as the item's `form` prop.
`open-file` (what other views run) is unchanged.

`files.write` `{ root, path, base, text?, machine? }` is for another extension's view (Search's Replace) and never an agent's: not
exposed, and refused unless that extension asks for `ui = ["run:files.write"]`. It writes `text` only while the file holds
`base`, after a copy of it went to local history, and answers `{ written, why?, fix? }`. With no `text` it writes nothing:
the answer says Files is there.
- It leaves a file with unsaved edits in a pane, changed or gone on disk, over 2 MB or not UTF-8, and one it could not keep a
  copy of. Unsaved text in another extension's editor is not seen.
- It reads the disk again once the copy is kept: what an agent wrote meanwhile stays. A write in the instant between that
  read and Files' own is not seen.
- With `machine`, a file read on another machine than the focused session's is refused.
- An agent's action that reads or writes the disk is refused for a session on another machine than the focused one's: focus one there first.
- `path` stays under `root`; the node checks both against the folders agents work in, as for a save.

Limits:

- A file opens in the Files pane of the tab in front, not of the asking session's tab.
- `files.save` needs the file open in a pane. It refuses a file read lossy (not UTF-8), over 2 MB or an image, and one
  changed on disk since it was read (nothing is written; pick a version in its tab). With Files panes in two tabs,
  the pane that registered the command last answers: it says when the file is not its own, and refuses, naming the
  tab, when the unsaved edits are in another pane (nothing is written).
- `files.reveal-in-tree` works only while the tree shows the session's folder (it follows the focused session).
- `files.show-changes`, `show-blame` and `show-history` refuse a file no commit holds; `show-preview` a file that is
  not Markdown. They need the pane to open the file, so the form shows a moment after the call answers.
- `files.delete` is for good (no recycle bin) and does not ask about an open file: its tab then says it is gone. A
  rename or delete leaves open tabs on the old path.
- Not exposed: the tree's refresh and collapse, drag to move, local history, find and go to a line (they act on the
  person's view, or are one `git` or shell call away).
- A new file is not opened after it is made (the tree opens it for a person): call `files.open`.

## Settings

`[extensions.files] autosave = "off" | "focus" | "delay"` in `config.toml`, declared under `[settings]` in
`orrery.toml`. Off by default.

## Tests

- `pnpm exec vitest run test` (logic: the match, the move rules, autosave timing, images; `test/picture.test.ts`: places on a picture; `test/review.test.ts`: a
  drag's lines either way, the line under the pointer, a selection's lines, the quote, the gutter mark's range).
- `cargo test -p orrery-desktop --test it -- files_changes::` (the views headless on the desktop: the filter narrows, a
  drag moves, an image shows, autosave writes once).
- `cargo test -p orrery-desktop --test it -- files_unsaved::` (a reload keeps what was typed, and no save writes over a change on
  disk without asking).
- `cargo test -p orrery-desktop --test it -- files_large::` (over 4 MB: whole and read only, by parts, changed while it is read, an
  older node, a tab left while its parts come).
- `cargo test -p orrery-desktop --test it -- file_comments::` (commenting headless: the + on hover, a drag's dialog and what
  Add sends, alt+m, esc, enter, a preview selection quoted, the marks). The harness has no mouse move at a point, no
  mouse drag and no text selection: those events are dispatched to the views as the window's backend sends them.

## Limits

- One text is unsaved in one place: the item's `dirty`, which the app asks about. A reload of the view hands the unsaved
  texts to the next one under the shared value `drafts@<pane>` (from `Application.on("quit")`: a `cleanup` is not called
  when a view stops). It is in memory only, and the app forgets it when the pane closes; an app from before that keeps a
  discarded text in memory until it ends. Each value goes to every view of Files, so a text discarded with its pane stays
  in the other open Files panes' memory, shown nowhere, until they reload.
- A restore stops when its copies cannot be made, unless the file is outside the session's folder and holds no unsaved
  edits. What is typed while it runs stays, and the tab asks.
- A file over 2 MB is read only. Over the 4 MB one call reads (`views/parts.ts`) it is read in parts of 4 MB: joined and
  shown whole up to 20 MB, one part at a time over it.
  - Not on such a file: the Changes form (Changes has it), comments and their marks, blame, History and Local history.
    Each walks the whole text again, and nsh gives a view 2 s a call.
  - By parts, the line numbers, `ctrl+g`, Find and its count are the part's. A part ends after a line, so parts are a
    little under 4 MB and their number is worked out from where one starts. A line over 4 MB is cut between two parts. A
    line another view hands over is found in the first part only: a notice says so.
  - It is never read again by itself: `changed on disk since it was read`, with Read again. A file that changes while its
    parts are read starts again once; written all the time (a log), it is shown as read, with that notice.
  - Of the texts over 2 MB only the one in front is held: another tab's is read again when it shows, which is slow over a
    slow link (20 MB, five calls). A part that fails keeps the part shown and says why.
  - An Orrery on the machine from before parts refuses over 4 MB, as before: the tab says which to update.
- The Changes form is not drawn when too many lines changed: changed lines (git's count, and those of unsaved edits) times
  the file's lines over 400 million, 3,000 in a file of 130,000. nsh's diff has no time limit and runs on the view's
  thread: 1 MB of short repeated lines took it a minute. The file opens in File, and Changes there offers the Changes dialog,
  which draws git's patch. A version in History or Local history is held to the same, its changed lines counted from the
  two texts, moved ones too. In texts of over 200,000 lines every line between the first difference and the last counts.
- Every save reads the file, then writes it: two calls, so a change that lands between them is overwritten.
- A file a viewer draws (`[opens]` in another extension's `orrery.toml`; Tables for a CSV) stays an item of the pane,
  but this view neither reads nor watches it until Text is pressed. `files.save` then answers `saved: false`, unless
  another Files pane has unsaved edits of it. Its place in the text is kept.

- A file tab restored after a restart takes the folder of the running session that holds the file (the deepest one);
  when that session is not running, the tab has no folder: its crumb is the absolute path and the preview has no Comment.

- The filter's list is git's (`ls-files --cached --others --exclude-standard`): outside a repository it searches
  the folders opened so far; a list over the node's 4 MiB output is cut, and the filter says so. Desktop only.
- A drop never writes over an entry (the node refuses it): a taken name is refused, not asked about. A drag stays
  inside the tree's own window.
- Images: up to 5 MiB, png, jpg, jpeg, gif, webp, svg; desktop only. Sized in points, so a screen scaled over 100%
  draws a small image at its pixel count in points.
- Comments on a picture: png and jpg only, up to 5 MB and 40 million pixels, 20 pictures a session, in a session of this
  computer. Points only, with a pointer; no zoom (widen the pane). Comment says why when it is off.
- The preview draws a block at a time: a selection stays inside one block, list items sit a little further apart
  than in one list, a list item's paragraph after a blank line is a block of its own, and footnotes do not resolve
  across blocks. A preview comment names the whole block's lines (in the first 256 KB), not the selected words'.
- The preview's Comment needs the kit's `Markdown` to pass nsh's `onSelectionChange` on to its TextView; until it
  does, no selection is heard and Comment never shows (alt+m in Source still works). The selection is not tinted
  while the dialog is open (a TextView cannot be told to style a range).
- The + is a column of the view's own beside the Editor's numbers, not on them: nsh 0.6.1's Editor reports a press
  on a number but no hover, press-down, drag or release there. The column reads the lines' places as the pointer
  comes over it (the + shows once the Editor has answered, a moment after the pointer came): the wheel over it does
  not scroll the text, a drag does not scroll past the view's edge, and a release outside the column drops the drag.
  Desktop only: a terminal comments with alt+m.
- No comment card under the lines, as the old ADE drew: nsh's Editor has no block widgets between lines. Change or
  drop a comment in Review.
- Commenting works even when Review is not installed: a view cannot list another extension's commands, so Add is
  refused then, with the fix. "Added to Review" means delivered: Review says itself if it could not queue it.
- Marks last while the view runs, at the lines they were added at: edits above them are followed by the Editor
  until the next comment, which sets them anew at those lines.
- A file shown again (its tab, alt+←/→, ctrl+e, f8 back to File, ctrl+r or a change on disk) opens where it was
  left: the Editor's scroll and selections, asked of it (`scrollOffset`, `selections`) as it goes. A line handed
  over (Search, a comment, go to a line) wins. After a reload a line that is gone is clamped to the last one.
  - Memory only, for the last 200 files: after the app closes a file opens at the top. Closing a tab does not
    record its place: opened again, it is where it was last left for another file, or at the top.
  - A Markdown file's preview is kept too: how far down it was, in points. Text above it edited elsewhere, or a
    narrower tab, leaves it on other text. A line handed over opens the preview at its top.
  - A switch waits for the Editor's answer (up to 150 ms; past that only the caret is kept, and the preview's place).
  - The file's top may show for a frame first: nsh's Editor and the preview take a scroll only once laid out, and
    the place is set again 50 and 200 ms later (rows not laid out cut an offset short), so a wheel turned in that
    time is undone.
- A wide table or code block scrolls as a whole: a code block's language strip moves with it. The sideways bar is
  drawn by the view (nsh's themed bar), not the platform's; a terminal draws its own.
- The autoscroll has no middle press to start from: nsh's Windows backend gives a view no event for a press of a
  button other than the left (`nsh-platform-windows` 0.6.1 `input.rs`), only the moves with it held and its
  release. A hold starts at its first move (a point or two off the press), a click at its release; 12 points or
  less of movement is a click. A release outside the window is not heard: the next move with no button ends a
  hold. Sideways moves only the block it started on.
- Autosave skips a lossy (not UTF-8), large (over 2 MB), image or changed-on-disk tab, reads the file before each
  write, and adds a local history copy each time. The setting is read when the view starts. Settings · Views does
  not show it yet (the shell lists a view's settings by hand).
