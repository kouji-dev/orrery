# Running and testing Orrery locally

For whoever works on the harness: build `orrery` from source, run it in a
sandbox, and check a change in **both** modes — interactive (the TUI) and
non-interactive (`run -p`, `--json`, the pipe, `serve` + `attach`) — with no
paid API. How to *use* Orrery (install, provider keys, TUI keys, every config
key) is the user documentation in [`docs-site/`](../../docs-site/); this page
links there instead of repeating it.

Every command and every block of output below was driven against the real
binary on a real machine. Where something does **not** work yet, it says so.
The step-by-step checklists per area are the `manual-testing` skill
(`.claude/skills/manual-testing/`).

**Contents**

- [0 · What you need](#0--what-you-need)
- [1 · Build](#1--build)
- [2 · A sandbox: home, workspace, trust](#2--a-sandbox-home-workspace-trust)
- [3 · Looking without a model](#3--looking-without-a-model)
- [4 · A model that costs nothing](#4--a-model-that-costs-nothing) — [the fixture](#the-fixture) · [Ollama](#ollama)
- [5 · Non-interactive](#5--non-interactive) — [`run -p` and `--json`](#run--p-and---json) · [down a pipe](#down-a-pipe) · [afterwards](#afterwards)
- [6 · Interactive](#6--interactive) — [driving it through ConPTY](#driving-it-through-conpty)
- [7 · Extensions: processes, load, park, crash, turn off](#7--extensions-processes-load-park-crash-turn-off)
- [8 · Agents and sub-agents](#8--agents-and-sub-agents)
- [9 · Automated tests](#9--automated-tests)
- [10 · The node](#10--the-node)
- [11 · A restart keeps the host sessions](#11--a-restart-keeps-the-host-sessions)
- [12 · Relay, repositories, containers](#12--relay-repositories-containers) — [starting at login on Windows](#starting-at-login-on-windows)
- [If something goes wrong](#if-something-goes-wrong)

---

## 0 · What you need

- **Rust** (the toolchain `rust-toolchain.toml` pins). Nothing else for the
  default build.
- **pnpm and Node ≥ 20.19** only for the Ink client and Node extensions.
- **Python with `pywinpty` and `pyte`** only to drive the TUI from a script (§6).
- **[Ollama](https://ollama.com)** only for a real model (§4). No API key, ever:
  development and tests use the fixture or a local model.

## 1 · Build

From the **repo root** (a virtual workspace; name harness crates with `-p`).
Every worktree of this repo builds into **one shared target directory**;
without `CARGO_TARGET_DIR` cargo writes a fresh `<worktree>\target` (tens of
GB each). It is set for Claude's tools by `.claude/settings.local.json`, not
for your terminal, so set it in the shell you build from:

```powershell
$env:CARGO_TARGET_DIR = node ~/.claude/scripts/cargo-shared-target.mjs   # prints (and creates) this repo's shared target
$env:HOME = "$env:TEMP\orrery-home"; mkdir $env:HOME -Force               # a sandbox home (§2), before building
cargo xtask dev-extensions --shipped     # orrery, and every extension copied into $env:HOME\.orrery\extensions
pnpm -C harness/clients/ink run package  # only for the Ink client
```

`cargo xtask` is an alias (`.cargo/config.toml`) for the repo's own task
runner in `harness/xtask`. **`cargo build -p orrery-cli` alone is not a
runnable harness:** nothing is compiled in ([plan 39](plans/39-every-extension-a-process.md)),
so every extension — builtin, git, the providers, ratatui — loads as a process
from `.orrery\extensions` ([decision 0069](decisions/0069-extensions-live-in-dot-orrery.md)).
`dev-extensions --shipped` builds each one, stages it under
`<target>\debug\extensions\<id>\` (what the release archive and the tests
use), and copies it into `$env:HOME\.orrery\extensions\<id>\`. Without a
sandbox `HOME` that is your real `~\.orrery\extensions`, which an installed
Orrery uses too: it says so when it does. `--no-install` stages only;
`--profile release` builds under `release`.

```powershell
$orrery = "$env:CARGO_TARGET_DIR\debug\orrery.exe"
$streams = "$PWD\harness\clients\conformance\streams"
& $orrery --version
```

```
orrery 0.0.0
  providers          orrery providers
  add one            orrery install <source>
  what it can reach  orrery --provider ?
```

## 2 · A sandbox: home, workspace, trust

Never test against your own `~\.orrery`: it holds your real config, sign-ins
and installed extensions. `orrery` finds its home through `HOME` (then
`USERPROFILE`), so point it at an empty folder for the shell you test in:

```powershell
$env:HOME = "$env:TEMP\orrery-home"; mkdir $env:HOME -Force
$ws = "$env:TEMP\orrery-ws"; mkdir $ws -Force; cd $ws
git init -q; "hello from notes" > notes.txt
& $orrery trust grant $ws
```

An untrusted workspace loads none of its own configuration, extensions or
interceptors, and every command says so; the user layer (`$env:HOME\.orrery\config.toml`)
needs no trust. `ORRERY_SHIPPED_DIR` adds one more extensions folder, for
tests only (they stage packages there). Delete both folders when done.

## 3 · Looking without a model

None of these starts a model or an extension:

```powershell
& $orrery --help                                     # the command tree; every subcommand has its own
& $orrery ext list                                   # every extension and its state (§7)
& $orrery ext show git                               # its layer, tools and state
& $orrery providers                                  # every provider kind and setup, and where its key comes from
& $orrery config explain providers.ollama.model      # the layer, file and line that set a key, and whether it won
& $orrery permissions explain "read(./notes.txt)"    # which rule decides a call; --subject ext:<id> for an extension
```

```
providers.ollama.model = "qwen3:4b" — user, C:\Users\you\.orrery\config.toml:5 — in force

read(./notes.txt) for agent: Allow — `read(./**)` in the allow list
  by allow `read(./**)` [Project] <built-in default>:2
```

Run `config explain` whenever a setting seems not to apply. The full command
list is [`docs-site/reference/cli.md`](../../docs-site/reference/cli.md).

## 4 · A model that costs nothing

### The fixture

The fixture provider replays a recorded model stream from a `.jsonl` file. It
is how the test suite runs and the fastest way to watch the whole loop —
kernel, tools, policy, session store — with no model. Ready-made streams are in
`harness/clients/conformance/streams/`: `text-turn`, `tool-call`,
`tool-call-consent`, `tool-call-write-docs`, `max-tokens`, `retryable-error`,
`never-ends`.

`one.jsonl` — the model asks for the `read` tool:

```json
{"t":"started","id":"m1"}
{"t":"tool-use-start","call":"0192f3a0-0000-7000-8000-00000000c001","name":"read"}
{"t":"tool-use-delta","call":"0192f3a0-0000-7000-8000-00000000c001","json_fragment":"{\"path\":\"notes.txt\"}"}
{"t":"tool-use-end","call":"0192f3a0-0000-7000-8000-00000000c001"}
{"t":"done","stop":"tool-use"}
```

`two.jsonl` — it answers and ends the turn:

```json
{"t":"started","id":"m2"}
{"t":"text-delta","text":"I read the file."}
{"t":"done","stop":"end-turn"}
```

```powershell
& $orrery --provider fixture:.\one.jsonl --provider fixture:.\two.jsonl `
    run -p "read notes.txt and tell me what it says"
```

Each `--provider fixture:` is **one pass** of the model, in order; the last
repeats. Add `--json` and watch `TOOL_CALL_RESULT` come back with the file's
real contents — the proof the tool ran rather than the fixture just talking.

### Ollama

A real model, free and local:

```powershell
ollama pull qwen3:4b
& $orrery --provider ollama:qwen3:4b run -p "Reply with exactly: hello from the flag"
```

```
hello from the flag
```

`ollama:` carries its own endpoint (`http://localhost:11434/v1`);
`ollama:<model>@http://host:port/v1` points elsewhere. To set it once in the
sandbox, `orrery providers add ollama --model qwen3:4b --use`, which writes
`[providers.ollama]` to `$env:HOME\.orrery\config.toml` — writing that table by
hand does exactly the same, and a test of a setup flow checks both routes
([decision 0003](decisions/0003-config-is-the-setup.md)). Every provider key
is in [`docs-site/use/providers.md`](../../docs-site/use/providers.md).

## 5 · Non-interactive

### `run -p` and `--json`

`run -p` opens a session, takes one turn and exits; with nothing set up it
refuses (a one-shot has nobody to ask). `--json` gives the raw AG-UI event
stream on stdout, one JSON object per line, never mixed with log output:

```powershell
& $orrery --provider fixture:$streams\text-turn.jsonl --json run -p "hello"
```

```
{"type":"RUN_STARTED","threadId":"default","runId":"01a0ba74-…","metadata":{"orrery":{"seq":1}}}
{"type":"TEXT_MESSAGE_START","messageId":"…","role":"assistant","metadata":{"orrery":{"seq":2}}}
{"type":"TEXT_MESSAGE_CONTENT","messageId":"…","delta":"…","metadata":{"orrery":{"seq":3}}}
{"type":"TEXT_MESSAGE_END","messageId":"…","metadata":{"orrery":{"seq":4}}}
{"type":"RUN_FINISHED","threadId":"default","runId":"01a0ba74-…","result":{…},"usage":[…],"metadata":{"orrery":{"seq":5}}}
```

Exit `0` on a completed turn, `2` on anything typed wrong, `3` on a budget
stop, `5` when a provider has no key. `run -p` prints the session id and cost
on stderr, so stdout stays the answer.

### Down a pipe

Bare `orrery` with stdin not a terminal is the json client: the same
interactive loop, **one line of stdin at a time**, events on stdout. A line is
a prompt, a `/command`, or the answer to a question a command put up:

```
/model
{"intent":{"surface":"<the question's id>","value":{"choice":"ollama qwen3:4b"}}}
```

The question arrives as a `STATE_DELTA` whose surface has `"status":"pending"`
at `/surfaces/<id>`. Every command runs as a run of its own and ends in
`RUN_FINISHED`. No banner and no onboarding down a pipe.

> **Wait for `RUN_FINISHED` before sending the next line.** A branch takes one
> turn at a time: piping two lines at once gets
> `RUN_ERROR … branch … is busy: one turn at a time per branch` for the second.
> `printf 'a\nb\n' | orrery` is not a two-turn conversation.

Closing stdin ends the session (exit `0`) once every started run has
finished; a question still waiting for an answer ends it too, rather than
hanging. `serve` + `attach` and the wire are
[`docs-site/automate/`](../../docs-site/automate/serve-attach.md).

### Afterwards

Every turn is stored; nothing below needs the model again:

```powershell
& $orrery session list                  # id, turns, profile, workspace
& $orrery replay <session-id> --json    # re-emit it as events, for any renderer
& $orrery telemetry -n 5                # what was asked of which model, and its cost
& $orrery ledger -n 20                  # what was decided, and by which rule
```

## 6 · Interactive

Bare `orrery` is the TUI (the shipped `ratatui` client; `--ui ink` for Ink
once it is installed with `orrery install ./harness/clients/ink/pkg`):

```powershell
& $orrery --provider fixture:$streams\tool-call.jsonl --provider fixture:$streams\text-turn.jsonl
```

It always opens with a banner (version, workspace and whether it is trusted,
model). With nothing set up it opens `/providers`; with providers but none in
use, `/model`. `--provider` applies to this session only and is not saved.

A UI change is checked in the running TUI, not only in snapshots. For each
screen it touches, check:

- what is drawn first, while it waits, when it fails (the message says what
  to do), and when it is empty;
- at **80 and 40 columns** (resize the window), and without colour
  (`$env:NO_COLOR = 1`, or `$env:ORRERY_THEME = "mono"`);
- no flicker, no jump, no lost scroll position;
- the same in Ink when the change reaches the wire.

The keys, overlays and themes are [`docs-site/use/tui.md`](../../docs-site/use/tui.md);
the checklists are `clients-ratatui.md` and `clients-ink.md` in the
`manual-testing` skill.

### Driving it through ConPTY

To check the TUI from a script, the `manual-testing` skill's drivers run the
real binary in a ConPTY (`pip install pywinpty pyte`), print `PASS`/`FAIL`
per step and keep every screen — `consent.py` (the consent bar, at 100 and 40
columns, both clients), `git_consent.py`, `attach_picker.py`, `sub_agents.py`,
`relay.py`. Each takes the `orrery.exe` path; see its header for arguments.

## 7 · Extensions: processes, load, park, crash, turn off

Every extension runs as its own process beside `orrery`, started and watched
by a supervisor ([decision 0066](decisions/0066-every-extension-is-a-process.md),
[plan 39](plans/39-every-extension-a-process.md)).

**Where they come from.** Two folders, both listed; for one id the workspace
copy is used ([decision 0069](decisions/0069-extensions-live-in-dot-orrery.md)):

| FROM | Folder | Filled by |
|---|---|---|
| `workspace` | `<workspace>\.orrery\extensions\<id>\` — the folder `orrery` runs in, or `--workspace` | `orrery install <source> --to workspace` (a trusted workspace only) |
| `user` | `$env:HOME\.orrery\extensions\<id>\` | `orrery install <source>`; ours by the installer or `cargo xtask dev-extensions --shipped` |

Nothing is read from beside `orrery.exe`. Ours (builtin, git, the providers,
ratatui, …) are trusted when they are in the user folder; the same id in a
workspace is that project's code and goes through policy and consent like any
other. To see shadowing, copy `$env:HOME\.orrery\extensions\git` into
`<workspace>\.orrery\extensions\git`: `ext list` shows `git  workspace` in
use and `git  user  shadowed` under it; delete the copy and the user one is
used again.

**The lifecycle.** Nothing starts until it is needed:

| State | When |
|---|---|
| `stopped` | Not needed yet. `ext list` and the model's tool list read what it offers from the cache `install` filled, so listing never starts it. |
| `running` | Its first call (a tool, a provider stream, a hook) started it. Pinged every 15 s; two missed pings count as a crash. |
| `parked` | 10 minutes with nothing open: stopped, and started again by the next call. |
| `crashed` | It died: logged, then restarted by the next call after 250 ms, doubling up to 30 s. |
| `broken` | 3 crashes within 5 minutes: left stopped, and a call says so naming `orrery ext show <id>`. |
| `disabled` | Turned off by configuration (below). |

To see it happen:

```powershell
& $orrery run -p "read notes.txt" `
  --provider fixture:$streams\tool-call.jsonl --provider fixture:$streams\text-turn.jsonl
```

In the Task Manager, `orrery-ext-tools-builtin` and
`orrery-ext-provider-fixture` appear under `orrery` for the run and are gone
with it: everything `orrery` starts — extensions, a tool's shell, an MCP or
language server, the `--ui` client — is in one Windows job that ends with it.
In a long session they stay up until parked; end one in the Task Manager and
the next call starts it again (`RESTARTS` counts it); end it three times and
it is `broken`.

**Watching them.**

```powershell
& $orrery ext list            # ID FROM RUNTIME STATE PID MEM CPU UP RESTARTS, then a totals line
& $orrery ext list --watch    # redraws in place every second (--json --watch: one line per tick)
& $orrery ext ps              # one row per process, the kernel's included (needs `orrery node up`)
```

In the TUI, `/extensions` is the same table, refreshing: `p` switches to
processes, Enter shows one row, Esc closes. Under 90 columns CPU and UP go;
under 60 only ID, STATE and MEM stay, and a shadowed copy keeps its row.

**Turning one off, ours included**
([decisions 0068](decisions/0068-shipped-extensions-trust-grants-and-off.md) and
[0069](decisions/0069-extensions-live-in-dot-orrery.md)):

```powershell
& $orrery remove git
```

```
turned off git in C:\Users\you\.orrery\config.toml
the folder is not deleted; `orrery install git` turns it back on
```

It writes the key, nothing else; writing it by hand does the same:

```toml
[extensions.git]
enabled = false
```

`ext list` then shows `git  user  process  disabled` and `git is disabled: turned
off by … in <file>`; a new session has no `git.*` tools. `orrery install git`
writes `enabled = true` and fetches nothing. `orrery remove ratatui` is
refused: it is the terminal client. To replace one of ours, put a copy with
the same id in the workspace's `.orrery\extensions`: it shadows the user one.

**Installing one from the tree.** The examples in `harness/extensions/examples/`
install from their folder: `& $orrery install ./harness/extensions/examples/node-hello`
(a Node one; native ones need building first, as `dev-extensions --only <id>`
does). `orrery ext show <id>` then lists what it registered; `orrery remove
<id>` takes it out. Declaring and configuring an extension
(`[extensions.<id>]`) is [`docs-site/extend/`](../../docs-site/extend/overview.md).

**Registering at runtime, calls between extensions, policy and router
hooks** ([decision 0067](decisions/0067-policy-and-router-hooks-out-of-process.md)).
No shipped extension uses them yet, so they have no manual walkthrough; the
tests drive them end to end through real processes:

```powershell
cargo test -p orrery-host-rpc --test runtime      # register/dispose, a run's registrations going with it, hooks, ext/call, refusals
pnpm -C harness/extensions/node/ext-sdk test      # the same from Node: ctx.register, ctx.callTool, policies, routers
```

## 8 · Agents and sub-agents

**Sub-agents** (the shipped `subagents` extension, `spawn_agents`) run in the
background ([decision 0032](decisions/0032-sub-agents-fire-and-forget.md)): main's turn
ends and each reports back when done. `run -p` stays open until every
sub-agent has reported and main has answered. To watch it without a model,
`sub_agents.py` in the `manual-testing` skill drives a recorded fan-out
through the TUI; the caps are `[extensions.subagents]` and `[tree]` keys
([`docs-site/reference/config-keys.md`](../../docs-site/reference/config-keys.md)).

**Agents** are Markdown files: a header (`name`, `description`, `tools`,
`model`, `effort`, `context`), then the system prompt
([decisions 0021–0023](decisions/0021-the-agents-extension.md)). To try one in
the sandbox:

1. Copy `harness/extensions/crates/orrery-ext-agents/examples/code-reviewer.md`
   to `$env:HOME\.orrery\agents\` and declare `[extensions.agents]` in
   `$env:HOME\.orrery\config.toml`.
2. Interactive: `/agents` lists it; `/code-reviewer review the last commit`
   runs it, folded as `▸ code-reviewer · done · 12s` (`ctrl+o` opens it).
   `/agents create <what it is for>` runs the agent-creator, which asks
   "global or local?" in the dock.
3. Non-interactive: the same `/code-reviewer …` line down the pipe runs it;
   the agent-creator's question is refused (`nobody can answer…`) with what
   to do instead.

A bad agent file fails the extension's load naming the file, the line and the
key; the rest of the harness starts. Steering, `--continue` / `--resume` and
stopping agents are checked in `runs-agents.md` in the `manual-testing` skill.

## 9 · Automated tests

**Run only what you touched**, one runner at a time — never a whole suite,
never two runners at once (they starve each other into phantom timeouts):

```powershell
cargo test -p orrery-cli --test ext                  # one integration file
cargo test -p orrery-cli --test node node_up_returns # one test by name
cargo test -p orrery-cells --lib el                  # one module
pnpm -C harness/extensions/node/ext-sdk test         # a Node package
cargo clippy -p <crate> --all-targets -- -D warnings # cheap: run freely
```

Gotchas:

- **Restage after a CLI test.** `cargo test -p orrery-cli` relinks `orrery`
  without its `extensions/`; tests that need an example extension stage it
  with `cargo xtask dev-extensions --no-install --only <id>,…`.
- **Provider keys leak in.** A `GEMINI_API_KEY` or `ANTHROPIC_API_KEY` in your
  shell changes what provider tests see; the test helpers remove them
  (`orrery-cli/tests/common/mod.rs` `PROVIDER_KEYS`), and a new helper must too.
- **A locked `orrery.exe`** (`Access is denied` on relink) means an `orrery`
  is still running — a test's, or your own installed app, which has the same
  image name. Wait and retry; if one is truly orphaned, stop it **by PID**
  after checking its path is under the target directory. Never by name.
- **Paid providers are never called.** Tests use the fixture or a local model.

## 10 · The node

`orrery node` is the kernel as a daemon: one per machine, holding many
sessions, reachable from any terminal on this machine without a token, and
from elsewhere only with one ([decision 0044](decisions/0044-node.md)).

```powershell
& $orrery --provider fixture:$streams\text-turn.jsonl node up   # detached
& $orrery node status            # pid, endpoints, sessions (--json for a script)
& $orrery attach                 # the whole TUI on the node's first session
& $orrery attach new             # ...on a new one
& $orrery attach <session-id>    # ...on that one, from a second terminal too
& $orrery node down
```

What `attach` accepts is in `orrery attach --help` and
[`docs-site/automate/serve-attach.md`](../../docs-site/automate/serve-attach.md).

**Manual check (interactive, two terminals)** — after a change to the node,
`attach` or consent:

1. In the sandbox home, put `ask = ["write(./docs/**)"]` under `[permissions]`
   in `$env:HOME\.orrery\config.toml`, make `docs/` in the workspace.
2. `& $orrery --provider fixture:$streams\tool-call-write-docs.jsonl --provider fixture:$streams\text-turn.jsonl node up`.
3. Terminal A: `orrery attach new`. Terminal B: `orrery attach <the id
   node status lists>`. Both draw the banner; `node status` shows 2 clients.
4. In A type `write it`. Both draw the run; B shows the consent bar. Press
   `y` in B: `docs/notes.md` is written and both draw the run ending.
5. `Ctrl+D` in each leaves; `node status` still lists the session.
   `orrery node down` stops it.

Checked on 2026-10-12 with pywinpty + pyte driving two ConPTYs: steps 3–5,
the composer clearing after Enter, and both clients drawing each other's turns.

Non-interactive: `cargo test -p orrery-cli --test node` and
`cargo test -p orrery-transport --test node`.

## 11 · A restart keeps the host sessions

`node down`, an upgrade, a reboot or a crash does not end the sessions a host
node held ([decision 0048](decisions/0048-host-sessions-survive-a-node-restart.md)):
the next `node up` lists them **hibernated**, and the first attach or message
resumes one.

```powershell
& $orrery node down; & $orrery --provider fixture:$streams\text-turn.jsonl node up
& $orrery node status                 # <id>  hibernated
& $orrery attach <id>                 # its earlier turns drawn, then `resumed`
& $orrery attach <id> -p "carry on"   # or a message resumes it and runs
```

Non-interactive: `cargo test -p orrery-cli --test node_sessions survives`
(down + up, and a crash, through the real binary) and the unit tests `host_`
in `cmd::node_sessions`; `scripts/stack/drill.py` checks it on the stack.

## 12 · Relay, repositories, containers

A node joined to a relay is reachable from any machine signed in to the same
account; `sessions.new` starts a session on a repository; `[node] sessions =
"container"` runs each session in its own Docker container
([decisions 0045](decisions/0045-relay-and-the-ws-wire.md), [0046](decisions/0046-sessions-in-containers-changes-git-permissions.md)). The container keys are in
[`docs-site/reference/config-keys.md`](../../docs-site/reference/config-keys.md).

A session on a repository, through a node's control port (the same body works
on the pipe or the WebSocket):

```powershell
curl.exe -s -X POST http://127.0.0.1:<port>/control -H "content-type: application/json" `
  -d '{"t":"sessions.new","id":"r1","repo":"https://github.com/o/r.git","branch":"main","prompt":"fix the build"}'
curl.exe -s -X POST http://127.0.0.1:<port>/control -H "content-type: application/json" `
  -d '{"t":"sessions.end","id":"e1","session":"<id>"}'
```

**Manual checks run on 2026-10-13** (Windows 11, Docker Desktop 29, fixture
provider only):

| Check | How | Result |
|---|---|---|
| Relay on localhost, node joins (device code against a mock cloud), `orrery attach box/<session>` in two real terminals | `relay.py` (pywinpty + pyte, two ConPTYs, the real `orrery-relay`) | pass: both draw the banner; a turn typed in A is drawn in A and B |
| Kill the node → offline → back | same script: the node killed by its own handle, then started again | pass: `orrery machines` says `offline`, then `online`; a third terminal attaches through the relay and runs a turn. The attached terminals end with the session summary when the node goes; they do not re-attach (open question in 0046) |
| `git.commit` asks in the TUI | `git_consent.py` | pass: the bar shows the exact command and `tool(git.commit)`; `y` commits, `n` leaves the repository as it was |
| `orrery attach http://127.0.0.1:<port>` on a node holding no session | `attach_picker.py <orrery.exe> 80` and `40` (three ConPTYs, the real node) | pass at 80 and 40 columns: `-p` and `--json` refuse with exit 2; A shows the picker, Enter starts a session and the TUI replaces it; B on the same URL joins that session; `q` at the picker leaves with 0 |
| A container session end to end | `ORRERY_RUNNER_DOCKER=1 ORRERY_NODE_LINUX_BIN=<linux orrery> cargo test -p orrery-cli --test node_container` (a Linux build from `docker run rust:1.95-bookworm cargo build --release -p orrery-cli`) | pass: setup fails → self-heal brief → `serve` in the container answers through the node → a change on the host reaches the client → idle → hibernated → a message resumes it → `sessions.end` removes container and clone; nothing left in Docker |

Run one Docker-heavy check at a time: Docker Desktop hangs under parallel
container load, and only restarting it recovers.

Non-interactive: `cargo test -p orrery-cli --test node_sessions`
(`sessions.new` on a repository, live changes, `sessions.end`), `--test cloud`
(heartbeat, queued `start_session`, `join --env-file`), `--test git_permissions`.

### Starting at login on Windows

`node up --install` registers a per-user scheduled task named after the
node's home (`orrery-node-<hash>`), so two homes on one machine get two tasks
and two nodes. No administrator. `node down` keeps the task;
`node down --uninstall` removes it; `node status` shows `startup  at login:
scheduled task …` or `startup  none`. Test it in a sandbox home only:

```powershell
$env:HOME = "$env:TEMP\node-home-a"                   # never your own ~/.orrery
& $orrery node up --install                           # ... scheduled task `orrery-node-<hash>`
schtasks /query /tn orrery-node-<hash> /xml           # trigger, user, cmd line, working dir
Stop-Process -Id <node pid>                           # by pid, never by name
schtasks /run /tn orrery-node-<hash>                  # what a logon does
& $orrery node status --json                          # running again, same fingerprint
& $orrery node down --uninstall                       # task removed
```

Run 2026-10-13 on Windows 11 (non-admin, the debug build): two sandbox homes
→ two tasks and two nodes; `up --install` twice → one node; killed by pid,
then `schtasks /run` → back with a new pid and the same fingerprint;
`down --uninstall` on both → no task, no process. The same run is the ignored
test `cargo test -p orrery-cli --test node windows_logon_task -- --ignored`.
A real logoff/boot was not run.

`node up` with its output captured (`out=$(orrery node up)`, a test's
`.output()`) returns as soon as the node listens: it starts a hidden copy of
itself so the node holds none of the caller's handles. Test:
`cargo test -p orrery-cli --test node node_up_returns_when_its_output_is_captured`.

## If something goes wrong

| Symptom | Cause |
|---|---|
| `` `ollama` is not a provider `` | Nothing in `$env:HOME\.orrery\extensions`, or a stale copy: run `cargo xtask dev-extensions --shipped` with the same `HOME` you run `orrery` with. The message lists what *is* installed. |
| `unrecognized subcommand` | Stale binary — rebuild. |
| `no model named`, from `run -p` | Nothing is set up. Pass `--provider fixture:…` or `--provider ollama:<model>`. |
| `no_such_model: model 'fixture' not found` | A provider is named with no model. `/model` picks one, or add `model =` to its `[providers.<id>]` table. |
| `connection` / refused, on a local model | Ollama is not running, or is not on `11434`. `curl http://localhost:11434/api/tags`. |
| `is not trusted, so its own configuration is not in force` | `orrery trust grant <path>` — or put the setting in `$env:HOME\.orrery\config.toml`. |
| `branch … is busy: one turn at a time per branch` | Two prompts submitted at once down a pipe. Wait for `RUN_FINISHED`. |
| It hangs on a prompt | `--json` refuses to prompt on purpose; run without it to answer interactively. |
| `<id> is broken` in `ext list` | It crashed 3 times in 5 minutes and is left stopped. See `orrery ext show <id>`. A call once those crashes are older than 5 minutes, or a new session, starts it again. |
| `<id> is disabled` / `` `<id>` is not loaded `` | `[extensions.<id>] enabled = false` turns it off; the message names the file. `orrery install <id>` turns it back on (§7). |
| `… is a stale native package hiding …` | An old `runtime = "native"` install from before plan 39. `orrery remove <id>` clears it, then `cargo xtask dev-extensions --shipped` copies the current one. |
| `Access is denied (os error 5)` on a build | An `orrery` still runs from the target directory (§9). |
