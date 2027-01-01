# `changes`

A Workspace extension with one view (plan 53, step D2): the focused agent's folder in the right pane, staged and
unstaged files with their `+8 -3` line counts, as a tree of folders (the default) or a flat list of paths, and git
done from there. The header names the branch (a detached HEAD by its short sha), how far it is ahead and behind,
and the file count. It reads again by itself when the folder changes.

| Keys | What they do |
|---|---|
| `s` · `S` · `U` | Stage or unstage the selected file · stage all · unstage all |
| `x` · `X` | Discard the selected file · discard everything (each asks first) |
| `c` · `a` · `C` | Commit · amend · commit and push |
| `p` · `P` · `f` | Push · pull (fast-forward only) · fetch |
| `b` | Branches: `enter` switches, `n` makes one |
| `z` | Stashes: `z` stashes all, `enter` applies, `D` drops (asks first) |
| `d` | The file's diff, split or unified: `[` `]` move by hunk, `h` stages or unstages it, `x` discards it (asks first) |
| `t` · `enter` · `r` | Tree or flat · open the file or fold the folder · read again |

In the desktop app Changes is a read-only dialog over the window: it shows what changed and nothing of git’s machinery.
Left: the file count with `+a −b`, **Refresh** (`r`; its ring while git reads, a second press does nothing), the **Tree / Flat** switch, then every changed file once. A file that is staged and unstaged is
one row, its change taken against the last commit; the name takes its state’s colour (M blue, A or a new file green,
D struck through, U the conflict colour) with its `+a −b`; a folder’s is never coloured, and shows a count. There are no
groups, no checkboxes, no commit box, no branch, no stage or conflict buttons. Right: the picked file’s change
against the last commit, **Unified** or **Side by side** (remembered in `[extensions.changes] diff`; a new file is all added, a deleted one all removed, a conflicted
file as the folder has it, with its markers). A press on a row picks it; **Open in a tab**, over the change, opens it in
Files (a deleted file has none to open). A right click (or `shift+f10` on the picked file; the arrows walk it) opens the row’s menu: **Open diff**, **Open file** · **Rename…** ·
**Open in default app**, **Show in file manager** · **Discard changes**, **Delete** (both ask first). All but Open diff and
Discard changes are off for a deleted file; the two that leave the app work on this computer only. Delete
sends the file to the Recycle Bin or Trash; Discard changes sends the file as it was there first, then puts it back as the
last commit has it, staged edits too (a new file only goes to the trash). Where the trash cannot take it, nothing changes and the question comes again, to do it for good. The list is 360 wide, at most 40 %
of the dialog, until the border between it and the diff is dragged: that width is kept across restarts. The dialog reads again by itself when the folder changes. The Changes button on a pane shows the file count (`desk.self.status`): a ring while git reads past 300 ms, the count in the error colour when the read failed (why, as its tooltip).

A comment goes on a line or several of the diff (the + beside it, a press on its number, a drag over the numbers): the
app's threads (`threads`, decision 0217), drawn between the lines, one circle on the file's row for its open ones. Those whose text stands nowhere now are counted in a line over the diff;
a press on it opens the app's list.

**Limits** of the desktop dialog:

