# 0033 · CI tests run on main, not on pull requests

**Status.** accepted, settled with the user on 2026-11-02
**Date.** 2026-11-02
**Amends.** [0027](0027-repositories-and-builds.md) §2 ("CI tests run on pull requests and only for
the part that changed").

## Context

- The `test` workflow ran on every pull request, always from a cold Rust cache: a cache made on a pull
  request's branch is not shared with the others, and nothing built `main`. One harness run took about
  35 minutes (clippy 8.6, `dev-extensions --shipped` 22), from the free Actions allowance.
- The suites run locally before a pull request opens (repo rule: the specs a change touches, one
  runner at a time).

## Decision

1. **The `test` workflow runs on a push to `main` and by hand (`workflow_dispatch`).** Not on pull
   requests.
2. **A pull request is checked locally** with the specs it touches, as today; a run by hand is the
   way to check a branch in CI before merging when that is wanted.
3. The speed-ups (a warm cache from `main`, one build for every shipped extension, clippy on the
   harness crates only) follow in their own change, measured before and after.

## Consequences

- Fewer minutes: one run per merge instead of one per push to every pull request.
- A cache saved on `main` is the one every later run restores, so runs after the first are warm.
- Drawbacks:
  - A break is found after it lands on `main`, not before; the fix is a follow-up commit.
  - A pull request shows no `test` check; reviewers rely on the local runs it reports.
- Limits:
  - A run by hand on a branch is cold unless `main`'s cache applies (same `Cargo.lock`).

## Open questions

- None.
