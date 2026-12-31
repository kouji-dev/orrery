# Stopping a session stops what it started

Item: `Fmy5kiaacrf` (P1, node and desktop). Second of the three items of run 25.

Paths are under `harness/` unless they start with `docs-site/`, `design/`, `docs/` or `product/`. Code was read on
2026-12-31 in the worktree `improvements`, while the lines feature was being written in it. Nothing was run or built.

The idea's line numbers moved: the close is at `core/crates/orrery-node/src/terminal/mod.rs:722-729` (the idea says 702).

## 1. Problem

| Who | Today | Done means |
|---|---|---|
| A person who presses Stop or Delete and finds port 3000 taken | One process gets a kill. On Windows `TerminateProcess` on the program alone; on Unix one `SIGHUP` to it, and nothing after when it ignores that (`pty.rs:228-230`; `portable-pty-0.8.1/src/lib.rs:290-327`) | Every program the session started is gone when Stop is over. Port 3000 can be bound |
| The same person, when something must stay | Nothing is said | It is named, with a way to end it |
| A person who left a server running on purpose | It survives, unseen: once its launcher is gone it is in no tree, so Performance does not list it (`processes.rs:18-19`) | They are told **before** the Stop, and can keep it |
| Another session, with the same server | Not touched | Not touched. No name and no port is ever used to choose what ends |

What the code does today:

| Fact | Where |
|---|---|
| The program starts through `portable-pty`, which gives no hold on creation flags: it is **not** started suspended and in no job of its own. A hold could only be taken after the start | `pty.rs:144`; `portable-pty-0.8.1/src/win/psuedocon.rs:135-150` |
| On Windows the node is in one job that kills on close and **allows breakaway**; terminals are born in it | `orrery-cli/src/main.rs:75`, `orrery-platform/src/windows.rs:525-540`, `orrery-broker/src/contain.rs:45-49` |
| So a node that ends on Windows ends what is still in that job. That is today's behaviour, and this item does not touch it | `windows.rs:385`, `terminal/mod.rs:58` |
| On Unix the program leads a session (`setsid`) and a shell gives each background job its own group: a kill of the group misses them | `portable-pty-0.8.1/src/unix.rs:220` (`setsid`) |
| When a program ends by itself, the node closes the pseudo-terminal and keeps the terminal listed as exited. Nothing else is ended | `pty.rs:182-191` |
| A start of the session throws the exited terminal away with a plain `terminal.close` | `clients/desktop/ui/lifecycle.ts:93-99` |
| Stop, Delete, Edit's restart, Stop all, "Stop all and quit" and Undo of an agent's create all end a tab through one function | `clients/app/ui/panels.tsx:211-215` |
| Closing the window, a tab or a pane ends nothing | `clients/desktop/ui/screens/confirm.tsx:30`, `docs-site/use/desktop.md:402` |
| Requests of one connection are answered one after the other; `view.*` alone runs beside them, so that a slow one holds up no key | `orrery-transport/src/listener/pipe.rs:274-295`, `src/node.rs:907-909`, `:937` |

Limits: no poll, no timer, no work while nothing is stopped. No new dependency.

## 2. Patterns found (checked 2026-12-31)

