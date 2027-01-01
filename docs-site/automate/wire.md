---
title: The wire protocol
section: Automate
order: 3
---

# The wire protocol

A client talks to a kernel (`orrery serve` or a node) in two directions:

- **Frames out:** the kernel pushes [AG-UI](https://docs.ag-ui.com) 1.0 events. Every frame carries a `seq`, in AG-UI's open `metadata` field: `"metadata": {"orrery": {"seq": 7}}`.
- **Requests in:** the client sends intents, never state. The kernel validates each one.

A client renders what it receives; it never writes the kernel's state directly.

## Transports

One HTTP listener serves every route:

| Route | What |
|---|---|
| `POST /run` | AG-UI's own: a `RunAgentInput` in, `text/event-stream` out — one run, as a stock AG-UI client expects (below). An off-the-shelf AG-UI client works unmodified. |
| `GET /events` | The same stream without starting a run: watch a session someone else drives. `?session=<id\|new>`. |
| `POST /control` | One request in, its reply as JSON out. |
| `GET /ws` | A WebSocket: the pipe's protocol, one JSON frame per message. |

A pipe (`pipe:<name>`) speaks the same protocol as `/ws`, one JSON object per line. On Windows it is the named pipe `<name>`. On Linux and macOS it is the socket `/tmp/orrery-<uid>/<name>`, in a folder only your user can enter; `orrery` refuses a folder that is anyone else's. Only you can reach it, so it needs no token.

### `POST /run` is one run

The stream starts with the run's `RUN_STARTED`, then a `STATE_SNAPSHOT` (`{"ui": …, "surfaces": {}}`), then that run's events, and closes after its `RUN_FINISHED` or `RUN_ERROR`. What the session says around the run — the sender's own message, the screen's echo — stays on `GET /events`.

While a run is in flight, `POST /run` answers `409`: input sent then would join that run as a steer and open no run of its own. Steer with `run.send` on `POST /control`, or wait for the run to end.

```bash
curl -N -X POST http://127.0.0.1:<port>/run -H "content-type: application/json"   -d '{"threadId":"<session>","runId":"r1","messages":[{"id":"u1","role":"user","content":"hello"}],"tools":[],"context":[],"state":{},"forwardedProps":{}}'
```

**Auth.** A request from loopback needs no token. Any other needs `Authorization: Bearer <token>` (or `?token=`, or `token` in the `Hello` over a WebSocket), from `orrery node token`. A `serve` started before this machine has a node key takes loopback only: `--listen 0.0.0.0:7420` alone opens nothing to the network. Run `orrery node token --name <client>` once, then restart `serve`.

## Requests

Each request has a `t` and an `id`:

| `t` | Does |
|---|---|
| `session.attach` | Attach to a session, replaying from `since`. |
| `turn.submit` | Submit a prompt. |
| `run.send` | Send input to a run: `target` is `steer` (next step), `queue` (after the current task) or `inject` (context, no wake). |
| `turn.cancel` | Cancel a turn. |
| `intent` | Answer a surface: a form submitted, a choice picked. |
| `ui.intent` | Act on a UI node: a list item chosen, a button pressed. |
| `consent.answer` | Answer a consent prompt. |
| `command` | Run a command by name. |
| `state.watch` · `state.unwatch` | Watch one extension's public state key. |
| `query` | Ask about state. |
| `sessions.list` · `sessions.new` · `sessions.end` | A node's sessions. |

```bash
curl -s -X POST http://127.0.0.1:<port>/control -H "content-type: application/json" \
  -d '{"t":"run.send","id":"r1","session":"<id>","input":{"text":"use vitest"},"target":"steer"}'
```

`sessions.new` takes, all optional:

| Field | Starts the session |
|---|---|
| `folder` | In this folder of the machine as it is, on the folder's own settings and rules. An absolute path. The answer has the `folder` used. |
| `repo`, `branch` | On a git repository (a URL, or a path on the machine): in a worktree of its own, unless `session.worktree = false`. |
| `agent` | On this profile. |
| `prompt` | With this first turn. |
| `session` | Under this id (a UUID). One already on the node is refused, in any form of it. |

`sessions.end` names the `session`. It stops what the session runs, and answers once that is over.

```bash
curl -s -X POST http://127.0.0.1:<port>/control -H "content-type: application/json" \
  -d '{"t":"sessions.new","id":"r1","folder":"/home/me/app"}'
```

**Limits**

- `folder` is refused, saying what to do, when it is relative, missing, a file or a network path, comes with `repo` or `branch`, or when the
  folder's settings do not load. A node that runs its sessions in containers takes `repo` only.
- A node older than this field ignores it, and its answer has no `folder`: check for it before you use the session.
- Nobody is asked about trust: a folder you have not [trusted](../work-safely/trust.md) runs without its own settings.
- Ending a session in a `folder` removes nothing there. It can take a few seconds. A client still attached can read the session,
  not send it work.
- The node's own `--consent` flag wins over the folder's `consent`, but not over a managed one.

On a pipe or WebSocket, every request gets a reply:

```json
{"t":"reply","reqId":"r1","ok":true,"value":{}}
{"t":"reply","reqId":"r2","ok":false,"error":"what to do"}
```

A frame always has `metadata.orrery.seq` and never `t`; a reply has `t` and never a `seq`. A reader that does not know replies can skip them. Over HTTP, the body is the reply's `value`, and a non-2xx status is `ok: false`.

## Terminals

The node also runs any command in a pseudo-terminal, outliving the client that opened it (Orrery Desktop's sessions are these). Same `t` and `id`, same replies:

| `t` | Takes | Answers |
|---|---|---|
| `terminal.open` | `command`, `args`, `cwd`, `cols`, `rows`, `name?`, `state?` (`bell`, `osc`, `hooks`), `env?` (variables of its process; `PATH`, `ORRERY_*` and a value with a NUL are left out), `account?` ([below](#open-on-another-account)) | `{ terminal, started }`: its id, and when it started (Unix ms), as in `terminal.list`; with `account`, `without` too |
| `terminal.attach` | `terminal` | `{ terminal, seq, state }`, the last 256 KiB again as one `terminal.output`, then its frames on this connection |
| `terminal.attach` with `"v": 2` | `terminal`, `v` | `{ terminal, sub, seq, state, size: { cols, rows }, snapshot }`, then its frames, each with `sub` (below) |
| `terminal.ack` | `sub`, `seq` | nothing: a post, sent without `id` |
| `terminal.detach` | `sub` | `{}` (also for a subscription already ended) |
| `terminal.input` | `terminal`, `data` (base64), `guard?` (`asking`, `asked`) | `{}`, or the code `asking` or `may_be_asking` (below) |
| `terminal.notify` | `terminal`, `state` (`working`, `needs-you`, `done`), `ask?` (`permission`), `text?`, `tool?`, `failed?` (its reply failed: `needs-you` that asks nothing), `prompt?` (with `working`), `answer?` (with `done`) | `{}`: what `orrery node notify` sends from a CLI's hooks |
| `terminal.asking` | `terminal`, `tool`, `answerable` | `{}`: what `orrery node asking` sends from a CLI's hook ([below](#answer-what-it-asks)) |
| `terminal.said` | `terminal` | `{ prompt?, answer? }`: the first prompt and the last answer (below) |
| `terminal.answer` | `terminal`, `ask` (the question's `id`), `input` (base64, 1 to 64 bytes) | `{}`, or the code `not_asking` (below) |
| `terminal.resize` | `terminal`, `cols`, `rows` | `{}` |
| `terminal.rename` | `terminal`, `name` | `{ terminal, name }` |
| `terminal.close` | `terminal` | `{ closed }`: its program alone is ended |
| `terminal.close` with `"tree": true` | `terminal`, `tree` | `{ closed, left }`: what its program started ends too, and what still runs is named (below) |
| `terminal.left` | `terminal`, `end` (must be `true`) | `{ left }`, or the code `left_unknown` (below) |
| `terminal.list` | | `{ terminals: [{ terminal, name, command, cwd, started, state, account?, ask?, exit? }] }` |

A terminal's id is given by `terminal.open` and holds a part made at each start of the node (`t-5f0c9a1e-01`; shortened to `t-01` in the examples). An id kept from before a restart names no terminal. A node of 0.6.1 or older counts from `t-01` again at each start and answers no `started` here: compare `started` in `terminal.list` with the one you kept.

An attached connection hears `terminal.output` (`seq`, base64 `data`), `terminal.state` (`running`, `working`, `done`, `needs-you`, `exited`), `terminal.renamed` (`name`) and `terminal.exit` (`code`). A rename reaches every connection attached to that terminal, so two clients showing it agree.

```json
{"t":"terminal.rename","id":"r4","terminal":"t-01","name":"review · shop"}
{"t":"terminal.renamed","terminal":"t-01","name":"review · shop"}
```

### Open on another account

`account` starts the agent on another account of the person, for a CLI that keeps its sign-in in a folder a variable moves
([Launchers](../extend/launchers.md#account)):

```json
{"t":"terminal.open","id":"r5","command":"claude","cwd":"/home/me/app","cols":80,"rows":24,
 "account":{"name":"Work","env":{"CLAUDE_CONFIG_DIR":"/home/me/.claude-work"},"unset":["ANTHROPIC_API_KEY"]}}
```

| Field | Meaning |
|---|---|
| `name` | What the person calls it, 1 to 32 characters. `terminal.list` gives it back as `account`. |
| `env` | The variable that moves it, and the one of `key` when there is one; put over `env` and over what the node has. |
| `unset` | The variables that would win over them, 64 at most; taken away. |
| `key` | Optional: which variable of `env` holds the account's key, for a CLI whose sign-in does not move with the folder. Its value is one line of 1 to 8192 plain characters with no space. |

The answer's `without` names those of `unset` that had a value: names only.

- **Ask first:** a node that has it lists `terminal.open.account` in `node.info`. An older one ignores `account` and starts the
  agent on the usual account. One that takes `key` lists `terminal.open.account.key` too: an older one refuses the two
  variables. Ask before you get the key.
- **A key is given to the program only.** No answer and no event says it, `terminal.list` neither. It is in the environment of
  everything the program starts.
- An `account` that does not fit is refused whole and nothing is opened, without its values in the refusal: `env` has one variable, whose value is a folder by its whole path, and with `key` the variable `key` names too, and none of `PATH`, `HOME`,
  `USERPROFILE`, `NODE_OPTIONS`, `LD_*`, `DYLD_*` and `ORRERY_*` is set or taken away. Whether the variable is one the agent reads is
  not checked: the node does not know its launcher.
- Neither the folder nor the sign-in in it is looked at: send a folder that is there, by its whole path (`~` is not read).
- What the agent starts has the same variables, and an agent started by hand in that terminal is on that account too.
- The CLI's own settings can still choose another sign-in: the node knows only the variables.

### End what it started

`terminal.close` with `"tree": true` is what Stop and Delete send in Orrery Desktop. The node ends the program and what is under it, each one while its parent still runs. A program that detached, so that whatever started it has ended (a server an agent left in the background), goes on: the reply names it in `left`, and `terminal.left` ends it.

```json
{"t":"terminal.close","id":"r11","terminal":"t-01","tree":true}
{"t":"reply","reqId":"r11","ok":true,"value":{"closed":"t-01","left":[{"pid":4120,"name":"node","why":"running"}]}}
{"t":"terminal.left","id":"r12","terminal":"t-01","end":true}
{"t":"reply","reqId":"r12","ok":true,"value":{"left":[]}}
```

`why` is `running` (it detached), `window` (Windows: it has a window of its own; `terminal.left` asks it to close, as its close button does), `refused` (the system does not let the node end it) or `stayed` (it was ended and is still there). `left` is `[]` when nothing still runs, and `null` when the node could not read the machine's processes: it then ended the program alone. A reply names at most 50 programs; with more, `more` says how many others there are, and `terminal.left` ends those too.

- Both answer when it is over, about 4 seconds at most, and hold back no other request of the connection. `POST /control` waits for it.
- Unix asks first (`SIGHUP` to the program, `SIGTERM` to the others) and ends after 2 seconds what is still there. Windows ends at once.
- A terminal whose program has ended by itself: nothing is ended, and what it left is named.
- `terminal.left` takes no pid: it ends only what that close named, and what is under it. The node keeps the last 32 closes that left something, until it stops. For another terminal it ends nothing and answers `ok: false` with `code: "left_unknown"`.
- An `orrery node …` started in a terminal is neither ended nor named, nor its sessions.
- Windows closes the terminal's console with its program, as a plain close does: a program that still uses that console (`start /b`) ends with it.
- Not named: a program started with an emptied environment or without [`ORRERY_TERMINAL_RUN`](../reference/environment.md), and on Windows one run as another account.
- Not seen: what runs in WSL, a container, a service or a scheduled task.
- Linux and macOS do not say which program has a window: an editor or a browser under the program ends with it.
- A helper that several sessions share (a build server, tmux) is named by the session that started it first.
- An older node takes `tree` for a plain close and answers no `left`; it does not have `terminal.left` (`node.info` lists what a node has).

### Answer what it asks

A CLI's hook can say what its needs-you asks: `terminal.notify` with `state: "needs-you"`, `ask: "permission"` and the question's `text`. While that needs-you holds, the terminal keeps `ask: { id, kind, text?, tool? }`: `terminal.state` frames, `terminal.list` rows and a v2 attach's reply carry it, and have no `ask` key otherwise. `id` is new for every notify that asks. `kind` is `permission`, or `question`: only the conversation answers that one.

A `permission` needs a named tool. Before it, `terminal.asking` says which `tool` the CLI is about to ask for, and `answerable`: whether the launcher lists that tool. The ask is a `permission`, with `tool`, only over a listed one; with no tool named, or an unlisted one, it is a `question`. Of several listed tools the last named goes with the next ask, and the one after it is a `question`. An unlisted tool named while a permission is open makes it a `question` at once, and every ask after it is one too, until somebody has typed in the terminal and then that tool finishes, a new prompt is sent or the turn is `done`. `asking` never changes the terminal's state. A `terminal.notify`'s `tool` is the hook's `tool_name`: with `working`, it says that tool finished.

`terminal.answer` types `input` (the launcher's `answers` keys, see [Launchers](../extend/launchers.md)) only if the terminal still asks that `id`; then it is an input, and the needs-you ends. Otherwise nothing is typed and the reply is `ok: false` with `code: "not_asking"` and the error "the question is gone: it was answered or the agent moved on".

```json
{"t":"terminal.state","terminal":"t-01","state":"needs-you","ask":{"id":3,"kind":"permission","text":"Claude needs your permission to use Bash","tool":"Bash"}}
{"t":"terminal.answer","id":"r9","terminal":"t-01","ask":3,"input":"MQ=="}
{"t":"reply","reqId":"r9","ok":true,"value":{}}
```

- **What ends an ask:** input that is typing, an answer, a notify of `done` or of another `needs-you` (one with `ask` replaces it under a new `id`; one with `failed` leaves it), an OSC notification, and the process's exit. An answer after any of these is refused, with nothing typed.
- **What only takes the answer away:** keys that move (arrows, Home, End, paging, Tab), and a notify of `working`. The ask stays under its `id` with `kind: "question"`, a new `terminal.state` says so, and `terminal.answer` is refused. A second ask beside an open one comes as a `question` too.
- A program's status record (OSC 7501, see [Launchers](../extend/launchers.md#status-record)) asks with `kind: "question"` too. Typing does not end that one, except Ctrl+C: the program's next record does.
- A bell keeps a standing ask (same `id`, no new frame); a bell with nothing asked is a needs-you that asks nothing.
- `text` is cut to 300 characters; control characters are dropped (line breaks and tabs become spaces). An `ask` with another state than `needs-you` is ignored; an unknown `ask` is refused with the ones that exist.
- An unknown or exited terminal answers what `terminal.input` would.

### Read what was said

A CLI's hooks can tell the node the conversation's own words: `terminal.notify` takes `prompt` with `working` and `answer` with `done`. `orrery node notify --stdin` fills them from the hook's JSON, `prompt` from its `prompt` and `answer` from its `last_assistant_message` (Claude Code's `UserPromptSubmit` and `Stop` hooks have them). `terminal.said` gives back the first prompt and the last answer, or `{}` when no hook gave any.

```json
{"t":"terminal.notify","id":"r13","terminal":"t-01","state":"done","answer":"Refunds now keep the order's currency."}
{"t":"terminal.said","id":"r14","terminal":"t-01"}
{"t":"reply","reqId":"r14","ok":true,"value":{"prompt":"Rework refunds","answer":"Refunds now keep the order's currency."}}
```

- **Who may ask:** whoever may attach to the terminal and read its screen. The node has no narrower right: a program of yours on this machine, a client with the node's token, and through a relay the clients it lets reach the machine.
- The two texts are in the node's memory only, until the terminal is closed or the node stops. No frame, listing or log holds them.
- `prompt` is cut to 1,000 characters and `answer` to 2,000. Line breaks stay (each as `\n`), a tab becomes a space, and control characters and characters with no width are dropped.
- The first prompt stays the first: after `/clear` or a resumed conversation in the same terminal it is still the old one. An `answer` stays until a later `done` brings another.
- `--stdin` reads at most 1 MiB, and waits half a second for the JSON. Longer, broken or later than that, the state is sent without words.
- With another state than its own, `prompt` or `answer` is ignored.
- An older node ignores `prompt` and `answer` and refuses `terminal.said` (`node.info` lists what a node has). An older `orrery node notify` takes `--stdin` with these states and reads nothing.

### Send text, not keys

`terminal.input` writes keys, always. For text plus Enter, add `guard`: the node writes it only when it answers nothing the agent asks, checked as it is written. The reply is else `ok: false`, with nothing written:

- `code: "asking"`: a question is open (it has an `ask`). Both guards refuse it.
- `code: "may_be_asking"`: a needs-you without an `ask` (a bell, a notification), an open question beside which another tool reported `working`, or a question that ended with anything but `done`: somebody typed at it, or another tool of the same agent reported `working`; or a tool named by `terminal.asking`, until the turn is `done`, and for an unlisted one until somebody has also typed at it. `guard: "asking"` refuses it; send again with `guard: "asked"` once the person has looked.

```json
{"t":"terminal.input","id":"r10","terminal":"t-01","data":"Zml4IGl0DQ==","guard":"asking"}
{"t":"reply","reqId":"r10","ok":false,"code":"asking","error":"the agent is asking the person something: nothing was sent. Answer it first, then send again"}
```

- **What is no typing:** focus reports, mouse moves, the wheel, a button let go, and a terminal's own answers (cursor, status, device, colours). They are written and end no ask. A button pressed is typing.
- After a permission is allowed, `may_be_asking` holds until the CLI reports `done`: nothing tells an answered question from one still open.
- The node does not clean the text: take the control characters out before you send it.
- A CLI that reports nothing cannot be guarded, and one that reports does so just after its question shows. A node from before `guard` ignores it.

### Attach with a snapshot (`"v": 2`)

A client that sends `"v": 2` gets the screen instead of a replay: `snapshot` is base64 bytes that, written to a terminal of `size`, redraw it (they start with a reset, so draw them over anything): the last 500 lines of scrollback, every cell with its colours, the cursor, the alternate screen, the scroll region, the title and the input modes (bracketed paste, cursor keys, keypad, mouse reporting). Nothing is replayed: `terminal.output` frames follow from `seq + 1`. A chunk never ends inside a UTF-8 character. When the output is in the middle of an escape sequence, the snapshot ends with its start and the next chunk carries the rest: feed the snapshot and the chunks to one parser, in order.

```json
{"t":"terminal.attach","id":"r5","terminal":"t-01","v":2}
{"t":"reply","reqId":"r5","ok":true,"value":{"terminal":"t-01","sub":7,"seq":41,"state":"running","size":{"cols":120,"rows":30},"snapshot":"G2M..."}}
{"t":"terminal.output","terminal":"t-01","sub":7,"seq":42,"data":"aGk="}
{"t":"terminal.ack","sub":7,"seq":42}
{"t":"terminal.resync","terminal":"t-01","sub":7,"seq":97,"size":{"cols":120,"rows":30},"snapshot":"G2M..."}
{"t":"terminal.size","terminal":"t-01","sub":7,"cols":100,"rows":30}
{"t":"terminal.detach","id":"r6","sub":7}
```

- **One stream per connection.** The reply's `sub` names the subscription; every frame to it carries `sub` (`terminal.output`, `terminal.state`, `terminal.renamed`, `terminal.exit`, `terminal.resync`, `terminal.size`). Attaching again on the same connection replaces it: drop frames whose `sub` is not the latest. `terminal.detach` or closing the connection ends it.
- **Acknowledge what you drew.** Send `terminal.ack` with the last `seq` taken (one ack may cover many chunks). When more than 1 MiB waits unacknowledged, the node drops it and sends one `terminal.resync`: clear, draw its `snapshot` at its `size`, go on from its `seq + 1`. A client that never acknowledges still works: it is resynced every 1 MiB.
- **One size.** The terminal has one size: the last client that typed (`terminal.input`) on a v2 subscription decides. A `terminal.resize` from another is kept and applied when it types. Every v2 subscription hears `terminal.size` when the size changes; a client at another size draws a cut screen until it types. A connection with no v2 subscription to the terminal resizes it at once, as before.
- **What takes the size.** Typing, and an input with empty `data`, which types nothing. Focus and mouse reports and a terminal's own answers do not.
- **One answer.** When a program asks its terminal something (cursor, device, colours), only the answer of the v2 client that has the size is written. Another's gets `{}` and goes nowhere.
- **Leaving gives it back.** When the client that has the size detaches or closes its connection, the last one still subscribed that asked for a size has it again, decides from then on, and hears `terminal.size`.

### Limits

- v1 (no `v`): output older than the last 256 KiB is gone after a reattach, and a connection that falls far behind skips chunks (`seq` jumps): attach again.
- A snapshot does not restore character sets (line drawing), tab stops, hyperlinks, images, blink or strike-through; the live output after it still carries them. A wrapped line at the edge of the 500 kept lines is cut in two.
- The node keeps 2 000 lines of scrollback per terminal, and its grid: a few MB for a wide terminal. A snapshot of a full scrollback is a few hundred KB of base64.
- `terminal.ack` is answered only when it carries an `id`; without one, a mistake in it is silent.
- A name is trimmed, then 1 to 80 characters with no control characters (no line break, no tab). Anything else is refused with what to fix.
- A name starting `terminal:` marks a plain terminal (an older desktop's Terminal dock), not an agent. A rename keeps that prefix on a plain terminal and refuses it on an agent, so a rename never turns one into the other.
- A client that is not attached to the terminal hears no `terminal.renamed`; it sees the name in its next `terminal.list`. An exited terminal streams nothing, so its rename shows only there.
- Names, like the terminals, are gone when the node stops.
- An ask is the CLI's word that its screen shows a question; the node does not read the screen.

## The app's actions

`orrery command` asks the node, and the node asks an app window. The window, on a connection that carries frames, says that it holds the actions; the node pushes it each call, and it answers.

| `t` | From | Takes | Answers |
|---|---|---|---|
| `actions.serve` | a window | `sessions` (the ids its tabs show), `seal?` (a random word of its own) | `{ serving: true, proves: true }` |
| `actions.list`, `actions.show`, `actions.run` | a caller | `action`, `input`, `session`, `node`, `from?` (the session the caller runs in, when `session` is another), `proof?` ([`ORRERY_SESSION_PROOF`](../reference/environment.md#set-by-orrery-for-what-it-starts)) | what the window answered |
| `actions.call` | the node, to the window | `call`, `ask` (the caller's `t`), the caller's fields, `seal?` | `actions.answer` |
| `actions.answer` | the window | `call`, `ok`, and `value`, `error` or `refused: { why, fix }` | `{ waited }`, or nothing without `id` |

`session` is what the caller says. A call carries the window's `seal` only when `proof` is the proof of that `session`: that is how a window knows who asks.

**Limits**
- The node takes `proof` and `seal` out of every call it relays: a window never sees a proof, and a caller cannot send a seal.
- A node of 0.6.1 or older answers no `proves`, and relays both fields as they came. Trust a `seal` only when it is your own, and never tell it to anybody.
- `from` is what the caller says: `orrery command` sends it, a program that clears its variables does not. The node passes
  it on as it is, and drops it when it is the same as `session`. Refuse with it, never allow with it.
- A window that sends no `seal` gets none, and cannot tell a proved call from another.
- `sessions.new` refuses an id whose session ended or moved away in this run of the node: its proof still holds.
- With no window, a call is refused at once. A window has 10 seconds to answer `list` and `show`, and 40 for `run`.
- Any local program can say it is a window: it gets its own seal, never another's, and can take calls for the sessions it names.

## Resuming

`seq` is the whole resumption story. A client that sees a gap, or reconnects, attaches again with `since` set to the last `seq` it has, and the kernel replays from there. A coalesced frame stands for several: `metadata.orrery.merged_from` is the first `seq` it covers. A `STATE_SNAPSHOT` sent outside the session's order has `seq` 0.

What the kernel replays from is bounded:

- It keeps the latest frames of a live session: at most 8192, and at most 4 MiB as held in memory (a frame counts for its text plus 16 bytes for each JSON value in it), whichever is reached first.
- A client further behind than that is refused, with the earliest `seq` still held, and reads the session's history from the store.
- A replayed `STATE_DELTA` whose ops are all `replace` may stand for several, with `merged_from` set, as a coalesced one does. A client that already saw part of that range applies the frame again: every op in it sets a value, so the result is the same.
- `orrery replay` is not bounded this way: it re-emits every frame of the stored session.

## How a run ends

Once: `RUN_FINISHED`, or — when the turn failed — `RUN_ERROR` alone, never followed by a `RUN_FINISHED`.

- `RUN_FINISHED.result` is Orrery's usage (`micro_usd` is the cost); `usage` is the same counts as AG-UI's `TokenUsage`.
- A cancelled run finishes with `"outcome": {"type": "cancelled"}`.
- A failed run's usage is in `RUN_ERROR`'s `metadata.orrery.result`.
- A tool result's full outcome (its surface, a denial's rule) is in `TOOL_CALL_RESULT`'s `metadata.orrery.outcome`.

## Shared state

`STATE_SNAPSHOT` and `STATE_DELTA` carry the UI document under `/ui` and each turn's surfaces under `/surfaces/<id>`. Every `STATE_DELTA` op is RFC 6902 (`add`, `replace`, `remove`), so a stock JSON Patch library applies it. A node that is already on screen changes field by field (`replace /ui/nodes/<id>/props/<field>`), and one that is the same again sends nothing, so a client applies an op at any depth and never waits for a whole node. Text streamed onto a surface (a command's output) arrives as `add …/kind/chunks` (the first piece, as an array) and `add …/kind/chunks/-` (each next one): the surface's text is `kind.value` followed by its chunks.

A2UI surfaces use the same state:

- Each surface's components are at `/ui/components/<owner>#<id>` as `{catalogId, components}`. They are sent again only when they change.
- A placed `component` node (`/ui/nodes/placed:<owner>:<id>`) names its components and its data pointer.
- Each surface's data model is at `/data/<owner>/<id>`, a sibling of `/ui`. The snapshot carries it under `data`, and each change is a `STATE_DELTA` op under `/data`.
- The first `add` brings any parents that are missing, so a stock client applies it to state that has no `/data` yet. On `orrery run --json` the data ops go out with no screen.
- A press on an A2UI surface is `ui.intent {node: "placed:<owner>:<id>", action: <event name>, value: {sourceComponentId, context}}`, the context resolved by the client. The host's own events (`prompt.send`, `state.*`…) run in the host; any other goes to the extension that owns the surface as a `ui/a2ui` `action`; `open` on a link the surface shows is the host's.
- Text an extension staged (`prompt.stage`) is the input node's `staged` (`{text, by, seq}`): a client puts it in its input once per `seq`.

### Limits

- **Loopback HTTP is open to every user on the machine:** a request from loopback needs no token, so on a shared machine another person can reach a node's HTTP listener. The pipe is not affected.
- `/data` is in the snapshot only while some component has data. Hiding the last one removes `/data` itself.
- An intent on a component whose extension is not running is refused, and the refusal names the fix.
- An intent on a component the agent showed becomes a hidden note the model sees on its next turn (`[ext:ui] <id>: <action> <value>`). It is never the person's message and starts no turn ([The agent's route](../extend/placements.md#the-agents-route)).
- A press on a mod of an extension with no process (`runtime = "none"`) runs one of the host's events, never anything of its own ([Mods](../extend/mods.md#events)).
- `orrery.placed` for a component carries `component`, `data` and the text form. A client that does not bind draws that text.

## Orrery's own events

Beyond AG-UI's standard events, Orrery sends `CUSTOM` events named `orrery.*`, such as `orrery.user.message` (every prompt or steer, before its run), `orrery.state.changed` (a watched key changed), `orrery.consent.resolved` (a prompt was answered elsewhere) and `orrery.notice` (`{ext, level, text}`: an extension's `ui.notify` when there is no screen to show it on, as on `orrery run --json`).

## Declaring what a client draws

A client that connects over HTTP has no manifest. It declares itself: `GET /events?client=<name>&draws=<id>,<id>,...`. A client missing a required element is refused, naming it. One that declares nothing can watch but cannot answer consent. See [Clients](../extend/clients.md). The `GET /events` answer carries `x-orrery-conn: <n>.<mark>`; send that whole value back on each `POST /control` to act as that client. A control without it, or with the number alone, is anonymous: it cannot answer a question or consent.

## The schema

The full types are generated from the Rust definitions into `harness/protocol` (`protocol.schema.json`, `protocol.d.ts`). They are not hand-edited.
