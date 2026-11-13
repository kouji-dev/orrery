# Recorded decisions to revisit · audit 2026-11-12

Each row is something already decided that an audit item runs into. Nothing here is decided again: a new decision
is written when the owner says so, and until then the items it blocks wait. Index: [README.md](README.md).

| # | Recorded today | Where | Evidence it costs | Proposed amendment | Blocks |
|---|---|---|---|---|---|
| 1 | The default floor allows `spawn(*)` | `harness/core/crates/orrery-config/src/merge.rs:169` (decided 2026-09-19), `:202-204` | Item 69: `curl` returns 200 while `permissions explain` says `net` is denied; a shell redirect writes outside the workspace. Claude Code asks for Bash; Codex runs with network off | Shell becomes `ask`; read and write keep their floor | 69 |
| 2 | `openai-compat` is the only provider installed | [0103](../../decisions/0103-the-defaults-install-on-first-run.md) §3 | Items 71, 72: both quickstart commands exit 2; the first screen asks for an endpoint URL | The default stays; `/providers` and `providers add` list and install Orrery's own providers | 71, 72 |
| 3 | Nothing returns "continue"; core keeps the pass | [0008](../../decisions/0008-run-and-agents.md), [0078](../../decisions/0078-extensions-drive-the-run.md) §6 | Item 78: the site says "down to the loop"; no example uses a driver; the site shows a `flow` key that does not exist. Pi's `turn_end` may continue | Say what "the loop" covers; decide whether a pass-level seam is added, or the existing ones are enough once shown | 78 |
| 4 | The input's caret is always at the end | `harness/clients/ink/src/catalog.ts:17` | Item 73 | A caret position is part of the input's state, in every client | 73 |
| 5 | Ink matches ratatui frame for frame | [0096](../../decisions/0096-ink-moves-with-ratatui.md) | Ink is `private: true`, answers 404 on npm, is absent from `orrery ext browse`; its 249 test cases run in no gate; 31 commits touched it in 30 days | Keep, or suspend parity until Ink ships | 73, 80 cost twice while it holds |
| 6 | The replay ring holds 8192 frames | `harness/core/crates/orrery-transport/src/lib.rs:61` | Item 109: a count bounds nothing when one frame is 130 KB | A byte budget beside the count; superseded UI frames fold | 109 |
| 7 | The outbound queue to an extension is unbounded, on purpose | `harness/core/crates/orrery-jsonrpc/src/client.rs:162-166` | Item 94: a slow extension grows the host | A bound, or a credit per chunk | 94 |
| 8 | Private repositories | platform [0027](../../../../docs/decisions/0027-repositories-and-builds.md) | Item 84: the SDK's link answers 404. Six of eight competitors publish source. 0027 lists "Extension authors can't follow links into a private repository" as open | Open the SDK and the examples at least | 84 |
| 9 | Tests run on main, then locally only | platform [0033](../../../../docs/decisions/0033-ci-tests-run-on-main.md), [plan 19](../../../../docs/plans/19-releases-from-the-owners-pc.md) | Item 75: the last 10 CI runs failed; 72% of Rust tests and 660 TypeScript cases run in no gate | Keep it local; make the release gate complete | 75 |

## Limits

- Rows 1, 4, 6 and 7 are recorded in code comments and a catalog file, not in a numbered decision. They were treated
  as decisions because the code says they were chosen.
- No decision file was written or changed by this audit.
