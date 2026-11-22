# `ci-board`

A Workspace extension whose view opens as its own tab (plan 53, step D3): the last 20 GitHub Actions runs of the
agent's repository, each with its state as a word and a glyph (`✓ success`, `✗ failure`, `● running`), its
branch and its age. `r` reads again.

- `views/board.tsx`: the view.
- `views/runs.ts`: `gh run list --json status,conclusion,name,headBranch,createdAt -L 20`, its parser, and the
  words for each failure: gh missing, signed out, no GitHub remote, or refused by the node.
- `test/runs.test.ts`: the parser, and the calls against `@getorrery/app/testing`.

```bash
orrery ext dev harness/extensions/examples/ci-board
pnpm -C harness/extensions/examples/ci-board test
```

## Limits

- Needs the GitHub CLI signed in on the agent's machine; the board says so when it is not.
- Reads once when it opens and on `r`; it does not poll, so it spends no API calls while you are not looking.
- It reads the repository of the agent focused last (the first agent's when none was).
