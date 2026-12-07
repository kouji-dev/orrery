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

In the desktop app Changes is a dialog over the window. Left: the file count with `+a −b`, the **Tree / Flat** switch,
then **Staged** and **Unstaged**, each with a checkbox, its count and `+/−`, and **Unstage all** / **Stage all**. Every
row and folder has a checkbox: a file's stages or unstages it, a folder's everything under it; a group's or a folder's
box shows a dash when part of what it holds is staged (a file staged in part shows in both groups, its Unstaged box a
dash). Names take their git colour (a deleted one struck through) and a folder the strongest of what it holds, with a
count. Under the list, the commit box: the message, the branch chip (a press lists the branches), pull and push with
how far behind and ahead, and **Commit N staged**. ⋯ holds Fetch, Stashes, Amend, **Create pull request…** (title and
body drafted from the branch's commits, a base, draft or not, through `gh pr create`; a branch not on GitHub is pushed
first, after a yes; a branch with an open pull request shows that one) and Discard every change. The view adds the
commands `commit` and `push`, which the desktop's Commit and Push keys run while the dialog shows. Right: the picked file's change, **Unified** or **Side by side**, its hunks, and
Discard for an unstaged file. One press on a row picks it, a second opens it in Files.

The desktop dialog also ends what git left half done. While a merge, a rebase or a cherry-pick has stopped,
**Conflicts** sits above Staged: the count, what stopped (`Merging main into feat/x`, `Rebasing feat/x · 2 of 5`,
read from the git folder), each file and its kind. A picked file shows each conflict (diff3's base too) with
**Ours**, **Theirs**, **Both**, which write the file; **Take ours** / **Take theirs** (`git checkout --ours/--theirs`,
or `git rm` for a side that deleted it), **Mark resolved** (`git add`, refused while a marker is left), **Open in a
tab**; **Continue** once nothing is unmerged (a merge takes a message) and **Abort** (asks). In a session that runs
an agent, **Resolve with the agent** types a prompt naming the operation and the files into its terminal through
`agent.send` (the app asks first). ⋯ adds **Merge main into this branch** and **Rebase onto main** (the default
branch, fetched first; diff3 markers; a rebase needs a clean tree, nothing is stashed for you). The branch list
renames in place, deletes (asks; an unmerged branch asks again before `-D`; never the checked-out one) and sets
the upstream (Publish, Track origin/x, Stop tracking).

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
- `test/changes.test.ts`: the parsers, and the calls against `@getorrery/app/testing`.
- `test/idle.test.ts`: what an idle minute costs (git runs, writes, `count`) with the app's state and ignored files
  churning, that a save still shows within a second, and that reads never overlap.

```bash
orrery ext dev harness/extensions/examples/changes     # link it; save a file and the panel reloads
pnpm -C harness/extensions/examples/changes test
```

## Limits

- **A folder that is not a git repository is read once and not watched** (a shell in your home folder): after a
  `git init` there, `r` reads it, or the next time the session is focused.
- **Discard cannot be undone.** Discard all is `git reset --hard` then `git clean -fd`: untracked files go too. Both
  ask first; nothing else in the view deletes work.
- **Never forced:** no force push, and a pull is fast-forward only. A push that is rejected says to pull first.
- **While a merge, a rebase or a cherry-pick is in progress** the view says so and offers no discard, stash or
  branch switch. On a detached HEAD a push is refused.
- **Conflicts are the desktop's**: the terminal panel lists a conflict as `U` and ends it in a shell. No 3-way
  editor (a hunk is Ours, Theirs or Both, or edited in a tab); nested or out-of-order markers are refused, not
  guessed; rename/rename and submodule conflicts get no view of their own (a submodule shows as text); a side over
  20,000 characters is cut. In a rebase git's ours is the branch rebased onto.
- **What stopped is read from the git folder**: a worktree's is outside the agent's folder and may be refused, and
  Conflicts then names the operation only. A rebase stopped on `edit` with no conflict shows no Conflicts section.
  It is read only while something is half done or in conflict: a quiet folder costs no extra git.
- **Merge or rebase onto the default branch** uses `origin`'s (else main, then master), fetches it first (offline,
  it stops) and never autostashes.
- `views/conflicts.ts`: the operation, the marker parser, taking a side, Continue and Abort, update from the
  default branch and the agent's prompt; `test/conflicts.test.ts` runs them against real git in temp repositories.
- **Push, pull and fetch show no progress**, only that they run, until git ends.
- **A hunk is staged from a patch written into the repository's git folder.** In a worktree that folder is outside
  the agent's folder, so the write is refused and the hunk actions say so: stage the whole file there.
- **A binary file and a file over 1 MB** are not drawn in the diff; the view says so.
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
