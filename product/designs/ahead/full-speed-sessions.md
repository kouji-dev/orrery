# Sessions run at full speed on Windows

One run, four tasks. Paths are under `harness/` unless they start with `docs-site/`, `docs/` or `product/`. Code read, pages opened
and numbers measured on 2026-12-31. **No product code was written. No Mac was used and the computer was never unplugged.**

> **Changed by the attack (a fresh agent, 2026-12-31).** The decision moved from a job that listens (A) to one unseen window (G): as fast, no job, nothing
> per process, and no program refused. New or rewritten: "Block 6" in §2, the window line and the Mac lines in §3, and all of §5 to §16. The first design is
> summed up in §9, with what was wrong in it. **One check by hand comes before building: a locked screen (§16).**

## 1. Problem
- A person starts an agent or a build in Orrery. The same work takes 3 to 6 times longer than the processor can do it, on a computer that is
  plugged in and has free fast cores.
- The node has no window. Windows gives its programs a low quality of service (QoS): only the slow cores, at a low clock.
- **Done:** a loop run by any program of a session, at any depth, takes within 10 % of what it takes at full speed.
- **Limits:** no administrator right, no polling, no fixed cores, nothing added for idle agents, on battery Windows decides.

## 2. Evidence
12th gen i7 (6 fast cores, 8 slow, 20 threads), Windows 11 build 26300, power mode Balanced, plugged in, a full test run going on beside it.
One fixed loop, started from a session of the installed app. Best of 5, the rows of one block taken in turn. "Fast cores": share of samples on them.

| | Best (ms) | Fast cores | Says |
|---|---|---|---|
| **Block 1**: as started | 1841 | 0 % | the problem |
| It opts out itself | 374 | 100 % | 4.9 times faster |
| Another process opts it out from outside | 382 | 100 % | we can do it for a program we did not write |
| Child of a program that opted out | 1771 | 0 % | **not inherited** |
| Slow mode asked for (EcoQoS) | 1173 | 0 % | "as started" is no better than that |
| Affinity on the 12 fast threads (`0xFFF`) | 1113 | 100 % | fast cores, still the low clock |
| Its child | 1249 | 100 % | affinity is inherited |
| **Block 2**: as started | 1061 | 0 % | |
| CPU sets on the fast threads | 1269 | 100 % | as affinity |
| Its child | 1831 | 0 % | CPU sets are **not** inherited |
| Grandchild in a job we listen to | 377 | 100 % | **the design** |
| Grandchild in a job, nobody listening | 1733 | 0 % | a job alone changes nothing |
| **Block 3**: in a ConPTY, as started | 1161 | 0 % | |
| The ConPTY's owner opted out | 1082 | 0 % | does not reach the child |
| Its console host opted out | 1054 | 0 % | does not reach the child |
| The ConPTY told it has the focus (`ESC [ I`; another minute, as started 1930) | 1504 | 0 % | does not reach the child |
| **Block 4**: below normal priority | 1228 | 0 % | |
| The same, opted out | 373 | 100 % | a lower priority does not cancel it |
| **Block 5**, 20 threads: as started | 3330 | 0 % | a build gets the slow cores only |
| Opted out | 542 | 91 % | **6.1 times faster**, all cores used |
| Affinity / CPU sets | 1205 / 1154 | 100 % | 2.2 times slower than opted out |

**Git Bash leaves the job.** The programs it starts ask to break away from a job that allows it, and the job the node is in allows it
(`JOB_OBJECT_LIMIT_BREAKAWAY_OK`). Claude Code uses Git Bash for its commands, so this is the main case, not a rare one.

| `bash -c loop.exe`, Git for Windows (runtime 3.4.10) | ms | Reached |
|---|---|---|
| One job we listen to, breakaway refused | 381, 404 | yes |
| One job we listen to, breakaway allowed (what the node has today) | 2138, 3066 | **no** |
| The job we listen to outside, today's job inside | 377 to 412 | yes, 4 of 4 |

