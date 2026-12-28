# Run 13: trusting one command leaves the others as they were

Items: `Fmy5l9vpi4p` (big, P2), `Fmy5jpt9nqw` (P1, bug), `Fmy4x8pw788` (P2), `Fmy4xmerwuh` (P2, docs).

**Look first at** decision 0202 (proposed: it moves a default of the permission rules), then `orrery` with `allow = ["spawn(git *)"]`: `git status` runs,
`npm test` asks, `a` allows `npm test` and nothing else.
**Take it out again:** revert the run's commit. Nothing is stored in a new form. One person's old behaviour back: `shell = "listed"`.

## 1. Problem

Someone allows one command, as the docs and our own refusal tell them. From then on every other command is refused and not asked, so trusting one command
makes the agent less able. They asked for fewer questions and got a wall. Three more faults sit beside it:

- `spawn(cargo test *)` does not cover `cargo test` alone, so the rule from the docs does not allow the most common form of the command.
- `a` ("allow always") on one command allows **every** command in the workspace for the session, and `d` refuses every command.
- The page says in three places that a line no rule covers is asked. It is refused.

**Limits.** A `deny`, an `ask` somebody wrote, a managed layer, Orrery's own folder and `run -p` keep their answers. No new wire message. The page says what is
true. Someone who wants only the listed commands can say so.

**Done means:** with `allow = ["spawn(git *)"]`, `git` and `git status` run, `npm test` asks at a terminal and is refused under `run -p` with the rule that
would allow it; `a` on it allows that same line and asks for the next one.

## 2. Patterns found (read 2026-12-28)

