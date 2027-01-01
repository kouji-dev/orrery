---
title: Orrery Desktop's extensions
section: Use
order: 6.8
---

# Orrery Desktop's extensions

What you see beside a session in [Orrery Desktop](desktop.md) comes from extensions. A **view** shows something (the
files, the changes, the pull requests). A **launcher** starts an agent (Claude Code, Codex). Each asks only for what
it uses, and each can be left out. These are the ones Orrery ships.

## The launchers

Claude Code, Codex, GitHub Copilot, Cursor, Pi, Gemini and Orrery's own agent. They come with the app, so an agent
starts before anything is installed. [Launchers](../extend/launchers.md) says what each one does, and how to write one.

## The views

| Extension | Where | What you get | Asks for |
|---|---|---|---|
| `files` | Left of the session, and a tab | The session's folder as a tree with each file's git status; new, rename, delete, move, copy a path, show in the file manager; files opened in tabs, edited and saved, with find, go to a line, a file's changes, blame, its history, local history and a Markdown preview | read and write the session's folders, run `git` |
| `tables` | In the Files pane, in the place of a file's text | A `.csv` or `.tsv` file as rows and columns, each row with its line in the file; **Text** is one press away ([Table and Text](desktop.md#table-and-text)) | read the session's folders |
| `changes` | A dialog, from the pane's button | Every file changed since the last commit, with its diff; open, rename, delete or discard one | read and write the session's folders, run `git` and `gh` |
| `review` | A tab | The agent's diff, with a comment on any line for the agent to answer | run `git` |
| `lsp` (its Editor) | A tab | A file of the agent's folder edited and saved, with your language server's diagnostics, hover, go to definition, references, the file's outline and the project's symbols | read and write the agent's folders, run language servers |
| `git-graph` | A tab | The history of every branch as a graph, with each branch and what it tracks; a commit's details, files and diffs, two commits compared, a filter, and a commit menu (copy, branch, checkout, cherry-pick, revert, reset) | run `git` |
| `pull-requests` | A tab | The repository's pull requests, filtered, with their checks, review and reviewers; one opened, checked out or created | run `gh` and `git` |
| `search` | A tab | A text in every file of the folder, or only the files a glob names, with the line of each match; replaced on a line, in a file or everywhere | run `rg`, else `git`; read the agent's folders; write through Files (`run files.write`) |
| `worktrees` | A tab | The repository's worktrees; a new one for a new branch from a base, lock, prune, and New agent opened in one | run `git` |
| `performance` | The bottom strip, and a dialog | The CPU and memory Orrery uses, its process count and a frame's time; pressed, every process in a table | read the list of Orrery's processes |
| `backlog` | A tab | The folder's tickets, to do, doing and done, with tags, and an agent started on one ([Backlog](backlog.md)) | read and write the folder's `.orrery/backlog.json` |
| `browser` | A pane, and a folder of its own | A web page or a file of this computer, beside a session ([A web page beside a session](desktop.md#a-web-page-beside-a-session)) or alone in [a folder](desktop.md#a-folder-an-extension-fills); [comments on its parts](desktop.md#comment-on-a-page) for your agent | web pages, files and your browser |

Performance comes with the app. The others install from **Extensions**, one by one, or with
`orrery install <id>`. Each is released on its own, so a view updates when its own version moves, not with Orrery's.

From a checkout of Orrery, install one with its folder, or link it while you change it:

```bash
orrery install harness/extensions/views/files
orrery ext dev harness/extensions/views/review     # reloads when you save
```

While one installs, its row says the step it is on (downloading, verifying, installing) and the progress dialog
shows a thin bar with the steps listed, then ✓ installed or the reason it failed. Welcome's list does the same. Several
at once: see [Add-ons](desktop.md#add-ons).

Limits:

- `performance` comes with Orrery, never from the list.
- A view's version is its own: the list may hold a view older than the Orrery you run, and one built for a newer
  Orrery may ask for what yours does not have.
- The bar moves by step, not by byte: a large download sits on its first third until it is whole, with the
  seconds counting after 3 s. An install from a folder has no download step.
- Installing needs the network and GitHub (60 unauthenticated requests an hour; `gh auth login` raises it).

A tab view opens from its button on the pane's header, or from Commands (`ctrl+space :`). To move a view, see
[Arranging the panes](desktop.md#arranging-the-panes). A view works on the session you looked at last.

## Keys

A view's keys work while its block has the focus; every other key stays the agent's. Where a question is asked,
`y` (or `enter`) says yes and `n` or `esc` says no.

| Extension | Keys |
|---|---|
| `files` (tree) | `↑` `↓` move, `→` `←` open and close a folder, `enter` opens a file in the File tab, `r` reads every open folder and git's status again. On the selected row: `n` a new file, `shift+n` a new folder (in the selected folder, or beside the selected file), `f2` renames, `delete` deletes (asks first), `y` copies its path, `o` shows it in the file manager, `c` closes every folder. Typing a name: `enter` saves it, `esc` cancels. A right click opens the same as a menu. |
| `files` (File tab) | **Tabs:** `ctrl+w` closes the shown file, `ctrl+alt+w` every other (a file with unsaved edits asks first: **Discard** or **Cancel**; to keep the edits, cancel and press `ctrl+s`), `ctrl+pagedown` `ctrl+pageup` the next and the previous tab, `alt+←` `alt+→` back and forward through what was shown, `ctrl+e` the recent files. **The file:** type to edit, `ctrl+s` saves, `ctrl+shift+s` saves every tab, `ctrl+r` reads the file again and drops unsaved edits, `ctrl+f` finds (`enter` or `f3` next, `shift+enter` or `shift+f3` previous, `alt+c` same case, `alt+w` whole words, `alt+r` regular expression), `ctrl+g` goes to a line, `esc` closes either row, `f7` and `shift+f7` go to the next and the previous changed line, `f8` switches between the file and its changes; in a file shown by parts, `alt+pgdn` `alt+pgup` the next and the previous part, `alt+home` `alt+end` the first and the last. **Beside it:** `alt+p` a Markdown file's preview (source, preview, both), `alt+b` Blame, `alt+h` History, `alt+l` Local history, each again to close; in a panel `alt+j` `alt+k` pick the next and the previous row. **On its changes:** `f7` and `shift+f7` go from change to change, `↑` `↓` `pgup` `pgdn` scroll. |
| `tables` | `↑` `↓` `←` `→` move the picked cell, `pgup` `pgdn` by a page, `home` `end` to the row's first and last cell, `ctrl+home` `ctrl+end` to the first and last row, `ctrl+c` copies the cell on one line. A press picks a cell; a second press on it picks its row, copied with tabs between the cells. |
| `changes` | `↑` `↓` pick the previous and the next file, `t` tree or flat, `r` reads again, `shift+f10` opens the picked file's menu (`↑` `↓` walk it, `enter` runs the item, `esc` closes it). |
| `review` | `↑` `↓` pick the previous and the next file, `r` reads the diff again, `shift+f10` opens the picked file's menu (`↑` `↓` walk it, `enter` runs the item, `esc` closes it). |
| `lsp` (Editor) | Type a path and `enter` to open it; `ctrl+s` saves; `ctrl+o` opens another; `escape` goes back from the path. `ctrl+k` then `i` the hover at the caret, `f12` (or ctrl and a click) the definition, `shift+f12` the references, `ctrl+shift+o` the file's outline, `ctrl+t` the project's symbols; in a list a click goes; `esc` closes the hover, then the list. |
| `git-graph` | `r` reads again, `↑` `↓` (or a press) pick a commit and show its details and files; a press on a file shows its diff; `ctrl` and a press on a second commit compares the two; a right click, or `shift+f10` on the picked commit, opens the commit's menu (`↑` `↓` walk it, `enter` runs the item, `esc` closes it); `esc` clears the comparison, then closes the details. |
| `pull-requests` | `↑` `↓` move, `enter` opens one, `escape` back to the list, `r` reads again, `f` filters (all, mine, review requested), `c` a new pull request. In one opened: `o` opens it on GitHub, `k` checks it out (asks where). |
| `search` | Type and `enter`; `↑` `↓` move through the matches, `enter` opens the match's file at its line, `r` searches again, `esc` stops a search that runs. |
| `worktrees` | `↑` `↓` move, `enter` goes to the agent that works in the selected worktree, `a` starts one there, `n` makes a worktree for a new branch, `l` locks or unlocks the selected one, `p` prunes the ones whose folder is gone (asks), `r` reads again. |
| `performance` | A press on the figures opens the dialog. There: a press on a group folds or unfolds it, a press on a column's header sorts by it, `r` reads again, `esc` closes. |
| `backlog` | `←` `→` the state shown, `↑` `↓` move, `enter` opens the ticket's page and `esc` returns, `a` adds, `e` edits, `[` `]` move it back or on, `d` deletes (asks), `s` starts an agent on it, `o` opens New session for it, `c` copies it, `r` reads again. |

## What each one shows

- **Files** reads one folder at a time, as you open it, and leaves `.git` out. Files the agent writes appear by
  themselves.
  - **Git colours:** modified and renamed names are blue, added green, untracked and deleted grey (deleted struck
    through), in conflict amber; what git ignores is dimmed. A changed file ends with its `+`/`−` line counts and
    its letter (`M`, `A`, `?`, `D`, `U`, `R`). Every folder above a change takes the strongest state of what it
    holds (conflict, then modified, added, deleted, renamed, untracked) and the number of changed files inside, folded
    or not.
  - **While it reads** a folder shows `Loading…` and grey bars. One that could not be read says why, with **Try
    again**; an empty one says `Empty folder`.
  - **A press:** one press on a changed file opens Changes on it (on any other file it only selects); a double press
    on any file opens it in a tab of its own; a press on a folder folds or unfolds it. `enter` opens the selected
    file, `space` opens its changes.
  - **The menu** (a right press): Open, Open changes, New file, New folder, Rename, Delete, Copy path, Show in file
    manager, Refresh, Collapse all.
    keys back to the tree. It keeps the files whose path holds the typed letters in order (`rdme` finds
    `docs/readme.md`), with their folders opened and the letters marked, from the whole folder, opened or not, as
    git lists it (what `.gitignore` names is left out). At most 500 show, then "N more: type more to narrow". Nothing
    matches: "No file matches" and **Clear filter**.
  - **Drag to move:** drag a file or a folder onto a folder: it moves there. A file's row means its
    folder; below the rows, the agent's folder itself. The folder aimed at is outlined, a closed one opens after
    600 ms under the pointer, and `esc` cancels. A note says what moved where, with **Undo** for 10 seconds.
  - **Images:** a png, jpg, jpeg, gif, webp or svg opens in its tab as the picture, fitted to the tab and
    never drawn larger than its own size, with its pixel size and file size in the header. No editor. On a png or a
    jpg you can [comment on a spot](#comment-on-a-picture).
  - **Autosave:** `[extensions.files] autosave` in `config.toml`: `"off"` (the default; only `ctrl+s`), `"focus"`
    (when the text or its tab loses the focus) or `"delay"` (a second after the last edit). It says nothing when
    it works, and says why when a save fails, as `ctrl+s` does.
  - **A large file** (a JSON export, a log) opens read only from 2 MB. Up to 20 MB it is shown whole; the tab says how
    much is read (`Reading data.json: 8 of 18 MB…`), and showing another tab stops it. Over 20 MB it is shown by parts of
    4 MB, with a row above the text: `Part 3 of 54 · 8 to 12 MB of 213 MB`, then **First**, **Previous**, **Next** and **Last**
    (`alt+home`, `alt+pgup`, `alt+pgdn`, `alt+end`). When it changes on disk the tab says so, and **Read again** (`ctrl+r`)
    shows it as it is now.
  - **A file that cannot be shown** (binary) says so in its tab, with **Show in file manager**.
  - **Making, renaming, deleting.** A new file or folder goes in the selected folder, or beside the selected file;
    a name row opens under the header, and says why a name cannot be (empty, a `/`, `< > : " | ? *`, or already
    there). A new file opens in its tab. A delete asks first and names what goes: a folder goes with all it holds.
  - **The File tab** holds every file you open, a tab each, `●` on one with unsaved edits. Above the text: the
    folder down to the file (`shop › src › a.ts`) and the caret's place (`Ln 12, Col 4`).
    `· modified` shows until `ctrl+s` saves it, with the line endings and the final newline it was read with;
    `ctrl+shift+s` saves every tab and says how many saved. A change on disk is read again by itself while nothing
    is edited; with edits it is never read over them: a notice says the file changed, and **Keep mine** (`ctrl+s`)
    saves over it or **Use the disk's** (`ctrl+r`) reloads it. Keep mine puts the disk's version in Local history first.
    Every save (`ctrl+s`, `ctrl+shift+s`, autosave, an agent's `files.save`) reads the file before it writes: one that
    changed or was deleted since is left as it is and asks. `ctrl+shift+s` saves the others and names the ones that ask,
    shown or not. Switching dark and light, or a new version of Files, keeps what you typed in every tab, unsaved.
    `ctrl+e` lists the last 20 files shown, the last one
    first. Two open files with one name show their folder too (`index.ts · src`).
  - **Find** (`ctrl+f`) opens a row under the tab's header: every match is tinted as you type and the row counts
    them (`4 matches`), `enter` goes to the next and the row says which one you are on (`2 of 4`, that match in
    another tint), `no results` when there is none. **Aa**, **word** and **.\*** (same case, whole words, a regular
    expression) are clicked, or `alt+c`, `alt+w`, `alt+r`; a regular expression that does not parse says why.
  - **Go to a line** (`ctrl+g`): type its number and `enter`; the caret goes there and the row closes. A number
    past the end says how many lines the file has.
  - **JSON keys and values differ.** In a `.json`, `.jsonc` or `.json5` file a key is one colour, a text value
    another, and a number, `true`, `false` or `null` a third.
  - **A file's changes.** A file that differs from the last commit opens on **Changes**, not on the file: the old
    and the new line number beside each row, removed rows red with `−`, added rows green with `+`, and the
    unchanged lines between two changes folded into one `⋯` row (a click shows them). The header counts them
    (`2 changes · +3 -2 · change 1 of 2`); `f7` goes to the next change and `shift+f7` to the previous, around the
    ends. `f8`, or a click on **File** in the header, shows the file to edit; `f8` again comes back. A file git
    says is deleted shows its changes only, every row removed.
  - **Markdown preview** (`alt+p`, or **Source · Preview · Both** in the header): the file drawn as
    Markdown beside the text, or alone. It follows your typing. An image beside the file (`![logo](./img/logo.png)`,
    a path relative to the file, an absolute path or a `file:` URL) is shown at its own size, never wider than the
    column; one that cannot be shown is its alt text.
  - **Outline** (in Preview and Both): a column of ticks at the left centre of the preview, one per
    heading, shorter and set in for a sub-heading, the brightest the one you are reading. Point at it and it
    opens into the list of headings, sub-headings indented under theirs; press one and the preview scrolls to
    it. It closes when the pointer leaves, or on `esc`.
    The preview is a reading column 760 points wide, centred;
    headings in their sizes (h5 and h6 in capitals); inline code in the accent on a chip; code blocks in a card
    with their language above and syntax colours; quotes with an accent bar; tables in a bordered box; task lists
    with their boxes; front matter as a small `yaml` card. The wheel and the scroll bar move it, and it keeps its
    place through **Source** and back, and through a save. Shown alone, `pgup` `pgdn` `space` `home` `end` `↑` `↓`
    scroll it too. A web link opens in the browser. The middle mouse button autoscrolls, as in a browser: hold it
    and move, or click it and move; the page goes the way the pointer is from where you started, faster the
    farther, and a wide table or code block you started on goes sideways too. A small round mark shows where you
    started. Releasing a hold, any press, `esc` or the pointer leaving the preview stops it.
  - **Comment on a file.** The app's box opens where you press; what you write is kept as a comment of the session
    in the file's folder ([Comments for the agent](#comments-for-the-agent)).
    - In the preview: select text in a block; **Comment** shows at the end of the selection. Press it.
    - In the source: point beside the line numbers and a **+** shows on that line. Press it, drag
      over more lines if you want (they tint as you go), release.
    - From the keyboard: `alt+m` comments on the caret's line or the selected lines, or on the preview's
      selection while it shows.
    - A line with an open comment has a bar in its writer's colour. Point at it and the comment's circle shows in the
      **+**'s place; press the circle to read the words beside the line, then **Reply** or **Resolve…**. In the preview
      the circle is in the block's margin.
  - **Blame** (`alt+b`, or the **Blame** chip): a panel of line ranges, each with who last changed them and when
    (`12–19  Ana  3d · 4f2a9c1`). Picking one puts the caret on its first line and says the commit's message. Lines
    not committed yet are dimmed.
  - **History** (`alt+h`): the commits that changed the file, newest first, through its renames. A commit picked
    shows as its changes against the text in the tab, or as the file then (**Changes · File**).
  - **Local history** (`alt+l`): a copy of the file kept at each save, in the agent's folder under
    `.orrery/history/`, listed by date and size. Picked, it shows as History does.
  - **Restore this version** (History and Local history) asks first, then keeps the file on disk in local history, and
    your unsaved edits when there are some, and writes the version over the file: nothing is lost by a restore. When a
    copy cannot be made, nothing is written. What you type while it runs stays, and the tab asks which to keep.
- **Changes** shows every file changed since the last commit, and its diff. It only shows them: stage, commit,
  pull, push and conflicts are done by the agent, or in a terminal.
  - **The list** is a tree of folders or a flat list (**Tree / Flat**, or `t`), with the file count and `+a −b` over
    it. A name takes its state's colour (M blue, A or a new file green, D struck through, U the conflict colour) and
    ends with its `+added −removed` and its letter. A rename reads `old → new`. A file both staged and unstaged is one
    row.
  - **The diff** of the picked file shows beside the list, **Unified** or **Side by side** (remembered in
    `[extensions.changes] diff`). **Open in a tab** opens the file in Files. Drag the border between the list and the
    diff to size the list; the width is kept across restarts.
  - **Comment on a change:** press the **+** beside a line, or its number; for several lines, drag over their
    numbers, then press the **+**. The comment shows
    between the lines, and its circle, with the count, on the file's row
    ([Comments for the agent](#comments-for-the-agent)).
  - **The menu** (a right click, or `shift+f10` on the picked file): **Open diff**, **Open file**, **Rename…**, **Open
    in default app**, **Show in file manager**, **Discard changes**, **Delete**. The last two ask first.
    **Delete** sends the file to this computer's Recycle Bin or Trash, as Files does. A deleted file has only Open diff
    and Discard changes. The two that leave the app are refused for a session on another machine.
  - **Discard changes** puts the file back as the last commit has it, staged edits included, a renamed one under its
    old name. The file as it was goes to the Recycle Bin or Trash first; a new file only goes there. Where the trash
    cannot take it (a session on another machine, a drive with no trash, a file too large for it or held open),
    nothing changes and the question comes again, to do it for good. The same for Delete.
  - **It reads again by itself** when the folder changes; **Refresh** (`r`) reads by hand.
  - **An agent** can do more through the app's actions: stage, commit, push, pull, branches and stashes
    ([What agents can do in the app](../automate/agents-in-the-app.md)).
- **Review** compares the agent's folder with its last commit (`git diff HEAD`): staged and unstaged together.
  A file git does not track yet is reviewed as a new file, against empty (`git diff --no-index`, which writes
  nothing to the index): every line is added and takes a comment like any other. It is listed after
  the changed files with a **new** mark. A session in a subfolder sees the whole repository's changes, new files
  included, named from its top. Press the **+** beside a line, or its number, to comment; for several
  lines, drag over their numbers, then press the **+**. The comment shows between the lines, and the file's row counts its open ones
  ([Comments for the agent](#comments-for-the-agent)). Review writes no file.
  The file list is read from git's counts alone, and a file's diff when the file is shown
  ("Reading the file's diff…"), kept until `r`, ↻ or another folder. A read that fails says so with **Try again**.
  **Unified** or **Side by side** is remembered in `[extensions.review] diff` (`unified` or `split`), as Changes
  keeps its own.
  The header names the session and its folder (`fix-login · C:/p/shop`). The diff reads again by itself when a file
  of the folder changes, about a second after the last change, while the tab is shown (the file shown stays on screen
  while its diff is read again). A file row's menu (a right click, or `shift+f10`) has **Show diff**, **Open file**
  (in Files) and **Copy path**. An agent reads the changes with `review.list` and comments with
  `orrery.thread.add` ([What agents can do in the app](../automate/agents-in-the-app.md)).
  Limits: only the rows in view are drawn, so a row that scrolls out loses hover and focus (the list scrolls
  to the shown file when it changes other than by a press); a huge diff is read and drawn whole; a file with a comment is read
  a second time, every line of it, to find where the comment stands. Only the first 20 new files are reviewed (one
  git call each); the rest are named under the list, so add them (`git add -N`) or review in smaller steps. A new
  file's `+` count is not shown in the list (git's counts skip untracked files), and a new binary file says so only
  once it is shown. Changes and Review keep their layout apart (one key each): switching one leaves the other.
  The live read watches the session's folder: a change under `node_modules`, `target` or git's own data (other than
  the index, HEAD and refs) wakes nothing, but another ignored folder (a build's output) wakes a read at most once a
  second; a commit in a linked worktree, whose git data is outside its folder, is seen at the next change or `r`.
  Hidden, it reads nothing and catches up when shown. Updating to it asks again for its new `read` permission (the
  folder watched); refused, the diff still reads on `r`.
- **Editor** shows `● modified` while an edit is unsaved; the language server's part is under
  [Editor and language servers](#editor-and-language-servers). Before writing, it reads the file again: if it changed on
  disk since you opened it (the agent edited it too), nothing is written and it asks; `ctrl+s` again overwrites,
  `ctrl+o` reopens it. A save keeps the line endings and the final newline the file was read with. `ctrl+o` with an unsaved edit asks first too, and so does quitting the app. Switching dark and
  light, or a new version of the extension, keeps the edit. A file that changes on disk while you have
  no edit reads again by itself.
- **Git graph** marks the checked-out branch and shows what each branch tracks: `→ origin/main (ahead 1)`, or
  `(gone)` for an upstream that was deleted. Each lane has a colour, and each commit's branches and tags are badges.
  - **A commit picked** shows its message, author, date, full hash (with a copy button) and its parents (a press
    picks one), the files it changed with their letter and `+added −removed`, and, for a file pressed, its diff
    (**Unified** or **Side by side**, remembered in `[extensions.git-graph] diff`, `unified` or `split`). A merge shows
    what it brought in against its first parent.
  - **Compare:** `ctrl` and a press on a second commit (or **Compare with …** in its menu) shows the files changed
    from the older of the two to the newer, and their diffs; the header says `Compare abc1234 → def5678`. `esc` or
    **Clear comparison** goes back to the one commit.
  - **The commit menu** (a right click, or `shift+f10` on the picked commit): Copy hash, Copy message, Compare with the selected commit, Create branch
    here… (a name git refuses or one taken is said before anything runs), Checkout (detached HEAD)…, Cherry-pick…,
    Revert…, Reset to here…. Every command that writes asks first. Reset offers Soft, Mixed and Hard and names what
    each loses; Hard over uncommitted changes asks a second time, with the count. A failed command shows git's own
    message and what to do (a conflict: resolve or abort it in a terminal).
  - **Filter:** the field at the top keeps the commits whose subject or author holds the text, or whose hash starts
    with it.
- **Pull requests** sums the checks up in a word and a glyph: `✗ 1 failing`, `● 2 running`, `✓ 5 passed`, and
  names who is asked to review. An opened one shows its branches (`fix/login → main`), its size, each check
  (`✓ pass test`, `✗ fail lint`) and its description.
  - **Filter** (`f`): all, the ones you opened, or the ones asking for your review.
  - **New pull request** (`c`) drafts one from the agent's branch: the base (the repository's default, or another
    picked), how many commits it is ahead, a title and a description from those commits (one commit: its subject
    and body; more: the branch's name and their subjects), and **Create as a draft**. A branch not on GitHub yet is
    pushed first, after a yes. It refuses with the fix: `gh` missing or signed out, no branch checked out, a branch
    with no commit the base lacks, an empty title, a pull request that already exists.
  - **Check out** (`k`) asks how. **Check out in a new worktree** (the default) makes a worktree beside the main
    checkout, named as Worktrees names one (`shop` and `fix/login` make `shop-fix-login`), checks the pull request
    out there with `gh` and opens New session in it: the session's own folder does not change. **Check out here**
    switches the session's folder; while an agent runs there it asks once more, naming it, and it refuses while the
    folder has changes not committed. **Open on GitHub** (`o`) opens your browser.
- **Search** ignores case and matches the text as typed, unless you turn on same case, whole words or a regular
  expression; in tracked and untracked files, not the ignored ones. **Include** and **Exclude** take globs
  separated by commas (`*.ts, src/**`); a glob without `/` matches a name at any depth. The header says which tool
  ran. A match opens in the Files File tab, at its line. **Replace** puts the replacement in for every hit on the
  line (in a regular expression, `$1` is its first group); the file is read again and written whole, with its own
  line endings. The Files extension writes it, as it writes a save: the file as it was goes to **Local history** first
  (open the file in Files, `alt+l`). Replace all asks first: `Replace 12 matches in 3 files with "x"?` A file that
  changed since the search is left alone; the others are written, and Search says how many it left, which ones and why. An agent searches too:
  `orrery command run search.find` (a query and the same options; it answers each matching line) and
  `search.open` (a path and a line: the file in the Files File tab), on the folder of the session that runs it.
- **Worktrees** marks the main worktree `main`, a locked one `locked`, and one whose folder is gone `✗ folder
  gone`. A new worktree goes beside the main one, named after both: `shop` and `fix/login` make `shop-fix-login`,
  from the base you pick (or the agent's current commit). The branch name is checked before git runs. Each row also
  shows how far it is ahead of and behind its upstream and its changed files, and has
  **Delete** (asks first; the branch stays). The list reads again by itself when
  a branch, HEAD or a worktree changes, while the tab is shown. An agent lists the worktrees and opens New agent in
  one with `worktrees.list` and `worktrees.open`; it cannot make, delete, lock or prune one.
- **Performance** adds its figures to the bottom strip: `cpu 4%  memory 1.3 GB  6 processes  frame 6 ms`, read again every 2 seconds. It counts the app, every agent on this computer with the processes it
  started, and the extensions' processes. **details** (or a press on the figures) opens a dialog: the totals, then
  every process under the one that started it, with its kind, PID, CPU and memory, then the agents on other machines
  (`on <machine>`).

Every state is a word or a shape as well as a colour, so all of it reads without colour.

## When something is missing

Each view says what went wrong and what to do, in its own block:

- **Not allowed**: the app's refusal as it is, naming the `[requires]` entry and the consent to accept again.
- **No session open**: said, and nothing else.
- **Not a git repository**, **no commit yet**: said, with the command that fixes it.
- **`gh` missing or signed out** (Pull requests): the install page, then `gh auth login`.
- **`rg` missing** (Search): it uses `git grep` instead; outside a git repository it says to install ripgrep.
- **A command this Orrery does not have** (a new folder, a rename, a delete, a reveal in Files): "This Orrery cannot
  … yet. Update Orrery, or do it in the agent's terminal."
- **The machine dropped**: "Check that the machine is connected, then press r."

## Comments for the agent

A comment is written where you read: on a line in Files, Changes or Review, or on a ticket in Backlog. All of them are
comments of the session, in one list in the app, from which you send them to its agent
([The app](desktop.md)). The views draw the circles; the app keeps the words.

- **Write one:** press the **+**, the selection's **Comment**, or a ticket's **Comment** button. The box opens there.
- **Read and answer:** the circle opens the comment's words, or its card. **Reply** and **Resolve…** are in the card.
- **It follows its line.** The comment keeps the text it was written on: when lines are added above, it moves with its
  text and says "moved from line 40"; when the text itself changed, it says "changed since".
- **On a ticket,** open the ticket and press the comment button. The title is the comment's place and the notes are
  quoted. Its circle is on the ticket's row until the comment is resolved.

### Comment on a picture

Show your agent the place instead of describing it.

1. Open a png or a jpg in Files and press **Comment** in its header, or `alt+m`. After you paste a screenshot into a session,
   **Comment on it** at the bottom of the window does both.
2. Press a place on the picture. A ring stands there and the box opens: write, then `ctrl+enter`.
3. The comment's number stays on the spot. Press the next place, and so on. **Done**, `esc` or `alt+m` ends it.
4. Send the comments from **Comments**, as any other. The message gives each number, its place in percent, and the path of a
   copy of the picture with the numbers drawn on it.

Press a number to read its words. In **Comments** the row says `shots/login.png · number 2`, and a press opens the picture you
commented on, also when the file has changed since.

**Limits:**

- **png and jpg only,** up to 5 MB and 40 million pixels. For any other picture **Comment** is off and says why.
- **A point only:** no box, no arrow, no comment on the whole picture. It needs a pointer.
- **No zoom:** widen the pane to see a large picture larger.
- **20 pictures a session, 5 in one message.** At the 21st, resolve some comments, then press **Clear resolved**. The
  comments on a sixth picture stay **to send**: send again.
- **When the file changes,** its numbers are not drawn on the new picture. *2 comments cannot be found here now* opens the list,
  which still opens the earlier picture.
- **Pictures of this computer only.** Your agent must be able to read the path: one in a container or in WSL does not
  see it, and has the percents.
- **The picture can be missing from the message,** when the disk is full or the copy is gone. The words and the percents go, and the
  message says `No picture goes with picture A` and why.
- **Orrery keeps a copy of each picture you comment on,** on this computer, until its comments are cleared. The path in an older
  message is gone then.
- **A photo that a phone stored on its side** is turned upright, so its numbered copy is not the same file.
- **An Orrery from before this** does not show the comments of a session that has one on a picture. It leaves them as they are.

### Limits

- **The comments are of a session on this computer,** not in the repository: nobody else sees them, and deleting the
  session deletes them (Undo brings both back).
- **A comment never closes because the code changed.** You resolve it.
- **A comment whose text stands nowhere now, or in two places,** has no circle. Files, Changes and Review say
  "2 comments cannot be found here now" over the file: press it for the session's list, which still has them. A renamed file loses its circles until it has its old name back.
- **In Files** the circle shows only on the line under the pointer, on the comment's last line; other lines have the bar.
  The words float beside the line and do not follow a scroll. Resolved comments are in the app's list only.
- **In Changes and Review** a comment shows only while its line is on screen: lines far from a change are folded. A
  resolved comment is folded to its `✓`.
- **Pressing a ticket's comment in the app's list does not open the ticket** yet: it opens the comment's card. A
  comment on a web page opens the page ([Comment on a page](desktop.md#comment-on-a-page)).
- **An agent adds comments** in its own session's list, with the tag `agent`, and answers there and in a comment you sent
  it from another session ([Comments](desktop.md#comments)); it cannot send or resolve one.
- **An Orrery Desktop from before comments** has none of this: there Review keeps its own queue, sent from its
  **Feedback** button, and Files adds to it. Update the app: comments still queued in Review move into the session's list.

## Editor and language servers

The `lsp` extension's Editor edits a file of the agent's folder (`ctrl+o`, a path inside the folder or an absolute
one) and asks a language server about it. Installing it also gives Orrery's own agent the same as tools.

Install the server for your language, on the machine the agent runs on, and put it on `PATH`:

| Files | Server | Install |
|---|---|---|
| `.rs` | rust-analyzer | `rustup component add rust-analyzer` |
| `.ts` `.tsx` `.js` `.jsx` | typescript-language-server | `pnpm add -g typescript-language-server typescript` |
| `.py` | pyright | `pnpm add -g pyright` |

Another language, or another server for one of these, is a table in `config.toml`
([`extensions.lsp.servers.<ext>`](../reference/config-keys.md#extensionsid)):

```toml
[extensions.lsp.servers.go]
command = "gopls"        # the program, on PATH or a full path
args = []                # optional
language = "go"          # optional: the server's language id, default the extension
```

What it shows:

- **The status line** in the header names the server, and says `starting…`, `indexing: <what>…` or
  `not started`. While an answer is slow it is asked again each second, so a first start says so.
- **Diagnostics** after each read and save: marked in the text, and one line under it (`2 errors · 1 warning ·
  line 12: expected …`, or `No problems`). They are listed under the text; a click goes to the line.
- **Hover** (`ctrl+k` `i`, or **Hover**): what the server says about the symbol at the caret, in a card.
- **Go to definition** (`f12`, ctrl and a click, or **Definition**): in the same file the caret moves; in another
  file it opens in Files at its line. `No definition found at the caret.` when there is none.
- **References** (`shift+f12`): a list of `path:line`, the folder's part left out; one picked goes there.
- **Outline** (`ctrl+shift+o`): the file's symbols, grouped by kind, with a filter.
- **Symbols** (`ctrl+t`): the project's symbols by name, asked after a pause in your typing.

With no server for the file, the line under the Editor says which key to set; with a server that does not start,
what to install.

### Limits

- **Over 2 MB, nothing is asked:** no diagnostics, hover or outline, and the lines say so.
- **A file needs a known extension:** with none, or one no server is set for, nothing serves it.
- **The server runs on the agent's machine:** a remote agent's files need the server installed on that machine.
- **A server that stops is said once** and started again on the next request; one that hangs answers after 30
  seconds with a timeout.
- **One server per program,** started in the folder of the first file asked about, and kept until the extension's
  process stops. A change of `command` applies to a server not running yet.
- **The server reads the file as saved:** after unsaved edits above the caret, hover, definition and references
  point at the saved lines. Save first.
- **Symbols is the server's own search:** a server that offers none says so. Orrery keeps no index.
- **Another file opens in Files:** with Files not installed, or its tree closed, the Editor says so and opens
  nothing.

## Turning one off

In **Extensions**, each installed extension has a **Loaded** switch. Turning it off writes, in the
Orrery home's `config.toml` (`ORRERY_HOME`, else `~/.orrery`):

```toml
[extensions.git]
enabled = false
```

Turning it on again takes the key out, and the table too when nothing else is left in it. Comments and every other
key stay. Writing the key by hand does the same, and **Refresh** shows it. While the change is written the switch
waits; a refusal is said above the list with its fix. Turning off the only session store or provider that is loaded
asks first.

An extension with a folder has the same switch in that folder's menu, **Turn off Browser**, while it has only one folder.

### Limits

- **Turning off an extension that has folders hides them all** and closes its pages. On again, they are back where they were.
- **`ratatui` cannot be turned off:** it is the terminal client bare `orrery` draws with. Its row keeps a Loaded
  badge. Every other installed extension, Orrery's own included, has the switch.
- **It is Orrery's agent that reads it.** A running Orrery agent drops a turned-off extension's tools within
  seconds; one turned on again loads in Orrery agents started from now on (or after `/extensions reload`). Other
  agents (Claude Code, Codex…) never load Orrery's extensions. The app's own views, panes, surfaces and menu items
  follow the switch at once, in every session; New agent's launchers do not read the key.
- **Only the home's file is written.** A trusted workspace's `.orrery/config.toml` that says `enabled = false` still
  wins: turning one on then says which file to edit. A folder that is not trusted (`orrery trust grant`) turns
  nothing on or off: its file is not read. A managed or organisation layer's key is not looked at; `orrery ext
  list` says which file turns one off.
- **The older list form** (`extensions = ["git"]`) is not rewritten: the switch says to write `[extensions.<id>]`
  tables first.
- **An extension not installed** has no switch; one removed since the list was read is refused with **Refresh** as
  the fix.

## Limits

- **The Extensions screen** opens on the roles Orrery's own agent needs filled (session store, provider,
  client): each card names the installed extension that fills it, or reads missing with the command that
  installs one; pressing a card narrows the list to that kind. The cards show only when the list of extensions
  could be read. The list can be narrowed by kind and by tag (when the list has tags) and sorted (installed
  first, name, recently updated, recently added). **Loaded** is a switch: see [Turning one off](#turning-one-off).
  One that comes with Orrery has no Remove. A linked folder's newer build of the same version reads
  **Update (newer build)**.
- **An extension's text to an agent asks you first.** The app shows which extension, which agent and the text, and types
  nothing until you press Send ([Text an extension sends to an agent](desktop.md#text-an-extension-sends-to-an-agent)).
- **Worktrees opens New agent with the folder filled in**; you still press Start.
- **Browser comes with a pinned folder** from its version 0.2.0, also when you update it. It has only one, so its folder's menu turns the whole of
  Browser off; for the panes without the folder, unpin the folder and close its tab.
- **Comments on a page need Browser 0.3.0.** With an older one the comments you wrote stay in **Comments**, with what
  they say of the part, and no page opens from there.
- **A binary file has no lines to show** in Review.
- **The Editor is part of `lsp`** (one extension per product): installing it also gives Orrery's own agent hover,
  definitions, references and diagnostics as tools, and it is listed in both groups. It edits files that exist; it
  does not make new ones. More in [Editor and language servers](#editor-and-language-servers).
- **The editor's check and its write are two calls**: a change landing between them is overwritten. `ctrl+s` again after
  it asked drops the disk's version: the Editor keeps no local history. A reload starts its undo history again. A file
  with both kinds of line ending is saved with CRLF throughout.
- **File icons**: each file row in Files and Changes leads with its type's icon, 167 of them
  (TypeScript, Rust, Java, Python, Go, `Cargo.toml`, `package.json`, `Dockerfile`, …; drawings from Material Icon
  Theme, MIT). The whole name is matched first, then the longest extension (`a.test.ts` before `.ts`). Limits: by
  name only, never by content, so a script with no extension gets the plain file; no patterns (`Dockerfile.dev` is
  plain); the icon says the type only, git state stays on the name's colour and letter; the set is fixed (no icon
  themes, no setting to turn it off); diff headers, file tabs and the
  other views still show the plain file.
- **Files and the editor show text only**: a file with a NUL in its first 8000 characters is called binary. Over
  2 MB it opens read only.
- **A file over 4 MB takes no comments and has no Changes, Blame, History or Local history** in Files: Changes shows what
  changed in it. Over 20 MB, line numbers, `ctrl+g` and Find are of the part shown, never of the whole file; a line opened from
  Search or by an agent is found in the first part only, and a notice says so. A part ends after a line, so parts are a little
  under 4 MB. To look through the whole file, use Search or the session's terminal.
- **Too many changed lines are not compared in Files** (about 3,000 in a file of 130,000 lines: the comparison would hold
  the view). The file opens on its text; its Changes form says so, with **Open in Changes**, which shows the changed lines
  and 3 around each. A version in History or Local history that differs as much is shown as a file only;
  a line that moved counts as changed there.
- **A file over 4 MB is not read again by itself**: a log that grows says "changed on disk since it was read" until you press
  **Read again**. One that changes while it is being read starts again once. Of the files over 2 MB only the one in front is in
  memory: another is read again when you show its tab, which takes time on a slow link.
- **The machine's Orrery must know parts**: an older one reads up to 4 MB, and the tab says which to update, or to restart
  Orrery's service on this computer (**Commands › Restart service**).
- **A file that is not UTF-8 opens read only** (a Windows code page, Latin-1): its other bytes show as `�`, and a
  line says "Not UTF-8: shown read-only so saving does not damage it". The node refuses any save over such a file,
  from any view: edit it in a program that keeps its encoding. A UTF-8 file that holds a `�` itself stays
  editable.
- **One press waits half a second** before it opens Changes, so a double press never shows the dialog first. A
  system set to a double-click time longer than 500 ms can still see Changes open before its second press.
- **A new folder lists each of its files** in Changes (`git status --untracked-files=all`). A folder that is a
  repository of its own (a nested clone, a worktree) is still one row ending in `/`, with nothing to show; a new
  folder holding thousands of files that no `.gitignore` covers makes the list slow.
- **The `+`/`−` counts are against the last commit** (`git diff --numstat HEAD`): an untracked or binary file, and
  every file of a repository with no commit yet, has none. The ignored list is git's own (`--ignored=matching`): a folder
  that a rule names, or that ignores itself, is one entry, so a large `node_modules` costs nothing to read. A folder
  whose files are ignored one by one (`out/*`, `*.log`) has no mark of its own; its files have theirs.
- **A linked folder is a folder**: a junction or a symlinked directory is listed as the folder
  it points to, opened from the tree; a broken link is listed as a file, and opening it says it cannot be read. The
  watch may not follow a link (Windows does not), so a change inside one shows after `r`. Go to's file list (ripgrep
  or git) does not follow links either: files reached only through one are not in it.
- **The filter searches git's list of the folder**: read when you first type, and again after a change the watch
  sees. A folder that is no git repository (or no `git`) is searched only in the folders opened so far, and the
  sees. A folder that is no git repository (or no `git`) is searched only in the folders opened so far, and the
  filter says so. A list over 4 MiB (hundreds of thousands of paths) is cut, and the filter says so.
- **A drag moves inside the tree only**: not onto an agent's prompt, not out of the window. A drop never writes
  over an entry: a name the folder already holds is refused, with why, rather than asked about. A file open in a
  tab keeps its old path after a move: the tab says it is gone; open it again from the tree. Undo moves it back
  only while nothing has taken the old name.
- **Images over 5 MiB are not shown**: the tab gives their size and "Too large to preview". A remote image comes
  whole over the relay or SSH. On a screen scaled over 100% a small image is drawn at its pixel count in points.
- **Autosave never writes** a file that is not UTF-8, one over 2 MB, an image, or one changed on disk since it was
  read: the tab shows the "changed on disk" notice instead, and you pick. It reads the file once before each write
  to know. Each autosave is a local history copy (the last 30 are kept). The setting is read when the File tab
  starts: reopen it after changing it; Settings · Views does not list it yet, so write it by hand. Closing
  the file or the app within a pending `"delay"` asks about it, as any unsaved file.
- **Files changes only what is inside the agent's folder.** A path outside it is refused before anything runs.
  **Delete** moves the file or folder to this computer's Recycle Bin or Trash (**Move to trash**), where you restore it.
  Where it cannot (an agent on another machine, a network drive with no trash, a file too large for the Recycle
  Bin, an older Orrery), nothing is deleted and the same question says why and offers **Delete permanently**,
  which cannot be undone. The File tab's own undo does not bring a deleted file back. A name holds no `/` or `\`: make one folder at a time.
  **Show in file manager** opens this computer's: it is refused for an agent on another machine.
- **Files reads git's status once per change**: every change the watch sees, and `r`, runs `git status` over the
  whole repository (three `git` runs: where the folder sits in it, the status, the line counts). In a very large repository that
  is a second or more per change, and the marks arrive after the tree. Files never writes git's index.
- **Files marks only what `git status` lists**: ignored files have no mark (they are dimmed), a deleted file is no longer in the tree
  (its folder's count shows it; Changes lists it, and opens what was removed), and a renamed file's old path is not shown. Staged and unstaged are one letter:
  the unstaged change wins (`MD` shows `D`). Outside a git repository, or when `git` is missing or not allowed,
  there are no marks and no error; Changes says why git failed.
- **Files opens in its own File tab, not in the editor.** Another view opens a file there with
  `run("open-file", [path])`: Changes and Search do. It is refused, with the fix, while Files is not installed or
  its tree is closed (`ctrl+space g` shows the views again).
- **A save reads the file, then writes it**: two calls, so a change that lands between them is overwritten. Only the
  shown tab is watched: another tab is read again when it is shown or saved, and asks then if it changed under your
  edits. A file outside the session's folder has no Local history: **Keep mine** drops the disk's version, and the
  notice says so; a restore there drops it too, and is refused while you have unsaved edits. A file that became binary, not UTF-8 or larger than 4 MB on disk is not written over: move it aside,
  then save. Two Files panes on one file hold a text each, and the second save asks. A symlink, a short Windows name
  (`PROGRA~1`) and, on a Mac, another case of the name open as files of their own; two Windows folders whose names
  differ by case only count as one.
- **What a reload keeps is in memory**: unsaved text comes back after dark and light or a new version of Files, not
  after the app crashed. Edits you discard with their pane may stay in the memory of your other File tabs, shown
  nowhere, until they reload. A Files tab that hung or crashed cannot hand its text over, and over about 10 MB of unsaved
  text at once may take too long: a notice then names the files (`Unsaved edits dropped: a.ts`). A reload, a switch of
  tab and a switch to Changes and back start the undo history again (the text is kept), and a reload shows an unsaved
  file as its text, not its preview or its changes. A tab shown again keeps its caret
  and its scroll. A file with both kinds of line ending is saved with CRLF throughout.
- **A file's changes are against the last commit** (`HEAD`), staged or not. A file no commit holds yet, a folder
  that is no git repository, or no `git`: there is nothing to compare, the header has no **Changes** and `f8` says
  so. Changes is read only and shows the text as it is in the tab, saved or not. A commit made elsewhere is seen at
  the next save, change on disk or `ctrl+r`. An edit is its removed rows over its added rows: the words changed
  inside a row are not marked, and the header's count is what says which change you are on. A row longer than
  the tab is cut with `…`. The File tab has no side-by-side form (Changes does), and no hunk is
  reverted from it: edit the file, or discard it whole in Changes.
- **JSON keys take their own colour in the file only**: in Changes and in a Markdown code block a key is
  coloured as any text value. A key whose `:` is on the next line, a key written without quotes (JSON5), and
  the keys of a file over 200 KB keep the value colour. The colours are fixed: no setting changes them.
- **A very long line has no syntax colours** (a generated or minified file): in File over 10,000 characters, in Changes
  over 2,000. The tab's last row says `no syntax colours: a line is too long`. Its changes and its text still
  show. With the colours on, such a file left every file opened after it empty.
- **On the file, `f7` goes by the file as it is saved**: after edits above a change, save first, or it lands a
  few lines off. With no changed line it says so.
- **Find is in the open file only**; replace across files is Search's. It counts 10 000 matches at most
  (`10 000+`). Without colour the matches have no mark: the count and the caret say where you are.
- **Blame is of the file as saved**: unsaved edits are not in it, and the panel says so while there are some. No
  blame over 2 MB. History lists the newest 200 commits; a version over 2 MB, or binary, is named, not shown.
- **Local history keeps the newest 30 copies of a file, 5 MB together** (the three newest always), in the agent's
  folder under `.orrery/history/` (on its machine). That folder holds a `.gitignore` of its own, so git leaves the
  copies out; ones a commit already holds stay in it, and in a folder whose copies are older than this it comes with the
  next file that gets its first copy. A copy is made by a save in the File tab, and of the disk's version that **Keep mine** or a restore replaces, not by the
  agent's writes; a text over 5 MB is not kept. When the copy of your save fails it is said, and the save stands; when
  the copy of the disk's version fails, nothing is written.
- **The Markdown outline is pointer only and reads `#` headings only**: no key opens it, and a title underlined
  with `===` or `---` or written as HTML is not listed. A file with fewer than two headings has none; past 40
  headings only the first two levels are listed. It is not shown in Source. A heading far
  down a long file is reached in a few steps, as the preview lays the text out on the way. While open it covers
  the start of the lines behind it.
- **The Markdown preview shows png, jpg, gif, webp and svg images up to 5 MB**, read on the agent's machine under
  the extension's `read` grant (a file outside the agent's folders is its alt text). A file whose name and bytes
  disagree, a larger one or another type shows its alt text. An svg is drawn as a picture: nothing in it runs. An
  HTML `<img>` shows its alt text. A web image (`https://`) shows only where the app lets views load it; else its
  alt text. Each image is read once while the file is open: close and open the file to see a changed one.
- **A web or mail link (`http`, `https`, `mailto`) opens in the browser or the mail app**, once
  you accepted Files' consent for it. A link to a file of the
  session's folder opens that file in a tab; a `#` link and any other kind go nowhere.
- **A Markdown file opens on its preview**, also when it has changes; **Source** and its changes are one press
  away. A file opened at a line (from Search, a diagnostic) opens on its text.
- **A comment needs a session in the file's folder:** one running there, or a stopped one in the same tab. With none,
  the box does not open and a notice says to start one there.
- **A preview comment is on the whole block's lines**, not the selected words'; the selection stays inside one block.
- **The preview's Comment needs the kit's Markdown to report a selection:** until it does, Comment never shows;
  `alt+m` in the source still works.
- **The `+`** sits in a narrow column of its own beside the line numbers. The wheel over
  that column does not scroll the text, a drag does not scroll past the view's edge, and a release outside the
  column drops the drag.
- **A comment's words are never between the lines in Files:** the editor cannot draw there. They float beside the line.
- **Where a comment stands is looked for at a save and when the pointer comes beside the numbers,** not at each key: until
  then its circle in the preview's margin may be off by the lines you typed above it.
- **A wide table or code block scrolls sideways on its own**, its bar showing whenever it does not fit.
- **The middle-button autoscroll starts at the first move of a hold**, not at the press (the window reports no
  middle press), and a click starts it at its release; moving no more than 12 points counts as a click. Sideways
  moves only the table or code block it started on: started elsewhere, it scrolls up and down only. A press that
  ends it is not passed on (a link is not followed, no text is selected).
- **The preview draws the first 256 KB** of a longer file, and says so; Source has all of it. It reads the whole
  text again on each edit, so a long file in **Both** costs some typing speed.
- **Raw HTML in the Markdown shows as text** (`<b>bold</b>` as written); nothing in it runs.
- **The page keys move the preview only while it shows alone** and no find or line row is open. In **Both** they
  are Source's: use the wheel or the scroll bar on the preview.
- **Tables in the preview have no striped rows.**
- **`tables` only shows**, up to 4 MiB: no sort, no filter, no edit. A cell is on one line and cut at 1,000 letters;
  copied, it has all of them, its line breaks as spaces. Its other limits: [Table and Text](desktop.md#table-and-text). Its details in **Extensions** say
  which files it opens once it is installed: before that, only its description does.
- **Changes draws a file up to 4 MB whole.** Over that, or when too many lines changed to compare the whole file, it
  shows the changed lines and 3 around each, says so over them, and takes no comment there: the file's comments are in
  the app's list. A new file over 4 MB, one of which only the name changed, and a change too large to draw say why and
  have **Open in Files**. A binary file is not drawn. On a machine whose Orrery is older, a file over 4 MB asks you to
  update it there.
- **Changes and Review show no syntax colours** in a file with a line over 2,000 characters, such as JSON on one line.
- **Changes cuts a line over 2,000 characters** to what changed in it, with a little around each change and how much is
  left out: `… 899,982 unchanged characters …`. A new or a removed one shows its start. The file's lines wrap, so the change is
  in sight at any width; line numbers and comments stay on the real lines. **Show whole lines**, over the diff, shows them as
  they are until you pick another file; you then scroll to the change. Copy takes what is drawn, so press it before you copy
  such a line. After nine changes in one line, the rest is one part. Review and Files draw the line whole.
- **Review does not draw a patch over 4 MB,** or one with too many changes, and says why.
- **A comment written in an older Review on a change further down a file may name another line.** Check its line before
  you send it.
- **Changes and Review keep your place in the diff** while files change: the change you read stays at its height when
  lines come or go above it. When the file you read changes itself, the lines you marked or unfolded are lost, and lines
  added inside that change, above your line, still move it. Another file opens at its top.
- **Changes compares with the last commit only:** staged and unstaged edits are not told apart, and a line edited
  twice counts twice. A repository with no commit yet shows every file as new.
- **Delete and Discard in Changes:**
  - Files only: a repository inside the project, a submodule or a folder that took a file's name is refused. Delete it
    in Files.
  - A file is refused when another file, or a link, stands where one of its folders was: move that away first. A Windows
    junction counts as a folder.
  - Only inside the session's folder: a session in a subfolder refuses the files above it.
  - Discard is refused on a conflict (resolve it, or abort the merge, in a terminal) and on a rename whose old name is
    taken. A rename that changes only the case of a name counts as taken on Windows and macOS: use `git mv`.
  - Text you staged and then changed again is not in the file, so not in the trash: the question says it is lost.
  - Git may fail after the file went to the trash (another git holds the repository): the message says where the file
    is, and Discard again puts the committed version back.
  - The trash keeps what you delete: a file with a secret in it, or a large one, is there until you empty it.
  - Restoring from the trash puts the file over the committed version: your system asks first.
- **The Changes list** is 240 points wide at least, the diff keeps 320, and the border moves with the pointer only.
- **Git graph reads the last 200 commits** of every branch, and again when a branch, HEAD or a tag moves (it watches
  the git folder while shown); `r` reads at once. **Load more** under the list reads 200 more each time.
- **The filter looks only in the commits read** (load more to search further back) and in their subjects, not their
  bodies; while it is on, the graph's lines between commits are hidden.
- **A diff is not drawn** for a binary file or one over 4 MB. A rename shows `old → new`. Compare puts the older of
  the two commits (lower in the list) first, whatever order they were picked in.
- **The commit menu's commands run in the agent's folder**, while the agent may be working there: a checkout or a
  reset changes the files under it. Checkout detaches HEAD (no branch moves); create a branch to keep commits made
  there. Cherry-pick and revert stop on a conflict and leave it to you. Reset never touches untracked files. There
  is no rebase, merge, tag or branch delete here. `shift+f10` opens the menu under the header, not beside the
  commit.
- **Pull requests lists 30** of the repository `gh` finds for the folder, per filter. Create's base is a branch of
  `origin`; a fork's `upstream` is not offered. There is no merge, no review and no comment here: open it on
  GitHub (`o`), in the browser of the machine the agent runs on. The list reads again when a
  branch moves.
- **Check out in a new worktree** needs a branch name `gh` can make there: a branch already checked out in another
  worktree is refused by `gh`, and the worktree it made stays (remove it in Worktrees). The folder goes beside the
  main checkout, not where New session's worktrees setting points. New session opens there; starting it is yours.
  "Here" asks again whenever any agent's session is in that folder, the one the view follows included.
- **Search keeps the first 500 matches** and says the rest was cut; a line is cut at 300 characters by ripgrep.
  A regular expression is ripgrep's (or POSIX extended with `git grep`); the hits marked and replaced are found
  again with JavaScript's, so a pattern the two read differently can mark or replace less than it found.
  Replace changes every hit on a matched line, and only lines the search found.
- **Replace needs Files** installed, on and up to date: without it nothing is written, and Search says so before Replace
  all asks. It asks for one more permission than before, to run Files' `files.write`, so its update waits for your yes in
  Extensions; it no longer writes files itself.
- **Replace leaves a file alone** when a line it found is not the same any more, when it changes on disk while it is
  replaced, when it has unsaved edits in Files, is not UTF-8 or is over 2 MB, when no copy could go to Local history, or
  when a line it found is over 300 characters: ripgrep does not show it, so Search cannot tell whether it changed. A
  change elsewhere in the file is kept and does not stop it. Unsaved text in the language servers' Editor is not seen:
  its next save asks. A write in the instant between Files' last read and its own is not seen either.
- **A search belongs to the session its tab was opened on,** also while another one is in front. Opened again from a session
  of another folder or machine, it clears the results and drops a search still running. A Replace that has started goes on
  in the folder it was asked for; Files writes for it, so it stops at the first file while a session on another machine is
  in front, and lists those left.
- **There is no one undo for a Replace all:** restore each file from its Local history, or commit first.
- **`search.find` answers at most 500 lines** and only reads; it runs on the machine of its tab's session, so a
  session on another machine is refused. `search.open` needs Files open, as a press on a match does.
- **Worktrees makes a new branch** from the base picked, beside the main worktree. Delete is git's own
  (`git worktree remove`); git refuses a worktree with changes, or a locked one. Prune forgets only worktrees whose
  folder is gone.
- **A Performance read that fails** (no answer in 30 seconds, or refused) shows its reason in one line, with **Try
  again**; it also tries again by itself every 2 seconds.
- **Performance measures this computer only.** An agent on another machine is named, not measured or counted.
  CPU is 0 on the first read (it is measured between two). A view has no CPU or memory of its own, only a frame's
  time, so a view slow outside drawing does not show. A process that detaches from its agent is not listed. The
  dialog is a snapshot: `r` reads again. The strip reads the process list every 2 seconds, shown or hidden (tens of
  milliseconds each). It cannot end a process: stop an agent from its tab.
- **Performance runs once you accept its question**: it asks to read the list of Orrery's processes, which names every
  command an agent runs, so it does not start before you accept that.
- **Every read is a round trip** to the agent's machine; a tab view reads when its agent's folder changes or on
  `r`, Files and the editor also when a file changes.