| Candidate | What it does | Fits |
|---|---|---|
| [Jenkins ProcessTreeKiller](https://wiki.jenkins.io/display/JENKINS/ProcessTreeKiller), page opened | Puts a marker in the environment of a build. At the end it reads every process's environment and ends those that carry it. A program is left alone when it is started with another value: `BUILD_ID=dontKillMe /usr/apache/bin/httpd` | **Chosen.** The same on Windows, Linux and macOS, it finds a detached program, and it comes with its own way out |
| Our tree holder: a job on Windows, a process group on Unix (`contain.rs`, `windows.rs:458-492`, `unix.rs:30-66`) | Holds what a command starts | No for a terminal. §4 says why |
| [Nested jobs](https://learn.microsoft.com/en-us/windows/win32/procthread/nested-jobs), page opened | "If the immediate job object allows breakaway, the child process breaks away from the immediate job object and from each job in the parent job chain, moving up the hierarchy until it reaches a job that does not permit breakaway" | This is what rules the job out |
| [libuv `process.c`](https://github.com/libuv/libuv/blob/v1.x/src/win/process.c), read in parts | Each child Node starts gets a job with `BREAKAWAY_OK` and `SILENT_BREAKAWAY_OK` | So what a Node agent's shell starts leaves every job above that allows it, silently |
| What the node already does for this | `ORRERY_*` in every terminal (`pty.rs:105-112`, decision 0187); a walk by parent (`processes.rs:104-126`); `sysinfo` reads environments (`with_environ`) | Yes: one more variable and one more walk |
| [Cursor forum](https://forum.cursor.com/t/stop-agent-dev-servers-when-a-chat-is-archived-or-show-all-open-local-ports-in-one-place/173394), 30 Sep 2026, opened | Staff: "archiving a chat doesn't stop the terminals it started"; the workaround is `lsof` and `kill` | The need |
| [claude-code #96299](https://github.com/anthropics/claude-code/issues/96299), 23 Sep 2026, open, opened | 42 `claude.exe` for 2 running sessions, 3.4 GB; shells left behind | The need |

Not opened: Paradev, claude-code #90070 (both from the idea). #90070's lesson, never end by name, is a rule here.

## 3. Impact

| Area | What changes |
|---|---|
| Node | `terminal.close` ends the tree and names what stays; a new `terminal.left`. One new file, `terminal/tree.rs` |
| Platform crate (published) | Three functions with defaults: end one process, list windows, ask a window to close. No signature changes |
| Environment | `ORRERY_TERMINAL_RUN` in every terminal |
| Wire | One optional field on `terminal.close`, one optional field in its answer, one request. An older side ignores them |
| Desktop | Two questions say more, one line with **End them** |
| TUI, Cloud, phone, views' SDK, manifest, config | Nothing. No key: §5, 4 |
| Decisions | A proposed one, next free number (0210 is the lines'): amends 0145 (`terminal.close` stopped "the process") and 0187 (one more variable). No invariant moves |
| Clip | None: the desktop app is not recordable yet. A row in plan 20 |

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| **A. A marker in the environment, and the parents** | 4 | 4 | 4 | 4 | 4 | 5 | **25** |
| B. A job for each terminal, a group on Unix (the holder we have) | 3 | 4 | 5 | 4 | 3 | 2 | 21 |
| C. By name or by port | 2 | 2 | 3 | 1 | 3 | 5 | 16: ends another session's server |

Why not the holder we have, though it was the first thought:

1. **On Windows a job that allows breakaway does not hold.** What a Node agent's shell starts leaves it silently (§2).
2. **A job that refuses breakaway does more than asked.** It sits inside the node's job, which kills on close. Programs that
   slip out of that job today would be held in both, so a restart of the node, or its crash, would end servers that
   survive it today. That must not happen. And a program that asks to break away would fail to start, where it starts today.
3. **On Unix a group is not the tree** (§1), and `Tree` also kills when it is dropped (`unix.rs:62-66`): a program that ends by
   itself would take its server with it.
4. It would be two mechanisms, and a walk would still be needed on Unix for a program that called `setsid`.

`contain.rs` stays as it is for what it was made for: one command of Orrery's own agent.

## 5. Decision

| # | Choice | Why | What we give up |
|---|---|---|---|
| 1 | Each terminal gets `ORRERY_TERMINAL_RUN`, a value never used twice. What a session started is: its program and everything under it, and every process that carries that value, with what is under those | `ORRERY_TERMINAL` is `t-01` again after a restart of the node (`registry.rs:30-32`), so it would match an old server of another session | A program started with an emptied environment whose launcher is gone is not found |
| 2 | Stop and Delete end all of it. A program that ends by itself ends nothing, at that moment or later: only a press does | The item's words | A server left by an agent that quit goes on. The next Start names it (§6.4) |
| 3 | **Told before.** Programs left in the background (not under the session's program any more) are named in a question before Stop and Delete. An idle session with none of them still stops at once | Exactly what the person cannot see in Performance today, and what somebody detached on purpose | One request of the node before each Stop |
| 4 | No setting. Two ways to keep a server: leave the program itself (`exit`) instead of stopping, or start it without the variable | A setting would be on for everybody or for nobody; Jenkins has lived with the variable alone | A person has to read it: it is in the question's words and in the docs |
| 5 | On Windows a program with a window of its own is not ended: it is named, and **End them** asks it to close | Stop must not close a browser with all its tabs, or an editor with unsaved work, because a dev server opened it | One more press for such a program. Not possible on Linux (§11) |
| 6 | The port in Performance is **out of this run** | §6.8 | Whoever finds a port taken by a program Orrery never stopped still has to look elsewhere |

## 6. Design

### 6.1 The marker

`pty.rs`, beside the three it sets: `ORRERY_TERMINAL_RUN = "<id>.<node's pid>.<unix ms at the start>"`. A launcher cannot set it:
`takes` refuses `ORRERY_*` (`pty.rs:73-80`). It is not a secret, no client is ever sent it, and it proves nothing.

The node is not a part of any session, even when somebody started it from one: `detached` (`cmd/node.rs:2409`) removes the
variable, as it does `ORRERY_NODE_HOP`. Without that line, stopping one session of a first node would end a second one and all its sessions.

### 6.2 What a session started

New file `terminal/tree.rs`. A pure function over a list of processes, and one that reads the list.

```rust
struct Seen { pid: u32, parent: Option<u32>, started: u64, name: String, run: Mark }
enum Mark { Ours, AnotherTerminals, None }   // None also when the environment cannot be read
/// `root`: the terminal's program, while it runs. `before`: what an earlier look found, by (pid, started).
fn started_by(all: &[Seen], root: Option<u32>, before: &[(u32, u64)]) -> Vec<Found>  // Found { pid, started, name, background }
```

| Rule | Why |
|---|---|
| Seeds: `root` while the terminal has not exited, every `Ours`, and `before` that still matches by pid **and** start | After an exit the program's pid may be somebody else's |
| Down from the seeds by parent, only to a child that did not start before its parent | Windows keeps a dead parent's pid on the child, and pids are used again |
| `AnotherTerminals` is never in it, nor what is under it | A node run inside a session has terminals of its own |
| Never the node itself, and no zombie | |
| `background`: not under `root` | What the question names. `conhost` and `OpenConsole` are ended with the rest and not named |

The list is a `sysinfo::System` of its own, made for the call: the node's shared sampler keeps the CPU times of Performance
(`terminal/mod.rs:325`). It reads the environment of every process this user may read, once a look.

### 6.3 Ending it

`tree::end`, called on `terminal.close`. The terminal stays in the registry until it is over; a second close waits on the
terminal's own lock and gets the same answer.

| Step | Unix | Windows | At most |
|---|---|---|---|
| 1. Look, before anything is ended | the chain of parents is still whole | same | – |
| 2. Set aside the windows | none | what has a visible window, and everything under it (`Os::windows()`); a console's own window does not count | – |
| 3. Ask | the program as today (`Pty::kill`, `SIGHUP`), the others `SIGTERM` | `TerminateProcess`, as today for the program | 2 s, looked at every 50 ms |
| 4. Insist, twice, looking again first: a program may have started another | `SIGKILL` | same | 1 s each |
| 5. Answer | what is still there, and why | same | – |

`Os::end_process(pid, started, now)` on Windows opens the process, checks its creation time **on that handle**, then ends it: a pid
used again is never ended. On Unix it is `kill(pid, …)` straight after a look. Not `sysinfo`'s own `kill`, which starts
`taskkill.exe` by pid on Windows (`sysinfo-0.38.4/src/windows/process.rs:365-374`).

`terminal.close` and `terminal.left` run beside the connection's other requests and answer through `push`, as `view.*` does
(`orrery-transport/src/node.rs:960-972`): 4 seconds of ending must not hold back a key typed in another session. `POST /control`, which has no
`push`, waits.

### 6.4 The wire

| Request | Fields | Answers |
|---|---|---|
| `terminal.close` | `terminal`, `tree?` | `{ closed, left? }` |
| `terminal.left` | `terminal`, `end?` | `{ left }` |

`left` is a list of `{ pid, name, why }`; the name goes through `plain_line`, 60 characters.

| The terminal | `terminal.close` | with `tree: true` |
|---|---|---|
| runs | Ends everything (§6.3) | The same |
| exited | Ends nothing, names what is left: `why: "running"` | Ends what is left |

| `terminal.left` on | Answers |
|---|---|
| a terminal, running or exited | Its background programs, `why: "running"` |
| one that was closed | What the close named and still runs. The node keeps the last 32 closes |
| the same, `end: true` | Ends those: a window is asked to close (`WM_CLOSE`), so an editor can still ask to save; anything else as §6.3. Then what still runs |
| one it does not know | `[]`: a node that restarted has forgotten. Nothing is guessed |

`why`: `running`, `window`, `refused` (the system does not let the node end it), `stayed` (asked, killed, and still there).
A client never sends a pid: the node ends only what it named itself.

### 6.5 In the window

`end` (`panels.tsx:211`) sends `tree: true` and hands `left` to a hook the desktop sets, as `quitGuard` is one (`wiring.ts:54`).
Every way out of §1 goes through it, so none needs its own line.

| Press | Today | With it |
|---|---|---|
| Stop, idle, nothing in the background | At once | At once |
| Stop, idle, a server in the background | At once, the server stays | **Stop payments?** "It left 2 programs running in the background: node, postgres. They end too. To keep them, leave the program in the terminal (exit) instead." Stop / Cancel |
| Stop, working or waiting | Asks | Asks as today, with that sentence when there is something to name |
| Delete, running | Asks | The same sentence |
| Delete, stopped, nothing left | At once, Undo | The same |
| Delete, stopped, a server left | At once, Undo | Asks: no Undo brings a server back (the rule of `notices.ts:21-25`) |
| Start again after the program ended by itself and left a server | Silent, the port is taken | Starts. Footer: `payments left 1 program running: node.` **End them** |
| `orrery.session.remove` by an agent, a stopped session with a server left | At once, Undo | The person is asked: one more reason in `DeleteWhy` (`session-acts.ts:287-294`) |
| Stop all agents, Stop all and quit | One question, or none | No new question. The first says "What they started in the background ends too." |

What is still there after a Stop: one line in the footer, for 8 seconds, through `offerUndo` (`lifecycle.ts:222`), and the same words in the notices.

| Case | Words |
|---|---|
| A window | `payments is stopped. Code is still open: it has a window of its own.` **End them** |
| Refused | `payments is stopped. Orrery may not end sudo (pid 812): end it with the rights it was started with.` No button |
| Stayed | `payments is stopped. ffmpeg (pid 4120) did not end.` **End them** |
| After End them | `✓ Ended: Code.` or `✗ Still running: Code (pid 9312). It may be asking something in its window.` |

At most three names, then "and 4 more"; the notice has them all with their pids. The words are pure functions in a new file, `left.ts`.

The question waits 1 second for the node. No answer, an older node (`unsupported`) or a lost machine: Stop goes on as today, and
nothing is claimed.

### 6.6 The cases asked for

| Case | What happens |
|---|---|
| Orrery's own agent | Not a terminal: `session.close` ends the session (`panels.tsx:213`), and each command is in its own job or group already. On Unix a command's program that called `setsid` still escapes, and what an MCP server started may go on, as the docs say (`desktop.md:719`). Not changed here |
| `orrery` typed in a session | A program like another |
| A session on another machine | The request goes to that machine's node, which looks at its own processes. An older node there does what it does today |
| The node restarts, stops or crashes | Nothing here runs: there is no handle and nothing on drop. Same as today on each system. What a session left before is no longer known to be its own |
| The window closes, "keeps running" | Nothing is sent |
| A program with more rights (sudo, an administrator's) | Found while its launcher lives. The system refuses: it is named, `refused` |
| A pid used again | §6.2 and §6.3: pid and start together, on the open handle on Windows |
| Docker, a service, a scheduled task | Started by another program, not by the session: they stay, and are not named |
| A detached program that starts others while it is ended | The second and third look find them. After that it is `stayed` |
| Two windows stop the same session | The second waits and gets the same answer |

### 6.7 Failure and security

| Failure | What happens |
|---|---|
| The list of processes cannot be read | The program itself is ended, as today, and `left` is absent |
| The node dies while it ends things | What was not ended yet stays. The app says the node went away, as today |
| 10 sessions stopped at once | Each on its own blocking thread, each its own look |

| | |
|---|---|
| Trusted | The system's list of processes: pid, parent, start |
| Not trusted | The environment and the name of a process: a program can change both |
| What a program can do with that | Drop the marker and stay unknown, or take another session's marker and be ended with it. It can never get another program ended |
| Who may ask | Whoever may send `terminal.close` today. A pid never comes from the wire |

### 6.8 The port in Performance: a later run

Out. Stopping frees the port of what Orrery starts, which is the problem. The port needs, for each system, a reader Orrery does not
have (`GetExtendedTcpTable`; `/proc/net/tcp` with every process's descriptors; `libproc` on macOS) or a new dependency, and
Performance reads a tree that has already lost these programs. `started_by` is what that run would start from: it says which session a pid belongs to.

## 7. Shared patterns

| Pattern | Change |
|---|---|
| New, `product/patterns.md`: "What a session started is known by its marker, never by a name or a port" | What: `ORRERY_TERMINAL_RUN`, then the parents; pid and start together before anything is ended. When: anything that ends, lists or counts a session's programs. Used by: `terminal.close`, `terminal.left`. Limit: an emptied environment |
| "Ending a session waits until it is over" | Now true of terminals too. Its **Used by** gains the tree, its **How** `terminal.close` |

## 8. Tasks

Two parts. The wire is fixed in §6.4, so they can be built at the same time. Tests are written and compiled, not run.

**No file is on the list the lines feature holds. Three more are in its design or its working tree today** (`orrery-proto/src/terminal.rs`, `terminal/wire.rs`,
`clients/app/ui/panels.tsx`): each part starts when the lines' part that has them (1A for the first two, 1C for the third) is done.
The paper (the boards, `desktop.md`, `CHANGELOG.md`, `vision.md`, `patterns.md`, plan 20) is also the lines' 1D: B changes it after.

| Part | Files | Steps, in order |
|---|---|---|
| **A. Node** (Rust) | `core/crates/orrery-platform/{Cargo.toml,src/lib.rs,src/windows.rs,src/unix.rs,src/macos.rs,src/linux.rs}`; `core/crates/orrery-proto/src/terminal.rs`; `core/crates/orrery-node/src/terminal/{tree.rs (new),mod,pty,wire}.rs`, `src/cmd/node.rs` (one line); `core/crates/orrery-transport/src/node.rs`; `core/crates/orrery-node/tests/terminals.rs`; `docs-site/automate/wire.md`, `docs-site/reference/environment.md` | 1. **The test with a detached child, first**: it fails on today's code. 2. `Processes::end_process`, `windows`, `ask_close` (feature `Win32_UI_WindowsAndMessaging` of the `windows-sys` it has). 3. `started_by` with its tests. 4. The marker, and its removal in `detached`. 5. `tree`, `terminal.left`, the kept closes. 6. Beside the other requests. 7. Two docs pages |
| **B. Window and paper** | `clients/app/ui/panels.tsx`; `clients/desktop/ui/{left.ts,left.test.ts} (new)`, `lifecycle.ts`, `session-acts.ts`, `session-acts.test.ts`, `pause.ts`; `clients/desktop/tests/{lifecycle,session_create_remove}.rs`; `design/desktop/desktop.dc.html`, `design/design-system/components/bundle.js`; `docs-site/use/desktop.md`; `clients/desktop/CHANGELOG.md`; the decision, `harness/docs/vision.md`; `product/patterns.md`; `docs/plans/20-videos-pipeline.md` | 1. Boards. 2. `left.ts`. 3. `end` and the hook. 4. `leftOf(session)`, `stop`, `remove`, `removeFor`, `launch`. 5. `pause.ts`'s sentence. 6. Window tests. 7. Paper, `node scripts/site/build-docs.mjs` |

## 9. Targets

| Target | Today | With it | Checked by |
|---|---|---|---|
| A detached child's port, bound again after Stop | Never, until somebody ends it | Within 1 s on Windows, 3 s on Unix | `terminals.rs` |
| Processes with the marker after an answer with no `left` | Not known | 0 | `terminals.rs` |
| `terminal.close` answered, an idle shell | Not measured | Under 300 ms on this PC; 4.5 s at the very most | By hand, and an assert at 6 s |
| `terminal.left` answered, 400 processes | – | Under 200 ms; over it, read only what started after the terminal | By hand |
| A key typed in session B while A is ending | Waits for the answer | Does not wait | `terminals.rs`, over a real connection |
| Questions for an idle Claude Code session with no server | 0 | 0 | By hand, on Windows with Git Bash too |
| Work while nothing is stopped | None | None: no timer, no poll, no handle | Review |

Tests that must exist:

| Where | Name |
|---|---|
| `terminals.rs` | `closing_a_terminal_frees_the_port_of_a_detached_child` (the test program starts itself detached, the launcher ends, the child listens: `setsid` on Unix, `DETACHED_PROCESS` on Windows) |
| `terminals.rs` | `the_same_server_of_another_terminal_keeps_its_port` |
| `terminals.rs` | `a_program_that_ends_by_itself_leaves_its_server_running` (then a plain close names it and ends nothing; then `end: true` ends it) |
| `terminals.rs` | `closing_an_exited_terminal_with_tree_ends_what_it_left` |
| `terminals.rs` | `a_program_that_ignores_the_first_ask_is_ended` (Unix, `trap '' HUP TERM`) |
| `terminals.rs` | `dropping_the_table_ends_nothing_more_than_today` (the node's end) |
| `terminals.rs` | `a_slow_close_holds_back_no_other_request` |
| `terminals.rs` | `two_closes_of_one_terminal_both_answer` |
| `tree.rs` | `a_dead_parents_reused_pid_brings_nobody_in`, `another_terminals_programs_are_left_alone`, `an_exited_programs_pid_is_not_a_seed`, `the_node_is_never_in_it`, `what_is_not_under_the_program_is_background` |
| `cmd/node.rs` | `a_node_started_from_a_session_is_not_of_it` |
| `windows.rs` | `a_process_with_another_start_is_not_ended`, `a_window_and_what_is_under_it_are_set_aside` |
| `orrery-proto` | `a_close_without_tree_reads_as_before` |
| `left.test.ts` | one name, three, seven; each `why`; no button when all are refused; the question's sentence |
| `session-acts.test.ts` | a server left is a reason to ask |
| `lifecycle.rs` | `stop_names_background_programs_first`, `stop_with_none_asks_nothing`, `delete_of_a_stopped_session_with_a_server_asks`, `start_offers_to_end_what_the_last_run_left`, `an_older_node_stops_as_before`, `what_stays_is_named_with_end_them` |
| `session_create_remove.rs` | `an_agents_delete_of_a_session_with_a_server_left_asks_the_person` |

By hand, in the real app: a dev server started by Claude Code in the background, on Windows and on a Linux node over SSH; a browser opened by
`vite --open` with none running before; `orrery node up` with another home typed in a session, which must outlive its Stop.

## 10. Way back

| From | To | What happens |
|---|---|---|
| This app, an older node | – | `tree` is ignored, `terminal.left` is unsupported: Stop as today, no question, no line |
| An older app, this node | – | Its Stop ends the tree, with no word before. A start after an exit still ends nothing |
| Switch it off for one program | – | Start it detached without `ORRERY_TERMINAL_RUN` |
| Take it out | – | Revert the two parts. Nothing is stored: no file, no key, no migration |

## 11. Known limits (for the docs pages' Limits)

- What ended cannot come back: Undo of a delete brings back the session, not its programs.
- A server you want to keep: leave the program in the terminal with `exit`, or start it detached without the variable
  (`env -u ORRERY_TERMINAL_RUN setsid my-server &`; in PowerShell, `Remove-Item Env:ORRERY_TERMINAL_RUN` before `Start-Process`). While its launcher runs, it is still ended.
- A shared helper that a session was the first to start (tmux, a Gradle daemon, adb) belongs to that session, with what others run in it. The question names it.
- Stop all agents and Stop all and quit do not name what is in the background.
- Not found: a program started with an emptied environment, or that empties it, once its launcher is gone; on macOS also a program of
  the system itself, whose environment macOS may not show.
- Containers, services and scheduled tasks are not the session's: `docker compose down` stays yours.
- Windows: a program with a window is asked about, not ended. One that shows only in the tray, or in a console window, ends. On Linux and macOS a window is not
  seen: a browser that a session started directly ends with it (`open` on macOS does not start it directly).
- Windows ends a program at once, with no time to save. Unix gives it 2 seconds.
- An update that an agent runs in the background ends too. The question names it.
- **End them** shows for 8 seconds; the notices keep the names and pids.
- After the node restarts, what a session had left is not known any more.
- A run's server is offered once, at the next Start; after that line only its pid is left.
- Orrery's own agent: as before.
- Cost: a look at every process of the machine before a Stop or a Delete, and two to four during one.

## 12. Mockups and docs

| Board (`design/desktop/desktop.dc.html`) | Change |
|---|---|
| `#session-stopped` (`:470`) | The question with the background sentence, beside today's two |
| `#session-play-stop` (`:717`) | The note: Stop asks when something runs in the background |
| `#session-actions-lines` (`:1316`) | Three footer lines: a window, refused, a server left by the last run |

All marked "not built" until B is in.

| Page | Change |
|---|---|
| `docs-site/use/desktop.md` | Stop (`:515`) and Delete (`:272`): what ends, the question, the line. Keep a server running: the two ways. **Limits** from §11. Stop all (`:1752`, `:1758`) |
| `docs-site/reference/environment.md` | A row after `:65`: `ORRERY_TERMINAL_RUN`, what it is for, starting without it |
| `docs-site/automate/wire.md` | `:116`: `tree`, `left`; a row for `terminal.left`; a client that sends `terminal.close` now ends the tree |
| `clients/desktop/CHANGELOG.md` | Two lines: what Stop ends now, and how to keep a server |
| Not touched | `reference/cli.md`, `reference/config-keys.md`: no command, no key |

## 13. The attack on the design

Done by the author, not by a fresh subagent: a subagent starts none (CLAUDE.md). What it changed is in the design above.

| Attack | Answer |
|---|---|
| The first draft held each terminal in a job. A Node agent's children slip out of it, or, held tight, die with the node | The job is gone (§4) |
| `ORRERY_TERMINAL=t-01` matches an old `t-01` of the same node | A value of its own (§5, 1) |
| A node started from a session dies with it, and all its sessions | The variable is removed (§6.1), with a test |
| Stop closes the browser that the dev server opened | Windows are set aside, and asked to close (§5, 5). Linux: said in Limits |
| End them loses unsaved work in an editor | `WM_CLOSE`, not a kill |
| VS Code opened from a session: its own terminals carry the marker | They are under a window, so set aside. What detached from them is named in the question |
| 4 seconds of ending freeze the keys of every session, since one connection answers in order | `push` (§6.3) |
| The filter "only programs that started after the terminal" breaks when the clock moves | Not used. Starts are compared only inside one look |
| Exited by itself, then Start: the app threw the terminal away and nobody could end the server any more | The plain close names it, with End them |
| A question at every Stop is noise | Only for what is no longer under the program. Git Bash may leave such programs by itself: to check by hand before release (§9) |
| A client could send any pid to `terminal.left` | It sends none |
| Simpler: no question, only the line after | Then who detached on purpose is told when it is too late |
| Simpler: no windows rule | Then Stop can cost somebody their browser. 40 lines for that is a fair price |

## 14. Not verified

- Nothing was built or run. That a detached child outlives Stop today is from reading; the first test proves it.
- That `BREAKAWAY_OK` alone lets a **silent** breakaway climb through a job: Microsoft's page says "permits breakaway" and does not tell the two apart. Either way a job that refuses it has the trouble of §4, 2.
- Whether an administrator's program keeps the session's program as its parent on Windows.
- Whether macOS hides the environment of its own programs from `sysinfo`: from memory, no Mac was used.
- The time of a look with environments on a machine with 400 processes.
- What Git Bash leaves as "not under the program" while Claude Code runs a command.
- How `ui/*.test.ts` are run in the build: only the comment in `spawn.test.ts` (`node --test`) was read.
- Paradev and claude-code #90070 were not opened.

## Open questions for the user

1. Stop asks only when something runs in the background. Or never ask, and only say it after?
2. On Windows a program with a window stays open and is named. Or should Stop close those too?
3. Stop all agents says one sentence and names nothing. Should it list them?
4. The port in Performance is left for a later run. Agreed?

## 15. The attack by a fresh agent (2026-12-31): the safe version is built

Where a section above says otherwise, this one holds.

**The rule:** parents end, the marker only names. Stop and Delete end what is under the program by living parents, which is what Performance shows. A program that detached is never ended by a Stop: it is named, with **End them**.

**Why.** The marker is inherited by everything a session ever started. Ending by it could end a node of an older Orrery started from a session with all its sessions, a build server (sccache, Gradle, adb, tmux) that another session uses, an editor or a browser on Linux and macOS, and Docker Desktop in its tray.

| Subject | Built |
|---|---|
| Ended by `terminal.close` with `tree: true` | The program and its descendants by living parents, each child not older than its parent. What has a visible window, and what is under it, is set aside (Windows). Never an `orrery` node, nor what is under it, nor another terminal's programs |
| Named in `left` | What has this terminal's marker and still runs, plus what was set aside, refused or stayed. An `orrery` node is never named |
| `terminal.close` without `tree` | Exactly as today, also from an older app. `left` is absent |
| `tree: true` is sent | Only by Stop and Delete. Closing a tab whose program has ended sends a plain close |
| `terminal.left { terminal, end: true }` | Ends what the close named, looked at again by pid and start; a window is asked to close. Never an `orrery` node |
| `terminal.left` without `end` | Not built: nothing asks before a Stop |
| The question before a Stop | None is added. `DeleteWhy`, `pause.ts` and the one second of waiting are left out |
| After a Stop | One line: `payments is stopped. Still running: node, postgres.` **End them**. The same words and the button stay in the notices |
| Several stops at once | One line for all: `4 sessions are stopped. Still running: node (payments), postgres (web).` |
| Start again after a program that ended by itself | Nothing new. Left out |
| Look at the processes | One look for all stops of the same moment. The environment is read only for a process whose parent is gone. After asking, wait on the pids or handles, not on new looks |
| Start time | The system's own (FILETIME, clock ticks), not whole seconds. The root's is kept from its start. Linux: without threads |
| Tests | The ender takes the list of pids it may end in a test; ports are 0; a close message goes only to the test's own window |

**What this gives up:** a detached server's port needs one more press. "Everything is gone" of section 1 becomes "everything under it is gone, and the rest is named".

**Limits to write:** programs in WSL and in Docker are not seen; a program that drops the variable is not named; an older node names nothing.

**Its questions:** no question before; windows stay; no list for Stop all; the port in Performance is a later run.
