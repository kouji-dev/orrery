# Threads and async · audit 2026-11-12

How processes, threads, tasks and queues are managed. From reading the code; the counts are measured.
Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** The model is sound: one process per extension, a kill-group per process tree, no lock held across an
await in the kernel, calls that race their cancel token. The gaps are at the edges: queues with no bound toward a
slow extension, a kill-group joined too late on Windows, and more threads than the work needs.

## How it runs today

| What | How (Read) |
|---|---|
| The host | a multi-thread Tokio runtime with the default worker count (`orrery-harness/src/lib.rs:340`). M: 32 to 37 threads on 20 cores |
| The TUI client | its own process, a multi-thread runtime (`clients/ratatui/src/client.rs:81`) and a key-reader thread |
| An extension | its own process; the Rust SDK pins 2 workers (`orrery-ext-sdk/src/lib.rs:150-151`) |
| Per extension, in the host | a supervisor actor, four connection tasks (writer, notes, ordered lane, reader), a stderr pump |
| Per tool call | one task for the call; one task per request the extension sends back, capped at 256 |
| Heartbeat | a ping per extension every 15 s (`orrery-host-rpc/src/supervisor.rs:46`) |
| The session store | one writer thread and connection per session; one read connection behind a mutex |
| Containment | Windows: a Job Object closed on drop. Unix: `setsid`, then `killpg` (`orrery-broker/src/contain.rs:1-14`) |

## Items to work on

- [x] **93 · On Windows a child joins its job after it has started** · P2 · plan 52 F4
  - Read: `orrery-platform/src/windows.rs:373-381` opens the process by pid and assigns it;
    `orrery-host-rpc/src/spawn.rs:82-83` calls it after `spawn()`.
  - Cost: a grandchild started before the assignment escapes the kill; a pid reused in between puts a stranger in
    the job. Unix: `orrery-platform/src/unix.rs:40-52` sends `killpg` on drop, after the child may have been reaped.
  - Fix: spawn suspended, assign by the child's own handle, resume. On Unix, skip the kill once the leader is
    reaped.
  - The windows are narrow; not reproduced.

- [x] **94 · Nothing slows the host down when an extension is slow** · P2 · plan 52 F5
  - Read:
    - `orrery-jsonrpc/src/client.rs:162-166`: the outbound queue is unbounded, by a comment that says on purpose.
    - `orrery-host-rpc/src/broker_bridge.rs:686-690`: each chunk of an HTTP body is queued without waiting.
    - `orrery-host-rpc/src/provider.rs:124`: the model-event channel is unbounded.
    - `orrery-jsonrpc/src/client.rs:424-428`: pings skip the 256-request cap.
    - `orrery-jsonrpc/src/framing/mod.rs:73`, `:123-135`: a line with no newline is buffered before the size check.
  - Cost: host memory grows with whatever the slow side has not read.
  - Fix: a bounded queue or a credit per chunk; cap the line while it is read.
  - The comment at `client.rs:162` records a choice: the fix needs it reversed on purpose.

- [x] **98 · Session store: threads and locks** · P2 · plan 52 F8
  - Read: one writer thread and connection per session, kept until delete
    (`orrery-ext-session-sqlite/src/lib.rs:124-134`); every read goes through one connection behind a mutex
    (`read.rs:38`, `:68-70`); no index on `branches(session)`; no `prepare_cached` anywhere; `schema.rs:56` repeats
    the index that `UNIQUE(branch, seq)` already makes.
  - Cost: a long read blocks every other read; `serve` keeps a thread per session it has ever opened.
  - Fix: one writer per database file, a small pool of readers, the missing index, cached statements.

- [x] **101 · 32 to 37 threads for one session** · P2 · plan 52 F9
  - Proof (M): thread count of `orrery.exe` on a 20-core machine.
  - Read: `orrery-harness/src/lib.rs:340` and `clients/ratatui/src/client.rs:81`.
  - Fix: pin a small worker count, as the SDK does.
  - Check: the thread count, and the turn timing unchanged.

- [x] **96 · Ctrl+C while a default is being placed can crash the first run** · P2 · plan 52 F7
  - Read, not run: `orrery-cli/src/cmd/first_run.rs:426-446` polls the same `quit` future again after it has
    completed, which panics.
  - Fix: leave the loop, or guard the branch.

Also read, smaller: 50 ms polling waits for a child's exit (`orrery-host-rpc/src/client.rs:207-213`,
`spawn.rs:364-366`); answer tasks that outlive a closed connection (`orrery-jsonrpc/src/client.rs:443-446`); a
workflow run not closed when its caller is dropped (`orrery-host-rpc/src/workflow.rs:180-188`).

## What is good already

- `unsafe` appears only in `orrery-platform` (29 blocks, non-test); 64 files carry `#![forbid(unsafe_code)]` (M).
- No lock is held across an await in the kernel, and a tool call races its own cancel token (reviewed, not re-read:
  `orrery-kernel/src/turn.rs:1758-1776`, `:3020-3056`).
- A client that falls behind is dropped, never waited for (`orrery-transport/src/lib.rs:53-58`).
- Output of a spawned command is capped while it is read, and both pipes drain together (reviewed, not re-read:
  `orrery-broker/src/limit.rs:113-134`).
- Extensions never get a console window (`orrery-ext-api/src/proc.rs:13-17`).

## Not checked

- Anything under load: several sessions in `serve`, a slow extension, a stalled client.
- macOS and Linux process handling.
- The node, relay and runner.