| Who | A command no rule names | Order | "Always" keeps | `x *` covers `x` |
|---|---|---|---|---|
| [Claude Code](https://code.claude.com/docs/en/permissions) | asks | deny, ask, allow | the command, for the repository | yes |
| [OpenCode](https://opencode.ai/docs/permissions/) | asks | last match | the proposed pattern, for the project | yes |
| [Codex rules](https://learn.chatgpt.com/docs/agent-configuration/rules) | not stated | strictest wins | a rule in the user's file | not stated |
| Orrery today | refuses | deny, ask, allow | every command, for the session | no |

A closed list exists elsewhere as a mode (`dontAsk` in Claude Code). What we have already: the built-in rules are rules like any other, with their own source
name, and `consent` decides what an ask does. That is enough.

## 3. Impact

- `orrery-policy`: `engine.rs` (order, `always`, what is kept, the refusal), `match.rs` (a star at the end), `actions.rs` (one value).
- `orrery-config`: `merge.rs` (when the built-in ask goes).
- No manifest, wire, client or store change. The label `a allow always` stays: the bar shows the command, and that is now what is allowed.
- Docs: `use/permissions.md`, `reference/config-keys.md`, and every page that describes a narrow allow.
- Decisions: 0132 §2 and §8, 0198 §5 (amended by 0202, proposed). Invariants 1, 2, 11, 13 hold: every start is still checked and audited, and a sub-agent's own
  rules still only narrow.

## 4. Options

| | Solves | Fits | Security | Simple | Undo | |
|---|---|---|---|---|---|---|
| A. The built-in ask is kept and read last | 5 | 5 | 4 | 5 | 5 | **chosen** |
| B. Only better wording and docs | 2 | 5 | 5 | 5 | 5 | the wall stays |
| C. A new key `else = "ask"` | 3 | 3 | 5 | 3 | 4 | nobody finds it, and the default stays wrong |
| D. Last match wins | 4 | 1 | 1 | 2 | 1 | a later layer could undo a deny |

For `a`: (1) the exact line, chosen; (2) a new key for the exact line beside "every command": a new answer on the wire and in seven clients, and `a` stays a
trap; (3) a pattern made from the line: a guess about what is safe (`Fmy4xmec54y`, later).

## 5. Decision

A and (1). We give up one key that allowed everything for a session. It said "allow always" beside one command and did something else. Who wants it writes
`allow = ["spawn(*)"]` or starts with `--consent always`.

## 6. Design

1. **Order:** deny, written ask, allow, then the built-in `ask = ["spawn(*)"]`. Only that rule moves: the built-in asks for the git tools stay before
   `tool(*)`, or a push would be allowed.
2. **When the built-in ask goes:** a **managed** layer names `spawn` in an allow or an ask (its list stays closed), any layer says `shell = "listed"`, or a
   profile says `spawn = true` (which allows all).
3. **`shell = "listed"`**: only the commands your rules name; the rest is refused, never asked. It adds no rule and does not touch `tool(builtin.bash)`.
4. **`--consent always` with a list that names commands:** an unnamed command is refused, as today. The list is what the person allowed, and nobody is asked.
   The message says so, and does not advise the flag that was passed.
5. **`run -p` (`never`):** refused as today, and the message names the rule. When a list names commands it does not advise `--consent always`, which would not
   help.
6. **A star at the end after a space** covers the command alone, in allow, ask and deny: `git *` is `git` and `git x`, never `gitk`.
7. **"Allow always" on a command** is kept for the rule, the folder it runs in and the **exact line**. "Deny always" on the built-in ask: the exact line, in
   every folder; on an ask somebody wrote: the whole rule, as today. What is no command (a write, a tool, the network) is kept per rule, as today. A command
   that runs in a folder below the workspace says so in the question, since the same line can do something else there.
8. **An extension's own start** (0132 §8) is let past the built-in ask only when no rule names commands, as today. With a list it is **asked** like any other
   command, never started in silence: a manifest's `spawn` is one mark for all it starts, so it cannot tell its own program from another.
9. **A sub-agent's own list** stays closed: its rules only narrow.

Failure: a value that is not known fails at load and lists the four. A rule set reloaded in a session keeps no old rule: "always" is found by the rule's id, as
today.

**What is trusted:** the person's config, a trusted project's config. **Not:** the line the agent wrote. It is matched as text, whole, and chained lines still
need `spawn(*)` or an answer.

**What gets wider, in one place:** a command no rule names goes from refused to **asked**, never to allowed. Where a client is attached somebody has to say
yes. A node whose sessions nobody watches holds each such question for 60 seconds, and three of them put the session to sleep: there `shell = "listed"` or
`consent = "never"` is the setting, and the page says so.

**`listed`** is read apart from `allow`, `ask` and `deny`, so it can never end as one of them, and only `shell` takes it. With no `allow` that names a command
the shell tool is not offered, as when no rule names `spawn` today. Cloud's settings page does not offer it yet, and an older Orrery refuses the file and names
the key.

## 7. Shared pattern

"The built-in rules never outrank what a person wrote": `floor_spawn_ask` in `engine.rs` is the one test for it, used by the order, `always`, `check_typed`,
`check_own_spawn` and `explain`. The two copies of "what a mode does to an ask" become one function.

## 8. Tasks

1. `match.rs`: the star (`Fmy5jpt9nqw`), with the suggested rules checked against the lines they were made for.
2. `engine.rs` + `merge.rs` + `actions.rs`: points 1 to 5 and 8 (`Fmy5l9vpi4p`).
3. `engine.rs`: point 7 (`Fmy4x8pw788`).
4. The pages (`Fmy4xmerwuh`), decision 0202, `patterns.md`.

One person's work, in order: they touch the same two files.

## 9. Targets

- Tests, each seen to fail first: the table of point 1 for no rules, one allow, a written ask, a deny, managed, `listed`, sub-agent; the three consent modes;
  the star with `git`, `git status`, `gitk`; "always" for the same line, another line, another folder; own start.
- `orrery permissions explain` and a check agree on the rule for each; the consent mode is not a rule, so it says Ask where `run -p` then refuses, as today.
- A check of one command stays under 5 µs with 50 rules (measure before and after).
- No existing test of a deny, a written ask or a managed layer changes. One does on purpose: `spawn_floor.rs`, the unnamed command after a narrow allow.

## 10. What the attack changed

A fresh agent read the design against the code. Dropped: a silent start for an extension's program beside a list. Changed: the folder below the workspace, "deny
always" on a written ask, how `listed` is read, the messages that advised `--consent always` where it does not help. Written as limits: unattended nodes, Cloud,
an older Orrery. Kept as today: one answer holds for the sub-agents too, and a program started with arguments counts as the same line as the shell's.

## 11. Way back

Revert the commit. For one person: `shell = "listed"`.

## 12. As built

- `Fmy5l9vpi4p`: `orrery-policy/src/engine.rs` (order, `names_commands`, `in_mode`, the refusals), `actions.rs`, `parse.rs`, `handler.rs`;
  `orrery-config/src/merge.rs` (`lists_are_closed`). Tests: `orrery-policy/tests/unnamed.rs`, `orrery-config/tests/spawn_floor.rs`,
  `orrery-cli/tests/permissions_enforced.rs`.
- `Fmy5jpt9nqw`: `orrery-policy/src/match.rs` (`compile`).
- `Fmy4x8pw788`: `orrery-policy/src/engine.rs` (`Kept`, `settle_as`), `call.rs` (`below`, `place`).
- `Fmy4xmerwuh`: `docs-site/use/permissions.md`, with `reference/config-keys.md`, `extend/first-extension.md` and `extend/manifest.md`.
- All: decision 0202, `vision.md` section 5, `product/patterns.md`, the consent board (its text said "always" was a program; it never was).
- **Changed tests, on purpose:** `spawn_floor.rs` (an unnamed command is asked, not refused) and `folder.rs` (an answer given in the workspace does not hold in
  a folder below it).
- **Speed:** a check beside 50 rules went from 1.8 to 11 microseconds, because the list is now walked before the built-in ask. The line is folded and split once
  per check now: 4 microseconds.
- **The label** stays "allow always": the bar shows the command, and that is what is allowed. No client changed. The clip of the consent prompt shows a write,
  which behaves as before, so there is no new clip.

## 13. After the review

- **Fixed:** a sub-agent's or an extension's own ask let a command past a list under `--consent always`, and so did an ask about one part of a chained line
  (`Outcome::uncovered`). An organisation's list stays closed too. `orrery init` no longer writes `ask = ["spawn(*)"]`, which would ask again before what is allowed
  later. A refusal by a written ask says to change that ask. The folder of a command is named from where the session works, and the audit has it. A chained line is
  split once per check. The memory of an "always" keeps a digest, not the line.
- **Decided:** a closer layer can still add an `allow` to a closed list, as every layer always could: closing means "not asked", not "locked". A `deny` locks.
- **Decided:** where the list is closed an extension's own program is refused until its full path is allowed, as before. Letting it through would make
  "only what you name" untrue. The page says it for nodes that use Claude Code.
- **Left:** each layer's file is read once more at the start (small files), and the two roots of a command's folder are both resolved.
- **Speed at the end:** 3.6 microseconds beside 50 rules, 2.9 for a chained line.
