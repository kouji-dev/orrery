# `changes`

A Workspace extension with one view (plan 53, step D2): the focused agent's folder in the right pane, staged and
unstaged files with their `+`/`−` line counts. `↑`/`↓` moves through the unstaged files, `s` stages the selected one
(`git add -- <path>`), `r` reads again. It reads again by itself when the folder changes.

- `views/panel.tsx`: the view, drawn with `@getorrery/app/ui`.
- `views/changes.ts`: parsing `git status --porcelain=v1 -z` and `git diff [--cached] --numstat -z`, and the two
  `exec` calls. `-z` keeps paths with spaces and non-ASCII names as they are.
- `test/changes.test.ts`: the parsers, and the calls against `@getorrery/app/testing`.

```bash
orrery ext dev harness/extensions/examples/changes     # link it; save a file and the panel reloads
pnpm -C harness/extensions/examples/changes test
```

## Limits

- Stages whole files only; no hunks, no unstage.
- A folder with thousands of changed files is read in full on every change (three git runs, coalesced while one is
  running).
- `[requires] spawn = ["git"]`: git must be on the agent machine's `PATH`.
