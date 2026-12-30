# Run 23: Agents and extensions list, open, show and rename sessions, by an id that stays

Item: `Fmyal0zsisv5m` (feature, P1), part 1 of 3 of `Fmya0u84i5bez`. Parts 2 (`session.create`) and 3 (`session.remove`) come later: nothing of them is designed here, and nothing here closes their way.

Paths are under `harness/` unless they start with `docs-site/`, `design/` or `product/`. Code was read on 2026-12-30; nothing was run.

## 1. Problem

| Who | Today | Done means |
|---|---|---|
| An agent in a session (Claude Code, Codex, a script) | `orrery command` opens files and pages. It cannot see, start, show or name a session | `orrery command list` shows four actions; each works from a session's terminal |
| An extension's view | `desk.sessions()` gives sessions whose `id` is the name (`clients/desktop/ui/arrange.ts:513`). It cannot start or rename one | The same four actions through `run`, after `ui = ["run:<id>"]` |
| The person | Renames and opens every session by hand | Sees who renamed what, and can undo it for 8 s. Is never moved away from what they type |
| Later ideas (sessions wait for reviews, helpers) | A session is known by its name (`clients/desktop/ui/keybind.ts:100` says so as a shortcut) or by a terminal id that dies with the terminal | One id per session that survives a rename, a restart and a stopped terminal |

Limits: no new question to the person, no polling, no new work per frame, no path and no terminal line in any answer, config is the setup (0003).

**A bug found on the way (read, not run).** A session renamed in its tab is saved under the new name (`renameSession`, `clients/desktop/ui/session-menu.tsx:16`), but its running terminal keeps the old one: only Edit session calls `renameAgent` (`clients/desktop/ui/screens/new-agent.tsx:288`). A session and its terminal are matched by name (`liveTab`, `clients/desktop/ui/lifecycle.ts:21`), so the renamed session reads as stopped while its program runs on. The rename action stands on this code, so the fix is part of this run.

## 2. Patterns found (checked 2026-12-30)

