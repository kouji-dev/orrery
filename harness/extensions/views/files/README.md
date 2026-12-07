# Files

The ADE's file tree beside any session whose folder is in a git repository, a plain shell too (`tree`, `pane.left`) and the File tab (`file`) where a file is edited, shown
as its changes, or, for an image on the desktop, shown as the picture. How to use it:
[docs-site/use/ade-extensions.md](../../../../docs-site/use/ade-extensions.md#what-each-one-shows).

| File | What it holds |
| --- | --- |
| `views/tree.tsx` | The tree: rows, git colours, the row menu; on the desktop the filter row and drag to move. |
| `views/file.tsx` | The File tab: tabs, Editor, Changes, find, go to a line, images, autosave. |
| `views/files.ts` | Listing, reading, saving, git status, the tree's changes (new, rename, move, delete), images. |
| `views/filter.ts` | The filter: git's list of the folder, the subsequence match, the filtered tree. |
| `views/autosave.ts` | `[extensions.files] autosave`: when a tab saves by itself and which tabs never do. |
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

As the old ADE did, a comment goes into Review's queue for the session running in the file's folder:
`run("review.comment", [session, path, "line 12" | "lines 12-14", text])` (`[requires] ui = ["run:review.comment"]`).

- Source, on the desktop: the pointer over the narrow column beside the line numbers shows + on its line. Press,
  drag over lines (they tint as it goes), release: the comment dialog for those lines.
- Preview: select text in a block; Comment shows at the selection's end. Press it: the dialog for the block's lines,
  the selection quoted (one line, at most 160 characters, sent as a `> ` line before the note).
- Keys: alt+m comments on the caret's line or the selected lines, or on the preview's selection while it shows.
- The dialog: "Comment on <file> · <lines>", the quote, the note; enter or Add adds ("Added to Review"), esc or
  Cancel drops it. With no session in the folder nothing opens: a notice says to start one.
- After: a commented line keeps a bar in the Editor's gutter, a commented block a mark in the preview's margin (its
  notes on hover), while the view runs.

## Settings

`[extensions.files] autosave = "off" | "focus" | "delay"` in `config.toml`, declared under `[settings]` in
`orrery.toml`. Off by default.

## Tests

- `pnpm exec vitest run test` (logic: the match, the move rules, autosave timing, images; `test/review.test.ts`: a
  drag's lines either way, the line under the pointer, a selection's lines, the quote, the gutter mark's range).
- `cargo test -p orrery-desktop --test files_changes` (the views headless on the desktop: the filter narrows, a
  drag moves, an image shows, autosave writes once).
- `cargo test -p orrery-desktop --test file_comments` (commenting headless: the + on hover, a drag's dialog and what
  Add sends, alt+m, esc, enter, a preview selection quoted, the marks). The harness has no mouse move at a point, no
  mouse drag and no text selection: those events are dispatched to the views as the window's backend sends them.

## Limits

- A file tab restored after a restart takes the folder of the running session that holds the file (the deepest one);
  when that session is not running, the tab has no folder: its crumb is the absolute path and the preview has no Comment.

- The filter's list is git's (`ls-files --cached --others --exclude-standard`): outside a repository it searches
  the folders opened so far; a list over the node's 4 MiB output is cut, and the filter says so. Desktop only.
- A drop never writes over an entry (the node refuses it): a taken name is refused, not asked about. A drag stays
  inside the tree's own window.
- Images: up to 5 MiB, png, jpg, jpeg, gif, webp, svg; desktop only. Sized in points, so a screen scaled over 100%
  draws a small image at its pixel count in points.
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
