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

The binary lands in the shared target directory, not under the checkout:

```powershell
$orrery = "<worktrees>\.cache\cargo\<repo-id>\target\debug\orrery.exe"
& $orrery --version
```

`node ~/.claude/scripts/cargo-shared-target.mjs` prints the exact path.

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
skills       Inspect the skills the discovery pass found
workflow     Check and run declared workflows
eval         Run, compare and replay evaluation suites
ledger       Query the decision ledger: what was asked, what was decided, and which rule decided it
telemetry    Query the telemetry stream: model requests and routing decisions
```

Five global flags are on **every** subcommand: `--workspace`, `--state-dir`,
`--profile`, `--provider` and `--ui` / `--json`.

**Which providers does *this* build have?** Ask it — the list is generated from
what is registered, so it cannot lie:

```powershell
& $orrery --provider ? run -p x
```

```
orrery: `?` is not a provider. What this build has:
  fixture:<path-to.jsonl>            A recorded stream, replayed
  gemini:<model>[@<base-url>]        Google Gemini (OpenAI-compatible endpoint)
  ollama:<model>[@<base-url>]        Ollama, on its own machine
  openai-compat:<model>[@<base-url>] Any OpenAI-compatible endpoint
  vllm:<model>[@<base-url>]          vLLM, on its own machine
```

Without `--features openai-compat` that list is one line long. This is the
fastest way to tell which binary you are holding.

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
builtin         0.0.0  ok        builtin  read, write, edit, bash, grep, glob
git             0.1.0  ok        builtin  status, log, show, diff, blame
lsp             0.1.0  ok        builtin  hover, definition, references, diagnostics
openai-compat   0.0.0  degraded  builtin  openai-compat, ollama, vllm, gemini
    no `net` grant: anything needing it is disabled
    no `creds` grant: anything needing it is disabled
sqlite          0.0.0  ok        builtin  sqlite
graders         0.0.0  ok        builtin  command, assertion, model
```

`degraded` there is **not** a failure: the provider bundle asks for `net` and
`creds`, and the workspace default rules deliberately grant neither. It is a
policy statement, and Ollama works anyway — the provider dials directly today.
`ext list` reads manifests and does not start guests, so anything with a guest
reports `unchecked`; `ext test <id>` is what actually boots one.

```powershell
& $orrery config explain model
```

```
model = "qwen3:4b" — user, C:\Users\you\.orrery\config.toml:1 — in force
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
not an oversight.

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

**Or put it in configuration** and drop the flag. The user layer needs no trust
decision, so this works in any directory — `~/.orrery/config.toml`:

```toml
model = "qwen3:4b"

[provider]
kind = "ollama"
```

```powershell
& $orrery run -p "summarise README.md"
```

Precedence for the model, closest first: `--provider ollama:<model>`, then a
top-level `model =` key, then `[provider] model`.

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

Bare `orrery`, with no subcommand, is the conversation:

```powershell
& $orrery --provider ollama:qwen3:4b
```

The renderer is chosen by **where output goes** — the TUI on a tty, the
line-delimited JSON client down a pipe — so there are no flags to juggle.
`--ui <id>` names a specific client when you want one.

The session outlives a turn: the next prompt continues the same branch, so the
model sees what came before. That is the difference from `run -p`, which opens a
session, takes one turn and exits.

### Down a pipe, for scripts

The same interactive loop, machine-readable: **one prompt per line of stdin**,
events on stdout.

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
> and the second prompt is lost. This is correct behaviour, not a race — but it
> does mean `printf 'a\nb\n' | orrery` is not a two-turn conversation.

Closing stdin ends the session cleanly (exit `0`).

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
| `no_such_model: model 'fixture' not found` | Nothing named a model. Use `--provider ollama:<model>`, or a `model =` key. |
| `connection` / refused, on a local model | Ollama is not running, or is not on `11434`. `curl http://localhost:11434/api/tags`. |
| `is not trusted, so its own configuration is not in force` | `orrery trust grant <path>` — or put the setting in `~/.orrery/config.toml`. |
| `not signed in to <x>` | Set the variable it names, or `orrery auth login <x>`. Never needed for `ollama`. |
| `branch … is busy: one turn at a time per branch` | Two prompts submitted at once down a pipe. Wait for `RUN_FINISHED`. |
| `unrecognized subcommand` | Stale binary — rebuild. |
| It hangs on a prompt | `--json` refuses to prompt on purpose; run without it to answer interactively. |
| `degraded` beside a provider in `ext list` | Expected. The bundle asks for `net`/`creds` and the default rules grant neither; a local model works regardless. |

**Also known:** `orrery telemetry` reports `in=0 out=0` for Ollama. The turn and
its text are right; the token counts are not read back from that endpoint yet.
