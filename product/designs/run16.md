# Run 16: A helper keeps its history, its report arrives and it can go on

Items: `Fmy4xch0z3t` (history), `Fmy5rpstrp5` (report), `Fmy5rpsob3j` (going on). Decisions 0011, 0030 §1 and 0032 §1 already say it.
Decision 0021 said an attached report goes to its waiter: 0204 (proposed) adds what happens when the waiter is gone, and
who may continue a stopped helper.

## 1. Problem

| Item | Who | Today | Done means |
|---|---|---|---|
| History | Someone whose agent starts another with the whole conversation (`context: "fork"`) | Parent and child both number from 1 and the view sorts by number, so they interleave. With a longer parent, an old message of the parent is the last one. A summary of the parent is ignored. The copy also ends on the call that started the child, still unanswered, which a real provider refuses. | The child reads the parent's conversation, then its own, and a summary made before the fork counts. |
| Report | Someone whose helper from `.orrery/agents` works longer than five minutes | The call fails, the helper goes on and spends, its report is kept for a wait that has ended. | The report reaches the main agent, once. |
| Going on | Someone with a helper out of turns, or one they stopped | Nothing says a message continues it. A message to a stopped one answers `delivered` and is lost. | The report says how to continue. A message runs or is refused with the reason. |

Limits: stored sessions keep opening; rows already sent to Cloud are not renumbered; Esc must not wake anyone; the
Rust and Node SDKs keep their calls.

## 2. Patterns found

- **Ours:** a background helper's report already joins or wakes its producer (0032 §1, `route_to_main`). Reuse it for a
  report whose wait ended. Drop guards end a wait (`Waiting`). A refused message is `MessageError::Rejected`.
