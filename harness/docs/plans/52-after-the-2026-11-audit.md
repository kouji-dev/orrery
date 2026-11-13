# Plan 52 · After the 2026-11 audit: the first five minutes, the boundary, bounded memory

**Status.** Written 2026-11-12. Nothing here is built. A draft of step C1 was written, unit-tested and taken out
again the same day, when the owner asked for analysis only; what it proved is under C1.
**Goal.** A person who installs Orrery gets a first answer by following the quickstart, the site says only what the
binary does, the default shell stays inside the boundary, no built-in tool loses data, and the process holds the same
memory after an hour idle as after a minute.
**Evidence.** [The audit of 2026-11-12](../audits/2026-11-12/README.md), one file per aspect: every finding with
its proof (a measurement, or the lines read), the baselines, how each was measured, and the competitor table. Item
numbers below (69 to 114) are its. This plan orders the work and says how each step is built and checked.

| Aspect | Items | Steps here |
|---|---|---|
| [Performance](../audits/2026-11-12/performance.md) | 74, 100, 103, 110, 113, 114 | B3, C1, F8, F9 |
| [Memory](../audits/2026-11-12/memory.md) | 109, 90, 87, 102, 112 | C1, F9 |
| [Algorithms](../audits/2026-11-12/algorithms.md) | 89, 91, 92, 108 | F1, F2, F3 |
| [Threads and async](../audits/2026-11-12/threads-and-async.md) | 101, 93, 94, 98, 96 | F4, F5, F7, F8, F9 |
| [Code quality](../audits/2026-11-12/code-quality.md) | 76, 77, 97, 99 | C3, C4, F7, F9 |
| [Codebase](../audits/2026-11-12/codebase.md) | 75, 88, 107 | A1 |
| [UI and UX](../audits/2026-11-12/ui-ux.md) | 73, 72, 79, 80, 81, 82, 95, 104, 105, 111 | B2, B6, D3, E1, E2, E3, F6 |
| [DX](../audits/2026-11-12/dx.md) | 71, 83, 84, 85, 106 | B1, B5, E4 |
| [Product and positioning](../audits/2026-11-12/product-and-positioning.md) | 69, 70, 78, 86 | B4, C2, D1, D2 |
**Covers.** No decision yet. Wave 0 lists the decisions the owner has to take first; nothing in a later wave that
depends on one starts before it is written.
**Builds on.** [Plan 45](45-next-release-ade-and-packages.md) (the release in flight) and
[plan 46](46-separate-releases-and-defaults.md) (the first-run defaults this plan changes the picker of).
**Mockups.** To draw before building, each marked "not built · plan 52": the first-run provider list (B2), the
composer with a caret (D3), `/resume` (E3), the shell prompt under the new default (C2). The TUI first, then Ink and
`@getorrery/chat` in the same change (decisions 0091, 0096, 0101).

## The owner's direction (2026-11-12)

- **Cloud is on standby.** No step here touches `cloud/`, the relay or the runner. Their open items stay in
  [`TODO.md`](../../../TODO.md).
