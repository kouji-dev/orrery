# Baselines and method · audit 2026-11-12

Numbers to compare against after a fix, and how to get them again. All measured (M) on `harness-v0.4.0`, Windows
x64, 20 logical cores. Index: [README.md](README.md).

## Baselines

| Metric | Result | How |
|---|---|---|
| Process start | median 35 ms | 35 ms | `orrery --version`, n=30, alternating, two rounds |
| Start through `cmd /c` | orrery 77 to 90 ms; git 73; Claude Code 2.1.322 96; Pi 0.85.1 473 | n=10 |
| One scripted turn | median 205 to 216 ms | 158 to 168 ms | n=15, alternating, two rounds |
| `ext list` / `session list` | 76 ms / 52 to 86 ms | n=5 to 15 |
| Extension install | `orrery install fixture` 1.9 s | timed once |
| Memory in a run | 73.9 MB working set, 16.5 MB private, 8 processes: orrery 23.6, 3 extensions 17.5, 4 `conhost.exe` 32.8 | process tree at 4 s |
| Threads | `orrery.exe` 32 to 37 | same sample |
| First request | 6,064 bytes; 830-character system prompt; 11 tools = 4,947 bytes; `max_tokens` 4096. About 1.5K tokens (E: bytes ÷ 4) | mock endpoint |
| Streaming | 1k chunks 233 ms, 4k 248, 16k 443, 64k 1,022: linear, about 12.5 µs a chunk | one answer as N text deltas |
| Passes in one turn | 10: 0.30 s; 40: 0.51; 160: 1.4; 320: 4.1; 640: 11.3; 1280: 36.5. Fit: 0.23 s + 6.3 ms·n + 17 µs·n² | one small `read` call per pass |
| CPU in that run | 1280 passes: `orrery.exe` 29.1 s of 37 s wall; fixture provider 3.8 s at 640 | per-process CPU time |
| Memory in that run | `orrery.exe` private: 25.2 MB at 160 passes, 29.2 at 320, 55.3 at 1280 | max private bytes |
| TUI idle, memory | host 10.2 MB, client 6.3 MB private, flat for 4 minutes, before and after one turn | sampled every 5 s |
| TUI idle, CPU | before a turn: about 5 ms a second per process. After a turn: client about 42 ms a second | same samples |
| `/extensions` or `/ps` open | host private +1.3 to 1.4 MB every 10 s (10.3 to 25.8 MB in 2 minutes); flat after esc, never released; host CPU about 38 ms a second | same samples |
| `/tasks` open | flat | same samples |
| TUI, 48 KB answer in short lines | client 3.5 s CPU over the turn; the screen keeps up | headless recording |
| TUI, same answer as one line | client 13.7 s CPU in 16 s; at 24 s the screen shows word 739 where the short-line run shows word 1542 | same |
| Sizes | zip 24,826,794 B; exe 70,530,048 B; extensions 4.8 to 11 MB each | `stat`, `du` |
| Disk after the runs | `sessions.db` 32.6 MB, `sessions.db-wal` 42.6 MB; `registry/quarantine` 30 MB beside `extensions` 30 MB | `ls`, `du` |
| Adoption | repository private, 0 stars; 1 to 3 downloads per platform binary per release, two of them this audit's | `gh api` |
| Size of the code | Rust 430,572 lines; 64 crates; 816 packages in `Cargo.lock`; 3,918 Rust test attributes | `git ls-files`, `wc`, `grep` |

## How each was measured

Every run used a separate `ORRERY_HOME`, a trusted empty workspace and `--provider fixture:<file>`. Nothing was sent
to a paid API. No helper script was added to the repository; these are the recipes.

- **Timing.** A script spawns the command n times and times each spawn with a high-resolution clock; it prints min,
  median, p90 and max. Run `git --version` and `node --version` the same way in the same minute: the machine's load
  moves every number together.
- **Scripted tool calls.** A fixture file holds one pass, one JSON object per line: `started`; `tool-use-start` with
  the tool's name; `tool-use-delta` with the JSON input as `json_fragment`; `tool-use-end`; `usage`; `done` with
  `stop: tool-use`. The fixture provider replays the file on every pass, so `[budget] maxTurns = N` in the test
  home's `config.toml` sets the number of passes. `maxTurns = 2` runs the tool once.
- **Streaming.** One pass of N `text-delta` lines, each about 24 characters, then `usage` and `done`.
- **The request.** A local HTTP server that answers `/v1/models` and one short stream and saves each request body.
  Run with `--provider openai-compat:mock@http://127.0.0.1:<port>/v1`. Answer `finish_reason: length` to see the
  cut-off path.
