# Run 17 · The agent reads and searches exactly what it asked for

Items: `Fmy5ki9k7vj` (any part of a file), `Fmy5kmi4dke` (search one file, page a read), `Fmy5kyn3w4y` (say which arguments were ignored).
Left out: `Fmy5l3gokxy` (say what an empty search skipped). It needs a new field on a listing, so the wire and both SDKs change.

## 1. Problem

**Who:** someone whose agent must quote or change a line in the middle of a long file, most of all on a local model with a small window, or in `orrery run -p`
where a shell command is refused.

**What happens today:**

- `read` takes a path and a number of bytes from the start. A longer result is cut to 10% of the window: its first and last parts stay. The message says
  "read parts of it with your tools", and no tool can.
- `grep` on a file, on the kept copy of an output, or on a folder that is not there answers "no match".
- An extension that reads a file in pages gets the first page each time.
- `grep` with `glob`, or `read` with `offset`, runs as if the argument was not there, without a word.

**Limits:** nothing past the call's 1 MiB in memory; no new permission; a path that may not be read is still never named; the
result of a read that fits today does not grow for nothing; Windows, macOS and Linux.

**Done:** with a 32k window, `run -p` and no shell, an agent quotes lines 700 to 720 of a 60 KB file, and of a kept output; `grep` on that file finds a line
of its middle; a wrong path is an error; an argument that was ignored is named in the first line.

## 2. Patterns found

Checked 2026-12-28, read in source by a research agent, not run:

