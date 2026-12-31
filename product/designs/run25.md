# Run 25: a line that says what goes on, a stop that ends everything, and files that open where they belong

A batch of three items, each with its own design to the ten sections.

| Item | Design |
|---|---|
| `Fmya0u7u9os7e` Every folder and session says in one line what goes on | [run25/sidebar-lines.md](run25/sidebar-lines.md), run 1 only: no model |
| `Fmy5kiaacrf` Stopping a session stops what it started | [run25/stop-ends-everything.md](run25/stop-ends-everything.md) |
| `Fmyam5n28z6uh` An extension opens its own kind of file from Files | [run25/files-open-where-they-belong.md](run25/files-open-where-they-belong.md) |

The lines are built first: their design was ready and attacked. The parts of the other two that need a file of the lines wait for them.
Tests are written and compiled with the code and run once, when the run is built, reviewed and fixed.

## The review of the code, and what changed

Three agents that wrote none of it read the change before any test ran. This section holds over the designs.

| Finding | Settled |
|---|---|
| **End them** after a restart of another machine's service could reach a program that a new session left: ids began again at `t-01`, and the window's own guard never fired there | Fixed at the cause: every start of the service puts a part of its own into its ids (`t-5f0c9a1e-01`). The guard in the window is deleted; a stale id is refused by the service |
| The processes could not be read: the window said nothing | `left` is `null` then, and one line says so. Absent still means an older service |
| `left` had no bound, and another machine's was taken as it came | At most 50 and a count of the rest; anything that is not a pid and a name is dropped |
| Stops of one moment waited for the slowest; a Delete during a Stop gave two notices | Told after 5 seconds; one pending close for each tab |
| Undo of a deleted folder lost a long description | It returns with its row |
| Two panes of Files, the file unsaved in one: `files.save` could say there was nothing to save | Refused, with where the edits are |
| Table to Text loaded the file before as well, could open the next one on its changes, and lost the place | One cause, fixed there |
| A copied cell with line breaks could run in a terminal that takes a paste as typing | Line breaks become spaces |
| A folder's viewer could be titled "Text" | Marked on the switch as the folder's own |
| Go to took a step for every pair of sessions and tabs | One map of each |
| A title set 60 times a second was worked out twice each time | Once, and only when it differs |

**Kept as designed:** an `orrery` service under a session is neither ended nor named, though a program can take that name: ending a real one would end all its sessions.

## The one test pass

Service: 246 passed. Window: 126 in node, 15 in the CSV parser, 228 in the app's library and all of `orrery-desktop`, with five failures. Four were mistakes of the tests: a refusal that starts with the file's path, a selector that met the footer's **Text** too (twice), an unquoted comma in a CSV. One was **a bug of the app since 0.30.13**: with no tab shown in the folder in front, a session opened from another folder started and never showed. The rule that keeps a folder in front after its last tab closes also held when there had been no tab (`tabs.ts`, `apply`). Fixed; `a_session_is_found_by_its_line` holds it.

**Timed on this PC, in node:** the lines of 200 folders with 1,000 sessions 0.8 ms (limit 5), 1,000 titles cleaned 1.3 ms, a 4 MB CSV of 50,001 records 14 ms with no slice over 4.5 ms. **Not timed:** a release build in a real window, and a Stop with 500 processes on the machine.

## Together

The merger, a fresh agent, says the three features work together and with runs 23 and 24. Whole suites: `orrery-config` 198, `orrery-proto` 122, `orrery-platform` 25, `orrery-ext-api` 229, `orrery-node` 175, `orrery-transport` 109, `orrery-app` 286, `orrery-desktop` 781 with one failure; node 186, 62 and 182; the views 15, 172, 56 and 127; docs, tsc and clippy (as CI runs it) clean. Its formatting finding and five sentences are corrected.

**The one failure is older than the run:** `a_folded_away_sidebar_hides_the_sections` presses before the first drawing. A build made before the run fails it 21 times in 120.

## What to look at in the review

1. In the real window, which nobody opened: the sidebar at both heights, the table's look, scrolling and copying, the switch at 360 points, the "Still running" line.
2. Stop on a real dev server started by an agent, on Windows and on a Linux machine. The node was never compiled for Linux or macOS here.
3. Decisions 0210, 0211 and 0212 are proposed.
4. An older Orrery on another machine names nothing after a Stop, and its ids still begin at `t-01`.

**To take it out again:** each design's section 10.
