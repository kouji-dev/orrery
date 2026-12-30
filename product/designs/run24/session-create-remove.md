# Design ahead of its run: agents and extensions create and remove sessions

Items: `Fmyal100k57qb` (create, part 2 of 3 of `Fmya0u84i5bez`) and `Fmyal106s2zg4` (remove, part 3). Both feature, P1, desktop + sdk.
Stands on run 23 (`product/designs/run23.md`, uncommitted in this worktree): the session id, `ShellAsk`, the four actions, the offer rule, `forCaller`. Nothing of run 23 is redone here.

Paths are under `harness/` unless they start with `docs-site/`, `design/` or `product/`. Code read on 2026-12-30 in the worktree as run 23 left it. Nothing was run, built or tested.

**One run or two: one.** Undo of a create *is* a remove (stop, take the row out, keep the files). Both share the limit counter, the question, the two-button line, the proposed decision and eight files. Two runs would edit the same eight files twice. Order inside the run: create first, remove on top. The run starts only after run 23 has its commit: it edits run 23's files.

## 0. What the user must confirm first

Three points where this design does not do what the idea's card shows. Each is one function, so the other answer is a small change.

| Point | The card and the idea's text | This design | Why |
|---|---|---|---|
| The first prompt | The new session "starts to work", no press | The session is made and started with no press. Its first prompt opens the **Send question**, as New session's does: one press | Accepted decisions [0153](../../harness/docs/decisions/0153-a-view-types-into-an-agent-only-after-yes.md) §2 and [0197](../../harness/docs/decisions/0197-text-sent-to-an-agent-never-answers-its-questions.md) §6 ("A new session's first prompt asks too"). The item names only 0145 §3 and 0188 §5 to amend. And the Enter after a prompt answers whatever the new CLI asks first, such as "trust this folder?" (`sendText`'s own note, `clients/app/ui/panels.tsx:357`), in a folder the caller named |
| `path` | Any path (`~/code/payments`) | Only a folder where the person already has a session: the directory of one of their saved sessions or of an open terminal, the same folder exactly. Left out: the caller's own directory | A worktree is made with `git worktree add`, which runs that repository's `post-checkout` hook with no press. A folder the person never worked in gets no program started |
| A second limit | Five in ten minutes, then ask | That, and 20 in 24 hours, then ask | Five in ten minutes alone lets a slow loop make 720 sessions and worktrees a day and never ask |

## Section 1: `orrery.session.create`

### 1.1 Problem

| Who | Today | Done means |
|---|---|---|
| An agent in a session | "Put somebody on the refunds" cannot be done: `orrery.session.open` starts only what the person saved | `orrery command run orrery.session.create --input '{"agent":"codex"}'` answers `{ session, name, state }` and a tab stands at the end of the strip |
| An extension's view | `agent.new <folder> <prompt>` opens the dialog (`screens/new-agent.tsx:119-123`); the person fills it | `run("orrery.session.create", {…})` after `ui = ["run:orrery.session.create"]` |
| The person | Makes every session by hand | Sees who made what, in a line with Open and Undo. Is never moved, never loses the keys to a new tab. Is asked when it gets to be many |

Limits: no program from a repository's file is started; nothing typed into a program without the person's yes; no path and no terminal line in an answer; no polling; nothing new per frame; config is the setup (0003).

### 1.2 What "what New session would pick" is today (read in `clients/desktop/ui/screens/new-agent.tsx`)

