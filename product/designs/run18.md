# Run 18: it calls you when it needs you, and only then

Items: `Fmy5kymb14a` (the status agents already send), `Fmy5pzgb0l4` (a question stays until it is answered), `Fmy4x8q1bpj` (our own prompts ring),
`Fmy4xf2sfaw` (a session stops saying working after Esc or an error, and our own agent shows its state).
`Fmy5nigmn2b` (looking away) left the run: commit 89db0d22 of this branch already did it.

## 1. Problem

**Who:** someone with several agents open, in the desktop app or in terminals, who looks at the dots and the Needs you list to know where to go.

**What happens today** (read in the code):

- One flag and one question per terminal (`orrery-node/src/terminal/signals.rs`). Any `working` clears both, so a tool or a sub-agent that ends beside an open
  permission prompt takes the session out of Needs you while the prompt still waits.
- Claude Code reports a prompt, a tool, a permission and the end of a reply. After Esc or a failure nothing is reported, and the session says working until the next prompt.
- Orrery's own agent prints a bell and a notification when a turn ends, which the node reads as "needs you". It prints nothing when it asks a permission or a question.
  It never says working.
- A permission in Orrery's own agent is refused after 60 seconds. With nothing that rings, the person comes back to work that stopped.
- An agent that prints the status record OSC 7501 is not understood: the node reads the bell, OSC 9;4, 9 and 777, and keeps 1024 bytes of a sequence.

**Limits:** the state never answers a question by itself, whatever a program prints; no polling; an older node, client or CLI keeps working; `run -p` still refuses at
once; Windows, macOS and Linux. Only Claude Code and pi can be tried here.

**Done:** with a real Claude Code, a permission prompt stays in Needs you while another tool ends, and Esc leaves working within a second. Orrery's own agent shows
working, needs you when it asks, and done, and it rings when it asks and the window is away. A program that prints the record shows each of its states.

## 2. Patterns found (read 2026-12-28)

