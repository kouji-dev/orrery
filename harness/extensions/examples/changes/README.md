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

In the desktop app the same actions are buttons: a row's actions, the commit box, **Commit**, **Push**, **Open PR**
(`gh pr create --web`) and the branch chip.

- `views/panel.tsx`: the terminal drawing; `views/desktop.tsx`: the desktop one; `views/controller.ts`: the state
  and actions both share.
- `views/changes.ts`: parsing `git status --porcelain=v1 -z` and `git diff [--cached] --numstat -z`, the git reads
  (with the branch) and `git add` through `exec`, `open-file` through `run`, and each row's props for `Row`. `-z`
  keeps paths with spaces and non-ASCII names as they are.
- `test/changes.test.ts`: the parsers, and the calls against `@getorrery/app/testing`.

```bash
orrery ext dev harness/extensions/examples/changes     # link it; save a file and the panel reloads
pnpm -C harness/extensions/examples/changes test
```

## Limits

- **Discard cannot be undone.** Discard all is `git reset --hard` then `git clean -fd`: untracked files go too. Both
  ask first; nothing else in the view deletes work.
- **Never forced:** no force push, and a pull is fast-forward only. A push that is rejected says to pull first.
- **While a merge, a rebase or a cherry-pick is in progress** the view says so and offers no discard, stash or
  branch switch. On a detached HEAD a push is refused.
- **Push, pull and fetch show no progress**, only that they run, until git ends.
- **A hunk is staged from a patch written into the repository's git folder.** In a worktree that folder is outside
  the agent's folder, so the write is refused and the hunk actions say so: stage the whole file there.
- **A binary file and a file over 1 MB** are not drawn in the diff; the view says so.
- **Open PR needs `gh`**, signed in. Without it the button says what to install.
- **A confirm covers this view only**, not the whole window.
- Tree or flat, and which folders are folded, last as long as the view: a new panel opens as a tree, every folder
  open. There is no setting for it.
- Opening runs the shell's `open-file`, which the Files extension answers: without it, the panel notifies why and the
  fix. A deleted file opens too: Files shows what was removed.
- An agent in a subfolder of its repository works: the root (`git rev-parse --show-toplevel`) is read once per
  folder, files open from it and `git add` runs there. If that read fails, the agent's folder stands in for it.
- The branch is one more git read per refresh (two on a detached HEAD).
- A folder with thousands of changed files is read in full on every change (four git runs, coalesced while one is
  running).
- `[requires] spawn = ["git", "gh"]`, `read` and `write` on the workspace: git must be on the agent machine's
  `PATH`; `gh` only for Open PR.
