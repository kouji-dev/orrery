---
title: The ADE's own extensions
section: Use
order: 6.55
---

# The ADE's own extensions

The features of the older desktop ADE come back to [the ADE](ade.md) as eight Workspace extensions ("Works with
every agent"): each is a view that runs on the machine of the agent you are looking at, asks only for what it
uses, and can be left out. A ninth, Performance, is new: what Orrery costs on this computer. Projects comes with
Orrery and runs without an install; the others are installed one by one.

| Extension | Where | What you get | Asks for |
|---|---|---|---|
| `files` | Left of the agent, and a tab | The agent's folder as a tree with each file's git status; a file opened in a tab, highlighted, edited and saved | read and write the agent's folders, run `git` |
| `review` | A tab | The agent's diff a hunk at a time, a comment per hunk, sent to the agent | run `git` |
| `lsp` (its Editor) | A tab | A file of the agent's folder edited and saved, with your language server's diagnostics under it | read and write the agent's folders, run language servers |
| `git-graph` | A tab | Local branches, what each tracks, and the history of every branch as a graph | run `git` |
| `pull-requests` | A tab | The repository's open pull requests, their checks and review; one opened with its description | run `gh` |
| `search` | A tab | A text in every file of the folder, with the line of each match | run `rg`, else `git` |
| `worktrees` | A tab | The repository's worktrees; a new one for a new branch, and New agent opened in it | run `git` |
| `projects` | Left of the agent | Your projects and their saved agents; one opened in New agent, filled in | nothing |
| `performance` | A line over the key bar, and a popup | The CPU and memory Orrery uses, its process count and a frame's time; pressed, every process grouped by parent | read the list of Orrery's processes |

From a checkout of Orrery, install one with its folder, or link it while you change it:

```bash
orrery install harness/extensions/views/files
orrery ext dev harness/extensions/views/review     # reloads when you save
```

A view placed as a tab opens from the command list (`ctrl+space :`); move any of them with `[layout]` in
`config-ade.toml` ([The ADE](ade.md#config-adetoml)). A tab view works on the agent you looked at last, else the
first one.

## Keys

A view's keys work while its block has the focus; every other key stays the agent's.

| Extension | Keys |
|---|---|
| `files` | `↑` `↓` move, `→` `←` open and close a folder, `enter` opens a file in the File tab, `r` reads every open folder and git's status again. In the File tab: `f8` switches between the file and its changes. On the file: type to edit, `ctrl+s` saves, `ctrl+r` reads the file again and drops unsaved edits, `ctrl+f` finds (`enter` or `f3` next, `shift+enter` or `shift+f3` previous, `alt+c` same case, `alt+w` whole words, `alt+r` regular expression), `ctrl+g` goes to a line, `esc` closes either row, `f7` and `shift+f7` go to the next and the previous changed line. On its changes: `f7` and `shift+f7` go from change to change, `↑` `↓` `pgup` `pgdn` scroll. |
| `review` | `n` `p` next and previous hunk (across files), `c` comment on this hunk (`enter` keeps it, `escape` drops the edit), `x` removes it, `s` sends every comment to the agent, `r` reads the diff again. |
| `editor` | Type a path and `enter` to open it; `ctrl+s` saves; `ctrl+o` opens another; `escape` goes back from the path. |
| `git-graph` | `r` reads again. |
| `pull-requests` | `↑` `↓` move, `enter` opens one, `escape` back to the list, `r` reads again. |
| `search` | Type and `enter`; `/` types a new search; `↑` `↓` move through the matches; `r` searches again. |
| `worktrees` | `↑` `↓` move, `enter` opens New agent in the selected worktree, `n` makes a worktree for a new branch, `r` reads again. |
| `projects` | The first row is the filter, an input: click it (or press `/`) and type an agent's or a project's name. `↑` `↓` move, also while typing; `enter` opens the selected agent in New agent or folds a project; `escape` clears the filter. |
| `performance` | On the line: a click, or `enter`, opens the popup. In the popup: `↑` `↓` move, `enter` folds or unfolds the group, `r` reads again, `esc` closes. |

## What each one shows

- **Files** reads one folder at a time, as you open it, and leaves `.git` out. A folder shows `▸` closed and `▾`
  open; a folder not read yet holds `…`, an empty one `(empty)`. Files the agent writes appear by themselves.
  A file git sees as changed ends with its letter: `M` modified (amber), `A` added and `?` untracked (green), `D`
  deleted and `U` in conflict (red), `R` renamed (blue). A folder that holds a change, at any depth, ends with an
  amber `●`; everything inside an untracked folder is `?`. Without colour the letters and `●` say the same.
  A file opens in the File tab, which takes the keys at once: type to edit it. `· modified` shows until `ctrl+s`
  saves it, with the line endings and the final newline it was read with. A change on disk is read again by
  itself while nothing is edited; with edits it is never read over them: a notice says the file changed, and
  `ctrl+s` overwrites it or `ctrl+r` reloads it. The tab's keys are on its last row.
  - **Find** (`ctrl+f`) opens a row under the tab's header: every match is tinted as you type and the row counts
    them (`4 matches`), `enter` goes to the next and the row says which one you are on (`2 of 4`, that match in
    another tint), `no results` when there is none. **Aa**, **word** and **.\*** (same case, whole words, a regular
    expression) are clicked, or `alt+c`, `alt+w`, `alt+r`; a regular expression that does not parse says why.
  - **Go to a line** (`ctrl+g`): type its number and `enter`; the caret goes there and the row closes. A number
    past the end says how many lines the file has.
  - **A file's changes.** A file that differs from the last commit opens on **Changes**, not on the file: the old
    and the new line number beside each row, removed rows red with `−`, added rows green with `+`, and the
    unchanged lines between two changes folded into one `⋯` row (a click shows them). The header counts them
    (`2 changes · +3 -2 · change 1 of 2`); `f7` goes to the next change and `shift+f7` to the previous, around the
    ends. `f8`, or a click on **File** in the header, shows the file to edit; `f8` again comes back. A file git
    says is deleted shows its changes only, every row removed.
- **Review** compares the agent's folder with its last commit (`git diff HEAD`): staged and unstaged together.
  Files git does not track yet are listed under the hunk by name. `s` sends one message to the agent's terminal:
  every comment, grouped by file, each with its lines (`lines 12-19`, `deleted line 10`). The comments are kept
  if the send fails, and cleared once it is sent. Review writes no file.
- **Editor** shows `● modified` while an edit is unsaved. Before writing, it reads the file again: if it changed on
  disk since you opened it (the agent edited it too), nothing is written and it asks; `ctrl+s` again overwrites,
  `ctrl+o` reopens it. `ctrl+o` with an unsaved edit asks first too. A file that changes on disk while you have
  no edit reads again by itself.
- **Git graph** marks the checked-out branch `*` and shows `→ origin/main (ahead 1)`, or `(gone)` for an upstream
  that was deleted. The history is git's own graph lines: `*` a commit, `|` `/` `\` the branches between.
- **Pull requests** sums the checks up in a word and a glyph: `✗ 1 failing`, `● 2 running`, `✓ 5 passed`; an
  opened one lists each check (`✓ pass test`, `✗ fail lint`).
- **Search** ignores case and matches the text as typed (not a pattern), in tracked and untracked files, not the
  ignored ones. The header says which tool ran.
- **Worktrees** marks the main worktree `main`, a locked one `locked`, and one whose folder is gone `✗ folder
  gone`. A new worktree goes beside the main one, named after both: `shop` and `fix/login` make `shop-fix-login`.
  The branch name is checked before git runs.
- **Performance** adds one line over the key bar: `◔ Performance  cpu 4%  memory 1.2 GB  6 processes  a frame 6 ms`, read again every 2 seconds. It counts the ADE, every agent on this computer with the processes it
  started, and the extensions' processes. A click on the line opens a popup, centred over the dimmed workspace:
  `orrery --ade` with its views (a frame's time each) and its extensions' processes under it, then each agent
  with its children under it, then the agents on other machines (`on <machine>`). Columns: name, kind, PID, CPU,
  memory, a frame.

Every state is a word or a shape as well as a colour, so all of it reads without colour.

## When something is missing

Each view says what went wrong and what to do, in its own block:

- **Not allowed**: the ADE's refusal as it is, naming the `[requires]` entry and the consent to accept again.
- **No agent open**: "Open an agent to …".
- **Not a git repository**, **no commit yet**: said, with the command that fixes it.
- **`gh` missing or signed out** (Pull requests): the install page, then `gh auth login`.
- **`rg` missing** (Search): it uses `git grep` instead; outside a git repository it says to install ripgrep.
- **The machine dropped**: "Check that the machine is connected, then press r."

## Projects

The `projects` panel lists the `[[projects]]` and `[[agents]]` of `config-ade.toml`: what
[`orrery ade import`](ade.md) brought over from the old ADE, and what you wrote there yourself.

- Each project shows its name and how many agents it has, `▾` open and `▸` folded, with its agents under it. Agents
  with no project, or one naming no `[[projects]]`, come last under **No project**.
- An agent shows its CLI's icon, then its name: `✻` Claude Code, `⬡` Codex, `✦` Gemini CLI, `π` pi, `◉` Orrery,
  each in its brand's colour. A [launcher](../extend/launchers.md) names its own; one that names none shows the
  first letter of its title.
- **The selected row shows what it can do on the row under it.** A click on a row selects it.

  | Action | Key | What it does |
  |---|---|---|
  | **Resume** | `enter` | Opens the agent's tab and goes on with its session. Shown when the agent has one. |
  | **Run** | `n` (`enter` when there is no session) | Opens its tab with a new session in the same folder. |
  | **Remove** | `x` | Asks `Remove it?`; `y` takes the agent out of the list, `n` or `esc` keeps it. |

  The tab opens at once, on this computer, and has the keys. The panel's last row says the selected row's keys
  (`↵ resume · n run · x remove`; `↵` is `enter`).
- **Remove changes the list only**: the entry leaves `config-ade.toml`, and it says so
  (`✓ checkout-fix removed. Its folder and its session are kept.`). The folder, the CLI's own session and a tab
  already open are not touched.
- A project has **Remove** only (`enter` folds it): its agents stay, under **No project**.
- An agent whose folder is gone is dimmed and ends with `folder gone`: it has **Remove** only, and `enter` says
  what to do.
- With nothing saved it says: `No saved agents. Coming from the old ADE? Run: orrery ade import`.
- Without colour, bold and dim carry the same.

### Limits

- **A long list scrolls**: 71 agents are 71 rows plus their projects. `/` and part of a name is the quick way to
  one; while filtering, every match shows, folded or not.
- **A row is one line of the panel's default width** (32 columns): a long name is shortened with `…`, and a
  project's path and an agent's branch are not shown (they are in `config-ade.toml`).
- **Resume and Run open on this computer, in the saved folder.** For another machine or folder, use New agent
  (`ctrl+space t`).
- **An agent that is already open opens again**, in a second tab: the panel does not know which tab is which
  agent.
- **Opening takes a second or two**: the ADE first checks that the agent's CLI is installed, as New agent does.
- **Nothing on a row says it has a session**: Resume is there when it has one. A launcher that cannot resume
  opens it fresh and says so.
- **Remove has no undo.** Write the entry again in `config-ade.toml`, or run `orrery ade import` for an agent the
  old ADE had.
- **The icon is one character**: a terminal draws no picture. Without colour it keeps its shape and loses its
  colour.
- **It shows beside an agent's tab**, as every panel does: right after bringing your agents over, start any agent
  to see it.
- **A missing folder is not repaired**: bring the folder back, or remove the agent from `config-ade.toml`.
- **An agent whose launcher is not installed** is listed with the first letter of the launcher's id; Resume and
  Run say the launcher is missing, and it opens once the launcher is installed.
- **It shows what `config-ade.toml` held when the ADE started**: an edit by hand shows after a restart or the next
  `orrery ade import`.
- **Folds and the filter are not kept**: they start fresh each time the ADE opens.
- **Projects' keys need the panel to have them**: click the panel (or its filter) first. Typing in the filter
  selects the first agent that matches, so a name and `enter` is enough.

## Limits

- **Not in the release list yet.** They install from a checkout's folder; `orrery install files` by id comes with
  a release that ships them.
- **Sending a review asks you first.** The ADE shows which extension, which agent and the text, and types
  nothing until you press Send; "Always for review" holds until you close the ADE. Cancel keeps your comments.
- **Worktrees opens New agent with the folder filled in**; you still press Start.
- **Review shows one hunk at a time**, which fits a 40-column tab; the whole file's diff is not drawn at once. A
  binary file has no lines to show. A comment is on a hunk, not a line. Files not tracked by git are named but not
  diffed: `git add -N <file>` puts them in the diff.
- **A sent review is typed into the agent's terminal** as one message, each comment on one line: a long review is
  one long paste.
- **The Editor is part of `lsp`** (one extension per product): installing it also gives Orrery's own agent hover,
  definitions, references and diagnostics as tools, and it is listed in both groups. Diagnostics show after each
  read and save; with no language server for the file's language, the line under the editor says so and what to
  install. It edits files that exist; it does not make new ones.
- **The editor's check and its write are two calls**: a change landing between them is overwritten.
- **Files and the editor show text only**: a file with a NUL in its first 8000 characters is called binary. A
  large file is read whole, in one call (2 s at most).
- **Files reads git's status once per change**: every change the watch sees, and `r`, runs `git status` over the
  whole repository (two `git` runs: where the folder sits in it, then the status). In a very large repository that
  is a second or more per change, and the marks arrive after the tree. Files never writes git's index.
- **Files marks only what `git status` lists**: ignored files have no mark, a deleted file is no longer in the tree
  (only its folder's `●` shows it; Changes lists it, and opens what was removed), and a renamed file's old path is not shown. Staged and unstaged are one letter:
  the unstaged change wins (`MD` shows `D`). Outside a git repository, or when `git` is missing or not allowed,
  there are no marks and no error; Changes says why git failed.
- **Files opens in its own File tab, not in the editor.** Another view opens a file there with
  `run("open-file", [path])`: the Changes example does, on `enter` or a second click on a file. It is refused,
  with the fix, while Files is not installed or its tree is closed (`ctrl+space g` shows the views again). A
  search match opens nothing yet.
- **The File tab keeps one file and the last writer wins**: `ctrl+s` after the "changed on disk" notice overwrites
  that change; picking another file drops unsaved edits and says so; a reload starts the undo history again, and
  so does a switch to Changes and back (the text is kept). A file with both kinds of line ending is saved with
  CRLF throughout. It edits files that exist; it makes none.
- **A file's changes are against the last commit** (`HEAD`), staged or not. A file no commit holds yet, a folder
  that is no git repository, or no `git`: there is nothing to compare, the header has no **Changes** and `f8` says
  so. Changes is read only and shows the text as it is in the tab, saved or not. A commit made elsewhere is seen at
  the next save, change on disk or `ctrl+r`. An edit is its removed rows over its added rows: the words changed
  inside a row are not marked, and the header's count is what says which change you are on. A row longer than
  the tab is cut with `…`. There is no side-by-side form.
- **A file with a line over 10,000 characters has no syntax colours** (a generated or minified file), in File and
  in Changes: the tab's last row says `no syntax colours: a line is too long`. Its changes and its text still
  show. With the colours on, such a file left every file opened after it empty.
- **On the file, `f7` goes by the file as it is saved**: after edits above a change, save first, or it lands a
  few lines off. With no changed line it says so.
- **Find is in the open file only**, with no replace. It counts 10 000 matches at most (`10 000+`). Without
  colour the matches have no mark: the count and the caret say where you are.
- **Git graph reads the last 200 commits** of every branch, once; `r` reads again. Long subjects wrap at 40
  columns.
- **Pull requests lists 30 open ones** of the repository `gh` finds for the folder, and opens nothing in a browser.
- **Search keeps the first 500 matches** and says the rest was cut; a line is cut at 300 characters by ripgrep.
  No regular expressions, no replace.
- **Worktrees makes a new branch** from the current one, beside the main worktree; it does not remove a worktree
  (`git worktree remove`).
- **Performance measures this computer only.** An agent on another machine is named, not measured or counted.
  CPU is 0 on the first read (it is measured between two). A view has no CPU or memory of its own, only a frame's
  time, so a view slow outside drawing does not show. A process that detaches from its agent is not listed. The
  popup is a snapshot: `r` reads again. The line reads the process list every 2 seconds, shown or hidden (tens of
  milliseconds each), and takes one row from the agent's terminal. In a window (`--window`) a frame's time is 0.
  The line and the popup's table fit from 80 columns up. Narrower, the table's rows wrap, and the line drops its
  process count and frame time first, then its memory (at 40 columns: `◔ Performance  cpu 9% …  [details ›]`); all of it shows from about 52 columns.
- **Performance must be installed to run**: it asks to read the list of Orrery's processes, which names every
  command an agent runs, so it does not start before you accept that.
- **Every read is a round trip** to the agent's machine; a tab view reads when its agent's folder changes or on
  `r`, Files and the editor also when a file changes.