- **The Claude sign-in is for testing.** No step ships or advertises it. It needs Anthropic's approval before it is
  offered to anyone (the quote is in the audit's product file).
- **The pitch against Pi is "extensions in any language"**, not grants or the ledger. SDKs are kept to Rust and
  TypeScript for now; another language is a new SDK (D2).
- **"Down to the loop" must be true**, not reworded (D1).
- **Memory must not grow with time.** Bounded, and as small as it can be (wave C).

## Impact check

- **Levels touched:** Permissions (C2), Tools (C3, C4, E2), Providers (B1, B2, B3), UI and Clients (C1, D3, E1, E3),
  the loop (D1), Extensions and the SDK (D2), Sessions (C1, F1).
- **Invariants:** none is removed. C2 narrows a default; it widens nothing.
- **What breaks, said once:**
  - C2: `orrery run -p` no longer runs `bash` unless a rule allows it or `--consent always` is passed. Scripts that
    rely on today's default stop with a message that names the rule to add.
  - C1: a client that re-attaches after falling far behind is sent to the session store sooner than today.
  - D3: the catalog rule "the caret is always at the end" (`harness/clients/ink/src/catalog.ts:17`) changes for
    every client.

### Decisions this plan needs

| # | Recorded today | Evidence it costs | Proposed amendment | Steps it blocks |
|---|---|---|---|---|
| W0.1 | The default floor allows `spawn(*)` (`orrery-config/src/merge.rs:169`, decided 2026-09-19) | Item 69: `curl` returns 200 while `permissions explain` says `net` is denied | Shell is `ask`; read and write keep their floor | C2 |
| W0.2 | [0103](../decisions/0103-the-defaults-install-on-first-run.md) §3: `openai-compat` is the only provider installed | Items 71, 72: both quickstart commands exit 2 | The default stays; `/providers` and `providers add` list and install Orrery's own providers | B1, B2 |
| W0.3 | [0008](../decisions/0008-run-and-agents.md) and [0078](../decisions/0078-extensions-drive-the-run.md) §6: nothing returns "continue" | Item 78: the landing page shows a `flow` key that does not exist; no example uses a driver | Say what "the loop" covers; decide whether a pass-level seam is added, or the existing ones are enough once shown | D1 |
| W0.4 | The catalog: the input's caret is at the end | Item 73 | A caret position is part of the input's state, in every client | D3 |
| W0.5 | Platform [0027](../../../docs/decisions/0027-repositories-and-builds.md): private repositories | Item 84: the SDK's repository link answers 404 | Open the SDK and the examples, or point the links at `orrery-releases` | B5 |
| W0.6 | Platform [0033](../../../docs/decisions/0033-ci-tests-run-on-main.md) and [plan 19](../../../docs/plans/19-releases-from-the-owners-pc.md): tests local only | Item 75: 72% of Rust tests and 660 TypeScript cases run in no gate | The gate stays local and becomes complete | A1 |
| W0.7 | [0096](../decisions/0096-ink-moves-with-ratatui.md): Ink matches ratatui frame for frame | Ink is private, unpublished, its tests ungated | Keep or suspend parity; D3 and E1 cost twice while it holds | D3, E1 |
| W0.8 | The replay ring holds 8192 frames (`orrery-transport/src/lib.rs:61`) | Item 109 | A byte budget beside the count; superseded UI frames fold | C1 |
| W0.9 | The outbound queue to an extension is unbounded, on purpose (`orrery-jsonrpc/src/client.rs:162-166`) | Item 94 | A bound, or a credit per chunk | F5 |

The same rows, with their evidence in full: [decisions-to-revisit.md](../audits/2026-11-12/decisions-to-revisit.md).

## Wave A · The gate, before anything else changes

- [x] **A1 · The release gate runs every harness test** (item 75).
  - Change: `scripts/release/local-harness.mjs:294-309` tests every package it already lints (the list it builds
    at `:293`), and runs the TypeScript suites of `clients/ink`, `cells-ts`, `chat-angular`, `bind-ts`, `anim-ts`.
    `.github/workflows/test.yml` gets the same list, so the two stay one.
  - Check: the gate's log names each crate; a test broken on purpose in `orrery-policy` stops a dry run.
  - Before relying on it: the last 10 CI runs failed, so expect red tests on the first full run. Fix or mark each;
    do not trim the list.
  - Cost: unknown until run once. A cold harness build was 35 minutes on CI.

## Wave B · The first five minutes

- [x] **B1 · `providers add <kind>` works from a fresh install** (item 71; needs W0.2).
  - Change: when the kind is one of Orrery's own and not installed, install it, then go on
    (`orrery-cli/src/cmd/providers.rs:573-583`). The hint after a first run lists every first-party kind, not only
    the installed one (`:561-568`).
  - Docs: `docs-site/start/quickstart.md`, `use/providers.md`, `reference/cli.md`.
  - Check: on an empty home, the two commands at `quickstart.md:19` and `:26` exit 0 against a local Ollama and a
    mock endpoint.
- [x] **B2 · The first run lists Orrery's providers** (item 72; needs W0.2 and a mockup).
  - Change: `orrery-cli/src/flows/setup.rs:75-79` lists the first-party providers from the extension list, marks
    what is installed, and installs on pick.
  - Check: the first-run recording shows more than `openai-compat`; picking `ollama` ends on its model list.
- [x] **B3 · The output cap** (item 74).
  - Found while planning: no per-model output limit exists anywhere in the code (no hit for `max_output` outside the
    4,096 at `orrery-kernel/src/turn.rs:637`). Decision 0070 gives each model its window; the output limit belongs
    beside it.
  - Change: a model's entry carries its output limit; the kernel uses it; with none known, a larger default.
    `maxOutputTokens` is documented in `reference/config-keys.md`.
  - Check: the request to the mock endpoint carries the model's limit; a `finish_reason: length` answer still ends
    with the cut-off message.
- [x] **B4 · The site says what the binary does** (item 70).
  - Change in `landing/index.html`: `orrery publish` (`:1375`, `:1468`), "any Wasm language" (`:38`, `:1294`),
    "One static binary … nothing to keep in sync" (`:1292`), and the `pgvector`, `jira`, `linear` and `flow` samples
    (`:1284`) are cut or labelled "planned" and "example". The mockups in `design/landing/` change with it.
  - Check: every command and key shown on the page exists in `orrery --help` or `reference/config-keys.md`.
- [x] **B5 · Links and licence** (item 84; needs W0.5). A `LICENSE` file; `repository` in `Cargo.toml:37` points
  somewhere a reader can open.
- [x] **B6 · The key sheet lists only keys that work** (item 79). `clients/ratatui/src/app/screen.rs:113-116` loses
  `@`, `esc esc` and `shift+tab` until each is built; Ink and the mockup with it.

## Wave C · The boundary, data, memory

- [x] **C1 · Memory does not grow while a panel is open** (items 109, 110, 90).
  - What grows (measured): `/extensions` and `/ps` add 1.3 to 1.4 MB every 10 s to the host and never give it back.
    Read, not run: an open agent view and an open process view do the same through the same path
    (`orrery-cli/src/session.rs:3324-3345`, `view_props` at `:1589`): the agent's whole thread is read from the store
    twice a second and sent again each time its age text changes. Not a source, by reading: the Cloud sync timer
    (the `spawn` loop of `cmd/cloud_sync.rs`, at lines 605-650 when read, publishes nothing) and the sign-in recheck (`flows/setup.rs:513-530`).
  - Three changes, each needed:
    1. **The ring is bounded by bytes.** `ReplayRing` (`orrery-transport/src/replay.rs`) gets a second constructor,
       `bounded(frames, bytes)`, used by `Hub::new`. It keeps the wire size of each frame (counted through a
       writer, nothing allocated) and drops the oldest while over either bound; the newest frame always stays.
       Proposed budget: 4 MiB, about 8192 ordinary frames. `ReplayRing::new` and `Hub::with_capacity` stay exact,
       because `orrery replay` reads every frame back (`orrery-cli/src/cmd/replay.rs:205-207`).
    2. **Superseded UI frames fold.** In a bounded ring, a `STATE_DELTA` made only of `replace` ops is merged into
       the frame before it when that one is the same kind, by the rule the per-client coalescer already uses
       (`coalesce::merge`). The folded frame keeps the first `seq` in `merged_from`, and `earliest()` reads it. A
       clock redrawn for an hour is one slot.
    3. **A panel sends what changed.** `View::put` and `View::notice` (`orrery-cli/src/view.rs`) compare the node on
       screen with the new one: nothing when equal, otherwise one op per field that differs (objects compared field
       by field, a list replaced whole). The comment on `Publisher::ui` then holds.
  - Also in this step: the TUI stops redrawing 20 times a second once a turn has ended
    (`clients/ratatui/src/app.rs:549`, item 110); the agent view reads its thread when the branch gains a row, not
    on every tick.
  - The draft, for whoever builds it: written and removed on 2026-11-12. With it, 4 new ring tests passed (an hour
    of replaces is one slot; only neighbours fold; the byte budget holds and reports too-old; a ring made by count
    is unchanged) and the transport crate's 69 tests passed. Not done: the `orrery-cli` build, the `view` and
    `session` tests, the measurement below.
  - Risk to check first: 11 tests in `orrery-cli/src/session.rs` read the ring back as text (`wire(&hub)`); a test
    that expects an intermediate value of a replaced field will no longer see it.
  - Check: the recording of item 109 again (a turn, `/ps` for 75 s, `/extensions` for 90 s), sampling the host's
    private bytes every 5 s. Pass: no upward trend while a panel is open, and the same number a minute after it
    closes. Then the 1,280-pass run of item 90: private bytes within a few MB of the 160-pass run.
  - Limits to write on the docs page that covers attach: a client far behind re-reads the store sooner; a replayed
    frame may stand for several.
- [x] **C2 · The shell asks** (item 69; needs W0.1 and a mockup of the prompt).
  - Change: the floor at `orrery-config/src/merge.rs:202-204` moves `spawn` from `allow` to `ask`. At a terminal the
    person is asked once per command shape; under `run -p` it is denied with the rule to add
    (`--consent` already decides, see `orrery --help`).
  - Docs: `use/permissions.md` (the floor at `:41`), `extend/overview.md:44`, `harness/docs/architecture.md:49` (the
    row that says "Core-enforced" for an OS sandbox that is not built), `reference/cli.md`.
  - Check: the four scripted calls of item 69. Pass: `bash` writing outside the workspace and `bash` running `curl`
    are both asked at a terminal and denied under `run -p`.
  - Not in this step: an OS sandbox. It is its own plan; until then the docs say so.
- [x] **C3 · `edit` refuses a file it cannot read as text** (item 76). `orrery-ext-tools-builtin/src/files.rs:156`
  uses `String::from_utf8` and answers `bad_input`, as `write` does at `:65`. Check: the Latin-1 file of item 76 is
  byte-identical after a refused edit.
- [x] **C4 · `grep` and `glob` search the project** (item 77).
  - Change: the walk honours `.gitignore` and skips `.git`; a cut-short walk prints a line; paths are relative to
    the workspace; the schema says "literal text", or the tool takes a regex. `max_matches` gets a ceiling.
  - Check: the three-file fixture of item 77. Pass: `src/a.txt` is found, `node_modules/dep/x.js` is not, and the
    result holds no absolute path.

## Wave D · The pitch

- [x] **D1 · "Down to the loop" is shown to be true** (item 78; needs W0.3).
  - What exists: 13 points where an extension acts (`docs-site/extend/the-loop.md:36-52`), `driver`, `run.send`,
    timers and holds (decision 0078).
  - What is missing: no example under `harness/extensions/examples/` uses a driver; the landing page shows
    `[harness] flow = your own flow`, and no `flow` key exists (`reference/config-keys.md:21` has `driver`).
  - Steps: (1) the owner's answer to W0.3; (2) one example extension that replaces the flow, plan, act, verify,
    with a driver and interceptors, with its fixture and its clip; (3) the landing page shows that example's real
    keys; (4) if W0.3 adds a pass-level seam, its decision and its build go here.
- [x] **D2 · "Any language" is backed** (item 86).
  - Today: SDKs for Rust and TypeScript; the `python` and `process` runtimes run without one; Wasm does not run.
  - Steps: the headline says any language; `extend/overview.md` gets a table of language, SDK, status; one worked
    extension with no SDK, speaking the protocol directly, proves the claim; a Python SDK is a later, separate
    step when asked for.
- [x] **D3 · The input has a caret** (item 73; needs W0.4, W0.7 and a mockup).
  - Change: a caret index in `clients/ratatui/src/composer.rs`; left, right, home, end, delete, word moves and
    word delete; a Ctrl chord never types its letter (`:215`). Ink and `@getorrery/chat` in the same change.
  - Check: the recording of item 73. Pass: `hello wrold`, Left ×3, `X` sends `hello wrXold`; Ctrl+A types nothing.

## Wave E · What every competitor has

- [x] **E1 · Syntax highlighting** (item 80; cost doubles under W0.7).
- [x] **E2 · A `web` extension: fetch and search** (item 81), with `net` as `ask`.
- [x] **E3 · `/resume` in the TUI, and input history that survives** (item 82; mockup first).
- [x] **E4 · `orrery ext new`** (item 85), and `install --link` through a junction on Windows (item 83).

## Wave F · Speed and robustness

Each is in the audit with its lines; none blocks a release.

- [x] **F1 · A pass costs the same at pass 1,000 as at pass 10** (item 89). Read only rows above the watermark; take
  failed calls from the outcomes in hand; count tokens through a counter and cache a count per turn; count over
  references. Check: the pass-scaling run; pass: time linear in passes up to 1,280.
- [x] **F2 · One long line does not stall the TUI** (item 91). Check: the one-line recording keeps up with the
  short-line one.
- [x] **F3 · A permission check normalises its target once** (item 92).
- [x] **F4 · A child joins its job before it runs** (item 93).
- [x] **F5 · A slow extension slows its sender** (item 94): bounded queues, a line cap while reading.
- [x] **F6 · The TUI redraws on resize and counts wide characters** (item 95).
- [x] **F7 · No silent loss** (items 96, 97): the first-run Ctrl+C, the config journal, the writer claim, the exit
  inside the runtime.
- [x] **F8 · The session store** (items 98, 114): one writer per file, a read pool, the missing index, cached
  statements, a limit on the write-ahead log.
- [x] **F9 · Tool dispatch and MCP** (item 99); **the config resolved once** (item 100); **a small runtime**
  (item 101); **no console host per extension** (item 102); **a default pass limit under `run -p`** (item 103).

## How the numbers were measured

So a check can be run again. Every run used a separate `ORRERY_HOME`, a trusted empty workspace and
`--provider fixture:<file>`; nothing was sent to a paid API.

- **Timing.** A script spawns the command n times and times each with a high-resolution clock; it prints min,
  median, p90, max. Compare with `git --version` and `node --version` run the same way, in the same minute.
- **Scripted tool calls.** A fixture file holds one pass: `started`, `tool-use-start` with the tool's name,
  `tool-use-delta` with the JSON input, `tool-use-end`, `usage`, `done` with `stop: tool-use`. The provider replays
  it on every pass, so `[budget] maxTurns = N` in the test home sets the number of passes.
- **Streaming.** One pass of N `text-delta` lines.
- **The request.** A local HTTP server that answers `/v1/models` and one short stream, and saves each request body;
  run with `--provider openai-compat:mock@http://127.0.0.1:<port>/v1`.
- **The TUI.** A headless terminal recorder plays keys into `orrery` and saves screenshots; nothing takes focus.
- **Memory and CPU.** While a run or a recording plays, sample each process under the test folders every 4 to 5 s:
  private bytes, working set, handles, threads, CPU time. Stop only those processes, by id.

## Risks

- **A1 turns the release red.** Ten failed CI runs say tests are broken today. The first full gate will take time
  that no later step can start without.
- **C2 changes what people's scripts do.** It needs a line in the release notes and an error that names the rule.
- **C1 changes what a re-attaching client is sent.** The store fallback exists (`Hub::join`), but is exercised less
  than the ring. Test a client that falls 5,000 frames behind.
- **D3 and E1 are built twice or three times** while Ink and the chat must match the TUI.
- **Everything measured is Windows.** A step is not done until its check has also run on macOS or Linux.
- **No real model was used.** B3 and F1 need one run on a real model before their numbers are quoted.

## Not in this plan

- Cloud, the relay, the runner, the phone.
- The Claude sign-in.
- An OS sandbox.
- Opening the whole repository (W0.5 covers the SDK's links only).