- **Claude Code** (https://code.claude.com/docs/en/sub-agents.md, read 2026-12-28 through a summary): out of turns can be
  resumed with a message; one the person stopped refuses the agent's message and only the person continues it.
- **Append-only logs with one order:** a branch continues the number of the point it left. It is what the readers here
  already assume (`upto <= seq`), so nothing new is needed.

Choice: what we have.

## 3. Impact

- Data: new forks start at the number after the fork point. No schema change, no migration. An older Orrery reads them.
- Public: `agents.message` answers one more optional key, `resumed`. `Delivery` (published crate) gets a field.
- Clients: no new element. The view's note line and the report's text are the ones drawn today, so no mockup changes.

## 4. Options

| | Solves | Fits | Speed | Safe | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| **History A:** number on from the fork, no sort, inherited mark | 5 | 5 | 5 | 5 | 4 | 4 | **28** |
| History B: order by ancestry only, marks carry a branch | 5 | 2 | 4 | 4 | 2 | 3 | 20 |
| History C: copy the parent's rows into the child | 5 | 2 | 2 | 4 | 3 | 2 | 18 |
| **Report A:** a wait that ends hands the report to the usual route | 5 | 5 | 5 | 4 | 4 | 5 | **28** |
| Report B: spawn never waits (`Fmy5rkwt3ku`) | 3 | 3 | 5 | 4 | 3 | 3 | 21 |
| Report C: one mailbox for helpers and commands (rework of the area) | 5 | 3 | 5 | 4 | 2 | 2 | 21 |

Report B does not help a typed command, which still waits. Report C belongs to the background command item, which needs
it; A does not stand in its way.

## 5. Decision and what we give up

- A fork made before this change keeps its low numbers. It reads in the right order, but the summary of its parent is
  not applied to it, because its own rows could fall below that mark. Its next summary puts that right.
- The person may continue a helper that was stopped; an agent may not, whoever stopped it.
- The child does not see the message of the parent that started it, nor calls made beside it: that message has a call
  with no answer.
- Each message that continues a helper is a run with its own turn cap, as today. The token and money caps are not renewed.
- A helper can be continued while its tree lives. Once the main agent is idle and nothing works, it is gone, as today.
- An extension that dies after it started a helper and before it waits for it: the report is kept, unread, until the
  tree ends (own item).

## 6. Design

### History
- `Seq` of a new branch = number of the fork turn + 1 (`branch` in the store, and `next_seq` for a branch reopened:
  the higher of its own last and the fork's, + 1).
- `View::new` keeps the order it is given (ancestry order) and does not sort. `last` is the last row's number. The three
  test stores and `materialise` callers already give that order.
- The fork point is the parent's last row with no tool call open before it: the child gets the conversation up to the
  message that led to it, never a call without its result.
- Mark of a branch = its own highest; with none, and only if its first row is above the fork's number (or it has no
  row), the highest `covers.1` among the `Summary` rows of its ancestry at or before the fork. From the rows, not from
  the table: that one keeps only the newest summary of a mark, so a later one of the parent would hide the earlier.
- Fails: a fork turn that is gone is `NoSuchTurn`, as in the ancestry.

### Report
- `attached` counts the waits on an agent. `Agents::leave(id)`: one wait ended without the report. The last one gone,
  the agent is no longer attached. Report already there: it goes to the producer (its run's inbox, else it wakes it) as a
  background report does. Still working and its producer busy: the producer is told once
  `[id goes on in the background]`, which names the id the error does not.
- A report is stored with whether its end was quiet (Esc, the tree closing). Quiet, or the tree stopping: `leave` drops it.
- `finished` looks at `attached` again under the lock that marks the agent done. A wait that ended in between: handed over.
- `join` on an agent that is done and whose report is gone answers with its last outcome, not by waiting for ever.
- `TreeFacade::join` holds a guard, disarmed by success: dropped, it ends the run it had opened (that run only, by its
  inbox), then calls `leave`; the other order puts the report in the inbox of a run nobody reads.
- `broker_bridge` `join` also ends when the extension's connection closes. The Node SDK sends `$/cancel` for a join when
  the tool's signal fires.

### Going on
- `send` to a helper that is `Stopped { cancelled }` (the state, which a continued session restores, not the token):
  - from the person: it gets a new cancel token, under its producer's, or the tree's when main is idle, and starts;
  - from an agent or an extension: `Rejected`, "stopped by …: only the person can continue it; start a new agent";
  - its producer is stopped too: `Rejected`, name that one;
  - it is still stopping: `Rejected`, send again in a moment.
- Deciding and starting are one step: two messages at once to an idle helper start one run, the second joins it. A
  message that could not start anything is an error, never `delivered`.
- `ask` carries the reason of a refusal instead of `stopped`.
- `Delivery.resumed`: why it had stopped, when the message started it again. The tool says so.
- The outcome of a helper out of turns, or failed, that a message can continue, ends with: `send_message to x continues
  it where it stopped`. Not when its token or money cap is spent (it is refused today).

## 7. Shared patterns

"A wait that ends hands over what it waited for" goes into `product/patterns.md`: used by `join` now, by background
commands next (`Fmy5kymq861`).

## 8. Tasks

1. **History** (alone): `orrery-session` (`algebra.rs`, `conformance.rs`, `tests/`), `orrery-ext-session-sqlite`
   (`lib.rs`, `read.rs`, `tests/`), the stores of `orrery-eval` and `orrery-orchestrator`.
2. **Report and going on**: `orrery-agents` (`lib.rs`, `report.rs`, `tools.rs`), `orrery-harness` (`build.rs`),
   `orrery-host-rpc` (`broker_bridge.rs`), `orrery-cli-core` (`control.rs`), `ext-sdk` (`ctx.mjs`, types).
3. **Docs**: agents pages, SDK reference, CHANGELOG, patterns.

1 and 2 share no file.

## 9. Targets

- Tests seen failing first: order of a fork (3 + 2 rows); fork of a summarised conversation; a later summary of the
  parent changes nothing; an old fork with low numbers; no call without its result in a fork; wait dropped before the end, and after the end but before it is
  read: one report, main busy and idle; Esc: no report; connection closed; typed command dropped; message to a helper
  out of turns, failed, stopped by the person (from the person, from an agent), and one whose parent was stopped.
- Speed: a view over 2,000 rows is no slower than today (within 5 %).
- Security: an agent cannot restart what a person stopped; `leave` and `resumed` give no new right.

## 10. Way back

Revert the commit. Forks made meanwhile have higher numbers, which the old code reads in order.

## 11. As built

Look first at `Agents::leave`, `hand_over` and `may_continue` (`orrery-agents/src/lib.rs`), then `effective_mark` (`orrery-session/src/algebra.rs`).

| Item | Files |
|---|---|
| History `Fmy4xch0z3t` | `orrery-session` (`algebra.rs`, `conformance.rs`, `trait.rs`, tests), `orrery-ext-session-sqlite` (`lib.rs`, `read.rs`, tests), the stores of `orrery-eval` and `orrery-orchestrator`, `settled` in `orrery-agents/src/lib.rs` |
| Report `Fmy5rpstrp5` | `orrery-ext-sdk/src/guest.rs`, `orrery-agents/src/lib.rs`, `orrery-harness/src/build.rs` (`Joining`), `orrery-host-rpc/src/broker_bridge.rs`, `ext-sdk` (`rpc.mjs`, `ctx.mjs`, types, test) |
| Going on `Fmy5rpsob3j` | `orrery-agents` (`lib.rs`, `report.rs`, `tools.rs`), `build.rs` |

Different from the design:
- No note in the agent's view when a message starts it again: the person sees it work.
- The report's line reads "a message to x continues it where it stopped", without naming the tool: a person reads it too.
- Seen failing with the old behaviour put back: every new test of the three items. Two messages at once to an idle helper lost one of them, three
  times of three. Not reproduced: the race between the end of a helper and the end of its wait, closed by reading the state again under the lock.
- Speed: a view over 1,600 passes takes 0.12 to 0.15 ms, 0.11 to 0.14 before (optimised store, two runs each): no difference beyond the noise.

- Found by the test in the real program (`orrery-cli/tests/agents.rs`, `an_agent_that_outlives_its_call_still_reports`): a tool an extension registers
  at start, as `agents.spawn` is, never heard that its call was cut. `orrery-ext-sdk/src/guest.rs` now ends what it asks of its agents.

After the review (three fresh readers), fixed, each with a test that fails without it:

- A router's redirect no longer lets the person's message continue another agent, one they stopped.
- Main is told once per run of an agent that it goes on, however often its wait is cut.
- The agents a cut call started and had not waited for yet report too, and no longer keep the tree open.
- A report unread at Esc wakes nobody.
- An agent stopped while it was idle is refused or runs again; the message is never lost.
- The run opened for a typed command ends `completed` when its call is cut, so a quit carries its agent on.

Also: a message to an agent whose run is just ending is refused with "send it again" (not tested: the gap is a few microseconds), and a spawn reads its
creator's rows shared, not copied.

Second reading, both approve. Also taken: an agent stopped by name while something waited for it is told to main; every agent of a cut call that still
works is named, not only the one waited for.

Tried in the real terminal (ConPTY, `toolTimeoutMs` 500, a reviewer that takes 14 s): the call fails, the footer keeps "1 agent", the report starts main's
next turn and main answers. Found on the way, and filed: an `agents` extension added with `orrery install` does not load.

Docs: `use/sub-agents.md` (new), `extend/first-extension.md`, CHANGELOG, decision 0204 (proposed), `patterns.md`. No clip: the change shows only with a
helper that works longer than five minutes. No mockup: no element is new.