- **An app from before `threads`** has no comment here. A thread in a folded or large diff shows once its line does.
- **A file over 4 MB** is drawn from git's patch: its changed lines and 3 around each, said over the diff, with nothing to
  unfold and no comment (nsh counts a patch's lines its own way; the file's comments are in the app's list). The same when too
  many lines changed to compare the whole file: changed lines times the file's lines over 400 million, 3,000 in a file of
  130,000. nsh's diff has no time limit, and 1 MB of short repeated lines took it a minute.
- **Not drawn, with why and Open in Files:** a new file over 4 MB; a patch over 4 MB, or whose changes times its lines are over
  100 million (about a second or two of nsh's diff); a file over 4 MB of which only the name changed.
- **No syntax colours** in a file with a line over 2,000 characters, such as a build's JSON on one line: nsh would hold the dialog.
- **A line over 2,000 characters is cut** to what changed in it (`views/longlines.ts`): each change with 60 characters around it, and
  `… 899,982 unchanged characters …` between. A new or a removed one, and one that did not change, shows its first 300. The rows of
  that file wrap, so the change is in sight in both layouts and at any width; numbers and comments stay on the real lines.
  **Show whole lines**, over the diff, draws them as they are, unwrapped, until another file is picked: a change may then be far
  to the right, and nsh has no way to scroll to it.
  - **Copy takes what is drawn**, the count between dots too: for the text itself, press **Show whole lines** or open the file.
  - **Nine changes in a line are told apart;** what is after them is one part, its start, its end and how much is between. So is a
    changed part over 360 characters, and changes over 2,000 characters apart from any text the two lines share.
  - **Which old line a new one is compared with** is a guess when lines come and go: the one most like it among the next 32
    changed long lines. With none, both show their start as removed and added.
  - **What it costs:** under 25 ms for a line of 4 MB, about 0.1 s for 1,900 changed lines of 2,000, 0.2 s for 4 MB of short lines around a long one.
- **The size of a file on disk** is asked with `readTextPart`: an older app, or a machine with an older Orrery, cannot say
  it, and a file over 4 MB there says to update Orrery.
- **The shown file's texts are read again** only when its row, its version in `HEAD`, or its size or time on disk changed; each
  read is of both texts, up to 4 MB each. **Refresh** (`r`) always reads them. On an older app or machine each change in the folder does.
- **The place in the diff** is kept while files change: the change you read stays at its height when lines come or go
  above it. When the file you read changes itself, marked and unfolded lines are lost, and lines added inside the change
  you read, above your line, still move it. The place is not kept per file, and an older app keeps the distance from the top only.
- **Shows, does not stage.** Stage, commit and conflicts are done in the terminal or by the agent; the terminal panel above keeps its keys. Discard changes on a conflicted file is refused.
- **The list's width** goes from 240 points to what leaves the diff 320, and shrinks with the dialog (the width dragged comes back with the room). It is kept in the app's state (`state/views/changes.json`, `listWidth`), not in `config.toml`: a view may write only listed words there. The border is dragged with the pointer only.
- **Delete and Discard changes take files only**, inside the session's folder: a folder on disk (a repository inside the project, a submodule) is refused, as is a rename whose old name is taken, and a file with a file or a link where one of its folders was. What they are is read from the disk, not from the list.
- **A staged version that differs from the file** is lost by Discard changes, and the question says so.
- **Refresh only reads.** It runs git again and never changes a file.
- **A partly staged file is one row.** The diff is against the last commit, so staged and unstaged edits are not told apart; its `+a −b` are the two counts added, so a line edited twice counts twice.
- **A repository with no commit yet** has no last commit: every file is new, so each shows all lines added.
- **A renamed file** reads `old → new` (Flat: “from old”); its diff is the old file at the last commit against the new one.
- **A conflicted file** is a U row; its diff is the file with its markers, with no way to resolve it here.

The list is a tree unless the setting says otherwise:

```toml
[extensions.changes]
list = "flat"   # or "tree" (the default)
```

The dialog's switch and Settings · Views · Changes list write the same key. A view may write only the settings its
`orrery.toml` declares under `[settings]` (`list = ["tree", "flat"]`), with one of the values listed.

- `views/panel.tsx`: the terminal drawing; `views/desktop.tsx`: the desktop one; `views/controller.ts`: the state
  and actions both share.
- `views/changes.ts`: parsing `git status --porcelain=v1 -z` and `git diff [--cached] --numstat -z`, the git reads
  (with the branch) and `git add` through `exec`, `open-file` through `run`, and each row's props for `Row`. `-z`
  keeps paths with spaces and non-ASCII names as they are.
- `test/longlines.test.ts`: the cut of long lines, and the one limit Changes, Review and Files share.
- `test/changes.test.ts`: the parsers, and the calls against `@getorrery/app/testing`.
- `test/discard.test.ts`, `test/settle.test.ts`: Delete, Discard and what wakes a read, against real git (`test/real-git.ts`).
- `test/idle.test.ts`: what an idle minute costs (git runs, writes, the pane state), the pane button's loading, count and failure, with the app's state and ignored files
  churning, that a save still shows within a second, and that reads never overlap.

```bash
orrery ext dev harness/extensions/views/changes     # link it; save a file and the panel reloads
pnpm -C harness/extensions/views/changes test
```

## Actions

An agent in a session runs these with `orrery command run changes.<id> --input '{...}'` (`orrery command list` shows them; see
[What agents can do in the app](../../../../docs-site/automate/agents-in-the-app.md)). Each acts on the repository of the session that asks, else the
focused session's. A refusal says what is wrong and what to do; git's own failure text is in it.

| id | input | returns | does |
|---|---|---|---|
| `changes.status` | none | `branch, detached, upstream, ahead, behind, pending, staged[], unstaged[]` | Branch, distance from upstream, half-done merge/rebase, files with line counts |
| `changes.diff` | `path`, `staged?` | `path, staged, binary, hunks, truncated, diff` | One file's unified diff |
| `changes.stage` / `changes.unstage` | `files[]` | `count` | `git add` / take out of the index |
| `changes.stage-all` | none | `count` | `git add --all` |
| `changes.discard` | `files[]` | `count` | Discard unstaged edits; the files go to the trash |
| `changes.commit` | `message` | `branch, files` | Commit what is staged |
| `changes.push` / `changes.pull` / `changes.fetch` | none | `branch` (push: `upstream`) | Push (never forced, publishes a new branch), pull (fast-forward only), fetch |
| `changes.branches` | none | `current, branches[]` | Local branches, then remote-only ones |
| `changes.switch-branch` / `changes.create-branch` | `name` | `branch` | Switch to a listed branch / create one from HEAD |
| `changes.stashes` | none | `stashes[]` | List stashes |
| `changes.stash-save` | `message?` | `stashes` | Stash everything, untracked files too |
| `changes.stash-apply` / `changes.stash-drop` | `ref` | `ref` | Apply (it stays) / delete a stash from `stashes` |
| `changes.pull-request` | none | `branch, base, upstream, unpushed, number?, url?` | Push state and the open pull request (needs `gh`); read only |
| `changes.show` | none | `opened` | Opens the Changes view in the app |

The handlers are in `views/actions.ts`, called from `views/panel.tsx` (the entry of both the terminal and the desktop drawing); the descriptors
are `views/actions-spec.ts`, and `orrery.toml` repeats them (`test/actions.test.ts` fails when the two differ). Skipped: amend, discard all, hunk
staging, branch rename or delete, conflict resolution and creating a pull request: the view has them, the first version of the actions does not.

## Limits

- **Actions give up after 30 s.** `push`, `pull` and `fetch` over a slow remote fail the call; git may still finish in the background, so read `status` before asking again. `discard` starts no file after 20 s, and says which it discarded: run it again for the rest.
- **Actions need the window.** Calling one loads this view if it is closed (a moment, and its memory); an agent's call reaches only sessions on this computer, and one whose machine is not the focused session's is refused: git runs on the focused session's machine. While the dialog is open, that is the session it was opened on.
- **`stash-drop` cannot be undone** and asks nothing: the agent's caller is the confirmation. `discard` asks nothing either: it checks
  every path before the first change, then stops at the first file the trash cannot take (the session is not in front, a drive with no trash) and says which files were discarded.
- **A `files` list is checked by the action**, not the app (the app checks only that it is an array): an empty list or a non-string is refused. A path is a name, never a pattern: `*.ts` stages nothing.
- **A folder that is not a git repository is read once and not watched** (a shell in your home folder): after a
  `git init` there, `r` reads it, or the next time the session is focused.
- **Discard all and a hunk's discard, in the terminal panel, are for good**: Discard all is `git reset --hard` then `git clean -fd`, untracked files
  too. Both ask first; nothing else in the view deletes work.
- **Never forced:** no force push, and a pull is fast-forward only. A push that is rejected says to pull first.
- **While a merge, a rebase or a cherry-pick is in progress** the view says so and offers no discard, stash or
  branch switch. On a detached HEAD a push is refused.
- **Conflicts are ended in a shell**: both the terminal panel and the desktop dialog list a conflict as `U`; neither
  resolves it.
- **Merge or rebase onto the default branch** uses `origin`'s (else main, then master), fetches it first (offline,
  it stops) and never autostashes.
- `views/conflicts.ts`: the operation, the marker parser, taking a side, Continue and Abort, and update from
  the default branch; `test/conflicts.test.ts` runs them against real git in temp repositories.
- **Push, pull and fetch show no progress**, only that they run, until git ends.
- **A hunk is staged from a patch written into the repository's git folder.** In a worktree that folder is outside
  the agent's folder, so the write is refused and the hunk actions say so: stage the whole file there.
- **A binary file** is not drawn in the diff; the view says so. The terminal panel draws no change whose lines are over
  1 MB together, however large its file is.
- **Open PR needs `gh`**, signed in. Without it the button says what to install.
- **A confirm covers this view only**, not the whole window.
- Which folders are folded lasts as long as the dialog: it opens with every folder open. Tree or flat is saved;
  written by hand while the dialog is open, it shows the next time the dialog opens.
- **A diff over 2,000 changed lines is folded** until **Show anyway**; a binary file says there is no preview.
- `[settings]` in `orrery.toml` is read by the app's host only: the manifest reader does not know it yet and warns
  "unknown key `settings` ignored" at install. Where a save is refused, the switch's pick holds until the dialog
  closes and says it was not saved.
- Opening runs the shell's `open-file`, which the Files extension answers: without it, the panel notifies why and the
  fix. A deleted file opens too: Files shows what was removed.
- An agent in a subfolder of its repository works: the root (`git rev-parse --show-toplevel`) is read once per
  folder, files open from it and `git add` runs there. If that read fails, the agent's folder stands in for it.
- **How often it reads git:** once when it opens or its agent's folder changes, at once after each action, and
  after a change on disk: changes are gathered for one second, then read once (six git runs, more for the picked
  file's diff; never two reads at once). Nothing is read while nothing changes, and a read that finds what the last
  one found draws nothing again and leaves the header's count alone.
- **What a change is:** a file outside the folders git ignores, a `.gitignore`, or git's index, `HEAD`, refs and a
  merge or rebase in progress. A build's output, `node_modules` and the rest of `.git` (objects, logs, locks,
  `FETCH_HEAD`) wake nothing. Which folders are ignored is asked of git once (`git check-ignore`, one run per second
  at most) and kept until a `.gitignore` changes.
- A save shows after about a second, not at once. Over 64 new folders changing in one second, the panel reads
  without asking which are ignored.
- A file git ignores inside a folder it does not ignore (`src/debug.log`) still wakes a read; it draws nothing new.
- An agent in a git worktree: its git folder is outside the agent's folder and not watched, so a commit or `git add`
  run in a terminal shows at the next change in the folder, or on `r`.
- A folder with thousands of changed files is read in full on every change.
- `[requires] spawn = ["git", "gh"]`, `read` and `write` on the workspace: git must be on the agent machine's
  `PATH`; `gh` only for Open PR.
