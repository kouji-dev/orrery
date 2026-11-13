# 0039 · The release gate runs every harness test

**Status.** accepted · 2026-11-13 (the user, in session: asked for every item of the 2026-11-12 audit to be fixed and
its decision written; this is item 75)
**Date.** 2026-11-13
**Amends.** [0033](0033-ci-tests-run-on-main.md) (which tests run, not where) and
[plan 19](../plans/19-releases-from-the-owners-pc.md) (the test step of a release from the owner's PC).

## Context

Decision 0033 moved the `test` workflow to pushes to `main`; plan 19 then switched its trigger off and made the release
script the gate. Measured on 2026-11-12 ([the audit](../../harness/docs/audits/2026-11-12/codebase.md), item 75):

- the gate ran the tests of 7 crates and one more test: 1,094 of 3,918 Rust test attributes;
- nothing ran `orrery-kernel`, `orrery-policy`, `orrery-broker`, `orrery-config`, `orrery-registry`, the TUI client, or
  660 TypeScript cases in Ink, `cells-ts`, `chat-angular`, `bind-ts` and `anim-ts`;
- the workflow's last 10 runs had failed;
- one crate's tests no longer compiled (`orrery-session/src/entry.rs`, a field added to a type its test builds).

## Decision

1. **The release gate tests every harness package it lints**, with `--no-fail-fast`, and every TypeScript client's
   suite. `scripts/release/local-harness.mjs` holds the list; `.github/workflows/test.yml` mirrors it.
2. **The gate stays local** (plan 19): the workflow's trigger stays as it is. Where the gate runs is not what this
   decision changes.
3. **A test that fails or does not compile is fixed or removed in the change that finds it.** The list is never
   trimmed to make a release pass.
4. A crate added to the harness is in the gate by being in the workspace: no line to add.

## Consequences

- A release takes longer by the time of the added suites. Not measured yet: the first full run sets the number.
- The first full run will find tests that broke while nothing ran them.
- Drawbacks: a break is still found at release time, or when someone runs the suite, not when it is pushed.

## Open questions

- Turning the workflow's trigger back on, once the suite is green and its cost on the Actions allowance is known.