| Candidate | Fits | Does not | Used by |
|---|---|---|---|
| **A. [OSC 7501](https://www.superlogical.com/rex/docs/build/program-status)**, revision 0.4 of 2026-10-10 | One record says idle, working, blocked with its kind, done or error; plain output, no process per report | Still a proposal. Claude Code and pi send it only after a probe, and the console of Windows breaks the answer (another terminal measured it; seen here too) | Sent by [Codex](https://github.com/openai/codex/blob/main/codex-rs/tui/src/terminal_program_status.rs) (no probe), [pi](https://github.com/earendil-works/pi/blob/main/packages/tui/CHANGELOG.md) 1.1.0 (`PI_PROGRAM_STATUS=1` skips the probe), Copilot, Claude Code 2.1.295. Read by several terminals |
| **B. Hooks** (what we have for Claude Code) | Exact, works on Windows, says main agent or sub-agent (`agent_id`, 2.1.69) | One launcher at a time; `Interrupt` needs 2.1.335 | Another terminal keeps hooks above the record |
| **C. OSC 9;4 and the bell** (what we have for the others) | Already read | Cannot say question, error or permission | Copilot, our own client if it sends them |

**Choice: A for programs that send it without a probe, B stays for Claude Code, C as the fallback.** Hooks above the record above 9;4, 9, 777 and the bell, as other terminals do. No probe in this version.

**What others met, to avoid:** Claude Code says done twice ([115871](https://github.com/anthropics/claude-code/issues/115871)); an invalid id read as the main record cleared
everything ([ghostty 14790](https://github.com/ghostty-org/ghostty/issues/14790)); the order of the record against text is not safe on an old Windows console, among records it is
(inferred, not measured).

**Open, to test before the build:** whether Esc at a permission prompt fires `Interrupt` (the docs say yes, another product's notes say no hook fires); whether an older Claude Code
accepts an unknown hook name in `--settings`.

### Tried on this machine (Windows 11, 2026-12-28), no paid call

The real programs in a pseudo console against a fake API on localhost, with their own empty settings folders.

| Program | Did | It reported |
|---|---|---|
| Claude Code 2.1.358 | Esc while it answers | `Interrupt`, reason stop, 0.4 s after the key |
| | Esc at a permission prompt | `Interrupt`, reason permission_denied (so those notes do not hold here) |
| | an API error | `StopFailure`, no `Stop` |
| | a permission prompt | `PermissionRequest` at once, the `Notification` 6 s later |
| | a sub-agent's tool ends beside the prompt | `PostToolUse` with an `agent_id`: **the bug, the prompt is still on the screen** |
| | in our terminal, any time | the probe `7501;?` once, and no record |
| Claude Code 2.1.334 | `Interrupt` in `--settings` | **a Settings Warning dialog that stops every start** |
| pi 1.12.0, `PI_PROGRAM_STATUS=1` | start, reply, Esc, error, exit | `idle`; `working`, `done`; `working`, `idle`; `working`, `error` with its message; `clear` |

## 3. Impact

- **Code:** `orrery-node` (`terminal/signals.rs`, `wire.rs`, `mod.rs`, `pty.rs`, `cmd/node.rs` notify), `orrery-proto` (`terminal.rs`), `orrery-ext-api` (one launcher field),
  `orrery-cli-core` (`args.rs`), `clients/ratatui` (status, bell), `clients/app` (`extensions.rs`, `notify.rs`, `panels.tsx`, `terminal.tsx`),
  `clients/desktop/ui/needs.tsx` (one sentence), the launchers `claude-code` and `pi`.
- **Data:** none kept. **Wire:** optional fields only; an older node ignores `env` and an older client shows a question without its words.
- **Manifest:** `env` is new, and an older Orrery refuses a manifest with an unknown key, as with `answers`: the pi launcher ships with this release.
- **Decisions:** amends 0151 (§5 to §8) and 0173 (§1) with a proposed 0205. No invariant touched.
- **UX:** no new screen. The row of Needs you says more.
- **Already there:** the tab of Orrery's own agent in the desktop app shows its real state (`bits.tsx` `markOf` reads the tab's status), so nothing to do for it.

## 4. Options (1 to 5: solves, fits, fast, safe, simple, undo)

| Question | Option | Score | |
|---|---|---|---|
| Esc in Claude Code | the `Interrupt` hook | 5 3 5 5 4 4 = 26 | stops every start of a version before 2.1.335 with a dialog |
| | that hook, only for versions that know it | 5 2 4 5 1 3 = 20 | a version rule in the manifest, and no `detect` on another machine |
| | **the Esc or Ctrl+C that ends the turn, read by the node** | 4 5 5 5 5 5 = 29 | works with every version and on every machine; wrong for a moment when Esc closes a menu |
| A tool ends beside a question | ignore reports with an `agent_id` | 4 3 4 4 3 4 = 22 | needs the whole hook input, which may be cut; misses parallel tools of the main agent |
| | **a question stays, without Allow** | 5 5 5 5 5 5 = 30 | Allow and Deny go, Open stays |
| Our own client says its state | OSC 9;4 | 3 5 5 5 5 5 = 28 | cannot say that it asks |
| | **OSC 7501** | 5 4 5 5 4 5 = 28 | the same reader as for the others, and other terminals understand it |
| pi's setting | the node sets it for every terminal | 4 1 5 4 5 3 = 22 | a product's name in the core |
| | **`env` in the launcher** | 5 4 5 4 4 4 = 26 | general, data only |
| The 60 seconds | leave it | 1 5 5 5 5 5 = 26 | it rings, and still refuses before the person is back |
| | 10 minutes while someone who can answer is attached | 5 2 4 4 2 4 = 21 | an extension's call is cut at 305 s, a container cannot sleep, editors follow the same number: **an item of its own** |

## 5. Decision

The bold rows. We give up: Allow on a question after another tool of the same agent ended; the record from Claude Code; an exact end for Esc.

The wait of 60 seconds stays in this run. Its prompts ring from now on; the longer wait is a new item, a part of `Fmy4x8q1bpj`.

## 6. Design

Changed after a fresh agent attacked it (section 11).

### 6.1 One reader of state: `Signals` (orrery-node)

- **A question** (`question: bool`, replacing what `open()` derives) begins with a hook's needs-you or a `blocked` record. It ends with an answer, `done`, a failure, the
  end of the process, or the next record (a record replaces the one before it). Typing ends a hook's question, except keys that only move (arrows, Home, End, paging, Tab);
  typing never ends a record's question, because its program says itself when it is over.
- **A hook's `working` beside a question:** the state stays needs-you, `working` is kept for later, and the ask becomes kind `question`: its words stay, Allow and Deny go. A
  permission that arrives beside an open question is kind `question` too: which of the two is on the screen is not known. Text sent to it may be forced, as for a maybe.
- **A bell** beside a question is ignored. A bell alone is as today, and a `working` clears it.
- **A failure** (`failed()`): needs-you with no question, and the last report is forgotten. Typing or a `working` clears it.
- **Esc or Ctrl+C** (exactly `1b` or `03`), typed or sent as an answer, on the `hooks` route while `working` was the last report: the last report is forgotten, so the state is
  `running`. Nothing is announced. A later `working` puts it back.
- **OSC 7501**, only on the `osc` route, parsed as revision 0.4 says: pairs `key=value` split by `:`, a malformed pair skipped, unknown keys ignored, the last duplicate wins, an
  unknown `state` drops the report. **A report with an `id` is dropped, valid or not.** `working`, `done` as they are; `idle` and `clear` are `running`; `blocked` is a question
  with its `msg` (base64, cleaned) or, without one, the words of its kind; `error` is a failure.
- **After the first record** the bell, OSC 9, 777 and 9;4 of that terminal are ignored, until `clear` or a shell's prompt mark (`133;A`), which also drops `working` and a question.
- **A sequence** is kept up to 4096 bytes; a longer 7501 is dropped whole.
- **`blocked` never offers Allow:** its ask has the new kind `question`, and Allow needs `permission`, which only `orrery node notify` can set.
- **Words from a program** lose control characters and the marks that change direction or have no width, and stay at 300 characters.

### 6.2 The hooks of Claude Code

`StopFailure` runs `orrery node notify --state failed`. On the wire: `needs-you` with `failed: true`. No `Interrupt` (section 2).

### 6.3 pi

`env = { PI_PROGRAM_STATUS = "1" }` in the launcher; `terminal.open` takes `env`. The node applies it before its own variables, so `ORRERY_*` always wins. The manifest refuses a name that
is not letters, digits and `_`, that is `PATH` or starts with `ORRERY_` (without case, as Windows reads names), and a value with a NUL.

### 6.3b The app

`terminal.tsx` stops setting needs-you on a bell and stops clearing it on typing: the node does both and says so. `notify.rs` tells again when the question changes (its id), not only
the state. The row without words says `A permission, a question or a reply that failed`.

### 6.4 Our own client (ratatui)

One function says the state from what the app holds (a consent bar or a question, a turn that runs, how the last one ended) and an effect is sent when it changes: `idle`,
`working`, `blocked:kind=permission|question`, `done`, `error`, `clear` at exit. No message: a command can hold a secret. When a question opens and the window is away: the bell and
`Needs approval · <tool>` or `Asks you a question`.

### When a part fails

An unreadable record changes nothing. A program that dies without `clear` in a shell: the prompt mark ends it when the shell sends one, else the state stays (as with 9;4 today). A hook
that cannot reach the node changes nothing.

## 7. Shared patterns

"One reader of a terminal's state" goes to patterns.md: every route ends in `Signals`, with its order (hooks, the record, 9;4 with 9 and 777, the bell).

## 8. Tasks (three parts, no shared file)

1. **Node:** `orrery-proto/terminal.rs`, `orrery-node/src/terminal/*`, `cmd/node.rs`, `cli-core/args.rs` (`failed`), their tests.
2. **Our client:** `clients/ratatui`, its tests.
3. **Launchers and the app:** `orrery-ext-api`, the two `orrery.toml`, `clients/app` (`extensions.rs`, `notify.rs`, `panels.tsx`, `terminal.tsx`), `needs.tsx`, their tests.

Then docs, decision 0205, the changelog and patterns.md (main agent).

## 9. Targets

- The table of section 2, run again on the real node: Claude Code keeps needs-you while the sub-agent's tool ends, Esc shows `running` within a second, an API error shows needs-you.
- pi in our terminal shows running, working, done, running after Esc, needs-you after an error.
- `orrery` in our terminal shows working, needs-you when it asks, working after the answer, done, and it rings only while the window is away.
- 20 MB of output is read by `Signals` no slower than today (within 5 %). No timer, no poll.
- Any printed text, a hostile one included, never gives an ask of kind `permission`; 100,000 random sequences do not panic.

## 10. Way back

Take the 7501 branch out of `Signals::read` and the pi launcher's `env` line: the bell and OSC 9 work as before.

## 11. The attack, and what it changed

Fixed in the design: the app's own bell and typing rules; keys that only move; a second question with no notification; a failure that turned to working on the next key; `clear`
gives the bell back; Allow for a second permission; `PATH` and the case of names in `env`; the wait taken out.

Kept, as limits to document: a hook sent just before Esc can land after it, and the session says working until the next report; a hostile file printed once can silence the bell of
its terminal until `clear` or a prompt mark; any program in a terminal can run `orrery node notify`, as today; `StopFailure` needs Claude Code 2.1.78 (from its changelog; not
tried on an older one), and both launchers ship with this release.

## 12. Built, and what was measured

**Differences from the design:** a second permission beside an open one was answerable by an old test, which now follows 6.1. `say_status` keeps `idle` for a panel the person opened
themselves (`/model`, `/extensions`). The notification says `Needs your approval`, not the tool. A prompt question of the terminal client stays silent to other terminals than those that know
OSC 7501 or OSC 9.

**The real programs in a real node of this build** (`terminal.open` with the shipped launchers' `args`, `state` and `env`; a fake API on localhost, which got every request):

| Program | Did | The node said |
|---|---|---|
| Claude Code 2.1.358 | reply | working, done |
| | Esc while it answers | running, in the same 0.1 s |
| | an API error, then a key | needs-you, running |
| | a permission, then a sub-agent's tool ends 2.5 s later | needs-you with Allow, needs-you without; two arrows change nothing; `1`: working, done |
| pi 1.12.0 | reply, Esc, error, exit | working, done; working, running; needs-you; exited |
| `orrery` with a fixture | a permission, `y`, exit | working, needs-you "Asks for a permission", working, done, exited |

**Speed**, `Signals::read` alone, optimised, 20 MB with an escape sequence every 90 bytes, median of 15, two runs: titles 54 to 61 ms before, 36 to 41 ms now; records 86 to 92 ms before,
82 to 87 ms now. It jumps over plain text.

**Not tried:** Codex, Copilot and OpenCode (not installed here); macOS and Linux; the desktop window by eye (its views run in tests).

**Files.** `Fmy5pzgb0l4`, `Fmy5kymb14a`, the Esc and failure of `Fmy4xf2sfaw`: `orrery-node/src/terminal/{signals,wire,mod,pty}.rs`, `cmd/node.rs`, `orrery-proto/src/terminal.rs`,
`orrery-cli-core/src/args.rs`, `orrery-ext-api/src/manifest.rs`, the launchers `claude-code` and `pi`, `clients/app` (`extensions.rs`, `notify.rs`, `panels.tsx`, `terminal.tsx`, `state.ts`),
`clients/desktop/ui/needs.tsx`. `Fmy4x8q1bpj` and our own agent's state: `clients/ratatui/src/{app,host,terminal}.rs`, `app/keys.rs`. Docs: launchers, desktop, permissions, cli.
Mockup: `design/desktop/desktop.dc.html` (one sentence).

## 13. What the review found, and what changed

Three fresh reviewers (quality, performance, security).

| Found | Now |
|---|---|
| An Allow that went was not told to the open app: the button stayed and was refused | `Live::mark` compares the kind too; the test reads the frame |
| Allow survived arrows, Tab and, beside status records, any key or its own answer | Any key takes it away; an answer is typed once |
| A program killed while it asked stayed in Needs you for good | Ctrl+C ends it; the rest is a written limit |
| `/skill:` and `/mods:create` counted as panels: no ring, no `done` | They are prompts |
| The next permission in the place of the last one was not announced | The record says working, then blocked |
| `/model` after a reply turned done into idle; another client's panel rang; a read-only client kept its effects | Fixed |
| A program that keeps asking filled one notification with its own name, every 2 seconds | One entry per agent, and 10 seconds between two questions of one that still waits |
| A client that reads nothing kept every state frame | The waiting one of a kind is replaced |
| A NUL in an `env` value could name another variable on Windows; more invisible characters | Refused; dropped |
| A printed file could put any words in a notification | They follow `It says:` |
| `automate/wire.md` was not updated | It is |

**Left, with the reason:** a stray letter beside an open prompt ends its question (older; the node cannot see whether a prompt took a key). Printed text can still mute a terminal's bell
until `clear`, a shell prompt or Ctrl+C: one source at a time is the rule. Sending text to an agent that asks by record shows the confirmation before the node refuses it. An ask alone
sends the views their state again.

**Second round.** Quality did not approve at first: Ctrl+C left a killed program on working. It now ends a record's question and what was said before it, and changes nothing while the program works
(the shell's prompt mark does). Also changed: a question that comes too soon is told when the 10 seconds end, not dropped; the terminal client says working before every question; only state
frames replace a waiting one, sizes keep their order. **Left:** a program that flips between working and asking is announced each time (as before this run); a run typed in another client ends as idle here.

**The merger (B12):** every suite run, no failure from this run. It found three texts that disagreed, corrected since: a failed reply beside an open question leaves the question (6.1 above says it ends it; the
code is right, because the failure is another agent's), the notification's mockup says `Needs your approval`. New flaky test, not ours: `node_sessions.rs:1281` ("a turn is running" just after the first one).

**Look at first:** `Signals::say`, `ask` and `typed` in `orrery-node/src/terminal/signals.rs`, then `say_status` in the terminal client. **To take it out:** section 10.