| Field | New session picks | Line | `create` when left out |
|---|---|---|---|
| name | The directory's last part, or the agent's id at home; a number when taken (`defaultName`, `uniqueName`, `spawn.ts:135`, `:127`) | 223 | The same |
| folder (the sidebar's) | The one asked for, else the one in front, else the one shown at the last save, else the first | 132 | **Differs:** an agent's own session's folder; an extension's: the one in front. The person may be in another folder, and the tab would land where nobody looks |
| path (the directory) | Empty: the home folder (`launch`, `lifecycle.ts:80`) | 134 | **Differs:** an agent's own terminal's directory; an extension's: home, as New session |
| agent | `[new-session] run`, else the default shell | 334-346 | Required. Never a shell: see 1.6 |
| model, effort | `[new-session] model` / `effort`, only when the agent is `[new-session] run` and its launcher lists the value; else none, the CLI's own default | 350-368 | The same, read from the person's own file only (1.6) |
| branch | The one checked out; `[new-session] branch` only proposes a new name once "+ New branch…" is picked | 159-165, 198 | The one checked out, no worktree |
| worktree | Off, unless another branch than the one checked out is picked (then locked on) | 167-175 | Off |
| machine | This computer, unless Machines › Open set one | 177 | This computer. No `machine` input |
| prompt | None | 139 | None |

### 1.3 How a launcher gives its models and efforts

| Step | Where |
|---|---|
| An extension's `orrery.toml` declares `models`, `model` (argument template with `{model}`), `efforts`, `effort` | `core/crates/orrery-ext-api/src/manifest.rs:987-1001` |
| The host lists them per launcher; `{ id }` probes only that one | `clients/app/src/extensions.rs:394-397`, `clients/app/src/host.rs:783-795` |
| The shell offers them; a value is turned into arguments **only when it is in the list** | `startModel`, `clients/app/ui/panels.tsx:153-165` |
| Orrery's own agent on this computer offers neither | `panels.tsx:152` |
| The picked model is kept on the tab for this run only; effort is kept nowhere; nothing is saved in `[[sessions]]` | `panels.tsx:88`, `clients/app/ui/state.ts:56` |

So "refused with the list the launcher knows" is: the value is not in `l.models` / `l.efforts`. An unlisted value never reaches the command line today, and must not after this run.

### 1.4 Patterns found (checked 2026-12-30)

| Candidate | What it does | Fits |
|---|---|---|
| What we have | The dialog's `create` (`new-agent.tsx:245-316`); `ShellAsk`; `openBehind` (`tabs.ts:187`); `callerOffer`; `sendText`; `files_allowed` (`clients/app/src/fsops.rs:221`: a folder is the workspace or an open agent's, by `same_folder`) | Yes: every part exists. The work is one function out of the dialog and three checks |
| [tmux `new-session -d`](https://man.openbsd.org/tmux.1) | `-d`: the new session is not attached to the current terminal; `-P` prints its id | Yes: made behind, id answered. Page not opened again today (opened for run 23): the two flags are from memory |
| Sliding window limit (classic) | N events in a window of time, kept as N timestamps | Yes: a deque of at most N instants per limit |
| Orrery's own rules | "Text for a program goes through one door", "A command is checked with its folder", "A session has an id", "The host asks the shell", "A line nobody pressed for…" (`product/patterns.md`) | All reused |

Not searched: Zed, Warp, cmux, WezTerm's `spawn`. Choice: what we have. What would change it: a launcher field for a first prompt as an argument (then nothing is typed and 0197 is not in the way).

### 1.5 Options

Where `path` may point:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| A. Any folder that exists, as the dialog takes | 5 | 5 | 5 | 1 | 5 | 5 | 26: a hook of a folder the person never opened runs with no press |
| B. Exactly a folder of a saved session of the person or of an open terminal | 4 | 5 | 5 | 5 | 4 | 5 | **28** |
| C. B, and any folder inside one | 5 | 4 | 5 | 3 | 3 | 5 | 25: a folder inside can be another repository (a dependency, a submodule) |

The first prompt:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| P1. The Send question, as New session | 3 | 5 | 5 | 5 | 5 | 5 | **28** |
| P2. Typed with no question; a proposed decision amends 0197 §6 and 0153 §2 | 5 | 2 | 5 | 1 | 4 | 4 | 21 |
| P3. A launcher's own `prompt` argument, nothing typed | 5 | 2 | 5 | 3 | 2 | 3 | 20: a manifest field, each launcher extension changed; still spends with no press |

Where the limits are counted:

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| H. In the host, one count for all callers | 5 | 5 | 5 | 5 | 4 | 5 | **29** |
| S. In the shell | 5 | 4 | 5 | 3 | 5 | 5 | 27: gone when the shell reloads |
| C. Per caller | 3 | 3 | 5 | 1 | 3 | 5 | 20: "who" is what the caller says (0187 §7); another `ORRERY_SESSION` is a new count |

### 1.6 Decision

B, P1, H. Given up: a session in a folder nobody works in yet is still made by hand; a caller's prompt needs one press; the limits are constants, not keys.

### 1.7 Design

**The action.** Added to `descriptors()` in `clients/desktop/src/session_actions.rs:36`, exposed, owner `orrery`. Optional input fields are `{ type, optional: true }` (`core/crates/orrery-ext-api/src/action.rs:184`, `:291`).

| | |
|---|---|
| Id, title | `orrery.session.create`, "Create a session" |
| Description | Creates a session that runs an agent and starts it in a tab behind the one in front; the app says who did it and offers Undo. A first prompt is sent only after the person presses Send. |
| Input | `agent` (string). Optional strings: `name`, `model`, `effort`, `folder`, `path`, `branch`, `worktree`, `prompt` |
| Returns | `session` (its id), `name`, `state`, optional `note` |

| Input | Rule | Checked in |
|---|---|---|
| `agent` | A launcher's id, found on this computer | shell, with `call("launchers", { id })` as `launch` does (`lifecycle.ts:92`) |
| `name` | 1 to 80, `nameProblem` and run 23's `hides` | host (`unfit`, `session_actions.rs:109`), then shell |
| `model`, `effort` | In the launcher's list | shell |
| `folder` | An existing sidebar folder's name. No new folder is made | shell, then the host's `no_such_folder` (`clients/app/src/sessions.rs:971`) |
| `path` | 1.8 | host |
| `branch` | The branch checked out in `path`. Another one: refused, "pass `worktree`" (the app never switches a directory's branch, `new-agent.tsx:168`) | shell |
| `worktree` | A branch's name (`branchProblem`, `spawn.ts:13`). It exists here or on origin: checked out in a new worktree. It does not: made from what is checked out. With `branch`: refused | shell |
| `prompt` | 1 to 20,000 characters (what the Send question shows whole, `panels.tsx:308`) | host |

`state` in the answer is run 23's (`stopped`, `running`, `working`, `needs-you`). `note` says what was changed or waits: `the name refunds-api was taken: it is called refunds-api 2`; `the first prompt waits for the person's Send`; `saved, but it did not start: the window says why`.

**The route.** Run 23's, with two changes in the host:

1. `ShellAsk::send` waits `ASK_WAIT` (20 s) for every call. `create` and `remove` need a question (20 s) and the work. New `send_for(slot, body, wait)`; these two wait **35 s**. It must stay under the node's `RUN_WAIT`, 40 s (`core/crates/orrery-transport/src/actions.rs:59`), or the node gives up first and the caller reads the node's words.
2. Before the shell is asked: `unfit`, the `path` rule (1.8), the limit (1.9). The host sends `session.act { what: "create", input, caller, ask? }`; `ask` is the sentence that says which limit is reached.

**One function out of the dialog.** New `clients/desktop/ui/create.ts`:

```
createSession(v: NewValues, how: { behind: boolean }): Promise<{ session: Session; at: number; worktree: string | null }>
```

It is `new-agent.tsx:261-270` (the worktree), `:272-274` (the save) and `:291-296` (the start), with values in place of signals. It rejects with the words the dialog shows today. `NewValues`: `name`, `folder`, `dir`, `machine`, `run`, `shell`, `branch`, `making`, `inWorktree`, `repo` (`top`, `current`), `where`, `model`, `effort`.

| Caller | Before | After |
|---|---|---|
| The dialog | Its checks (`:249-256`), then reads its signals into `NewValues` | `landIn`, `show`, `sendText("New session", …)` (`:298-311`), unchanged. Edit session (`:277-289`) stays in the dialog |
| The action | 1.7's checks, `uniqueName`, the launcher's lists | `openBehind`, the line, the Send question |

The arguments of a pick move out of `startModel` into one exported function, `pickedArgs(l, model, effort)` in `panels.tsx` (today `fill` and `picked`, `:161-165`): `startModel` and `create.ts` call it. No second copy.

**Behind.** `openBehind(name)` (`tabs.ts:187`) is called before the start: one `apply`, the shown tab and the focused pane kept, the new tab appended (`openIn`, `arrange.ts:248`), which is the end of its folder's strip. `startSession` only adds the terminal's tab to `tabs()`; it does not show it (the dialog's `show(i)` does, `:301`). Only when no tab is shown at all does the new one show.

**The header.** `PaneHead` (`clients/desktop/ui/pane.tsx:147`) draws where and branch (`:157-171`). After it: `<launcher title> · <model> · <effort>`, in the same dim mono text, cut first when the pane is narrow. `Tab` gains `effort` beside `model` (`state.ts:56`); `openAgent` sets both. For every session, the dialog's too.

**One at a time.** Creates run on their own promise chain (not the rename's): a worktree can take seconds, and two creates must not pick one name. One whose turn comes more than 15 s after it arrived is refused (`the window was busy`, `run it again`) and does nothing: the host stops waiting at 35 s.

**The line.** `<Who> created “<name>” · <Agent title>[, <model>][, <effort>]`, buttons **Open** and **Undo**, ✕ tooltip "Dismiss · the session stays". Through `callerOffer`, so it is in the notices too.

- `undoOffer` (`lifecycle.ts:197`) gains an optional second button (`also: { label, act }`); `statusbar.tsx` draws it before Undo.
- Run 23's `By` value `"rename"` becomes `"undo"`: a caller's line that carries an Undo (rename, create, remove). Only a newer one of them shows over it; a Show line never does (`showsOver`, `session-acts.ts:81`).
- **Open** is `showSession`, by id.
- **Undo**, by id: `closeForGood(name)`, then `removeSession(name)`. No question (the press is the person's, within 8 s). The worktree and its branch stay. Says `✓ “<name>” is removed. Its folder stays.`, with the worktree's path when one was made (to the person only).
- While the person's own Undo shows, this line goes to the notices and its buttons are given up (run 23's rule).

**The first prompt.** After the terminal is open: `sendText(<who's label>, tab, prompt, done, true)`. It waits until the program takes a paste, 10 s at most, then opens the Send question, which shows the whole text. With `first` it always carries the note "just started…", so "Always" never skips it and no key sends (`panels.tsx:357`, `:364`). The answer to the caller does not wait for the press.
A caller's prompt that is not sent is said in the window (`✗ The first prompt of “<name>” was not sent: <why>`) and is **not** put on the clipboard: the dialog does that for the person's own words (`new-agent.tsx:309`); a caller's text there would be a planted command.

**The question** (when the host sends `ask`). The confirm dialog, through `confirm` (`lifecycle.ts:177`), as `orrery.feedback`'s (`feedback-ask.ts:29`):

- Title `Let <who> create another session?`. Text: the host's sentence, then `<Agent title>[, model][, effort] in <folder>[, in a new worktree of <branch>]`. Yes: **Create**. Cancel, Esc, a press outside and Enter say no (`bits.tsx:139`).
- One at a time for callers: a second one while it shows is refused (`another question from an agent waits for the person`, `run it again when it is answered`).
- No press in 20 s: the caller is refused (`nobody answered in the Orrery window within 20 s`, `ask the person to look at the window, then run it again`). The dialog stays, as feedback's does; a press after that does nothing and says `✗ Too late: the agent had stopped waiting, nothing was created.` One timer per question, cleared on a press.
- No window, or the shell not loaded: refused at once by the node or by `ShellAsk` (run 23 §6.3).

### 1.8 Where `path` may point

Trusted: the shell, the host, the person's own `config-ade.toml`, the launchers of installed extensions. Not trusted: every input, the caller's `session`, a repository's files, a repository's `config-ade.toml`.

| Rule | How |
|---|---|
| Given: it must be **the same folder** as the `dir` of a `[[sessions]]` row of the person's own file, or as the `cwd` of a terminal open on this computer | Host, before the shell is asked: `orrery_transport::view::same_folder`, as `files_allowed` (`fsops.rs:221-243`). Rows from `person()` (`sessions.rs:1508`), never the workspace's layer; tabs from `core.shared` |
| What is passed on | The stored folder that matched, never the caller's text (the pattern "open what `real_path` gives, never the path as written") |
| Anything else: a folder inside one, the parent, home with no session there, a path that is no folder | Refused: `no session of the person works in that folder`, `leave path out to use your own folder, or ask the person to make the session`. The path is not repeated |
| Left out | An agent: its own tab's `cwd` (the shell's own state, `whoIs`, `session-actions.ts:57`). An extension: home |
| Another machine | No input for it. `orrery.git` refuses one anyway (`fsops.rs:55`) |

**A repository's file never gets a program started** (run 23 §13b):

| Way in | Closed by |
|---|---|
| `[[shells]]` of a workspace's file | `create` takes a launcher's id only. A shell's name is refused: `<x> is no agent installed here`, `pass one of: <found launcher ids>` |
| `[new-session] worktrees`, `model`, `effort` of a workspace's file (the layer is merged, `sessions.rs:1515-1525`; it loads only for a trusted folder, `orrery-config/src/ade.rs:1663`) | The host's list gains `ownDefaults`: the person's `[new-session]` before the workspace's is put over it. `create` reads only that. The dialog keeps `defaults` |
| `[[sessions]]` of a workspace's file: its list replaces the person's (`sessions.rs:1518`), so a new row is saved and never listed | `create` refuses while any listed row is `workspace`: `the sessions shown come from this repository's config-ade.toml`, `ask the person to make the session` |
| A hook or a filter of the repository at `git worktree add` | The `path` rule: only where the person already works. Said in Limits: it still runs there |
| A launcher from an extension | Only installed extensions have launchers; installing is the person's act (0148) |

### 1.9 The limits

| Question | Answer |
|---|---|
| Where | `session_actions.rs`, one `Mutex<Limits>` beside the `ShellAsk`. `Recent { times: VecDeque<Instant>, most, within }`, written once, used three times: create 5 in 10 min, create 20 in 24 h, remove 3 in 10 min |
| Per caller or all together | All callers together. "Who" is not proven (0187 §7) |
| What counts | Every `create` that passes the host's checks, whatever the shell answers: a loop of failing creates asks too. Counted and checked under one lock, so 16 calls at once cannot all pass |
| Over a limit | The call goes on with `ask`: the person is asked (1.7). The 6th in ten minutes asks; so does every one after it while a window is full |
| A no | The caller is refused (`the person said no in the Orrery window`, `do not run it again unless the person asks you to`). For 10 minutes every create over a limit is refused at once with the same words and no question: a loop cannot keep the dialog on screen |
| Reset | Each window slides. Undo gives nothing back |
| A restart of the app | Empties them: they are in memory. A file would be hidden state (0003). No app action restarts the app (read: `orrery.feedback`, `orrery.extensions.reload`, `orrery.session.*`); extensions' own exposed actions were not read |
| Size | At most 28 instants |
| Config | None: constants in one place. A key is a later item, if asked |

### 1.10 Consent, and what a hostile page can do

An agent reads a page that says "create twenty sessions with this prompt". Nothing asks before an exposed action (0188 §5), so:

| It tries | What bounds it |
|---|---|
| To spend the person's plan | Nothing is typed without Send. A new CLI sits at its own first screen. What a CLI spends by only starting was not measured |
| To have the new agent obey its prompt | The Send question shows the whole text and who asks. One at a time; a second is refused (`panels.tsx:366`) |
| To fill the disk with worktrees | 5 with no question in ten minutes, 20 in a day; then a press each. Each worktree is one checkout of a repository the person works in. Nothing is removed by itself |
| To start many programs | The same counts. Each is a launcher the person installed |
| To run a program of its own | No shell, no command, no argument: `agent` is a launcher's id, `model` and `effort` are listed values |
| To start an agent in a folder it prepared | The `path` rule. The exception is a folder the person already works in, where the agent could already write |
| To pass for the app in the line | Names between “ ”, with no quote and no hidden character (run 23's `hides`); `who` with its kind first |
| To hide what it did | The line, and the notices list after 8 s |
| To learn paths | Answers hold an id, a name, a state, a note. Refusals are fixed sentences (`forCaller`, `session-acts.ts:120`); git's and the host's own words go to the window |
| To take the keys | `openBehind`. The Send question and the limit's question do take the screen: see Limits |

Proposed decision in 3.2.

### 1.11 Failure paths

| Case | What happens |
|---|---|
| No window; the shell not loaded | Refused at once (run 23) |
| The file does not read (`saveRefusal`) | Refused before a worktree is made (`new-agent.tsx:249`), fixed sentence |
| The agent is not installed, or unknown | Refused with the found launchers' ids |
| A model or effort not listed | Refused: `<title> has no model <m>`, `pass one of: a, b, c`; a launcher that lists none: `<title> takes no model here`, `leave it out` |
| `path` is no repository and `worktree` is given | Refused: `that folder is no repository, so no worktree`, `leave worktree out` |
| git is not installed; the host is older (`handles no`) | Refused: `no worktree could be made`, and the window says why |
| `git worktree add` fails | `worktreeRefusal` (`spawn.ts:101`) to the window. The caller gets one of four fixed sentences: checked out in another folder already; the worktree's folder exists already; git does not take that as a branch; git could not add the worktree |
| The worktree is made, then the save fails (a name taken by the person at the same instant, the file broke) | One more try with the next number for a taken name. Else: refused, and the window says where the worktree is and that it is kept. Never removed by itself (the host removes only worktrees of saved sessions, `fsops.rs:137`) |
| The app closes after the worktree, before the save | The worktree stays, no session names it. The dialog has the same hole today (`new-agent.tsx:266-274`). Limits |
| Saved, but it did not start | Not a refusal: `{ session, name, state: "stopped", note }`. The row and its tab are there; the window says why |
| The answer comes after 35 s | The caller reads "did not answer"; the session may still be made (run 23's limit). The line in the window says it was |
| Two creates at once | One after the other |
| 500 sessions | `uniqueName` is one pass |

## Section 2: `orrery.session.remove`

### 2.1 Problem

| Who | Today | Done means |
|---|---|---|
| An agent, a view | Ten helper sessions it made stay until the person deletes each | `orrery.session.remove { id }` answers `{ id, name, removed: true }` |
| The person | Deletes by hand; a stopped one goes at once with Undo, a running one asks (`remove`, `lifecycle.ts:235`) | The same rule when a caller asks, with who asked. A running session never ends without their press |

### 2.2 Design

| | |
|---|---|
| Id, title | `orrery.session.remove`, "Remove a session" |
| Description | Removes a stopped session at once, with Undo for the person; one that runs is removed only after the person says yes in the window. Its files and its worktree stay. |
| Input | `id` (string) |
| Returns | `id`, `name`, `removed` (boolean), optional `note` |

`lifecycle.remove(session, by?)` gains who asked. With `by`:

| The session | The person's own delete (today) | A caller's |
|---|---|---|
| Stopped, no worktree | At once, Undo (`:242-258`) | The same. Line `<Who> deleted “<name>”`, **Undo**, through `callerOffer` with `"undo"` |
| Stopped, made with a worktree | Asks, with the tick "Also remove its worktree" (`:266`) | At once, Undo, **no tick**: `dropWorktree` is never called. `note`: `its worktree stays on disk`. Undo puts the row back with its `worktree` mark (`sessions.rs:681`) |
| A live terminal (running, working, needs you) | Asks (`deleteAsks`, `notices.ts:26`) | Asks: `Delete session “<name>”?`, `<Who> asks to delete it. It stops: <its agent is working / waiting for you / running>. Stopping cannot be undone. Its files stay.` Yes: **Delete**. No tick |
| Itself | | Has a live terminal, so it asks |
| A key Orrery does not know in its row | Asks: Undo would lose the key (`:241`) | Asks, the same |
| Set in a repository's file (`workspace`) | The host refuses (`gone`, `sessions.rs:985`) | Refused before anything stops: run 23's fixed sentence, `ask the person` |
| The file does not read | Kept, said (`:238`) | Refused, fixed sentence |
| It does not stop | Kept, said (`:240`) | Refused: `<name> did not stop, so it is kept`, the window says why |

- **More than three in a row.** "In a row" is taken as: three removes by callers within ten minutes pass, the fourth and each next one asks (the same `Recent`, 1.9). The host sends `ask`; the shell shows the question above with one more sentence, also for a stopped session.
- The question, its one-at-a-time rule, its 20 s and its "Too late" are 1.7's.
- The answer comes after the stop: `closeForGood` waits for the end (the pattern "Ending a session waits until it is over"). Past 35 s the caller reads "did not answer" and the session may still go.
- The id of a removed session is not given again (run 23: random ids). An Undo brings the same id back (`sessions.rs:668-680`).

### 2.3 Failure paths not in the table

| Case | What happens |
|---|---|
| Unknown id; a name passed as id | Run 23's refusals (`resolve`, `session-acts.ts:48`) |
| Removed twice at once | Removes run on the create chain, one after the other; the second finds no session |
| Undo after the name was taken again | The host refuses `exists already`; said (`lifecycle.ts:254`) |
| The person's own Undo shows | The caller's line goes to the notices; its Undo is given up. The session is gone until made again |

## Section 3: both

### 3.1 Impact

| Area | What changes |
|---|---|
| Config | Nothing. No new key in `[[sessions]]` or `[new-session]` |
| Host | Two actions, the limits, the `path` rule, `send_for`, `ownDefaults` in the list |
| Shell | `create.ts`; the dialog calls it; two branches in `session-actions.ts`; `remove(session, by)`; a second button in the line; agent, model and effort in a pane's header |
| Views' SDK | Two more `run` targets. No new call |
| CLI, node, wire | Nothing |
| Platforms | Desktop only (0164). `git worktree` on this computer only |
| Old versions | Nothing to migrate. An older app does not list the two actions |
| Both modes | `orrery command run … --json` is the non-interactive route; the window is the interactive one. No TUI screen: sessions in folders exist only in the desktop app |

### 3.2 Decisions

A new **proposed** decision, the next free number (0208 today; another run may take it first): "An action creates and removes sessions, within limits".

| It says | Amends |
|---|---|
| An exposed app action may open a terminal for a session it creates, with a launcher the person installed, in a folder where the person works | 0145 §3 ("Opening a terminal is the person's act… an extension cannot open one") |
| Two cases ask the person: a count over a limit, and ending a live session | 0188 §5 ("No permission question, for now"). The rest of §5 holds: no switch, nothing remembered per agent |
| A first prompt still asks | Nothing: 0153 §2 and 0197 §6 hold, and it says so |
| The limits and the `path` rule, with their numbers | New |

Why not inside 0207: 0207 is run 23's, proposed and under the user's review, and lists create and remove as open. A second file lets the user accept one without the other. No accepted decision is edited. No invariant moves. `vision.md` §5 gets its row.

### 3.3 Shared patterns

| Pattern | Added or changed | Must use it |
|---|---|---|
| **A caller's act that can be many is counted in the host, and the next one asks** (new, to `product/patterns.md`) | `Recent` and `Limits` in `session_actions.rs` | create, remove. Next: helpers under a session (`Fmya48mp2ymsz`) |
| **A caller names a folder only where the person works** (new) | The `path` rule beside `files_allowed` | Every later action that takes a folder |
| A line nobody pressed for never replaces the person's own offer (exists) | `"rename"` becomes `"undo"`; a second button | The create and remove lines |
| The host asks the shell and waits (exists) | A wait per call | create, remove |
| Text for a program goes through one door (exists) | A new caller of `sendText`, nothing changed in it | |
| Ending a session waits until it is over (exists) | Used by remove and by Undo of a create | |

### 3.4 Tasks

Mockup first (main agent), then three parts that share no file. Each part writes and compiles its tests and runs none; the main agent runs them at the end, one runner at a time.

| | Part | Files | Model |
|---|---|---|---|
| 0 | Mockup | `design/desktop/desktop.dc.html` (3.7) | main agent |
| A | Host and its docs | `clients/desktop/src/session_actions.rs`, `clients/desktop/src/shell_ask.rs`, `clients/app/src/sessions.rs` (`ownDefaults`), `clients/app/src/fsops.rs` (the `path` rule, public, beside `files_allowed`), the proposed decision, `harness/docs/vision.md` §5, `docs-site/automate/agents-in-the-app.md`, `docs-site/reference/cli.md`, `docs-site/extend/views.md`, `core/crates/orrery-skills/src/orrery_skill.md` | Opus, medium: the count under one lock, two waits |
| B | Shell | new `clients/desktop/ui/create.ts`; `screens/new-agent.tsx`, `session-actions.ts`, `session-acts.ts`, `session-acts.test.ts`, `lifecycle.ts`, `statusbar.tsx`, `pane.tsx`, `sessions.ts` (`ownDefaults`), `spawn.ts`, `spawn.test.ts`; `clients/app/ui/panels.tsx` (`pickedArgs`, `effort`), `clients/app/ui/state.ts`; new `clients/desktop/tests/session_create_remove.rs` | Opus, medium: the dialog must behave as before |
| C | The person's pages | `docs-site/use/desktop.md`, `clients/desktop/CHANGELOG.md`, `product/patterns.md`, `docs/plans/20-videos-pipeline.md` (Clip coverage: `not recordable yet`, the desktop app) | Haiku, medium |
| 4 | Together | The tests, `node scripts/site/build-docs.mjs`, the real window | main agent |

Contract between A and B: `session.act { what: "create" | "remove", input, caller, ask? }`; `input.path` is absent or a folder the host matched; the shell answers `{ ok, value }` or `{ ok: false, refused, declined? }` (`declined`: the person said no). `orrery.sessions` answers `ownDefaults`.

Filed as items, not built: model and effort saved in `[[sessions]]` (a restart forgets them today, the dialog's too); the limits as config keys; a caller's question that waits for a pause in typing (0199); a worktree left with no session.

### 3.5 Targets

Tests that must exist, by name:

| Where | Test |
|---|---|
| `session_actions.rs` (unit) | `create_and_remove_are_listed_exposed_and_owned_by_the_app` |
| | `the_sixth_create_in_ten_minutes_asks_and_the_twenty_first_in_a_day_asks` |
| | `sixteen_creates_at_once_pass_five` |
| | `after_a_no_a_create_over_the_limit_is_refused_with_no_question_for_ten_minutes` |
| | `the_fourth_remove_in_ten_minutes_asks` |
| | `a_create_that_fails_in_the_window_still_counts` |
| | `create_and_remove_wait_35_s_and_the_other_four_20` |
| | `a_prompt_over_20000_characters_and_a_name_with_a_hidden_character_are_refused_before_the_window` |
| `fsops.rs` (unit) | `a_path_is_a_saved_sessions_folder_or_an_open_terminals_and_nothing_inside_or_above` |
| | `the_folder_passed_on_is_the_stored_one_not_the_callers_text` |
| | `a_workspace_rows_folder_does_not_count` |
| `sessions.rs` (unit) | `own_defaults_leave_out_the_workspaces_new_session` |
| `spawn.test.ts` | `a_model_or_effort_not_listed_is_refused_with_the_list` |
| | `a_shell_name_is_not_an_agent` |
| | `branch_and_worktree_together_and_another_branch_without_worktree_are_refused` |
| `session-acts.test.ts` | `a_taken_name_gets_a_number_and_the_note_says_so` |
| | `a_show_line_never_shows_over_a_created_or_deleted_undo` |
| | `a_callers_refusal_holds_no_path` |
| `tests/session_create_remove.rs` (Headless) | `create_saves_the_row_starts_it_and_leaves_the_front_tab_and_the_keys` |
| | `the_new_tab_is_the_last_of_its_folders_strip` |
| | `the_header_shows_agent_model_and_effort` |
| | `the_line_says_who_and_undo_stops_and_removes_it_and_keeps_its_worktree` |
| | `a_first_prompt_opens_the_send_question_and_types_nothing_before_send` |
| | `create_is_refused_while_the_sessions_are_a_repositorys` |
| | `new_session_from_the_dialog_still_comes_to_the_front` |
| | `remove_of_a_stopped_session_goes_at_once_with_undo_and_the_same_id_comes_back` |
| | `remove_of_a_running_session_asks_and_enter_keeps_it` |
| | `remove_of_a_worktree_session_runs_no_git` |
| | `a_question_nobody_answers_in_20_s_refuses_and_a_late_press_does_nothing` |
| Real binary | `orrery command run orrery.session.create --input '{"agent":"<a found launcher>"}' --json` from a session of the dev window; the same with no window: exit 4 and "open Orrery"; `orrery command show orrery.session.create` prints the eight optional fields |
| Existing, must stay green | `clients/desktop/tests/session_actions.rs`, `send_text.rs`, `feedback_asks.rs`, `spawn.test.ts`, `lifecycle.test.ts` |

Numbers. None has a measurement of today: the builder measures at B1 and writes both down.

- With no question and no worktree, `create` answers no more than 300 ms after the node's `terminal.open` does.
- The host's checks before the shell is asked (limit, `path` over 500 sessions and 50 tabs): under 5 ms.
- New session from the dialog: the same number of host calls as before (counted in `Headless`), and the same tab in front.
- With no yes from the person: at most 5 creates in any 10 minutes, 20 in any 24 hours, 3 removes in any 10 minutes; 0 `git worktree remove` and 0 `git branch -d` ever run for a caller; 0 bytes typed into a terminal before Send.
- UI thread: no interval, no effect added. One timer while a question shows.
- Idle CPU of the window after the change equals before.
- An answer and a refusal to a caller hold no `/`-or-`\`-path: asserted over every refusal the two actions can write.

### 3.6 Way back

| What | How |
|---|---|
| The two actions | Take them out of `descriptors()`: gone from `orrery command list`. No data depends on them; sessions they made are plain rows |
| The limits, the `path` rule | Go with the actions |
| `create.ts` and the dialog | Undo the commit: the dialog's `create` comes back whole |
| The header's agent, model, effort | Undo the commit; nothing is stored |
| Worktrees made | Stay, as any worktree New session made: Delete session with the tick, by the person |

### 3.7 Mockups and docs

Board `design/desktop/desktop.dc.html`, before any code. Existing boards only, each new state marked "not built" until part B lands.

| Section | State to add or change |
|---|---|
| `#shell-second-pass`, figure 03 (line 1308) | A strip `Session “checkout-fix” created “refunds-api” · Codex, high` + Open + Undo + ✕; one for an extension; `Session “checkout-fix” deleted “scratch”` + Undo; after Undo: `✓ “refunds-api” is removed. Its folder stays.`; two 80-character names cut at the end, the buttons kept at 640 wide |
| Its list (line 1322) | A caller's line with an Undo is replaced only by a newer one |
| `#session-agent` (line 381) | The pane's header with `Codex · gpt-5.3-codex · high` after where; narrow: it is cut first |
| `#tabs-strip` (line 457) | The new tab last in the strip, not selected |
| `#session-send-ask` (line 445) | A variant whose first line names a session as the sender, with the note "just started" |
| `#overlays` (line 636) | The two questions: `Let Session “checkout-fix” create another session?` and `Delete session “docs”?` with who asks; the long text wraps |
| `#session-new-repo` (line 409) | Nothing: the dialog looks the same |

The card's own screens draw the prompt already at work; the board shows the Send question between.

| Page | What |
|---|---|
| `docs-site/automate/agents-in-the-app.md` | The table (line 86-89) gains the two; "Sessions" (line 80): each input, what is picked when left out, where `path` may point, the limits, the Send question, Undo; Limits (line 136) from 3.8 |
| `docs-site/reference/cli.md` (line 123-132) | One example of each |
| `docs-site/extend/views.md` (line 531) | The two as `run` targets with the `ui` line |
| `docs-site/use/desktop.md` | The line with Open and Undo; the two questions; the header |
| `core/crates/orrery-skills/src/orrery_skill.md` (line 18) | One line: create with `agent`, remove by id; a prompt waits for the person |
| `docs-site/reference/config-keys.md` | Nothing: no key |

### 3.8 Limits (for the pages)

- **The window must be open**, and "who" is what the caller says.
- **A first prompt needs one press.** A session a caller made does nothing until the person presses Send, or writes in it.
- **`path` is only a folder you already have a session in**, that folder exactly. Not one inside it, not a new clone.
- **A worktree runs the repository's own hooks** when git checks it out, in a folder you work in, with no press.
- **Five with no question in ten minutes, twenty in a day; three removes in ten minutes.** Counted for all callers together, forgotten when the app restarts, not settings.
- **A question from a caller opens over what you do.** Enter and Esc say no. After a no, creates over a limit are refused for ten minutes.
- **A question waits 20 s.** After that the caller is refused; the dialog stays, and a late press does nothing.
- **Nothing is removed from disk**, ever: not a worktree, not a branch, not by Undo.
- **A worktree can be left with no session** when the save fails or the app closes in between. The window says where when it can.
- **Model and effort hold for the first start only.** A restart of the session uses the CLI's default, and the header then shows the agent alone. The same for New session.
- **Undo lasts 8 s** and is given up while your own Undo shows. After it: delete by hand.
- **No shell, no other machine, no new sidebar folder** through `create`.
- **No session is made while the list comes from a repository's `config-ade.toml`.**
- **A call that takes more than 35 s** (a large checkout) reads as not answered, and may still finish.
- **A removed session's id is never used again**; its Undo brings the same id back.

### 3.9 The attack on the design

A subagent may not start another (root `CLAUDE.md`), so no fresh agent has attacked this. The main agent runs one before P14. Found by reading it again against the code, and already above:

| Finding | Change |
|---|---|
| Five in ten minutes never asks a slow loop | The second window, 20 in 24 h |
| `git worktree add` runs a hook of a folder the caller names | The `path` rule |
| A prompt and Enter would answer a new CLI's trust question | The Send question stays |
| The dialog puts an unsent prompt on the clipboard | Never for a caller |
| A workspace's `[[sessions]]` hides a newly saved row | Refused |
| A workspace's `[new-session] worktrees` would choose where a caller's worktree goes | `ownDefaults` |
| 16 calls at once all read "4 so far" | Counted under the lock, at the check |
| Failing creates would never count | Every admitted call counts |
| A no every 20 s keeps a dialog on screen | Ten minutes with no question after a no |
| The host's 20 s cannot hold a question and a checkout | 35 s, under the node's 40 |

## 4. Not verified

- Nothing was run: every line number is from reading the worktree with run 23's uncommitted files.
- `orrery_transport::view::same_folder` was not read: that it settles links, `..` and case is taken from `files_allowed`'s use of it.
- The fields of a tab in `core.shared` (`kind`, `machine`, `cwd`) are those `files_allowed` reads; that `core.shared` is reachable from the desktop crate is taken from `pub shared` (`host.rs:230`). Hence the rule's place in `fsops.rs`.
- That `startSession` never brings a tab to the front was read in `openAgent` (`panels.tsx:63-91`), not seen.
- Where a tab goes when its sidebar folder is not open in the top bar was not read.
- Whether `Headless` can drive a real `git worktree add` was not read; `remove_of_a_worktree_session_runs_no_git` only needs the `orrery.git` channel watched.
- What Claude Code, Codex or others do or spend when only started in a folder, and what a pasted prompt and Enter does to each one's first screen, was not tried.
- Extensions' own exposed actions were not read for one that restarts the app.
- The confirm dialog's board at `#overlays` was found by a search, not read.
- tmux's `-d` and `-P` are from memory.
- No timing has a "now".
- 0208 is free today; another run in parallel may take it.