Also measured:
- From the start of a program to its opt-out: median 1.9 to 2.0 ms, 95 % under 15 to 19 ms on the loaded computer.
- Opening a process, checking it is ours, reading, setting and closing: 76 µs, on a slow core.
- 64 jobs nest without an error.
- `PowerSettingRegisterNotification` works from a program without a window, and says "plugged in" at once.
- Handing a program back to Windows (`ControlMask` 0) makes it slow again (1469 to 2447 ms, against 404 to 514).
- A program in a job that refuses breakaway, asking for it, does not start: error 5. In today's job inside ours, it starts.

**Block 6, added by the attack: a parent that owns a window nobody can see** (2 by 2, alpha 0, off the screen, never in focus). Same computer, half busy,
another loop (its times do not compare with the blocks above).

| | No window (ms) | With it | |
|---|---|---|---|
| Its child | 304 to 668 | 100 to 121 | an opted-out child: 105 to 109 |
| A program in a ConPTY | 489, 509 | 116 to 129 | |
| ConPTY, then `cmd` | 324, 472 | 109 to 115 | |
| ConPTY, then Git Bash | 265, 506 | 107 to 126 | nothing to do for its breakaway |
| Node, then Git Bash | | 114 | |
| Its parent has ended | | 116 | |
| Below normal priority | 1030, 1811 | 101 | |
| 20 threads | 1261 to 1712 | 212 to 228 | opted out: 212 to 233 |
| After 35 s | | 110 to 129 | |
| Covered by another window, or on the screen | | 114 to 124 | |
| Made but never shown | | 286 to 470 | it must be shown |
| Minimized | | 203 to 213 | |

A program that already runs follows within a second: 747 ms, window shown, 113; hidden, 399; shown again, 173 then 130. Memory of the parent: +450 KB.

## 3. How Windows and macOS decide
**Windows** ([Quality of Service](https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service), updated 2025-12-09):
- In focus or audible: High. Visible: Medium. Minimized or covered: Low. Background services: Utility. Asked for: Eco, or High.
- The window rule covers a window's owner **and its descendants**. That is why a terminal with a window is fast. The node is detached: it has no
  such parent. **So give the node a window** (§7). The page: "Processes which directly own a window (or are descendants of window owning processes)". That
  one off the screen counts as visible is measured (block 6), not promised.
- The page says Low and Utility pick slow cores "on battery". We measured it plugged in too.
- The opt-out is [`SetProcessInformation`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessinformation)
  (2025-07-01): `ControlMask` 1 and `StateMask` 0 is High; `ControlMask` 0 lets Windows decide. It needs `PROCESS_SET_INFORMATION` on the process and
  no administrator right.
