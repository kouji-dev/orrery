# Audit of 2026-11-12: index

A product and Rust audit of this repository at commit `33cfd78a`, measured on the published `harness-v0.4.0` Windows
x64 build. One file per aspect; each ends with the items to work on. Item numbers continue
[`TODO.md`](../../../../TODO.md), which ends at 68. The order of work is
[plan 52](../../plans/52-after-the-2026-11-audit.md).

## State · 2026-11-13

All 46 items are fixed and verified, each with its proof in [checklist.md](checklist.md). The release gate's own
commands pass on the tree that holds them: format and clippy on 72 packages, 3,897 Rust tests and 1,375 TypeScript
tests, 0 failed, in one run from start to end on the final tree. On Linux the same tree passes the same
step (3,878 Rust tests, 0 failed, every TypeScript suite), and the managed layer's 11 tests pass there on their own. Nothing is committed. Three things found on the way, outside the 46 and not fixed, are in the
checklist under "Found during this work".

Five items took a second pass after a first report called them open:

| # | Item | What closed it |
|---|---|---|
| 84 | Source links are dead for outsiders | No outward link leads into the private repository: packages and the extension list name the public one, and the docs show an example's source in the page. The repository stays private (platform decision 0027) |
| 88 | `orrery-cli` is too large | Three packages: `orrery-cli-core` (the library, 41,851 lines), `orrery-node` (the node and Cloud commands, 17,528), `orrery-cli` (the binary, 219) |
| 89 | Time is quadratic in passes | A provider is sent only what is new (decision 0139): 1,280 passes in 4.7 to 5.2 s against 35.2 s; 3.7 to 4.8 ms a pass from 320 passes to the 4,334th, where the model's window ends the turn |
| 90 | Memory grows with every pass | +4.4 to +5.1 MB from 160 to 1,280 passes, against +30 to +31 MB |
| 112 | A panel leaves handles and threads behind | The list is fetched by a child process: 153 handles before a panel, 158 after; threads 13 before, 10 after |

What the work did not do is in the checklist's rows and in the last section of
[baselines-and-method.md](baselines-and-method.md).
## The files

| Aspect | File | Items |
|---|---|---|
| Numbers to compare against, and how each was measured | [baselines-and-method.md](baselines-and-method.md) | none |
| Performance: start, latency, tokens, idle cost, disk | [performance.md](performance.md) | 74, 100, 103, 110, 113, 114 |
| Memory: bounded, and small | [memory.md](memory.md) | 109, 90, 87, 102, 112 |
| Algorithms and complexity | [algorithms.md](algorithms.md) | 89, 91, 92, 108 |
| Threads and async | [threads-and-async.md](threads-and-async.md) | 101, 93, 94, 98, 96 |
| Code quality: correctness and data safety | [code-quality.md](code-quality.md) | 76, 77, 97, 99 |
| Codebase: structure, tests, weight | [codebase.md](codebase.md) | 75, 88, 107 |
| UI and UX | [ui-ux.md](ui-ux.md) | 73, 72, 79, 80, 81, 82, 95, 104, 105, 111 |
| DX: setup and extension authoring | [dx.md](dx.md) | 71, 83, 84, 85, 106 |
| Product and positioning | [product-and-positioning.md](product-and-positioning.md) | 69, 70, 78, 86 |
| Competitors | [competitors.md](competitors.md) | none |
| Recorded decisions to revisit | [decisions-to-revisit.md](decisions-to-revisit.md) | none |

## How to read a proof

- **M** = measured: a command was run and the result is quoted.
- **Read** = the lines were read at this commit; nothing was run for it.
- **E** = estimated, with the method.

Priorities: **P1** blocks adoption, loses data or contradicts the pitch; **P2** a clear, proven gain; **P3** nice
to have.

## The owner's notes (2026-11-12)

- **Cloud is on standby.** Its code is ahead because it was being worked on. No Cloud item is scheduled; the open
  ones stay in [`TODO.md`](../../../../TODO.md) (15, 21 to 37).
- **The Claude sign-in is for testing only for now.** A product decision later.
- **The pitch against Pi is "extensions in any language".** Not grants or the ledger. SDKs are Rust and TypeScript
  only for now; a new language needs a new SDK (item 86).
- **"Down to the loop" has to be true.** A must-fix, not a wording change (item 78).
- **Memory must not grow with time.** Bounded, and as small as it can be (item 109).

## Every item, by priority