- **The TUI.** A headless terminal recorder plays keys into `orrery` and saves screenshots. Nothing takes focus. A
  screenshot is taken one step late: read the frame after the key, not at it.
- **Memory and CPU.** While a run or a recording plays, sample every process whose path is under the test folders,
  every 4 to 5 seconds: private bytes, working set, handles, threads, CPU time. Stop only those processes, by id.
- **Policy.** `orrery permissions explain '<call>'` beside the same call made through a tool.

## Limits

- Windows only. Process and memory numbers differ on macOS and Linux (no console host there).
- Timings move with machine load: the first session measured `orrery --version` at 189 ms under load, the second at
  38 to 50 ms. Compare within one run, never across days.
- The fixture provider answers in microseconds. A real model's seconds per pass hide most of the per-pass costs
  below 100 passes.

## After the fixes · 2026-11-13

Measured on a release build of the working tree that holds the fixes, beside the published 0.4.0, on the same
machine. Where it says "back to back", the two builds were run alternately in the same minutes, because the machine's
load moved every number that day (0.4.0 took 39 s, then 61 s, for the same run). Every row is in
[the checklist](checklist.md) with its command.

| Metric | 0.4.0 | After | How |
|---|---|---|---|
| Process start | median 27 to 31 ms | 28 ms | `orrery --version`, n=30, alternating, two rounds |
| One scripted turn | median 172 ms | 140 to 142 ms | n=15, alternating, two rounds |
| 640 passes in one turn | wall 10.7 s; host CPU 8.1 s | 3.1 s; 2.2 s | alternating |
| 1,280 passes in one turn | wall 35.2 s; host CPU 27.3 to 27.5 s; provider 7.8 to 7.9 s | 4.7 to 5.2 s; 3.7 to 4.0 s; 0.4 to 0.7 s | alternating, twice |
| A pass, as the turn grows | 17 ms at 640 passes, 27 ms at 1,280 | 4.3 / 4.8 / 3.8 / 3.8 / 3.7 / 4.0 / 3.7 ms at 320 / 640 / 1,280 / 2,560 / 3,200 / 3,840 / 4,334 (the window's end) | wall time over passes |
| Session store, cost of a pass | 2.3 / 3.9 / 10.1 / 24.5 ms at 200 / 400 / 800 / 1,600 passes (after the first round) | 0.64 / 0.68 / 0.71 / 0.98 ms | `pass_cost_scaling`, debug |
| Host memory after one turn | 23.1 to 23.4 MB at 160 passes; 53.6 to 54.2 at 1,280 | 18.2 to 18.4; 22.8 to 23.3; 42.0 at the window's end | max private bytes, alternating |
| Host threads | 32 to 37 | 16 to 17 in a long turn; 10 to 14 in the TUI, panels open or not | same samples |
| Handles after a panel was opened | 342 (162 before) | 158 (153 before) | handle count, by type, release build |
| Processes in a fixture run | host, 3 extensions, 4 console hosts | host, provider, tools, 1 console host | process tree |
| `max_tokens` asked | 4,096 | 8,192 with no window known; 16,384 for a 200K window | mock endpoint; unit test |
| `/ps` or `/extensions` open | host +1.3 to 1.4 MB every 10 s | 9.4 to 9.6 MB at every sample for 60 s; 10.6 at the last sample after closing | release build, sampled every 5 s |
| Idle TUI after a turn | client about 42 ms of CPU a second | about 4 ms | release build |
| Disk after long runs | `sessions.db` 32.6 MB with a 42.6 MB log | 3.6 to 3.9 MB with a 4.0 MB log | `ls` |
| `run -p` on a model that loops | until killed | stops at 200 passes, exit 3 | fixture |

### What the numbers do not show

- A turn is linear up to the model's window, which ends it: with this fixture at the 4,334th pass. Near 3,300
  passes the conversation crosses the clearing threshold, one whole request is sent, and the host's memory steps
  from 27 to 41 MB.
- A provider written in TypeScript or without an SDK still gets whole requests: for it a long turn costs as before.
- The provider's process now holds the conversation between passes: 3.7 MB at 1,280 passes, 16.8 MB at the
  window's end.
- No number here was taken with a real model: a real pass takes seconds, and hides all of this below about 100
  passes.
- Every row was measured on the release build of the final tree, except the disk row, which the verification
  script checks as a bound (the log file stays under 16 MiB).