| Product | Arguments of read | Says when it cuts | Missing path in a search |
|---|---|---|---|
| [opencode](https://github.com/anomalyco/opencode/blob/dev/packages/core/src/tool/plugin/read.ts) | `offset` (line, from 1), `limit` (lines) | names the next offset | an error |
| [Claude Code](https://code.claude.com/docs/en/tools-reference) | `offset`, `limit` (lines) | names both arguments | an error |
| [Pi](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/src/core/tools/read.ts) | `offset` (line, from 1), `limit` (lines) | `Showing lines A-B of T. Use offset=N to continue.` | an error |
| [Gemini CLI](https://github.com/google-gemini/gemini-cli/blob/main/packages/core/src/tools/read-file.ts) | `start_line`, `end_line` | names the next `start_line` | an error |

- Line numbers in front of each line cost others bugs: they end up in edits (opencode
  [#56096](https://github.com/anomalyco/opencode/issues/56096), Claude Code [#23741](https://github.com/anthropics/claude-code/issues/23741)). Pi and Gemini
  CLI print none, and say the range in one line.
- In Orrery: the wire already carries `offset` on a broker read, and a node's own broker (`orrery-node/src/ext_calls.rs`) already uses it.

**Choice:** `offset` and `limit` in lines, no numbers, one line at the end that names the next call.

## 3. Impact

- **Files:** `orrery-broker` (open at an offset), `orrery-harness/src/broker.rs`, `ToolBudget` in `orrery-tools`, `orrery-ext-api`, `orrery-host`, the wire and
  both SDKs (one more field), `orrery-kernel` (`output.rs`, `turn.rs`), the built-in tools.
- **People:** `limit` of `builtin.read` changes from bytes to lines. Only a model passes it: no code, example or page in the repo does.
- **Extension authors:** `ctx.fs.read` with an offset starts to work as documented. `ctx.fs.list` on a file or a missing folder rejects; it answered an empty
  list. `ctx.budget.result_bytes` is new and optional.
- **Decisions:** 0119 §1 stays: capped where it enters the log, the whole kept in a file. No invariant is touched. Nothing new on screen.

## 4. Options

Scores: solves it, fits the code, performance, security, simple, easy to undo.

| Option | Score | Why |
|---|---|---|
| A. The kernel tells a tool how much the model reads; `read` sizes its page to it | 5 4 5 5 3 4 = 26 | A page is never cut in its middle, on any window |
| B. `read` pages at a fixed 50 KB, as opencode and Pi do | 2 5 4 5 5 5 = 26 | On a 32k window the cap is 12.8 KB: the page is cut in its middle again |
| C. A larger cap for `read` | 1 5 2 5 5 5 = 23 | Fills small windows, which decision 0119 ended |
| D. New names (`start_line`, `lines`), `limit` stays bytes | 3 4 5 5 3 4 = 24 | Models send `offset` and `limit` as lines from habit: `limit: 20` would give 20 bytes |

**A**, with the names of the table in section 2. B ties on points and fails the case the item is about.

## 5. Decision

`offset` and `limit` are lines. The kernel passes `result_bytes`: what one result may be before it is cut, counted as the kernel counts it (its JSON, in bytes).
We give up: line numbers in front of lines, a byte limit, and paging inside one very long line.

## 6. Design

**Broker.** `read` opens the file, seeks to `offset`, then reads as today; `eof` and `total` are of the file. Past the end: no bytes, `eof`.
`offset: 0` does not seek, so a pipe reads as today.
`list` asks the rules as the caller of the call, as a read does. "Open" below means the rules allow both the root and what is in it:

| The root | Answer |
|---|---|
| Missing, open | `Io`: no such file or folder |
| A file, open | `Io`: it is a file, not a folder |
| The system refuses it, open | `Io`: the system's reason |
| Any of these, not open | `Io`: it is not there, or this call may not read it |
| Listed, nothing to name, and nothing in it may be read | The same words |
| Listed, nothing to name otherwise | An empty list, as today |

The last two are decided after the walk: a grant deeper down still lists. A folder below the root that cannot be listed is still skipped.

**Kernel.** `ToolBudget.result_bytes: Option<u64>` = `output_cap() * 4`, worked out once per call, carried by `tool/call`. A
host of this version always sends it, `output_bytes` when nothing cuts (MCP, workflows, tools registered after load). So `None` means an older host, which
also ignores `offset`: the tool then reads one piece, and says that the rest needs a newer Orrery. The cut of any other output ends at a line, and says which lines are left out: `Lines 213 to 940 of 1100 are left out. The whole
output is in <path>: read it with offset 213.` One long line has no such sentence. A structured result is
kept and cut as indented JSON, so it has lines. The line left by a cleared read says its `offset` and `limit`.

**read.** A reader shared by `read` and by `grep` on one file goes through the file in pieces of `output_bytes`, yields whole lines with their numbers, holds one piece
and at most 1 MiB of one line, and looks at the cancel between pieces.

| Case | Answer |
|---|---|
| The whole file fits | The file as it is, nothing added |
| Part of it | The lines, then `[lines 700 to 720 of 1843. For more: offset 721]`. The total only when the file was read to its end |
| One line larger than a page | Its first part, then `[line 7 is too long for one result: only its start is shown. For more: offset 8]` |
| `offset` past the end | A failure: `the file has 3 lines` |
| An empty file | `[the file is empty]` |
| The page ends the file | `[lines 1700 to 1843 of 1843]`, without a next offset |
| `offset: 0`, `700.0` | From line 1, and 700 |
| `limit: 0`, a negative or broken number | A failure that says what it takes. Never ignored |

The page is measured as the kernel measures it: after decoding, as JSON, with its `{"text": …}`, the last line and the `[ignored: …]` line in it.
Line ends are kept as they are, so a copy of the text works in `edit`.

**grep.** When `list` fails, the path is read as one file: if that works, the whole file is searched, in pieces. If not, the error of `list` is the answer. A binary
file says that it is not text. A line over 1 MiB is searched in its first 1 MiB, and that is said.
A folder pays nothing for this. `glob` on a file is the error.

**Ignored arguments.** Checked once, in `call`, against the names in the tool's own schema. The tool runs, and its result begins with
`[ignored: grep takes no glob. It takes pattern, path, max_matches]`. Two are refused, because ignoring them does something else than asked: `append` on `write`, and
`background` or `run_in_background` on `bash`. `description` on `bash` is taken without a word: models trained on other tools send it each time.

**Failures.** A file that changes between two pieces gives lines from both versions, as any reader. A cancel ends as today.

## 7. Shared patterns

New: `result_bytes`, for any tool that pages. The line reader is private to the built-in tools.

## 8. Tasks

Three parts that share no file. The third is written beside the others and compiles once they are in:

1. **Broker:** `orrery-broker/src/{fs,lib}.rs`, `orrery-harness/src/broker.rs`, `orrery-ext-api/src/testing.rs` (the mock answers the same), their tests (`tests/broker*.rs`).
2. **Budget and cut:** `result_bytes` from `orrery-tools` to both SDKs, `orrery-kernel/src/{turn,output}.rs`, `orrery-harness/tests/builtin.rs`, their tests.
3. **Tools:** `orrery-ext-tools-builtin`, then the docs, the changelog and a test in the real program.

## 9. Targets

- Broker: a 3 MiB file read in pages equals the file; an offset past the end; a missing root, a file as root, a denied root that exists and one that does not
  give the answers of section 6, the last two with the same words.
- Real program, a 32k window, `run -p`, no shell: lines 700 to 720 of a 60 KB file arrive whole; the same from the kept copy of an output, with the call its
  cut names; a file read page by page by following the last line equals the file; no page is cut by the kernel, on 8k, 32k and 200k windows, with text full of quotes and
  accents.
- `grep` on a file finds a line of its middle and one past 1 MiB; a wrong path is an error; a folder is searched as today.
- Each case of the two tables in section 6 has a test.
- Speed: reading a 60 KB file and searching a folder of 2,000 files stay within 5% of today. Memory: at most two pieces and one line for a 100 MiB file.
- Security: a denied path gives nothing away, for a sub-agent with fewer rights too: no size, no kind, no existence.
- An older host (no `result_bytes`, `offset` ignored): one piece, no loop.

## 10. Way back

`offset` and the new messages are in the built-in tools alone. `result_bytes` is optional on the wire: an older extension ignores it, an older host leaves it out.

## 11. Limits, for the docs

- Text inside one line longer than a page cannot be paged: a shell command can.
- Each page of a file is found from its start, so paging through a very large file gets slower towards its end.
- A file over 1 MiB is read in several pieces. A rule that asks, asks for each one, unless you answer "always".
- With `--state-dir` outside the project, the kept copy of an output is outside what the rules allow by default, so `run -p` refuses it.
- A `tool.after` hook that adds text can make a page too large, and it is cut again.

A fresh agent attacked this design on 2026-12-28. Its findings are in the text above. Left out on its advice: numbers sent as text, which the schema check
refuses before a tool sees them.

## 12. Built, and where it differs

| Item | Files |
|---|---|
| Read any part of a file | `orrery-ext-tools-builtin/src/{files,lines}.rs`, `orrery-broker/src/lib.rs`, `orrery-harness/src/broker.rs`, `orrery-kernel/src/{output,turn}.rs`, `result_bytes` in `orrery-tools`, `orrery-ext-api`, `orrery-host`, `orrery-host-rpc`, `orrery-ext-sdk` and the Node types |
| Search one file | `orrery-ext-tools-builtin/src/search.rs`, `orrery-harness/src/broker.rs`, `orrery-ext-api/src/testing.rs` |
| Ignored arguments | `orrery-ext-tools-builtin/src/lib.rs` |

- **The cut counts JSON bytes, as the cap does.** It counted characters, so text full of accents or quotes stayed over its limit. Its two parts never overlap now.
- **A part of a cut stays cut inside a line** when ending at a line would lose more than half of it. That line counts as left out.
- **`list` now asks as the caller of the call,** its scope and its extension's denies included. It asked as the session.
- **`grep` on one file stops** once its matching lines reach the call's output limit, and says so.
- **`append: false` and `background: false` are only named as ignored:** they ask for what the tool does anyway.
- **`timeout_ms: 0`, `max_matches: 0` and `max_results: 0` mean what they meant before.** A call that worked keeps working.
- **A root under a rule that asks** gets the words for a hidden one: a listing never asks.

**After the review** (three agents, 2026-12-28; quality and performance found nothing that breaks, security one serious problem of this change):

- **Indented JSON is held to 4 MiB.** A result nested deep would have grown a hundred times. Past that it stays compact, on one line.
- **A cut leaves room for its own note and path,** so it stays under the cap at a window of 8k too. A cleared result is kept indented, as a cut one.
- **A line longer than 1 MiB is no longer read to its end** to say its length. The note says it is too long, without a number.
- **A scan stops at three quarters of the call's time** and answers what it has. It would have been cut off with nothing.
- **A folder a rule names itself, and a path below a hidden file,** get the words for one that is not there.
- **No room for even one line** is an error that names `tools.outputMaxTokens`.

**Kept as it is:** each page is found from the start of the file, and each MiB read is two audit lines. Remembering where a page ended needs a sure sign that
the file did not change, and the broker gives none. An extension with rules of its own costs its listings a second check per file: only then. A piece that
ends inside a character crosses to the extension as text and as base64, and the schemas are built on each call: both cost little.

**Measured,** the program of run 16 against this one, unoptimised, per call:

| | Before | After |
|---|---|---|
| `read`, 60 KB | 32.2 ms | 29.6 ms |
| `grep`, 2,000 files | 1,922 ms | 1,912 ms |
| `glob`, 2,000 files | 229 ms | 225 ms |
| `read`, last page of 98 MiB | not possible | 3.2 s |
| `grep`, one file of 98 MiB | "no match" | 3.7 s |
