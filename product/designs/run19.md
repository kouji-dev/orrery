# Run 19 · A session on a repository keeps strict rules and an id of its own

Item: `Fmy5lbymdas` (security, P1). Two of its parts are here.

| Part | State today |
|---|---|
| 1. A session went on with other rules when its repository's settings do not resolve | Fixed by an earlier run: `Hosting::settings_for` and `refresh_in` return the error and the session is refused. Run again here on a real node |
| 2. A chosen session id in another form replaces a live session | **This run** |

## 1. Problem

A client may choose a session's id (`sessions.new { session }`, or `orrery acp` opening a stored one). The node refuses an id it already holds, but compared the text as typed, while the session is
built under the id's normal form. So the same UUID in capitals, without dashes, in braces or as `urn:uuid:` passed the check, and the new session took the live one's place in the table: the live one
went on running with nothing able to show or stop it.

**A second way to the same end**, found by the attack on this design and reproduced: `orrery acp` opens a stored session through the store's own lookup, which takes the first characters of an id. `session/load`
or `session/resume` with 8 characters of a live session's id, or an empty one, built it a second time over the first. **Done:** every form of a held id is refused, and the message names the session.

## 2. Patterns

- **Parse, then compare** ([Parse, don't validate](https://lexi-lambda.github.io/blog/2019/11/05/parse-don-t-validate/), 2019; checked 2026-12-28): `chosen_id` in `orrery-node/src/cmd/repo.rs` already
  does it for the build, one step too late.
- With what we have: `SessionId`'s own parser. Nothing to add.

## 3. Impact

`Sessions::reserve` in `orrery-transport/src/node.rs`, used by `Sessions::start` and `orrery acp`. No wire, config or data change. Ids that are no UUID (a single session's `serve`, tests) stay as typed. `reopen` in
`orrery-cli-core/src/cmd/acp.rs` takes the exact id only: an ACP `sessionId` is opaque, and an editor sends back the one it got.

## 4. Options

| Option | Solves | Fits | Speed | Safe | Simple | Undo |
|---|---|---|---|---|---|---|
| A. Normal form inside `reserve` | 5 | 5 | 5 | 5 | 5 | 5 |
| B. Each caller parses first | 4 | 3 | 5 | 3 (the next caller forgets) | 4 | 5 |
| C. The table keyed by `SessionId` | 5 | 2 (ids that are no UUID exist) | 5 | 5 | 2 | 3 |

## 5. Decision

A. We give up nothing; attaching to an id still wants the form the node lists.

## 6. Design

`reserve` turns the id into its normal form when it is a UUID, then checks the table and the ids being built, and marks that form. The guard frees the same form. A failure or a panic in the build drops the
guard, as before.

## 7. Shared pattern

None new.

## 8. Tasks

1. The test, seen failing. 2. The change. 3. A test through `Sessions::start`. 4. Changelog.

## 9. Targets

- Every form is refused while the session is being built and while it is live; the table still holds the live one. An id that is no UUID behaves as before.
- Part 1: a session on a repository whose rules do not read is refused, with file and line, on the real program.
- Cost: one parse per new session (under a microsecond; nothing per message).

## 10. Way back

Revert the one change in `reserve` and the check at the top of `reopen`.

## 11. The attack, and what stays

A fresh agent attacked the design: the prefix above (serious, fixed); a live session asked for in capitals by an editor would have said "still being opened" (now "not a session id"). `orrery --resume <part>` keeps
taking the first characters: it is a process of its own, with no table. A session that resumes after its profile was removed goes on with the node's settings, on purpose. The guard frees the form it marked;
`replace` was read and holds.

**Review:** quality, performance and security approved. **Look at first:** `reserve`, then the check at the top of `reopen`.

## 12. Built

`orrery-transport/src/node.rs` (`reserve`, one test), `orrery-cli-core/src/cmd/acp.rs` (`reopen`), `orrery-cli/tests/acp.rs` (one test), `docs-site/use/editors.md`, `docs-site/automate/wire.md`,
`harness/CHANGELOG.md`. Both tests were seen failing first. On a real node: the same id in capitals (`repo`) and without dashes (`folder`) is refused with the held id, the list holds it once; three broken rules
files are each refused with file and line, for `repo` and for `folder`.

Measured (debug build, 200,000 calls): `reserve` takes 448 ns, 371 ns without the change; once per session started.

**The merger (B12):** every harness, app, desktop and cloud suite; no failure from this run. The web suites were left out, since nothing they read changed.
