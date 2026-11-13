# Algorithms and complexity · audit 2026-11-12

Where the cost of a step grows with the size of the session, the answer or the rule set.
Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** Streaming is linear. Three paths are not: a model pass (quadratic over a turn), a long line in the TUI
(quadratic in its length), and a permission check (filesystem work per rule).

## What was measured

| Input | Result (M) | Shape |
|---|---|---|
| One answer as 1k / 4k / 16k / 64k chunks | 233 / 248 / 443 / 1,022 ms | linear, about 12.5 µs a chunk |
| One turn of 10 / 40 / 160 / 320 / 640 / 1280 passes | 0.30 / 0.51 / 1.4 / 4.1 / 11.3 / 36.5 s | 0.23 s + 6.3 ms·n + 17 µs·n² |
| CPU at 1280 passes | `orrery.exe` 29.1 s of 37 s wall | the host, not the extensions |
| A 48 KB answer as 600 short lines | TUI client 3.5 s CPU; the screen keeps up | grows with the answer |
| The same 48 KB as one line | client 13.7 s CPU in 16 s; half the text on screen at the same moment | quadratic in line length |

The quadratic part of a turn passes the linear part near 360 passes. At 640 passes a pass costs about 30 ms of
host CPU: small against a model's seconds, large for sub-agent trees and day-long sessions.

## Items to work on

- [x] **89 · A pass costs more as the session grows: time is quadratic in passes** · P2 · plan 52 F1
  - Proof (M): the table above.
  - Causes (Read):
    - `harness/extensions/crates/orrery-ext-session-sqlite/src/read.rs:292-313`: every `materialise` reads and
      decodes the whole ancestry, rows below the compaction watermark included. Called at
      `orrery-kernel/src/turn.rs:1973`, `:2321`, `:2588`, `:2748`, `:3948`. Decision 0006 already names this cost
      ("Every pass re-reads the whole history").
    - `orrery-kernel/src/turn.rs:1545`: every tool round reloads all rows of the branch to find this round's
      failed calls.
    - `orrery-provider/src/counter.rs:66`, `:76` and `orrery-proto/src/frame.rs:123-126`: each token count
      serialises every tool input and result to a `String`. A pass counts the history three to five times.
    - `orrery-kernel/src/context.rs:94-105`: `messages()` deep-clones the whole history on each call.
    - `orrery-session/src/algebra.rs:135-144`: each elided turn re-clones and recounts every kept message.
    - Linear finds inside loops: `turn.rs:3769`, `:3810`, `:4364` (a `Vec::contains` per row).
  - Fix: read only rows above the watermark; take failed calls from the outcomes already in hand; count through a
    byte counter and cache a count per turn; count over references; index rows by id once.
  - Check: the pass-scaling run. Pass: time linear in passes up to 1,280.

- [x] **91 · One long line makes the TUI fall behind** · P2 · plan 52 F2
  - Proof (M): the table above.
  - Causes (Read):
    - `harness/clients/cells/src/el/markdown.rs:47` builds a `String` of the rest of the line at every character.
    - `clients/ratatui/src/app/screen.rs:358-361`: the live turn is never cached, so the whole answer is parsed and
      laid out again on each draw, every 50 ms and after every batch of frames.
    - `clients/ratatui/src/app.rs:1183` with `testing.rs:28-35`: every running surface, the streaming answer
      included, is deep-cloned on each applied frame. `clients/cells/src/from.rs:993` clones it again per draw.
    - `clients/cells/src/lib.rs:384-387`: wrapping one long word re-collects the rest of it per chunk.
    - `core/crates/orrery-client/src/store.rs:694-704`: one UI patch serialises and parses the whole UI document.
  - Fix: slice by byte offset; cache the rows of finished lines of the live answer and lay out only from the last
    newline; pass surfaces by reference; patch the document in place.
  - Check: the one-line recording keeps up with the short-line one.

- [x] **92 · A permission check does filesystem work once per rule** · P2 · plan 52 F3
  - Read: `orrery-policy/src/match.rs:166-167` normalises the target inside each path rule; `:299-318` calls
    `dunce::canonicalize` on it and on each missing parent. The check runs on an async worker.
  - Fix: normalise the target once per call and pass the result to every rule.
  - Not measured.

- [x] **108 · Small Rust costs** · P3
  - Read: `orrery-kernel/src/output.rs:81` copies an output into a `Vec<char>` to cut it;
    `orrery-ext-tools-builtin/src/diff.rs:122-125` recounts from the first op for each hunk;
    `orrery-host-rpc/src/node.rs:866` clones the tool input on every call; `orrery-broker/src/proc.rs:299`, `:321`
    apply the wall clock twice.

## What is good already

- The stream parser is a linear byte splitter with a frame cap, and tool-call fragments are accumulated once
  (reviewed, not re-read: `orrery-openai-wire/src/sse.rs:55-75`, `orrery-provider/src/accumulate.rs:103`).
- Text deltas are appended in place and merged per client tick (`orrery-transport/src/coalesce.rs:73-105`).
- Settled turns are cached per width in the TUI (`clients/ratatui/src/app/screen.rs:358-361`).
- Policy globs and regexes are compiled once (reviewed, not re-read: `orrery-policy/src/match.rs:76-113`).

## Not checked

- Resume and replay time on a large session.
- `grep` and `glob` on a large repository (their correctness is in [code-quality.md](code-quality.md), item 77).
- Any of this on a real model, where a pass takes seconds.
