# Codebase: structure, tests, weight · audit 2026-11-12

Directory structure, module boundaries, duplication, dependency weight, test coverage and CI.
Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** The boundaries are real: only the composition crate depends on extensions, and every crate has tests.
The tests mostly do not run anywhere, and the same UI is kept by hand in three places.

## What was measured

| Fact | Result (M) |
|---|---|
| Size | Rust 430,572 lines in 64 crates; TypeScript 66,223; 816 packages in `Cargo.lock` |
| By area | Cloud 45,376 lines; relay 7,603; runner 8,963; CLI cloud and node files 16,857; kernel 9,753; policy and broker 8,911 |
| UI copies | ratatui + cells 40,991 lines; Ink + cells-ts 22,307; chat-angular 12,853 |
| Largest files | `orrery-cli/src/cmd/node_sessions.rs` 6,404; `orrery-cli/src/session.rs` 4,799; `orrery-kernel/src/turn.rs` 4,463 |
| Rust tests | 3,918 attributes. Largest: `orrery-cli` 822, `orrery-harness` 387, ratatui 268, `orrery-ext-api` 180 |
| Tests the release gate runs | 7 crates and one test: 1,094 attributes (28%) |
| TypeScript tests | Ink 249 cases, chat-angular 244, cells-ts 85, sdk-ts 72, anim-ts 69, bind-ts 13. Only sdk-ts runs in the gate |
| CI | every workflow but the landing deploy is by hand; the `test` trigger is commented out; its last 10 runs failed (2 to 4 Nov) |
| Activity | 320 commits in 30 days, one author; 68 touch Cloud, relay or runner; 74 touch `design/`; 31 touch Ink |
| Records | 130 harness decisions, 38 platform decisions, 55 harness plans |

## Items to work on

- [x] **75 · Most tests run in no gate, including the boundary's** · P1 · plan 52 A1
  - Where: `scripts/release/local-harness.mjs:294-309`; `.github/workflows/test.yml:8-10`.
  - Proof (M): the table above. Not run by anything: `orrery-kernel` 55, `orrery-policy` 71, `orrery-broker` 33,
    `orrery-config` 131, `orrery-registry` 133, ratatui 268, and 660 TypeScript cases.
  - What does run on every crate: `fmt --check` and clippy with `-D warnings` (`local-harness.mjs:296-297`).
  - Fix: the release gate tests every package it already lints, and the TypeScript suites; the workflow keeps the
    same list.
  - Check: the gate's log names each crate; a test broken on purpose in `orrery-policy` stops a dry run.
  - Expect red tests on the first full run.

- [x] **88 · `orrery-cli` is 57,568 lines; one file is 6,404; `cloud` is a default feature** · P2
  - Where: `harness/core/crates/orrery-cli/src/cmd/node_sessions.rs`; `orrery-cli/Cargo.toml:39-42`.
  - Fix: move the node and Cloud commands to their own crate, so a standalone build does not carry them.
  - E: build time; not measured.

- [x] **107 · Dependency and duplicate weight** · P3
  - Proof (M): 816 packages in `Cargo.lock`; `design/ds/orrery/components/bundle.js` and
    `design/design-system/components/bundle.js` are identical (11,903 lines, same SHA-1).

## The three copies of the UI

Not an item: it is a recorded decision ([0096](../../decisions/0096-ink-moves-with-ratatui.md)), listed in
[decisions-to-revisit.md](decisions-to-revisit.md). The facts: Ink is `private: true`, answers 404 on npm, is absent
from `orrery ext browse`, and its 249 test cases run in no gate. Every TUI change in [ui-ux.md](ui-ux.md) is built
two or three times while the rule holds.

## What is good already

- `fmt` and clippy with warnings as errors run on every harness crate at release.
- Every crate has tests; the SDK's conformance fixtures run in both Rust and TypeScript.
- `docs-site/reference/cli.md` covers all 33 commands in `orrery --help` (M: one grep per command).

## Not checked

- Whether the ungated tests pass today. None was run.
- Dead code beyond what clippy reports.
- The ADE repository.