| Candidate | What it does | Fits |
|---|---|---|
| What we have | Name is the key everywhere: `Session` has no id (`clients/desktop/ui/sessions.ts:8`), `[[tabs]] panes` hold names, a caller is a terminal id `t-01` (`clients/app/src/host.rs:1678`) | No: a rename breaks every holder of the name, a stopped session has no terminal id |
| [tmux](https://man.openbsd.org/tmux.1), page opened | Each session has an id `$N` beside its name. A target is tried as an id first, then as a name. Ids "are unchanged for the life of the session … in the tmux server" | Yes for id beside name. Its ids die with the server; ours must outlive a restart, so they are written down |
| [WezTerm CLI](https://wezterm.org/cli/cli/activate-pane.html), page opened | `activate-pane --pane-id`; the caller's own pane comes from `WEZTERM_PANE` | Yes: ids in, the caller's own from the environment (`ORRERY_SESSION` does that here). No rule about typing |
| [Windows `SetForegroundWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow), page opened | A program may not take the foreground "while the user is working with another window. Instead, Windows flashes the taskbar button" | Yes: deny the move, leave a mark the person can press. Chosen for `focus` |
| Orrery's own rule, [decision 0199](../../harness/docs/decisions/0199-a-question-does-not-take-the-keys-of-someone-typing.md) and `product/patterns.md` "A question that appears by itself…" | Half a second after the last key before a question takes the keys | Same idea, reused. The time differs: see §6.4 |
| VS Code `Terminal.show(preserveFocus)` | Show without taking the keys | From memory: the reference page was too long to check today. Not relied on |

Not searched: Zed, Warp, cmux. Claude Code's agent view was opened by the ideator, not by this design.

Choice: an id beside the name, written in the file (tmux's shape, made durable), and a denied move leaves a line to press (Windows' shape).
What would change it: the shell being re-keyed by id (see §11), which makes the edge translation unnecessary.

## 3. Impact

| Area | What changes |
|---|---|
| Config | `[[sessions]]` gains `id` (`core/crates/orrery-config/src/ade.rs:380`). The app writes it once for rows that have none |
| Host (Rust) | Four app actions (`Core::host_action`, `clients/app/src/host.rs:1604`), in the desktop crate beside `orrery.feedback`. `ShellAsk` moves to its own module and serves both |
| Shell (TS) | The four are carried out in the shell. One rename function for the person and for callers. The footer's offer line gets one rule. One timestamp per key |
| Views' SDK | `desk.sessions()` rows gain `sessionId`. `id` there stays the name: see §11 |
| CLI, node, wire | Nothing. `orrery command` already lists, shows and runs host actions |
| Decisions | A proposed one, `harness/docs/decisions/0207-sessions-have-an-id-and-four-actions.md`: amends 0164 §9 (the keys of `[[sessions]]`), 0145 §3 (a saved session may be started by an action) and 0186's consequence "only a view's commands". 0188 §5 stays: no question. No invariant moves |
| Platforms | Desktop only. Sessions in folders exist nowhere else (0164), so the TUI has nothing to draw |
| Old versions | An app older than this run does not know `id` and refuses to start such a row (`odd`, `clients/app/src/sessions.rs:1411`; `oddIn`, `clients/desktop/ui/lifecycle.ts:57`). See §10 |

## 4. Options

Where the id lives:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| A. `id` key in `[[sessions]]`; the shell keeps names inside and translates at the edge | 5 | 5 | 5 | 4 | 4 | 3 | **26** |
| B. Re-key the shell by id now (panes, `[[tabs]]`, `liveTab`, terminals' names) | 5 | 2 | 5 | 4 | 1 | 1 | 18 |
| C. A file beside the config that maps name to id | 3 | 2 | 5 | 4 | 3 | 4 | 21: hidden state (0003), stale after a rename by hand |
| D. The terminal id or the name, as today | 1 | 5 | 5 | 3 | 5 | 5 | 24: fails the one thing asked |

Who answers the four:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| R1. Rust registers them; the shell carries each out and answers | 5 | 5 | 4 | 4 | 4 | 5 | **27** |
| R2. Rust answers `list` from the file and the tabs the shell posted; the shell does the rest | 5 | 3 | 5 | 4 | 2 | 5 | 24: a second copy of "what state is it in" |
| R3. A bundled view extension declares them | 2 | 2 | 3 | 3 | 2 | 4 | 16: a view cannot start a terminal or rename one |

## 5. Decision

A and R1.

- The id is a key of the row, so the file alone says which session is which.
- Names stay the shell's inner key in this run. Ids are turned into names in one place, at the action's edge.
- The shell answers all four, because it alone knows what is open, what has the keys and whether a key was just pressed.

Given up: `desk.sessions()[].id` and `[[tabs]] panes` still hold names; a downgrade needs one clean-up (§10); a caller sees the names of all sessions.

**Differs from the idea's card, on purpose, because the item says so:**

| Point | The card and the idea's text (bucket line 871, 1009) | This item, and this design |
|---|---|---|
| Rename of another session | Asks the person | Done at once, with who and Undo |
| Open of a stopped session | Shown stopped, the person starts it (0145 §3) | Started at once |
| Action ids | `session.list` in the item, `orrery.session.list` in the idea | `orrery.session.*`, as the two app actions that exist (`orrery.feedback`, `orrery.extensions.reload`), and so an extension named `session` cannot clash |

The first two are the user's to confirm. `mayRename` and `mayStart` (§6.5) are each one function, so "ask first" goes in one place later.

## 6. Design

### 6.1 The id

| Question | Answer |
|---|---|
| Shape | `s-` and 8 characters of `a-z2-7`, 40 random bits taken from `orrery_proto::ReqId::new()`, the uuid v7 `orrery-app` already makes (`clients/app/src/session.rs:274`): no new dependency. Example `s-k3m9x2aa` |
| Why random, not `s-1`, `s-2` | A counted id is given again after a delete (part 3), and a caller holding the old one would act on another session |
| A row written by hand, or before this run | Gets one at the next read of the file, in the pass that already mends it (`normalize`, `clients/app/src/sessions.rs:273`, called by `answer` `:231`). Written once, with the rest of the file untouched (`toml_edit`) |
| A person writes their own | Taken as it is when it is 1 to 32 of `a-z 0-9 -`, starts with a letter or digit, and does not start with `n-` (kept for derived ids) |
| Two rows with one id (a copied row), or an id that does not fit | The first row keeps it. The other gets a new one at the next read; the log says so (`orrery_app::log`), no line in the window |
| The file does not read (`trouble`), the write of the ids fails (a read-only or managed file: `ade::edit` in `answer`, `sessions.rs:239-252`), or the row is in a workspace's file, which the app never writes (`gone`, `sessions.rs:867`) | Nothing is written, and the list is answered all the same, never failed. The row answers a derived id: `n-` and 8 characters of FNV-1a 64 of its name. It is the same at every read until the name changes |
| Rename, edit, move | `sessionSave` (`sessions.rs:536`) rebuilds the row from a fixed list of keys. `id` joins the list, and the old row's id always wins over what the shell sent |
| A new session | `sessionSave` without `was`: a new id |
| The list the shell gets | Every row of `orrery.sessions` carries `id`, stored or derived |
| The terminal | Unchanged. `ORRERY_SESSION` stays the terminal id, as the Files and Browser extensions read it (`extensions/views/browser/views/actions.ts:84`) |

What parts 2, 3 and "sessions wait for reviews" stand on: `id` in the row, `sessionOfId(id)` in the shell, and the row's id in every answer.

### 6.2 The four actions

Registered in a new `clients/desktop/src/session_actions.rs`, beside `feedback::register`. All `exposed: true`. Owner `orrery`.

| Id | Title | Description (as `orrery command show` prints it) | Input | Returns |
|---|---|---|---|---|
| `orrery.session.list` | List sessions | Lists the sessions of the app with their id, name, state and folder; `current` is the id of the session that asks. | none | `sessions: array`, `current: string` (optional) |
| `orrery.session.open` | Open a session | Opens the session's tab without bringing it to the front, and starts it when it is stopped. | `id: string` | `id: string`, `state: string` |
| `orrery.session.focus` | Show a session | Brings the session's tab to the front; it does not take the keys while the person types, and never starts a stopped session. | `id: string` | `id: string`, `shown: boolean`, `keys: boolean`, `note: string` (optional) |
| `orrery.session.rename` | Rename a session | Gives the session another name at once; the app says who did it and offers Undo to the person. | `id: string`, `name: string` | `id: string`, `name: string`, `was: string` |

A row of `sessions`: `{ "id", "name", "state", "folder" }`. `state` is `stopped`, `running`, `working` or `needs-you` (`Run`, `clients/desktop/ui/spawn.ts:158`).

**The route.** The one the feedback action has, made shared: `ShellAsk` (`clients/desktop/src/feedback.rs:585-664`) asks the shell, waits 20 s and knows through its `ready` handshake whether the shell listens. It moves to its own module, `clients/desktop/src/shell_ask.rs`, and takes the name of the message; feedback and the session actions both use it. `ViewRegistry::ask` stays private.

1. `run_action` (`host.rs:1693`) checks `exposed` and the input, then calls the handler, registered in a new `clients/desktop/src/session_actions.rs` beside `feedback::register`.
2. The handler leaves the caller's thread and asks the shell `session.act { what, input, caller }`. The shell not listening yet: refused at once, `the Orrery window is starting: run it again in a moment`.
3. No answer in 20 s: a fault, `the Orrery window did not answer in 20 s: look at the window, then run it again (a start may still finish)`.
4. The shell answers `{ ok, value }` or `{ ok: false, refused: { why, fix } }`.

Shell side: a new `clients/desktop/ui/session-actions.ts` with `watchSessionActions()`, called in `main.tsx` beside `watchFeedbackAsks()` (`main.tsx:148`). Its rules are pure functions in `session-acts.ts`, tested under node as `asking.ts` and `notices.ts` are.

- `list` and `focus` answer at once: they wait for nothing.
- `rename` runs one at a time on one promise chain (only its writes need an order); more than 16 waiting are refused.
- `open` is off that chain: up to 4 starts run together, so a slow start (SSH, a launcher's check) holds back no `list` and no rename.

**Who asks.** `caller.kind == "agent"`: `caller.session` is a terminal id; the shell finds the tab with that terminal and takes its name. `caller.kind == "extension"`: `caller.ext`, shown by its listing title.

### 6.3 What each answers when it cannot

Every refusal is `CallError::refused(why, fix)`: exit 4 for the CLI, a `refused` result for a view.

| Case | Why | Fix |
|---|---|---|
| No window | The node's own refusal (0188 §2), unchanged | open Orrery |
| The caller's terminal is in no tab | `run_allowed` (`host.rs:1968`), unchanged | run it from a session's terminal |
| A view without the declaration | `check_run` (`core/crates/orrery-policy/src/view.rs:130`), unchanged | add `ui = ["run:orrery.session.rename"]` |
| Unknown id | `no session <id>` | `run orrery.session.list for the ids` |
| The id given is a session's name | `<x> is a session's name, not an id` | `pass its id, <id>` |
| Name empty, over 80 characters, with a control character, or starting like a plain terminal's (`nameProblem`, `clients/app/ui/panels.tsx:242`) | `the name does not fit: <nameProblem's sentence>` | `pass another name` |
| Name in use (`save`, `sessions.rs:729`) | `a session named <name> exists already` | `pass another name; that session's id is <id>` |
| The same name as now | Not a refusal: `{ id, name, was }` with both equal, no line shown | |
| `config-ade.toml` does not read (`saveRefusal`) | `config-ade.toml is not read, so no name can be saved` | `the person fixes the file: the line at the bottom of the window says where` |
| The row is in a workspace's file, or has a key Orrery does not know (`whole`, `sessions.rs:502`) | The host's sentence, passed on | The host's fix |
| `open`: the launcher is missing, the shell is not listed, the folder is gone, the other machine does not answer | `<name> did not start: <the start's own words>` (`startSession`, `lifecycle.ts:43`, whose rejection is kept, not `start`, which only says it) | The start's own fix |
| `open`: 4 starts asked through actions are still on their way | `4 sessions are starting` | `run it again when they have started` |
| More than 16 calls wait | `too many session actions wait` | `run it again` |
| A session on another machine | No special case: `list`, `focus` and `rename` work (`renameAgent` asks the tab's machine); `open` starts it there or says why not | |

### 6.4 `open` and `focus`

| | `open` | `focus` |
|---|---|---|
| Its tab | Made when the session has none (`openIn`, `arrange.ts`), in its folder | Made when it has none |
| The tab in front | Stays as it was. Only when no tab is shown does the new one show | Becomes this session's, unless the person is typing |
| The keys | Never moved | Moved to its pane, unless the person is typing |
| A stopped session | Started (`startSession`) | Left stopped, shown with its Start |
| Answers | When the terminal is open, or with why it did not start | At once |

`open` is "open in a background tab". `tabs.ts` gains `openBehind(session)`: `openIn`, then the shown tab and the focused pane are put back as they were.

**"The person is typing", measured:** any of

1. a key reached a terminal of this window less than 5,000 ms ago;
2. something whose keys the shell cannot see holds them: a dialog or screen (`screen()`), a name field (`renamingSession()`), a view or a web pane (`viewFocus()`, `webFocused()`), or the tab of Orrery's own agent.

Where: one module variable in `session-actions.ts`, set to `Date.now()` in the terminal's `onInput` (`clients/desktop/ui/main.tsx:385`). One assignment per key, no timer, no signal, so nothing redraws.
When the window is not the active one, nobody types in it: `focus` shows the session. It never raises the window.

Why 5 s and not 0199's half second: a question waits in place and costs nothing to delay; a change of tab takes the screen, and the next key may answer a permission question in the other session.

**While typing, `focus` does this:**

| The session is | Result | In the window |
|---|---|---|
| In a pane already on screen | `{ shown: true, keys: false, note }` | Nothing |
| In another tab or folder | `{ shown: false, keys: false, note }` | The footer line `Session <caller> asks to show <name>`, button **Show**, 8 s. Show does what `focus` would have |

`note` is `the person is typing: a line in the window offers Show`. It is a result, not a refusal: exit 0.

### 6.5 Rename

One function for the person and for callers: `renameSession` in `session-menu.tsx`, now:

1. `nameProblem` first.
2. Wait for a start of that session that is on its way (`starting`, `lifecycle.ts:50`, through a new export `settled(name)`), so the terminal is not opened under the old name after the row has the new one.
3. `sessionSave` with `was`: the host refuses a name in use.
4. In the same `batch` that takes the answer, the tab takes the name (`named`, `panels.tsx:252`). No frame shows the session as stopped.
5. `terminal.rename` to the node. Refused: the row and the tab go back to the old name, and the refusal is passed on.

`mayRename(caller, session)` answers `"at once"` for every caller today. It is the one place a later "ask first for another session" goes.

**The line.** After a caller's rename:

| Caller | Text | Button | ✕ tooltip |
|---|---|---|---|
| A session, another one renamed | `Session <caller> renamed <old> to <new>` | Undo | Dismiss · the name stays |
| A session, itself | `Session <old> renamed itself to <new>` | Undo | same |
| An extension | `<Extension title> renamed <old> to <new>` | Undo | same |

The same text goes to the notices list (the history mark, `keep`, `clients/desktop/ui/notices.ts:14`), so it can be read after the 8 s.
The person's own rename shows no line, as today.

**The person's pending offer is never replaced.** `offerUndo` (`lifecycle.ts:194`) gains who asked for the offer:

| Shown | New offer from | What happens |
|---|---|---|
| Nothing, or a caller's | anyone | The new one shows for 8 s, as two deletes replace each other today |
| The person's own (a delete's Undo) | a caller, or a view's notice (`desktopCommands.offer`, `statusbar.tsx:67`) | The caller's line is not shown. It goes to the notices list, where it can be read; its Undo is given up |

No offer waits, so nothing queues. A first design kept one waiting; the attack found it more than the case needs.

**Undo pressed.** It works by id and puts `<old>` back only while the name is still `<new>`:

| Since the rename | Undo does |
|---|---|
| Nothing changed | Renames back, row and terminal: `✓ <new> is <old> again` |
| Renamed again, by anyone | Nothing: `✗ <new> is called <now>: not undone` |
| `<old>` was taken by another session | Nothing: the host's `exists already`, said |
| The session is gone | Nothing: `✗ <new> is gone: not undone` |

Undo is the person's act: it offers no line of its own.

### 6.6 What `list` gives, and what it never gives

The same answer for an agent and for a view.

| Given | Never given |
|---|---|
| `id`, `name`, `state`, the folder's name | `dir`, `branch`, `machine`, `run`, `shell`, `worktree` |
| `current`: the caller's own session id, absent for a view or a terminal that is no saved session | `session`, the agent CLI's own conversation id: with it another program could resume the conversation |
| Sessions on other machines, as rows like the others | Terminal ids, what a session asks, any line of its screen |

A view still reads `dir` and `machine` from `desk.sessions()`, as before: that is what its manifest was approved for (0193).
`desk.sessions()` rows gain `sessionId`, the id these actions take (`deskOf`, `arrange.ts:497`).

### 6.7 Consent

| Action | Question | Why that holds |
|---|---|---|
| `list` | None | Reads four fields. Cost: every program in a session sees the names of all sessions |
| `focus` | None | Changes what is in front, never while the person types, starts nothing, sends nothing |
| `open` | None | Starts only a session the person saved, with the program and folder they chose. Nothing is typed into it, so an agent in it spends nothing until someone writes. Bounded by the person's own list and 4 at a time |
| `rename` | None | A name. Said with who, undone in one press, and kept in the notices |

- 0188 §5 holds: an exposed action runs when asked. `exposed` is the only guard, and "who" is what the caller says, not a proof (0187 §7).
- A view names each one it runs: `[requires] ui = ["run:orrery.session.list", …]`. Installing the extension approves it (0194).
- Trusted: the shell, the host, the person's file. Not trusted: the input, the caller's `session`, a name. They meet in `check_action_input` (types), then in the shell's `sessionOfId` and `nameProblem`, then in the host's `save`. A name is drawn as text, cut to one line.

### 6.8 Failure paths

| Case | What happens |
|---|---|
| No window | Refused by the node at once |
| The window is starting, sessions not read yet | The shell reads them first (`load`), then answers |
| The shell never answers | The 20 s fault of §6.2, `ShellAsk`'s own |
| Two renames of one session at once | They run one after the other on the chain. The second sees the first's name as `was`. Each line's Undo holds only for its own `<new>` |
| Two callers want one name | The host's `save` lets one in; the other is refused `exists already` |
| Rename while the session starts | Waits for the start (§6.5 step 2) |
| The node refuses the terminal's rename | The row goes back; the caller gets the refusal. The way back fails too (the file stopped reading in between): the answer and a footer line say that the row is `<new>` and the terminal `<old>`, and that Edit session sets it right |
| The app closes between the row and the terminal | The row has the new name, the terminal the old: the session reads as stopped at the next start, as the bug does today. Said in Limits |
| The file changes by hand during a call | Every write is one locked read-modify-write (`ade::edit`); the answer is the list as it is then |
| 500 sessions | `list` is one pass with a map of live tabs by name: about 60 KB of JSON, no paging |
| An old file with no ids | Written once, at the first read |

## 7. Shared patterns

| Pattern | Added or changed | Must use it |
|---|---|---|
| **A session has an id; a name is only shown** (new, goes in `product/patterns.md`) | `id` in `[[sessions]]`, `sessionOfId` in the shell | Every action, call or stored thing that points at a session: parts 2 and 3, sessions that wait for reviews, helpers. Not yet: `[[tabs]]`, `desk`, `liveTab` (§11) |
| **An offer nobody pressed for never replaces the person's** (new) | `offerUndo`'s "who asked" | The rename line, the Show line, a view's notice with an action |
| A question that appears by itself does not take the keys of someone typing (exists) | A second user: `focus`. Its "Where" line gains `session-actions.ts` | |
| The host asks the shell and keeps the reply by id (exists: `ViewRegistry::ask` + `orrery.answer`) | First use by an app action; a 20 s timer beside it | Parts 2 and 3 |

## 8. Tasks

Mockup first, then three parts that share no file. Tests are written and compiled by each part and run at the end, one runner at a time.

| | Part | Files | Model |
|---|---|---|---|
| 0 | Mockup | `design/desktop/desktop.dc.html` (§12) | main agent |
| A | The id in the file | `core/crates/orrery-config/src/ade.rs`, `clients/app/src/sessions.rs`, `docs-site/reference/config-keys.md` | Haiku, high |
| B | The four actions in the host, their docs | new `clients/desktop/src/session_actions.rs` and `shell_ask.rs`, `clients/desktop/src/feedback.rs` (uses the moved `ShellAsk`), the desktop crate's `lib.rs` or `main.rs` where `feedback::register` is called, new `clients/desktop/tests/session_actions.rs`, `clients/app/src/host.rs` (one unit test), `docs-site/automate/agents-in-the-app.md`, `docs-site/reference/cli.md`, `docs-site/extend/views.md`, `core/crates/orrery-skills/src/orrery_skill.md`, the proposed decision 0207 and its row in `harness/docs/vision.md` §5 | Haiku, high |
| C | The shell | new `clients/desktop/ui/session-acts.ts`, `session-acts.test.ts`, `session-actions.ts`; `session-menu.tsx`, `lifecycle.ts`, `statusbar.tsx`, `tabs.ts`, `arrange.ts`, `arrange.test.ts`, `sessions.ts`, `main.tsx`; `clients/app/ui/sdk/app.ts` (the `DeskSession` type) | Opus, medium: two async steps that must not show a wrong state |
| 4 | Together | `harness/CHANGELOG.md`, `docs-site/use/desktop.md` (the footer line), `product/patterns.md`, plan 20's Clip coverage row (`not recordable yet`: the desktop app), the real window | main agent |

The contract between B and C is §6.2 step 2 and 4. Between A and C: every row of `orrery.sessions` has `id`.

Filed as items, not built here: the shell and `desk` keyed by id (§11); `[[tabs]] panes` by id; Edit session using the one rename function.

## 9. Targets

Tests that must exist, by name:

| Where | Test |
|---|---|
| `sessions.rs` | `a_row_without_an_id_gets_one_and_the_rest_of_the_file_is_untouched` |
| | `an_id_stays_through_a_rename_an_edit_and_a_move` |
| | `a_copied_id_is_replaced_on_the_second_row_only` |
| | `a_file_that_does_not_read_is_not_written_and_answers_the_same_derived_id_twice` |
| | `a_workspace_row_keeps_a_derived_id_and_is_never_written` |
| `ade.rs` | `id` in the test that sets every key (`over`) |
| `clients/desktop/src/session_actions.rs` (unit) | `the_four_session_actions_are_listed_exposed_and_owned_by_the_app` |
| | `a_session_action_before_the_shell_listens_is_refused_at_once` |
| `sessions.rs` | `a_file_that_cannot_be_written_still_lists_its_sessions_with_derived_ids` |
| `clients/desktop/tests/session_actions.rs` | `list_gives_id_name_state_and_folder_and_nothing_else` (asserts no `dir`, `session`, `machine`, `run`) |
| | `rename_changes_the_row_and_the_terminal_and_shows_who_with_undo` |
| | `a_running_session_renamed_in_its_tab_still_runs_under_the_new_name` (the bug) |
| | `open_starts_a_stopped_session_and_leaves_the_front_tab` |
| | `focus_right_after_a_key_leaves_the_tab_and_offers_show` |
| `host.rs` (unit, where `check_run` is reached) | `a_view_without_the_run_line_is_refused_with_the_line_to_add` |
| `session-acts.test.ts` | `typing_is_a_key_within_5_s_or_keys_held_where_the_shell_cannot_see` |
| | `a_callers_line_never_replaces_the_persons_offer` |
| | `a_name_with_a_direction_mark_is_refused_for_a_caller` |
| | `two_renames_in_one_answer_keep_both_panes` (`arrange.test.ts`, by id) |
| | `undo_does_nothing_once_the_name_changed_again` |
| | `an_id_that_is_a_name_is_refused_with_its_id` |
| Real binary | `orrery command run orrery.session.list --json` from a session of the dev window; the same with no window: exit 4 and "open Orrery" |

Numbers. None has a measurement of today: the builder measures first, at B1, and writes both down.

- `listOf` for 200 sessions and 200 tabs: under 2 ms in `session-acts.test.ts`.
- `orrery command run orrery.session.list` on 200 sessions: no more than 20 ms over `orrery command show orrery.feedback` on the same machine.
- The id pass on a file of 500 sessions: under 20 ms, and zero writes at the second read.
- UI thread: no timer, no interval, no effect added. One `Date.now()` per key.
- Idle CPU of the window after the change equals before (the check of `desktop-hidden-views-cpu`).
- Security: `list`'s JSON holds none of `dir`, `branch`, `machine`, `run`, `shell`, `session`; a name of 81 characters, with a tab, or starting like a plain terminal's is refused before any write.

## 10. Way back

| What | How |
|---|---|
| The actions | Remove `session_actions::serve` from `Core::serve`: they are gone from `orrery command list`. No data depends on them |
| The rename fix, the offer rule | Undo the commit |
| The ids | They stay in the file and harm nothing in this version. **An older app refuses to start a row that has `id`** (it reads it as a key it does not know). Before going back: remove the `id` lines of `[[sessions]]`. The changelog and `docs-site/use/desktop.md` say so |

## 11. Known limits (for the docs pages' Limits)

- **The window must be open**, as for every action.
- **`current` and "who" are what the caller says.** Any program in a terminal can set `ORRERY_SESSION` (0187 §7).
- **Every program in a session sees the names, states and folders of all sessions.** No switch turns it off (0188 §5).
- **Nothing asks before a rename or a start.** A page an agent reads can tell it to rename or start sessions. Undo lasts 8 s; after it, rename by hand.
- **`open` can start many programs:** every stopped session you saved, 4 at a time.
- **Typing is a guess:** a key in the last 5 s, or keys the app cannot see (a dialog, a view, a web page, Orrery's own agent). After 5 s of thinking, `focus` changes the tab. In a view or a web page it never does, even when nobody types.
- **One line at a time.** A second caller's line replaces the first's; both stay in the notices list.
- **An id written by the app is not readable.** Write your own in the file if you want one you can remember.
- **A session set in a workspace's file, or read while the file is broken, has an id made from its name:** it changes when the name does, until the app can write one.
- **An agent that kept an id from before the file was mended is refused once**, with the way to get the new one.
- **`desk.sessions()[].id` and a pane's `session` are still the name** for views; `sessionId` is the one that stays. They become the id in a later release, said on `docs-site/extend/views.md` where they are listed.
- **`[[tabs]]` still names sessions.** A rename by hand in the file, of a session with an open tab, drops the tab as today.
- **Edit session renames in two steps**, as before: the row, then the terminal.
- **The app closed between the two steps of a rename** leaves the terminal under the old name: the session reads as stopped at the next start; its old terminal stays in the node until closed.
- **No paging in `list`:** 1,000 sessions are about 120 KB in one answer.
- **Other machines:** only this machine's node takes the call (as today). A session on another machine cannot run these actions from its own terminal, but can be listed, opened, shown and renamed from here.

## 12. Mockups and docs

Board `design/desktop/desktop.dc.html`, before any code:

| Section | State to add or change |
|---|---|
| `#shell-second-pass`, figure 03 (line 1308), the footer | A strip `Session claude-api renamed scratch to stripe-retry` + Undo + ✕ (tooltip "Dismiss · the name stays") |
| | A strip for an extension: `Backlog renamed scratch to stripe-retry` + Undo |
| | A strip `Session claude-api asks to show tests` + Show |
| | Two 80-character names: cut at the end, whole text in the tooltip; the narrow window (640) keeps the button |
| | After Undo: `✓ stripe-retry is scratch again`; refused: `✗ stripe-retry is called billing: not undone` |
| The list under it (line 1322) | "Undo … is one deep" gains: an offer nobody pressed for waits for the person's |
| `#session-rename` (line 418) | Its note: a running session keeps running under the new name |
| `#tabs-strip` (line 457) | Nothing: no new mark on a tab |

Each new strip carries "not built" until part C lands. The Design canvas gets the same change when the maintainers have access.

Docs, in the same change:

| Page | What |
|---|---|
| `docs-site/automate/agents-in-the-app.md` | The Orrery row of the table (line 48): the four, their input and result; a section "Sessions" with `open` against `focus`, the typing rule, the line and Undo; Limits from §11; line 119 ("The session is a terminal id") says which id is which |
| `docs-site/reference/cli.md` (line 123) | An example with `orrery.session.list` and `rename`; that `--session` is still the terminal id |
| `docs-site/extend/views.md` (lines 180, 515, 803) | The four as `run` targets with the `ui` line; `sessionId` on `desk.sessions()`; `id` there is the name and will change |
| `docs-site/reference/config-keys.md` (line 390) | `[[sessions]] id`: written by the app, yours to write, the rule for two alike, the way back |
| `docs-site/use/desktop.md` | The footer line; the note for going back to an older app |
| `core/crates/orrery-skills/src/orrery_skill.md` | One line: sessions are listed, opened, shown and renamed by id, from `orrery.session.list`; never by name. Short, as 0189 §3 asks |

`node scripts/site/build-docs.mjs` after the edits.

## 13. The attack on the design

A fresh agent read the design and the code it names (2026-12-30, read, nothing run). Taken, and already in the sections above:

| Finding | Change |
|---|---|
| One serial chain could not hold "4 starts at a time", and a slow start would time out every `list` | Only rename is serial; `open` runs beside it (§6.2) |
| A file that cannot be written made the whole list fail | Derived ids, and the list is answered (§6.1) |
| A second copy of "the host asks the shell" | `ShellAsk` is shared, with its `ready` handshake (§6.2) |
| `getrandom` was not needed | The uuid the app already makes (§6.1) |
| A name can carry direction marks and read as the app's own words in the footer | For a caller, a name with U+200E, U+200F, U+202A to U+202E or U+2066 to U+2069 is refused; the line shows names between quotes |
| `followIn` finds a rename by comparing two lists (`arrange.ts:526-535`): two changes in one answer drop both panes | It matches rows by `id` |
| `openBehind` as "apply, then put back" would flicker | One `apply`, with the shown tab and the focused pane kept (`openIn` is pure, `arrange.ts:243`) |
| A derived id could equal a written one | `n-` is kept for derived ids (§6.1) |
| The way back of a refused rename can fail too | Said in the answer and the footer (§6.8) |
| The offer that waits | Dropped for a simpler rule (§6.5) |
| An id equal to another session's name | The id is tried first, then the name only to say "that is a name, its id is …" |

Settled by reading: the rename bug is real (`strip.tsx:256`, `session-menu.tsx:16-20`); the node does not refuse a terminal name in use (`orrery-node/src/terminal/registry.rs:80-112`), so the host's `save` is the only guard; a view cannot answer for the shell (`views.rs:424`); the tests' `Headless` can send a host event and press the footer (`feedback_asks.rs:156,164`).

Kept against the attack, with the reason:

- **Ids are written at the first read**, not at the first action. A view's `sessionId` must not change from derived to stored under it. Cost: an older app refuses to start, edit or rename every row with `id` (`whole`, `sessions.rs:502-522`), so going back needs the `id` lines removed (§10). No softer place exists inside a row (`ade.rs:2908`), and a table beside the rows goes stale on a rename by hand.
- **A person may write an id.** The key is in the file, and config is the setup (0003).

For the user's review: rename and open with no question (§5), the 5 s of typing, and the one manual step of going back to an older app.

## 13b. The review of the code, and what changed

Three fresh reviewers read the change (quality, performance, security; 2026-12-30). Where a section above says otherwise, this one holds.

| Finding | Change |
|---|---|
| **Serious.** `open` started a program that a repository's own `config-ade.toml` defines (`[[shells]]` and `[[sessions]]` of the workspace layer): any agent in the repository could have a command run with no press. §6.7's "only a session the person saved" was wrong for those rows | The host marks such a row `workspace: true`. `open` opens its tab and refuses to start it: only the person does. Its id is always derived, a written one is ignored |
| Refusals of `open` and `rename` passed on the start's and the file's own words: a path, a launcher, a shell's name | Callers get fixed sentences; the full words are said in the window |
| A name could break out of the quotes, or hold a hidden character | For a caller: no quotation mark, no control character, none of the categories Cf, Zl, Zp, no U+00A0. Checked in the host before the window is asked, and in the shell |
| Name and id were checked in the shell only | The host checks both first (`session_actions.rs`) |
| A Show line or a view's notice replaced a rename's Undo | They go to the notices while it shows |
| 16 waiting renames refused the person's Undo | The shell has no cap of its own (the host's 16 holds callers); the person's Undo is never counted. A rename whose turn comes after 20 s is refused and does nothing |
| The person's Undo of a delete gave the session a new id | A row saved without `was` keeps a sent id that fits and is free |
| Two names with one hash shared a derived id | Derived ids join the ones seen |
| A file that cannot be written was written again, and warned about, at every read | Once per text |
| A thread per call before the limit | The waiting slot is taken first |
| `keyed()` ran for mouse and focus reports | Only for a key (`isKey`) |
| `followIn` found the row that went by name | By id where ids stay |
| The caller of a rename was read before its turn | Inside the turn |

Not written, though §6.5 names them: `mayRename` and `mayStart`. Nothing uses them yet; "ask first" goes where `open` now refuses a repository's row.

## 14. Not verified

- The rename bug, the old app's refusal of `id`, and the order of registration in `main.tsx` were read in the code, not seen running.
- Whether the node's `terminal.rename` refuses a name another terminal has was not read.
- No timing was measured: the numbers of §9 have no "now".
- `getrandom` is pinned in the workspace; that `orrery-app` builds with it was not tried.
- The desktop tests' `Headless` harness (`clients/desktop/tests/feedback_asks.rs:18`) was seen, not read to the end: that it can send `session.act` and press the footer's Undo is assumed from the test at line 153.
- VS Code's `preserveFocus`, Zed, Warp and cmux were not opened.

## 15. Together

The run's own tests ran once, when it was built, reviewed and fixed: shell 23 of 23, config 34, app sessions 37 and the run-line test, desktop 30 unit, 5 actions, 31 feedback, 8 menus. One test had a wrong input and was corrected.

The merger, a fresh agent, then ran the whole suites of what the run touches: `orrery-config` 194 pass, `orrery-app` 263, `orrery-desktop` 678, the app's UI tests 72, the docs build, clippy clean with `-D warnings`. Two failures, neither from this run and both filed: `clients/desktop/ui/spawn.test.ts:52` (finds 0 cases, at HEAD too) and `scripts/loops.test.mjs:256` (chance: passed on two reruns).

Its findings of the run, corrected: the mockup's footer lines now quote the caller and say `Extension “Backlog”`, as the code does.

**Not done, for the review:** the real window was not opened, and `orrery command run orrery.session.list` was not run from a real terminal: the app is built only when the user asks. What is proven is the real shell and host over a stand-in node.

Files: `core/crates/orrery-config/src/ade.rs`; `clients/app/src/{sessions,host}.rs`; `clients/desktop/src/{session_actions,shell_ask,feedback,lib,main}.rs`, `clients/desktop/tests/session_actions.rs`; `clients/desktop/ui/{session-acts,session-acts.test,session-actions,session-menu,lifecycle,statusbar,tabs,arrange,arrange.test,sessions,main,ext-pane}`; `clients/app-sdk-ts/src/index.ts`; `core/crates/orrery-skills/src/orrery_skill.md`; decision 0207 (proposed) and its row in `vision.md`; `docs-site/{automate/agents-in-the-app,reference/cli,reference/config-keys,extend/views,use/desktop}.md`; `design/desktop/desktop.dc.html`; `clients/desktop/CHANGELOG.md`; `product/patterns.md`; `docs/plans/20-videos-pipeline.md`. Also in this commit, at the user's word: `.claude/skills/orrery-builder/SKILL.md` (batches, tests at the end, the fastest path) and `product/proposals/2026-12-30-2330.md`.