- Low exists since Windows 10 1709, Eco since Windows 11, Utility since 22H2. Reading the setting fails before 22H2 (Chromium's comment, §4).
- A job object has no documented power setting. It can report each new process to a completion port, without a guarantee
  ([completion port](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_associate_completion_port), 2025-03-13).
- Breakaway goes up the chain of jobs until one that refuses it ([nested jobs](https://learn.microsoft.com/en-us/windows/win32/procthread/nested-jobs)).
- [EcoQoS](https://devblogs.microsoft.com/performance-diagnostics/introducing-ecoqos/) (2021-04-21): the same work for less than half the energy. That is
  what we give up while plugged in.

**A second cause at login.** `orrery node up --install` writes a scheduled task with no `Priority`. The default is 7: below normal priority, low disk
priority, low memory priority ([Priority](https://learn.microsoft.com/en-us/windows/win32/taskschd/taskschedulerschema-priority-settingstype-element)). Children
inherit a below normal priority. Read in the code and the page, not measured: a task was not registered on this computer.

**macOS** (read, not tried):
- `launchd.plist`: with no `ProcessType`, "the system will apply light resource limits to the job, throttling its CPU usage and I/O bandwidth".
  `Interactive` has "the same resource limitations as apps, that is to say, none", and "should only be used if an app's ability to be responsive depends on
  it": terminals people type in do. It holds on battery too. Timers are still grouped unless `LegacyTimers` is set. The page is Apple's
  `man launchd.plist`; the link is a mirror of it ([man page](https://keith.github.io/xcode-man-pages/launchd.plist.5.html)).
- Our plist (`orrery-platform/src/macos.rs`, `definition`) has no `ProcessType`. Others measured priority 20 without it and 31 with `Interactive`, children
  included, on [macOS 26 and 27](https://github.com/nwverse/persona/pull/13419) (2026-11-23), and the same job at 54.8 s against 0.7 s on
  [a busy macOS 15.5](https://github.com/MemPalace/mempalace/pull/2507) (2026-09-15).
- `taskpolicy -B` from outside does not undo it (first link). The plist is the only place.
- App Nap is for apps with a window. Nothing found says it reaches the programs of a launchd agent. A node started by the app rather than at login is
  not a launchd agent of ours: to check on a Mac.

**Linux:** the user unit sets no `Nice` and no CPU limit. Nothing to do.

## 4. What others do
| Who | What | Where |
|---|---|---|
| Windows Terminal, OpenConsole | Has a window. Tells Windows which console programs may take the foreground. Nothing on power in its code; a request for an efficiency mode was closed as a duplicate | [InteractDispatch.cpp](https://github.com/microsoft/terminal/blob/main/src/terminal/adapter/InteractDispatch.cpp), [#17759](https://github.com/microsoft/terminal/issues/17759) |
| VS Code, WezTerm, Alacritty, Zed | No use of the power setting found by a code search in their repositories. Each has a window, so its descendants follow it: Low when minimized | search of 2026-12-31 |
| Chromium | Sets Eco on its background processes from their parent, hands the others back to Windows, reads before it writes so as to keep the other flags | [process_win.cc](https://github.com/chromium/chromium/blob/main/base/process/process_win.cc), [win_util.cc](https://github.com/chromium/chromium/blob/main/base/win/win_util.cc) |
| code-goblins (Go, MIT) | **Our case:** hidden consoles for agents. A job with a completion port, High for each new process, a program's own choice is kept | [job_scheduling_windows.go](https://github.com/fpresta0607/code-goblins/blob/main/internal/conpty/job_scheduling_windows.go) |
| Process Governor (C#, MIT) | A job and its completion port to apply settings that children do not inherit | [source](https://github.com/lowleveldesign/process-governor) |
| Etherm (Rust) | Opts out the shell only, so not what it starts | [pty.rs](https://github.com/MartinSchubert04/Ethereon/blob/main/apps/etherm/src/pty.rs) |
| GitHub Actions runner | `ProcessType` `Interactive` in its launchd plist | [template](https://github.com/actions/runner/blob/main/src/Misc/layoutbin/actions.runner.plist.template) |
| libuv, Cygwin | Why breakaway matters: Cygwin asks for it when the job allows it | [process.c](https://github.com/libuv/libuv/blob/v1.x/src/win/process.c), [spawn.cc](https://github.com/msys2/msys2-runtime/blob/msys2-3.4.10/winsup/cygwin/spawn.cc) |

## 5. Options (each out of 5)
| | Solves | Fits the code | Speed | Safe | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| **G. The node owns one window nobody can see** (added by the attack) | 4 | 5 | 5 | 4 | 5 | 5 | **28** |
| A. The node listens to a job around itself and opts out each new process | 5 | 4 | 5 | 2 | 2 | 4 | 22 |
| B. Opt out the program of each terminal only | 1 | 5 | 5 | 5 | 5 | 5 | 26 |
| C. Affinity or CPU sets on the fast cores | 2 | 3 | 2 | 3 | 4 | 2 | 16 |
| D. List the processes every second | 4 | 3 | 2 | 4 | 3 | 5 | 21 |
| E. `powercfg /powerthrottling disable` for each program | 2 | 1 | 5 | 2 | 2 | 2 | 14 |
| F. Make the node a child of the app's window | 2 | 1 | 3 | 2 | 1 | 2 | 11 |

- **G** loses a point on "Solves": a locked screen was not tried (§16). If that is slow, it is no worse than today.
- **A** was the first decision. It breaks programs that work today (§9), and does the same work with two jobs, a port and a call per process.
- **B** does not solve the problem: `claude` would be fast and the build it runs slow.
- **C** keeps the low clock and takes 8 cores from a build. **D** polls, and misses short programs. **E** needs an administrator.
- **F** ends sessions with the app, and slows them each time it is minimized.

## 6. Decision
**G, on while plugged in, off on battery, with one key to switch it off.** On a Mac, `ProcessType` `Interactive`. At login on Windows, a normal
priority.

- **On by default.** Idle agents cost nothing more: nothing runs for them, and an idle one uses 0 to 0.2 % of one core (an idle `claude` and ten `node`,
  over 25 s). What costs is work, and work ends 3 to 6 times sooner. The energy was not measured.
- **On battery, leave it to Windows.** The window hides, and everything goes back to what it is today, at once.
- **A program that chose for itself is left alone**: the page says Eco, once asked for, "always" takes the slow cores. Read, not measured under G.
- **Priorities are not touched.** A build started below normal still gives way to the rest, on fast cores (101 ms against 1030 to 1811).
- **What we give up:** more heat and fan noise while a session works plugged in, and it shares the fast cores with the app in front. Windows still
  favours the window in front.
- No invariant and no accepted decision is touched. It is a mechanism of the host (decision 0099), in `orrery-platform` (decision 0110). No mockup:
  nothing is seen.

## 7. Design
### 7.1 `core/crates/orrery-platform/src/lib.rs`, trait `Processes`
```rust
/// Ask the system to run this process and all it starts at full speed while the computer is plugged in. On battery the
/// system decides. A program that chose for itself is left alone.
///
/// # Errors
///
/// The system refused: programs run as the system decides.
fn full_speed() -> io::Result<()> { Ok(()) }
```
macOS and Linux keep the default: there it belongs to how the service is registered (§7.4).

### 7.2 `core/crates/orrery-platform/src/windows.rs`, module `here`
- A thread `orrery-speed` registers the class `OrrerySpeed`, makes one window and waits in `GetMessageW`. It sends back "made" or the error.
- The window: `WS_POPUP`, 2 by 2, at -32000, -32000; `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT`, alpha 0. So: no
  button in the taskbar, not in Alt+Tab, no focus, no click, nothing drawn.
- `plugged()`: `GetSystemPowerStatus`, `ACLineStatus != 0` (255 is "unknown": a desktop computer). Shown with `SW_SHOWNOACTIVATE`, else `SW_HIDE`.
- Its procedure:

| Message | What it does |
|---|---|
| `WM_POWERBROADCAST`, `PBT_APMPOWERSTATUSCHANGE` ([page](https://learn.microsoft.com/en-us/windows/win32/power/pbt-apmpowerstatuschange), 2025-07-16) | show or hide, by `plugged()` |
| `WM_CLOSE` | nothing: `taskkill` without `/F` must not take the speed away and leave the node |
| Any other | `DefWindowProcW` |

- **`visible_windows()` leaves the class `OrrerySpeed` out**, beside `PseudoConsoleWindow`. Without it, Stop would take a node started from a session
  (a dev one) for a program with a window, and send it `WM_CLOSE` (`orrery-node/src/terminal/tree.rs:114`, `:192`, `:375`).
- `Cargo.toml`: windows-sys features `Win32_System_Power`, `Win32_Graphics_Gdi` (for `WNDCLASSW`), `Win32_System_LibraryLoader`. No new crate.

### 7.3 Who calls it
- `core/crates/orrery-node/src/cmd/node.rs`, `run`: once the settings are read and before the first program starts,
  `if settings.full_speed { Os::full_speed() }`. An error is one warning in `node.log`.
- `main.rs`, `contain_self`, `terminal/pty.rs`: **no change.** No new job, so no program meets a job it did not meet before.
- `core/crates/orrery-config/src/node.rs` and `keys.rs`: `node.full_speed`, true by default. A change needs a restart of the node.

### 7.4 At login, and people who update
A new registration:
- Windows, `LogonTask::xml` in `node.rs`: `<Priority>4</Priority>` (normal for the processor, the disk and memory; 5 and 6 lower memory).
- macOS, `definition` in `macos.rs`: `ProcessType` `Interactive`.

One made before, **without a command to type** (the first version asked for one):
- **Windows:** the task runs `orrery node up` with the very arguments it was registered with. So `up`, when its own priority class is below normal and
  `registration(dir)` finds the task, calls `install_task(dir, exe, args)` once more. The next login is right.
- `Os::detach` also gets `NORMAL_PRIORITY_CLASS`: the processor part is right from the first login. A child otherwise inherits the class, the disk
  priority and the memory priority (measured), and setting the class alone does not bring the other two back. Hence the new registration.
- **macOS:** launchd runs `node run` itself. `run`, when `service_file()` exists and has no `ProcessType`, puts the two lines before `RunAtLoad` and
  replaces the file. **No `launchctl`**: `bootout` would end the node and its programs. launchd reads the file at the next login.
- Both are silent, and an error is one line in `node.log`. Nothing is written where nothing was registered.

## 8. When a part fails
| What | Then |
|---|---|
| The window cannot be made | As today: slow, nothing else lost. One line in `node.log` |
| The node runs where no desktop is (started over SSH, a service) | No effect: as today |
| The node ends or crashes | The window goes. What outlives the node (a dev server that broke away) is slow again, and stays so with the next node |
| The node restarts | The new one makes its own window. Nothing piles up |
| Thousands of short programs, a program with more rights, an id used again | Nothing of ours runs per process |
| A future Windows sees that nobody can see the window | As today. The test of §11 on speed is by hand, so a person finds it, not the build |

Trust: no input. The window takes messages from programs of the same user only, and answers two of them.

## 9. The first design, a job that listens: why not, and when
Kept as **plan B**, if the locked screen matters and is slow with G (§16). It is the documented call, it works without a desktop, and it was right on speed.
What the attack found, on a job with a port outside and today's job inside:

| Claim | Found |
|---|---|
| Error 5 "only below a program that broke away already" | True, and that is **everything Claude Code runs through Git Bash** |
| Who asks to break away and does not try again | Codex's daemon (`ensure_detached_launch` returns the error), Zed's remote server, Chrome's relaunch, `azd` update, updaters made with Wails. Mistral Vibe gives up its shared server. Zellij, Turborepo, Crush, Pi, Grok, Slack, VS Code's tunnel and our own `spawn_detached` and `update.rs` try again without |
| Can the outer job allow breakaway and still report? | No. But a third job can: at each notice of a process outside the inner job, put it in one that allows breakaway and kills nothing, itself inside the outer one. Then no error 5: chains from a plain program, Node and Git Bash, 11 of 11 |
| 76 µs per process | 300 µs of processor time on a loaded computer, 415 with the third job. Each program with a console counts twice (its `conhost`) |
| Lost notices | None in 3200 processes, 16 at a time. All opted out, median 0.5 ms, worst 7 ms |

Plan B is to be built **only with the third job**.

## 10. Tasks
1. `orrery-platform`: `full_speed`, the class left out of `visible_windows`, `NORMAL_PRIORITY_CLASS` in `detach`, tests. Size S.
2. `node.rs`, the key `node.full_speed`. Size S. After 1.
3. The task's `Priority`, the plist's `ProcessType`, the two repairs of §7.4. Size S. Alone.
4. Docs, changelogs. Size S. After 2.

## 11. Tests
- `orrery-platform`, Windows: after `full_speed()`, `EnumWindows` finds one `OrrerySpeed` of this process, visible when plugged in; the window in front
  is the one that was; `Windows::windows()` does not list this process.
- `WM_CLOSE` sent to it: it is still there. `plugged` is a pure function of `ACLineStatus`: 0, 1, 255.
- `orrery-node`: with `node.full_speed = false`, no such window.
- `orrery-node`, the task's XML has `<Priority>4</Priority>`; `macos.rs`, the plist has `Interactive`; an old plist gets it once, a second pass changes
  nothing, and one a person edited keeps their lines.
- `orrery-cli/tests/node.rs` (it registers a real task): a task with the old text, run once, has the new one, with the same arguments, `--listen` included.
- **Speed is not in the tests**: a loaded computer would break them. By hand, the loop of §2 in a session: PowerShell, Git Bash, inside Claude Code.
- **By hand, before the release:** the screen locked, the display off, a Remote Desktop session disconnected, another virtual desktop, a game in full
  screen, and the plug pulled and put back. The node does not show under "Apps" in Task Manager, nor in Alt+Tab.
- By hand, on a Mac: `launchctl print gui/$UID/dev.orrery.node` says `spawn type = interactive`, and `ps -o pri=` in a session says 31. An old plist is
  repaired, and macOS shows no notice of a new login item.

## 12. Targets
| | Now | Must be |
|---|---|---|
| One thread, a program two levels down, plugged in | 1061 to 2040 ms | under 450 |
| 20 threads | 3330 ms | under 700 |
| The same through Git Bash | 2138 to 3066 ms | under 450 |
| Processor time of the `orrery-speed` thread, 20 idle agents, 10 minutes | none | 0 ms |
| Added to the node, whatever the sessions | none | 1 thread, 1 window, under 1 MB (450 KB measured) |

## 13. Way back
`node.full_speed = false`, then restart the node. To remove it: take out the call. Nothing is kept on disk.

## 14. Docs
- `docs-site/reference/config-keys.md`: `node.full_speed`.
- `docs-site/use/desktop.md`: "Full speed for your sessions", beside "Slow checkouts on Windows". `docs-site/automate/serve-attach.md`: one line and a link.

**Limits, for the page:**
- On battery Windows decides, as before. Plug in, and what runs speeds up. On a Mac there is no such difference: full speed on battery too.
- More heat and fan noise while your agents work. `[node] full_speed = false` turns it off after a restart of the node (Windows only).
- A program that asks for slow mode itself keeps it.
- A node started over SSH or as a service on Windows has no desktop: its programs stay slow.
- Programs in WSL, in Docker, or started by a service are not covered: the node does not start them.
- A server that outlives a restart of the node is slow until you start it again.
- A node registered at login before this version is right from the second login on.
- What the checks by hand of §11 find on a locked screen.

## 15. Changelog
Both `clients/desktop/CHANGELOG.md` and `CHANGELOG.md`:

> - **Sessions run at full speed on Windows.** Shells, agents and the builds they start no longer stay on the slow cores while your computer is plugged
>   in: up to 6 times faster on a laptop with fast and slow cores. On battery Windows decides, as before. `[node] full_speed = false` turns it off.

## 16. Not checked
- **G with the screen locked, the display off, a disconnected Remote Desktop session or another virtual desktop.** The first matters most: agents work
  overnight. It needs a person at the computer, one minute, before building.
- That the speed holds for days: tried for 35 s.
- The real change of power, Windows 10, AMD and Arm processors, a computer with one kind of core, the energy used, a Mac.
- The low priority of a login task: read, not measured. That `schtasks /Create /F` is safe from inside the task that runs: the test of §11 says.
