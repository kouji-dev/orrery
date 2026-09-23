# Running Orrery from source

There is no release yet. This is how to build the `orrery` binary, learn its
command tree, and drive a **local model through Ollama** — both as a one-shot
command and as a conversation.

Every command and every block of output below was driven against the real
binary on a real machine. Where something does **not** work yet, it says so.

---

## 0 · What you need

- **Rust** (stable). Nothing else for the default build.
- **[Ollama](https://ollama.com)** for §5 and §6. Any model it has will do; the
  examples use `qwen3:4b` (`ollama pull qwen3:4b`).
- **Node** only for node extensions or the Ink client. Neither is needed here.
- No API key and no network for §7.

## 1 · Build

Cargo runs from the **repo root**, a virtual workspace whose `default-members`
is the harness. The ADE desktop app is a member but not a default member.

```powershell
cargo build -p orrery-cli                          # the binary and what it needs
cargo build -p orrery-cli --features openai-compat # …and local models
```

**The provider features are off by default.** Not because of keys — Ollama
wants none — but because each links a TLS stack, and the default build pulls no
TLS. `openai-compat` is the one that talks to Ollama, vLLM, llama.cpp, LM Studio
or any gateway. Add `anthropic` too if you want a hosted model.

The binary lands in cargo's target directory — `target\debug\orrery.exe` at the
repo root, or under `$env:CARGO_TARGET_DIR` when that is set:

```powershell
$orrery = if ($env:CARGO_TARGET_DIR) { "$env:CARGO_TARGET_DIR\debug\orrery.exe" } else { ".\target\debug\orrery.exe" }
& $orrery --version
```

```
orrery 0.0.0
  features           openai-compat
  what it can reach  orrery --provider ?
```

**Check the `features` line.** A checkout that has been built more than once can
hold an old binary built without them, and it answers `ollama` with *"is not a
provider"*. It is the fastest way to tell which binary you are holding.

> **`cargo test` silently un-features your binary.** `cargo test -p orrery-cli`
> rebuilds `orrery.exe` **without** your `--features`. If `ollama:` suddenly
> answers *"is not a provider"*, that is what happened. Rebuild.

## 2 · The command tree

Start here. `--help` is the map, and every subcommand has its own.

```powershell
& $orrery --help
```

```
run          Run one turn, print the final text, and exit
serve        Start a kernel, print its endpoint, and keep running without a client
attach       Attach a renderer to a running kernel
replay       Re-emit a stored session as events, so any renderer can draw any past session
session      Inspect stored sessions
install      Install an extension. A bare name is the signed registry
remove       Remove an installed extension
registry     Author a signed registry index: the pin set an organisation enforces
ext          Inspect and manage extensions
auth         Sign in to a model provider, sign out, or say where you stand
permissions  Explain a permission decision
config       Explain resolved configuration
trust        Decide whether a workspace's own configuration and code may load
init         Write a starter configuration into the workspace
import       Import configuration from another harness
mcp          Inspect the MCP servers this workspace declares
providers    List the model providers this build can talk to
models       List every model the providers you set up serve, in one list
skills       Inspect the skills the discovery pass found
workflow     Check and run declared workflows
eval         Run, compare and replay evaluation suites
ledger       Query the decision ledger: what was asked, what was decided, and which rule decided it
telemetry    Query the telemetry stream: model requests and routing decisions
```

These global flags are on **every** subcommand: `--workspace`, `--state-dir`,
`--profile`, `--provider`, `--consent`, `--ui` / `--json` and `-v`.

**Which providers does *this* build have?** Ask it — the list is generated from
what is registered, so it cannot lie:

```powershell
& $orrery providers
```

```
PROVIDER       GRANT          KEY        SET UP  WHAT IT IS
fixture        fixture        none               A recorded stream, replayed
gemini         gemini         missing            Google Gemini (OpenAI-compatible endpoint)
ollama         ollama         none       in use  Ollama, on its own machine
openai-compat  openai-compat  none               Any OpenAI-compatible endpoint
vllm           vllm           none               vLLM, on its own machine
```

Without `--features openai-compat` that list is one line long. `KEY` says whether
a provider that takes one has it — in the environment or from a login — and
`SET UP` whether your configuration names it (§5).

## 3 · Trust the workspace

A workspace nobody has vouched for does not get to load its own configuration,
extensions or interceptors. Until you answer, every command narrates a warning
and your project's `orrery.toml` is ignored.

```powershell
& $orrery trust grant C:\path\to\your\project
& $orrery trust list                            # every stored answer
& $orrery trust revoke C:\path\to\your\project
```

The **user** layer (`~/.orrery/config.toml`) needs no trust decision, which is
why §5 puts the provider there.

## 4 · The commands worth knowing early

None of these starts a model.

```powershell
& $orrery ext list          # what this build actually has
```

```
EXTENSION           VERSION    STATUS      LAYER      CONTRIBUTES
ollama              0.0.0      degraded    builtin    ollama
    no `net` grant: anything needing it is disabled
vllm                0.0.0      degraded    builtin    vllm
    no `net` grant: anything needing it is disabled
gemini              0.0.0      degraded    builtin    gemini
    no `net` grant: anything needing it is disabled
    no `creds` grant: anything needing it is disabled
openai-compat       0.0.0      degraded    builtin    openai-compat
    …
builtin             0.0.0      ok          builtin    read, write, edit, bash, grep, glob
git                 0.1.0      ok          builtin    status, log, show, diff, blame
…
```

Each provider is its own extension and asks for only what it needs — `ollama`
for `http://localhost:11434/**` and no credential at all. `degraded` is **not** a
failure: the workspace default rules deliberately grant no `net`, so it is a
policy statement, and Ollama works anyway — the provider dials directly today.
`ext list` reads manifests and does not start guests, so anything with a guest
reports `unchecked`; `ext test <id>` is what actually boots one.

```powershell
& $orrery config explain providers.ollama.model
```

```
providers.ollama.model = "qwen3:4b" — user, C:\Users\you\.orrery\config.toml:5 — in force
```

Every key, the layer that set it, the file, the line, and whether it won. Run it
whenever a setting seems not to apply.

```powershell
& $orrery permissions explain "read(./notes.txt)"
& $orrery permissions explain "net(domain: localhost)"
```

```
read(./notes.txt) for agent: Allow — `read(./**)` in the allow list
  by allow `read(./**)` [Project] <built-in default>:2

net(localhost) for agent: Deny — no rule allows `net(localhost)` for `agent`
  by no rule (the default is to refuse)
```

A call, not a pattern. `--subject ext:<id>` asks the same question for an
extension.

```powershell
& $orrery auth status        # every provider in this build that can sign in
& $orrery init               # write a starter profile into the workspace
& $orrery session list
```

`auth status` names only providers that **have** a login. `ollama` never
appears, because a local model needs no credential — that is the honest answer,
not an oversight. It exits `5` while any of them is signed out.

A login is stored once for every workspace, in `~/.orrery/credentials` — the
broker's file, not configuration, and never printed by `config explain`.

## 5 · Ollama, non-interactive

Make sure the model is there:

```powershell
ollama pull qwen3:4b
curl http://localhost:11434/api/tags     # it should list it
```

**The one-liner.** Everything after the colon is the model:

```powershell
& $orrery --provider ollama:qwen3:4b run -p "Reply with exactly: hello from the flag"
```

```
hello from the flag
```

`ollama:` carries its own default endpoint, `http://localhost:11434/v1`. Point
it somewhere else with `ollama:<model>@http://host:port/v1`. `vllm:` is the same
one port over (`8000`); `openai-compat:<model>@<url>` covers llama.cpp, LM Studio
and any gateway — it has no default endpoint, on purpose, because guessing which
local server you run is worse than asking.

**Or set it once** and drop the flag. The easy way is from inside the client:
run bare `orrery` and type `/login` (§6) — it writes this for you. By hand, the
user layer needs no trust decision, so this works in any directory —
`~/.orrery/config.toml`:

```toml
[providers]
default = "ollama"            # the one in use

[providers.ollama]
model = "qwen3:4b"
models = ["qwen3:8b"]         # added by hand: /model offers them beside what it lists
# baseUrl = "http://host:11434/v1"   only when not the provider's default

[providers.vllm]              # set up, not in use: /model can switch to it
model = "qwen2.5-coder"
```

```powershell
& $orrery run -p "summarise README.md"
& $orrery models              # every model those providers serve, in one list
& $orrery models add ollama qwen3:8b --use   # add one by id, save it, use it
```

A model the server does not list yet — added before it was downloaded there —
is offered as `not on the server yet`: fetch it on the server before a message
uses it.

```
PROVIDER  MODEL
ollama    qwen3:4b  in use
vllm      qwen2.5-coder
vllm      could not ask: not reachable: is it running?
```

Precedence for the provider, closest first: `--provider`, then a single
`[provider]` table (the older spelling, still read), then `[providers].default`.
For the model: `--provider ollama:<model>`, then a top-level `model =` key, then
the provider table's own `model`.

**No key goes in this file.** A provider that takes one gets it from `/login`,
`orrery auth login`, or its environment variable.

**For scripts**, `--json` gives the raw AG-UI event stream on stdout, one JSON
object per line, and never mixes log output into it:

```powershell
& $orrery --provider ollama:qwen3:4b --json run -p "hello"
```

```
{"seq":1,"type":"RUN_STARTED","threadId":"default","runId":"01a0ba74-…"}
{"seq":2,"type":"TEXT_MESSAGE_START","messageId":"…","role":"assistant"}
{"seq":3,"type":"TEXT_MESSAGE_CONTENT","messageId":"…","delta":"hello"}
{"seq":4,"type":"TEXT_MESSAGE_END","messageId":"…"}
{"seq":5,"type":"RUN_FINISHED","threadId":"default","runId":"01a0ba74-…","result":{…}}
```

Exit code `0` on a completed turn, `2` on anything you typed wrong, `5` when a
provider needs a login.

## 6 · Ollama, interactive

### In a terminal

Bare `orrery`, with no subcommand, is the conversation — **whatever is set up**:

```powershell
& $orrery
```

It always opens, and always shows a banner first: the version, the workspace
(and whether it is trusted), and the model in use. Then:

- **Nothing set up yet** — it walks you through `/login`: pick a provider from
  everything this build has, confirm its endpoint (Enter keeps the provider's
  own default, `http://localhost:11434/v1` for Ollama), sign in if it takes a
  key, then pick one of the models it lists. The choice is saved to
  `~/.orrery/config.toml` (§5), so the next start goes straight to the prompt.
- **Providers set up, none in use** — it opens `/model`.
- **A model in use** — you are at the prompt.

| Type | What it does |
|---|---|
| `/model [provider]` | One list of every model across every provider you set up; the one in use is marked. Pick one and the **same conversation** carries on with it. Each provider also offers **`+ add a model…`**: type the id as the provider names it, and it is saved to that provider's `models` and used. |
| `/login [provider]` | Add a provider, or sign in to one again. A key it refuses is not kept. |
| `/logout [provider]` | Forget a provider's stored key. |
| `/providers` | Every provider this build has: set up, in use, key or none needed. |
| `/mcp [add \| remove <name>]` | The MCP servers declared, and adding or removing one (saved to the user layer). A server connects when a session starts, so an added one is there after a restart. |
| `/skills [add]` | The skills the model is given, and adding one (`~/.orrery/skills/<name>/SKILL.md`). The model sees it from the next message. |
| `!<command>` | Run a shell command in the workspace. Its output is shown, and goes to the model with your next message. |
| `/help` · `/quit` | What you can type · leave. |
| Tab | Completes a command. Typing `/` lists them with their arguments; a whole name shows its own. |
| ↑ ↓ Enter | Answer a question with choices. |
| Esc | Close a question, or stop the turn running. |
| ^C · ^D | Stop a turn · quit. |

The commands are a registry the host keeps (`orrery-cli/src/flows/commands.rs`,
one `Command` implementation each): it dispatches through it, `/help` lists it,
and it is published to the client with the banner — so what the input box
suggests is exactly what the host will run.

A question with no choices, and a form, are answered by typing in the input
box; a key is masked as you type or paste it and never enters history. A prompt
sent with no model set up opens the picker instead of failing. Something typed
while a turn runs is **queued** and sent when it ends, shown as `⎿ queued: …`.

While a turn runs, the agent's state is pinned to the last element of the turn:
under the element, what it is doing — `thinking · 3s`, `running  shell · 5s`,
`needs approval`, `needs your answer`, `working · 1s` for a command — over a dim
`esc to interrupt`, and beside those two lines, like a spinner, the design's
13 px pixel mark (`design/Orrery Marks.html`, "Agent states") pooled to 7 × 7
dots and drawn as braille: 4 × 2 cells in a 5-column gutter. A finished turn
stays live while `done · 12s` or `error · …` plays once, then goes to
scrollback. A long reply follows its tail, so the mark stays under the newest
line. Without colour, or with fewer than two rows, a spinner glyph leads the
words instead. The banner is the 13 px mark beside the pixel wordmark
"Orrery", as the design's terminal has it; the mark traces itself as the
session opens. The frames are generated from `design/orrery-pixel.js` by
`harness/clients/ratatui/tools/pixel_frames.mjs`; rerun it when the design
changes.

Tool calls are drawn as they run — `▾ ✓ builtin.read`, the arguments, then what
it produced — and a tool's output appears once, inside its call.

`--provider ollama:qwen3:4b` still works, for this session only, and is not saved.

The renderer is chosen by **where output goes** — the TUI on a tty, the
line-delimited JSON client down a pipe — so there are no flags to juggle.
`--ui <id>` names a specific client when you want one.

The session outlives a turn: the next prompt continues the same branch, so the
model sees what came before. That is the difference from `run -p`, which opens a
session, takes one turn and exits — and which, with nothing set up, still refuses:
a one-shot has nobody to ask.

### Down a pipe, for scripts

The same interactive loop, machine-readable: **one line of stdin at a time**,
events on stdout. A line is a prompt, a `/command`, or the answer to a question
a command put up:

```
/model
{"intent":{"surface":"<the question's id>","value":{"choice":"ollama qwen3:4b"}}}
```

The question arrives as a `STATE_DELTA` whose surface has `"status":"pending"`;
its path is `/surfaces/<id>`. Every command runs as a run of its own, so it ends
in `RUN_FINISHED` like a turn. No banner and no onboarding down a pipe: that
stdout is somebody's parser.

```powershell
"Reply with exactly: one" | & $orrery --provider ollama:qwen3:4b
```

Driven properly — one prompt, wait for `RUN_FINISHED`, send the next — two turns
on one branch look like this:

```
turn 1:
   text: one
   events: RUN_STARTED TEXT_MESSAGE_START TEXT_MESSAGE_CONTENT TEXT_MESSAGE_END RUN_FINISHED
turn 2:
   text: two
   events: RUN_STARTED TEXT_MESSAGE_START TEXT_MESSAGE_CONTENT TEXT_MESSAGE_END RUN_FINISHED
```

> **Wait for `RUN_FINISHED` before sending the next line.** A prompt is submitted
> the moment its line is read, and a branch takes one turn at a time. Piping two
> lines at once gets you
> `RUN_ERROR … branch … is busy: one turn at a time per branch`
> for the second, and it is lost; the first still runs to its end. This is
> correct behaviour, not a race — but it does mean `printf 'a\nb\n' | orrery` is
> not a two-turn conversation.

Closing stdin ends the session cleanly (exit `0`), once every run already
started has finished.

### Afterwards

Every turn is stored, and nothing below needs the model again:

```powershell
& $orrery session list                  # id, turns, profile, workspace
& $orrery replay <session-id> --json    # re-emit it as events
& $orrery telemetry -n 5                # what was asked of which model
& $orrery ledger -n 20                  # what was decided, and by which rule
```

```
model qwen3:4b in=0 out=0
```

`replay` is how any renderer draws any past session.

## 7 · No model at all: the fixture

The fixture provider replays a recorded model stream from a `.jsonl` file. It is
how the whole test suite runs, it is in the **default** build, and it is the
fastest way to watch the entire loop — kernel, tool registry, policy broker,
session store — without a model.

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
repeats. It is the only form that repeats. Add `--json` and watch
`TOOL_CALL_RESULT` come back with the file's real contents — the proof the tool
ran rather than the fixture just talking.

## 8 · A hosted model, briefly

```powershell
cargo build -p orrery-cli --features anthropic,openai-compat
$env:ANTHROPIC_API_KEY = "sk-ant-…"        # or GEMINI_API_KEY
& $orrery auth login anthropic             # choose "Paste an API key"
& $orrery --provider anthropic:claude-sonnet-4-5 run -p "summarise README.md"
```

`auth status` says where you stand; `auth logout <provider>` forgets it. With
one signing-in provider in the build, bare `auth status` means that one; with
several it reports them all, and `login` / `logout` want the name.

> **Known limitation.** `auth login anthropic` also offers a device-code flow.
> It reaches `console.anthropic.com` and fails, because the `client_id` is a
> placeholder until Anthropic publishes one. Choose the API-key option. The
> failure is honest — the flow itself is tested.

---

## If something goes wrong

| Symptom | Cause |
|---|---|
| `` `ollama` is not a provider `` | Built without `--features openai-compat`, or a `cargo test` rebuilt over it. The message lists what the build *does* have. |
| `no model named`, from `run -p` | Nothing is set up. Run bare `orrery` and type `/login`, or pass `--provider ollama:<model>`. |
| `no_such_model: model 'fixture' not found` | A provider is named with no model. `/model` picks one, or add `model =` to its `[providers.<id>]` table. |
| `/model` says `could not ask: not reachable` | That provider's server is not running. Its configured model is still listed. |
| `connection` / refused, on a local model | Ollama is not running, or is not on `11434`. `curl http://localhost:11434/api/tags`. |
| `is not trusted, so its own configuration is not in force` | `orrery trust grant <path>` — or put the setting in `~/.orrery/config.toml`. |
| `not signed in to <x>` | Set the variable it names, or `orrery auth login <x>`. Never needed for `ollama`. |
| `branch … is busy: one turn at a time per branch` | Two prompts submitted at once down a pipe. Wait for `RUN_FINISHED`. |
| `unrecognized subcommand` | Stale binary — rebuild. |
| It hangs on a prompt | `--json` refuses to prompt on purpose; run without it to answer interactively. |
| `degraded` beside a provider in `ext list` | Expected. Each provider asks for `net` (and a hosted one for `creds`) and the default rules grant neither; a local model works regardless. |

**Also known:** `orrery telemetry` reports `in=0 out=0` for Ollama. The turn and
its text are right; the token counts are not read back from that endpoint yet.
