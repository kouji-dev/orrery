# Run 24: sessions are created and removed by agents, and a folder is pinned

A batch of three items, designed and built at the same time. Each has its own design, written to the ten sections; this file says how they go together.

| Item | Design |
|---|---|
| `Fmya7qojpodoq` Pin a folder: it stays open and in place | [run24/pin-a-folder.md](run24/pin-a-folder.md) |
| `Fmyal100k57qb` Agents and extensions create a session | [run24/session-create-remove.md](run24/session-create-remove.md) |
| `Fmyal106s2zg4` Agents and extensions remove a session | the same file |

## Who builds what, at the same time

Two agents never edit one file. Where two items need the same file, it says here who has it and who waits.

| Agent | Files |
|---|---|
| R1. Config and the sessions host (pin, and `ownDefaults` of create) | `core/crates/orrery-config/src/ade.rs`, `clients/app/src/sessions.rs` |
| R2. The actions' host (create, remove) | `clients/desktop/src/session_actions.rs`, `shell_ask.rs`, `clients/app/src/fsops.rs`, `core/crates/orrery-skills/src/orrery_skill.md` |
| S1. Shell, pin (and the `ownDefaults` field of create in `sessions.ts`) | `clients/desktop/ui/pins.ts`, `pins.test.ts`, `sessions.ts`, `tabs.ts`, `topbar.tsx`, `rail.tsx`, `menus.ts`, `menus.test.ts`, `keys.ts`, `keys.test.ts`, `keybind.ts`, `screens/palette.tsx`, `clients/desktop/tests/folders.rs` |
| S2. Shell, create and remove | `clients/desktop/ui/create.ts`, `screens/new-agent.tsx`, `session-actions.ts`, `session-acts.ts`, `session-acts.test.ts`, `lifecycle.ts`, `statusbar.tsx`, `pane.tsx`, `spawn.ts`, `spawn.test.ts`, `clients/app/ui/panels.tsx`, `clients/app/ui/state.ts`, `clients/desktop/tests/session_create_remove.rs` |
| Paper, for the whole run, after the code | decisions 0208 (pin) and 0209 (create and remove), `vision.md`, the board, the docs pages, the changelog, `product/patterns.md`, plan 20 |

## Decided here, against a design, with the reason

- **The first prompt of a created session is sent with no press.** The design of create kept the Send question (accepted 0153 part 2 and 0197 part 6). The user's words on 2026-12-30 are the other way: "What I meant by opening a session, it means creating a new session", "Opening the dialogue is meaningless", no dialog and no press, and the idea's card shows the new session at work. So the proposed decision 0209 amends 0153 part 2 and 0197 part 6 for this one case: the first prompt of a session the caller has just created. Everything else of those decisions holds: text sent to a session that exists still asks. What bounds it: the limits of create (5 in 10 minutes, 20 in a day, then the person is asked), the footer line that says who created what, with Open and Undo, and the new agent's own permission questions. For the review.
- **Decision numbers:** pin is 0208, create and remove 0209 (both designs took 0208).

## The attack on the designs, and what it changed

A fresh agent attacked both on 2026-12-30. Where an item's design says otherwise, this table holds.

### The first prompt: when no press, when the Send question

It is sent with no press only when all of this is true; in every other case the Send question opens, as New session's does:

