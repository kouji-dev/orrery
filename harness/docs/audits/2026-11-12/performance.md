# Performance · audit 2026-11-12

Start, latency, tokens, idle cost and disk. Memory has [its own file](memory.md); what grows with the size of a
session is in [algorithms.md](algorithms.md). Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** The short path is fast: start equals `git` and Claude Code, a scripted turn is 266 ms, the first request
is 6 KB, streaming is linear. The costs are at the edges: a 4,096-token cap that fails the run, a TUI that keeps
redrawing after a turn, and work repeated at start.

## What measured well

| Metric | Result (M) |
|---|---|
| Start | 38 to 50 ms, level with `git` (57) and Claude Code (96 through `cmd /c` against 77 to 90) |
| One turn | 266 ms median, including starting three extension processes |
| First request | 6,064 bytes for an 830-character prompt and 11 tools |
| Streaming | linear: about 12.5 µs a chunk up to 64,000 chunks |
| Idle before a turn | about 5 ms of CPU a second per process |

## Items to work on

- [x] **74 · Output is capped at 4,096 tokens a pass, and hitting the cap fails the run** · P1 · plan 52 B3
  - Where: `harness/core/crates/orrery-kernel/src/turn.rs:637`; key `maxOutputTokens` at
    `orrery-harness/src/config.rs:172`, with 0 hits in `docs-site/reference/config-keys.md`.
  - Proof (M): the request carries `max_tokens: 4096`. A mock that answers `finish_reason: length` ends the run with
    exit 6, "the answer was cut off at the model's output limit".
  - Read: no per-model output limit exists anywhere in the code. Decision 0070 gives each model its context window;
    the output limit is not beside it.
  - Fix: a model's entry carries its output limit; the kernel uses it; with none known, a larger default. Document
    the key.
  - Check: the request to the mock endpoint carries the model's limit.
  - Not measured: how often a real task exceeds the cap.

- [x] **110 · After a turn, the idle TUI redraws 20 times a second for good** · P2 · plan 52 C1
  - Proof (M): client CPU about 5 ms a second before the first turn, about 42 ms a second after it, for 110 s idle.
  - Read: `harness/clients/ratatui/src/app.rs:549` marks the screen dirty on every 50 ms tick while `ended` is set;
    it is cleared only when the next turn starts (`app.rs:958`).
  - Fix: stop the tick once the "Done" mark has finished moving.
  - Check: client CPU after a turn within 2 ms a second of before it.

- [x] **100 · The config is resolved several times before the first prompt** · P2 · plan 52 F9
  - Read: `orrery-cli/src/cmd/layers.rs:301`, `:308`, `cmd/first_run.rs:109`, `cmd/interactive.rs:110`, each reading
    every layer, the trust store and the extension manifests again.
  - Fix: resolve once in `main` and pass it down.
  - Not measured on its own.

- [x] **103 · No default limit on passes** · P3 · plan 52 F9
  - Read: `orrery-kernel/src/budget.rs:291` enforces only when `max_turns > 0`.
  - Proof (M): a repeating tool call ran until it was stopped at 120 s.
  - Fix: a default cap under `run -p`.

- [x] **113 · Every installed extension is stored twice** · P3
  - Proof (M): `registry/quarantine` 30 MB beside `extensions` 30 MB in the test home, hours after install.
  - Read: created at `orrery-registry/src/install.rs:714`.
  - Fix: remove the staging copy once the install has landed.

- [x] **114 · The session store's log file is never cut back** · P3 · plan 52 F8
  - Proof (M): `sessions.db-wal` 42.6 MB beside a 32.6 MB `sessions.db` after the long-turn runs.
  - Read: no `journal_size_limit` or checkpoint setting in `orrery-ext-session-sqlite/src`.
  - Fix: set a size limit on the write-ahead log.

## Not checked

- Time to the first frame of the TUI, and frame cost in milliseconds (only CPU time over a window was sampled).
- Build time from source. CI's cold harness build was 26 to 41 minutes (M: `gh run list`); the transport crate's
  test build was 9 minutes cold on this machine (M).
- Token use on a real task.
