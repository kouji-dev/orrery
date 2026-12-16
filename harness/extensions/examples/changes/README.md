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
Left: the file count with `+a −b`, the **Tree / Flat** switch, then every changed file once. A file that is staged and unstaged is
one row, its change taken against the last commit; the name takes its state’s colour (M blue, A or a new file green,
D struck through, U the conflict colour) with its `+a −b`; a folder’s is never coloured, and shows a count. There are no
groups, no checkboxes, no commit box, no branch, no stage, discard or conflict buttons. Right: the picked file’s change
against the last commit, **Unified** or **Side by side** (a new file is all added, a deleted one all removed, a conflicted
file as the folder has it, with its markers). A press on a row picks it; **Open in a tab**, over the change, opens it in
Files (a deleted file has none to open). A right click opens the row’s menu: **Open diff**, **Open file** · **Rename…** ·
**Open in default app**, **Show in file manager** · **Delete** (asks first). All but Open diff are off for a deleted file;
the two that leave the app work on this computer only. The dialog reads again by itself when the folder changes.

**Limits** of the desktop dialog:

- **Read-only.** Stage, commit, discard and conflicts are done in the terminal or by the agent; the terminal panel above keeps its keys.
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
- **Conflicts are ended in a shell**: both the terminal panel and the desktop dialog list a conflict as `U`; neither
  resolves it.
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