| # | Item | P | File | Plan 52 |
|---|---|---|---|---|
| 69 | The default shell goes around the boundary | P1 | product-and-positioning | C2 |
| 70 | The landing page states things the product cannot do | P1 | product-and-positioning | B4 |
| 71 | Quickstart step 1 fails as written | P1 | dx | B1 |
| 72 | The first run offers one provider and asks for an endpoint URL | P1 | ui-ux | B2 |
| 73 | The TUI input is append-only | P1 | ui-ux | D3 |
| 74 | Output capped at 4,096 tokens a pass; the cap fails the run | P1 | performance | B3 |
| 75 | Most tests run in no gate | P1 | codebase | A1 |
| 76 | `edit` corrupts a file that is not valid UTF-8 | P1 | code-quality | C3 |
| 77 | `grep` and `glob` search the wrong files, silently cut short | P1 | code-quality | C4 |
| 78 | "Down to the loop" is not yet true | P1 | product-and-positioning | D1 |
| 109 | Memory grows about 1 MB every 10 s while a panel is open | P1 | memory | C1 |
| 79 | The key sheet lists keys that do nothing | P2 | ui-ux | B6 |
| 80 | No syntax highlighting | P2 | ui-ux | E1 |
| 81 | No web fetch or search tool | P2 | ui-ux | E2 |
| 82 | No resume inside the TUI; history dies with the session | P2 | ui-ux | E3 |
| 83 | `install --link` fails on stock Windows | P2 | dx | E4 |
| 84 | Source links are dead for outsiders | P2 | dx | B5 |
| 85 | No extension scaffold | P2 | dx | E4 |
| 86 | Lead with "any language", and back it | P2 | product-and-positioning | D2 |
| 87 | An unused provider process starts on every run | P2 | memory | F9 |
| 88 | `orrery-cli` is 57,568 lines; `cloud` is a default feature | P2 | codebase | none |
| 89 | Time is quadratic in passes | P2 | algorithms | F1 |
| 90 | Memory grows with every pass | P2 | memory | C1 |
| 91 | One long line makes the TUI fall behind | P2 | algorithms | F2 |
| 92 | A permission check does filesystem work once per rule | P2 | algorithms | F3 |
| 93 | On Windows a child joins its job after it has started | P2 | threads-and-async | F4 |
| 94 | Nothing slows the host down when an extension is slow | P2 | threads-and-async | F5 |
| 95 | The TUI ignores a resize and miscounts wide characters | P2 | ui-ux | F6 |
| 96 | Ctrl+C during the first-run install can crash | P2 | threads-and-async | F7 |
| 97 | Three places drop an error that loses data | P2 | code-quality | F7 |
| 98 | Session store: threads and locks | P2 | threads-and-async | F8 |
| 99 | Tool dispatch and MCP | P2 | code-quality | F9 |
| 100 | The config is resolved several times before the first prompt | P2 | performance | F9 |
| 101 | 32 to 37 threads for one session | P2 | threads-and-async | F9 |
| 110 | After a turn, the idle TUI redraws 20 times a second | P2 | performance | C1 |
| 102 | A console host per extension on Windows | P3 | memory | F9 |
| 103 | No default limit on passes | P3 | performance | F9 |
| 104 | The trust notice prints three times | P3 | ui-ux | none |
| 105 | No reduced-motion or screen-reader mode | P3 | ui-ux | none |
| 106 | `harness/README.md` names a folder that is gone | P3 | dx | none |
| 107 | Dependency and duplicate weight | P3 | codebase | none |
| 108 | Small Rust costs | P3 | algorithms | none |
| 111 | A panel says "Turn running" when no turn runs | P3 | ui-ux | none |
| 112 | Opening `/extensions` leaves handles and threads behind | P3 | memory | none |
| 113 | Every installed extension is stored twice | P3 | performance | none |
| 114 | The session store's log file is never cut back | P3 | performance | F8 |

## Limits of this audit

- One machine: Windows 11, 20 logical cores. Nothing was run on macOS or Linux.
- No real model was called. Runs used the fixture provider or a local mock endpoint, so real token use and task
  success are unmeasured.
- No test suite was run. Test counts are greps of `#[test]`, `it(` and `test(`.
- The Rust findings come from five code reviews; every line quoted was then read again. A cost given as O(...) and
  not measured says **Read**.
- Not read: Cloud, relay, runner, Ink, `chat-angular`, `orrery-router`, `orrery-eval`, `orrery-skills`, most of
  `orrery-cli`'s node and handoff files.
- Line numbers are from `33cfd78a` and will drift. The branch was then fast-forwarded to `879e30bb` (the 0.4.0
  release, version numbers only).
- The fixes were made on 2026-11-13, after this audit was written. Its files keep what was measured before;
  [checklist.md](checklist.md) has each item's state and proof, and
  [baselines-and-method.md](baselines-and-method.md) ends with the numbers measured again.
