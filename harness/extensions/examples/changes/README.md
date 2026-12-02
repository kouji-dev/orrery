# `changes`

A Workspace extension with one view (plan 53, step D2): the focused agent's folder in the right pane, staged and
unstaged files with their `+8 -3` line counts, as a tree of folders (the default) or a flat list of paths: `t`, or a
click on ` Tree  Flat `, switches. The header names the branch (a detached HEAD by its short sha) and the file count.
`↑`/`↓` moves through the unstaged rows, `s` stages the selected file (`git add -- <path>`), `enter` opens the
selected file or folds the selected folder (`▾ src/`, `▸ src/`), a click folds a folder or picks a file and a second
click on it opens it, `r` reads again. It reads again by itself when the folder changes. A rename reads `old → new`.

- `views/panel.tsx`: the view, drawn with `@getorrery/app/ui`.
- `views/changes.ts`: parsing `git status --porcelain=v1 -z` and `git diff [--cached] --numstat -z`, the git reads
  (with the branch) and `git add` through `exec`, `open-file` through `run`, and each row's props for `Row`. `-z`
  keeps paths with spaces and non-ASCII names as they are.
- `test/changes.test.ts`: the parsers, and the calls against `@getorrery/app/testing`.

```bash
orrery ext dev harness/extensions/examples/changes     # link it; save a file and the panel reloads
pnpm -C harness/extensions/examples/changes test
```

## Limits

- Stages whole files only; no hunks, no unstage. `s` on a folder does nothing.
- Tree or flat, and which folders are folded, last as long as the view: a new panel opens as a tree, every folder
  open. There is no setting for it.
- `enter` acts on the selected unstaged row only; staged rows have no selection: a staged folder folds by a click,
  a staged file opens by a second click.
- Opening runs the shell's `open-file`, which the Files extension answers: without it, the panel notifies why and the
  fix. A deleted file opens too: Files shows what was removed.
- An agent in a subfolder of its repository works: the root (`git rev-parse --show-toplevel`) is read once per
  folder, files open from it and `git add` runs there. If that read fails, the agent's folder stands in for it.
- The branch is one more git read per refresh (two on a detached HEAD).
- A folder with thousands of changed files is read in full on every change (four git runs, coalesced while one is
  running).
- `[requires] spawn = ["git"]`: git must be on the agent machine's `PATH`.