1. the session is not in a new worktree (its folder is new to the agent's CLI, which may first ask whether to trust it: the prompt and its Enter would answer that question);
2. the agent has said it takes pasted text (`takesPaste()`), not only that ten seconds went by;
3. the session does not wait for an answer (not `needs-you`), and the node's `asking` guard agrees;
4. nothing about the text is worth a look: no hidden character, no control character but a line break and a tab, nothing cut.

Void in session-create-remove.md: the lines of 1.7, 3.5 and 3.8 that say nothing is typed before Send, the target "0 bytes before Send", and the test `…types_nothing_before_send`. In its place, two tests: a prompt is typed once when the four hold, and nothing is typed when one does not (one case each). The action's description and `note` say which of the two happened.

### Create and remove

| Finding | Settled |
|---|---|
| Five creations in a second left one Undo and four working sessions | One line per caller while it shows: `created 5 sessions`, its Undo removes all of them |
| Undo or remove by name could close a tab of the same name that is not saved | A name counts as taken when a session or a tab has it; Undo and remove go by id and the tab they opened |
| Removing a session in its own worktree at once would leave the worktree with no session | It asks in the window, as the person's own delete does. Never drops the worktree by itself |
| Removing while the person's own Undo shows would lose the row with no way back | It asks in that case |
| One function for the dialog and the action lost three things the dialog does (saving a new folder, Edit's `was`, closing between save and start) | Two helpers are shared (add the worktree; start a saved session). The dialog keeps its own flow |
| A row of another machine made a local folder with the same path allowed; refusals told a caller which folders exist | Only rows and terminals of this machine count. A call is counted before its path is checked, and every path refusal has the same text |
| The new tab could be in a folder that is closed in the top bar | The folder is opened in the top bar, behind; nothing moves in front |
| A yes at the last second, then a slow checkout: the caller hears a timeout, tries again and makes a second one | The timeout of create says the session may exist: `run orrery.session.list first` |
| The action did not always check the branch's name | Always, in the host and in the shell |
| 80 characters and ` 2` did not fit | The base is cut so that the number fits |
| Not built: the `branch` input (only the branch already checked out would pass; `worktree` names one) and the shell's own 15 s refusal | Left out |

Limits to write on the page: one no holds for every caller for ten minutes, and one caller can use the day's twenty; a caller that can write files can place an agent's own settings in a folder and then have a session started there (true of `open` too); the counts start again with the app.

### Pin

| Finding | Settled |
|---|---|
| `pinned = true, open = false` written by hand: Unpin made the tab vanish | Unpin writes `open = true` |
| An app of 0.30.21 or earlier refuses the whole file when `[keys.bind]` holds `pin-folder` | Said in Way back and in the page's Limits |
| Under 140 points of room the count of drawn pins went below zero | Never below 0 |
| Pin was offered on a folder a repository's file sets, then refused | Disabled there, with the reason |
| "Unpin and close" | Left out: two presses exist |

## The review of the code, and what changed

Three fresh agents read the change on 2026-12-30: quality (12 findings), performance (2), security (12). This holds over everything above it.

| Finding | Change |
|---|---|
| **Serious.** A trusted repository's extension could replace the launcher `claude`, and `create` started its program with no press. Run 23's `open` too | A launcher from a repository is marked by the host. No caller starts it, in `create` or `open`, and it is not probed for one. The person still can |
| **Serious.** `create` with a worktree and no prompt, then `create` in that worktree with one: the prompt answered the trust question | A prompt goes with no press only where this agent is known to have worked a turn in that folder; else Send |
| **Serious, found twice.** The turn of a creation was held through the start and the first prompt: later calls timed out though their session was made, and Undo came after the prompt it should have stopped | A turn ends when the session is saved and its tab open. The start, the prompt, every question and the person's Undo are outside it; Undo stops a prompt not yet sent |
| **Serious.** After the person's yes, `remove` closed a terminal of the same name on another machine | Machine and name, in the check and in the close |
| A prompt that starts with `!` or `/` is a command of the agent's CLI | Send |
| The question past a limit hid the prompt and the folder | It shows both |
| Three removals in a second left one Undo; a caller's rename replaced a delete's Undo | A caller's removals join in one line, as creations do; a delete's offer is replaced by no caller's line |
| Removals had no limit for a day | 20 in 24 hours, as creations |
| A session started while the question about it was open was ended unannounced; one on its way up read as stopped | Read again after the question, and a start under way is waited for |
| The person's Undo of a delete failed when the name was taken meanwhile | It comes back with a number, and the line says so |
| A second click could answer a caller's question that took the first one's place | A yes counts from 500 ms after it shows, as Send does, for a caller's question and for one that waited behind another. Built first for every question, it also swallowed the person's own quick yes: the tests showed it |
| A no after 20 s was forgotten; a terminal's or an extension's own name could hold a direction mark; U+200C to U+200F, U+2028, U+2029 passed as clean | Remembered; checked; Send |
| The limits were written a second time in the shell, a refusal a second time in `pins.ts`; one check in `folders.rs` could not fail | The host sends the numbers; a test reads the host's words; removed |
| Every folder tab and row filtered every session | One map from folder to sessions, computed when the list changes |

**Left, and written under Limits:** a call with an agent that is not installed and a guessed path tells by its refusal whether a session works in that folder. Several creations at once whose prompts need Send show one question; the others say so in their `note`.

Tests are written and compiled by each agent and run once, when the run is built, reviewed and fixed.

## Together

The run's tests ran once, when it was built, reviewed and fixed: 13 failed. Eight came from the half second of the confirm dialog, first built for every question, now only for a caller's and for one that waited; one showed that Enter did nothing on a question over a terminal (it says no now); four were mistakes of the tests.

The merger, a fresh agent, then ran the whole suites: `orrery-config` 196, `orrery-app` 274 with one failure, `orrery-desktop` 722, `orrery-skills` 28, the windows' node tests 231, `scripts` 182, the docs, clippy and fmt clean. The failure was a test whose two extensions shared a folder; corrected and passed (15 of 15 in `extensions`). Three sentences that did not match the code are corrected.

**Not done, for the review:** the real window was not opened (the app is built only when the user asks), so the pinned tabs in a crowded bar, the pane's header and the questions were seen by tests only. No real agent CLI was started: whether Claude Code's trust screen takes pasted text is not known, which is why a folder new to an agent always asks. `orrery command run` was not run against a live app.

**For the user:** decisions 0208 and 0209 are proposed; the limits (5 and 20 creations, 3 and 20 removals) are the builder's numbers.

Files: `git show --stat` of the run's commit.
