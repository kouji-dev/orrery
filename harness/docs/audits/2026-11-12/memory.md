# Memory · audit 2026-11-12

The owner's rule: memory is bounded, as small as it can be, and does not grow with time.
Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** At rest the host is small and flat (10.2 MB private). Two things break the rule: a panel that is open
grows the host by about 1 MB every 10 seconds, and every model pass leaves about 27 KB behind.

## What was measured

| State | Host (`orrery.exe`) private memory (M) |
|---|---|
| Nothing open, 4 minutes, before and after one turn | flat at 10.2 MB |
| `/tasks` open, 45 s | flat at 10.5 MB |
| `/ps` open, 45 s | 12.9 to 19.1 MB: about 1.4 MB per 10 s |
| `/extensions` open, 2 minutes | 10.3 to 25.8 MB: about 1.3 MB per 10 s |
| After the panel closes | growth stops; the memory is not given back |
| One turn of 160 / 320 / 1280 passes | 25.2 / 29.2 / 55.3 MB |
| Process tree in a run | 73.9 MB working set: orrery 23.6, 3 extensions 17.5, 4 `conhost.exe` 32.8 |

The `/ps` panel shows the host's own number rising (`kernel 19.1 MB`): watching memory there is what grows it.

## Items to work on

- [x] **109 · Memory grows by about 1 MB every 10 seconds while `/extensions` or `/ps` is open** · P1 · plan 52 C1
  - Reported by the owner, 2026-11-12; reproduced (M, table above).
  - Cause (Read), three parts:
    - `harness/core/crates/orrery-cli/src/control.rs:735-748` republishes the whole panel every second
      (`ext_view.rs:24`, `TICK` = 1 s), the full list of 22 extensions included, whatever is shown.
    - `harness/core/crates/orrery-cli/src/view.rs` `put` always returns an `add` of the whole node, changed or not.
      The comment on `fn ui` in `session.rs` ("nothing goes out when nothing changed") does not hold for it.
      `notice` has the same shape.
    - Every frame is kept in the replay ring, bounded by count and not by size:
      `harness/core/crates/orrery-transport/src/lib.rs:61` (`REPLAY_RING_FRAMES` = 8192), `replay.rs` `push`.
  - E: about 130 KB kept per frame, so about 1 GB when the ring is full, after 2.3 hours open. Not run that long.
    More installed extensions make each frame larger.
  - The same path, read and not run: an open agent view and an open process view
    (`orrery-cli/src/session.rs:3324-3345`, `view_props` at `:1589`). The agent's whole thread is read from the store
    twice a second, and sent again each time its age text changes.
  - Not a source, by reading: the Cloud sync timer (the `spawn` loop of `cmd/cloud_sync.rs`, at lines 605-650 when read, publishes nothing) and the sign-in
    recheck (`flows/setup.rs:513-530`).
  - Fix, three changes, each needed:
    1. The ring is bounded by bytes as well as by count. A second constructor, `bounded(frames, bytes)`, used by
       `Hub::new`; it keeps each frame's wire size and drops the oldest while over either bound; the newest frame
       always stays. Proposed budget: 4 MiB, about 8192 ordinary frames. `ReplayRing::new` and `Hub::with_capacity`
       stay exact, because `orrery replay` reads every frame back (`orrery-cli/src/cmd/replay.rs:205-207`).
    2. Superseded UI frames fold. In a bounded ring, a `STATE_DELTA` made only of `replace` ops merges into the
       frame before it when that one is the same kind, by the rule the per-client coalescer already uses
       (`coalesce::merge`). The folded frame keeps the first `seq` in `merged_from`. A clock redrawn for an hour is
       one slot.
    3. A panel sends what changed. `put` and `notice` compare the node on screen with the new one: nothing when
       equal, otherwise one op per field that differs.
  - What the draft proved (written and removed 2026-11-12): 4 new ring tests passed (an hour of replaces is one
    slot; only neighbours fold; the byte budget holds and reports too-old; a ring made by count is unchanged), and
    the transport crate's 69 tests passed. Not done: the `orrery-cli` build, its `view` and `session` tests, and
    the measurement.
  - Risk: 11 tests in `orrery-cli/src/session.rs` read the ring back as text; one that expects an intermediate
    value of a replaced field will no longer see it.
  - Check: a turn, `/ps` for 75 s, `/extensions` for 90 s, sampling the host's private bytes every 5 s. Pass: no
    upward trend while a panel is open, and the same number a minute after it closes.
  - Not tested: MCP servers, `orrery ext ps --watch`, the ADE.

- [x] **90 · Memory grows with every pass and several structures are never trimmed** · P2 · plan 52 C1
  - Proof (M): about 27 KB kept per pass, for passes that add under 1 KB of history (table above).
  - Candidates (Read): the replay ring of item 109 (every tool result is a frame);
    `orrery-agents/src/lib.rs:2891` (an event log read only by `orrery-harness/src/facades/model.rs:215`);
    `orrery-kernel/src/turn.rs:680`, `:707` (per-branch maps with no remove); `orrery-policy/src/token.rs:234` (a
    token per allow, removed only at `:250` and `:284`, with no expiry sweep); `orrery-memory/src/lib.rs:212-214`.
  - Overlaps [`TODO.md`](../../../../TODO.md) 59.
  - Fix: after item 109, measure again; then cap or drop the logs, forget a branch when its agent ends, sweep
    expired tokens.
  - Check: private bytes after 1,280 passes within a few MB of 160 passes.

- [x] **87 · An unused provider process starts on every run** · P2 · plan 52 F9
  - Proof (M): `orrery-ext-provider-openai-compat.exe` (6.7 MB plus a 7.5 MB console host) alive during a
    fixture-only run.
  - Fix: start a provider on first use. The repository's own rule: "A part nobody uses adds no work."

- [x] **102 · Each extension gets its own console host on Windows** · P3 · plan 52 F9
  - Proof (M): 4 `conhost.exe` = 32.8 of 73.9 MB.
  - Read: `orrery-ext-api/src/proc.rs:13-17` asks for no window, which still creates the host.
  - Fix to try: a detached process.

- [x] **112 · Opening `/extensions` once leaves about 180 handles and 20 threads behind** · P3
  - Proof (M): host handles 162 to 349 and threads 27 to 52 on open; 342 and 47 a minute after closing.
  - Fix: drop the fetch client and its threads when the panel closes.

## Not checked

- macOS and Linux.
- A session of hours on a real model.
- The TUI client's memory on a very long transcript (it stayed at 6 to 7 MB in every run here).
