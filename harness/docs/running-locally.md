# Running Orrery from source

No harness release is published yet; §1b is how one installs. This is how to build the `orrery` binary, learn its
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

## 1b · Install a release instead

Once a `harness-vX.Y.Z` release exists, no Rust is needed:

```bash
curl -fsSL https://orrery.kouji.dev/install.sh | sh          # Linux, macOS (Apple silicon), Git Bash
```
```powershell
irm https://orrery.kouji.dev/install.ps1 | iex               # Windows
```

It reads the release manifest (`harness-latest.json` in `kouji-dev/orrery-releases`), downloads the
archive for this machine, **checks its sha256 before writing anything**, and installs `orrery` to
`/usr/local/bin` (root or writable), else `~/.local/bin`; on Windows to `~\.orrery\bin`, added to the
user PATH (never next to the desktop app's `Orrery.exe`). Release builds carry every provider
(`--features providers`).

| Variable | Does |
|---|---|
| `ORRERY_VERSION=0.2.0` | that version, not the latest |
| `ORRERY_INSTALL_DIR=DIR` | install there |
| `ORRERY_WITH_RELAY=1` | also `orrery-relay` |
| `ORRERY_RELAY=https://relay…` | then `orrery node join <relay>` (device code) and `orrery node up --install` |
| `ORRERY_JOIN_ENV=/etc/orrery/join.env` | then `orrery node join --env-file …`, the node started at boot, the file shredded (cloud instances) |
| `ORRERY_MANIFEST_URL=URL` | another manifest (a mirror, a test) |

```bash
curl -fsSL https://orrery.kouji.dev/install.sh | ORRERY_VERSION=0.2.0 sh
```

Running it again upgrades in place; a running node keeps its old binary until
`orrery node down && orrery node up`. Releases are cut with `pnpm release:harness patch|release`
(`scripts/release/bump-harness.mjs`, `.github/workflows/harness-release.yml`). The installers are
tested against a fake release: `harness/install/test/fake-release.sh` and `fake-release.ps1`.

## 2 · The command tree

Start here. `--help` is the map, and every subcommand has its own.

```powershell
& $orrery --help
```

```
run          Run one turn, print the final text, and exit
serve        Start a kernel, print its endpoint, and keep running without a client
attach       Attach a renderer to a running kernel
node         This machine's node: the long-running kernel that holds its sessions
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
`--profile`, `--provider`, `--consent`, `--ui` / `--json`, `--max-turns`,
`--budget` and `-v`.

**`--consent <always|once|never>`** is what a rule in the `ask` list does, and
`consent = "…"` (top level, or `[profile.<name>]`) is the same setting in a
file. `once` asks the person (the default at a terminal; `allow always` and
`deny always` are remembered for the session), `always` allows without asking,
`never` denies (the default under `run`, so CI cannot hang). A managed
`consent` is a ceiling neither the profile nor the flag can lift.

**Which providers does *this* build have?** Ask it — the list is generated from
what is registered, so it cannot lie:

```powershell
& $orrery providers
```

```
PROVIDER       KIND           KEY          SET UP  MODELS  WHAT IT IS
fixture        fixture        none needed                  A recorded stream, replayed
gemini         gemini         missing                      Google Gemini
ollama         ollama         none needed  in use  1       Ollama, on its own machine
openai-compat  openai-compat  none needed                  Any OpenAI-compatible endpoint
vllm           vllm           none needed                  vLLM, on its own machine
```

Without `--features openai-compat` that list is one line long. One row per
provider kind and one per setup you configured (§5): `KIND` is the provider that
serves it, `KEY` where its key comes from (`in config.toml`, `$VAR`,
`from GEMINI_API_KEY`, `signed in`, `missing`, `none needed`), `SET UP` whether
your configuration names it, `MODELS` how many models it has.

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
& $orrery providers          # every provider kind and every setup, with its key
& $orrery providers status   # can each setup run? exits 5 while one has no key
& $orrery init               # write a starter profile into the workspace
& $orrery session list
```

`providers status` says where each setup's key comes from — `in config.toml`,
`$VAR`, `from GEMINI_API_KEY`, `signed in`, `missing` — and never the key. A
local model needs none, and says `needs no key`.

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

**Or set it once** and drop the flag. Three routes, one result — whichever you
take, what is saved is these keys in `~/.orrery/config.toml`, and writing them
by hand does exactly the same (decision 0003, "configuration is the setup"):

- inside the client: bare `orrery`, then `/providers` (§6);
- from a script: `orrery providers add ollama --model qwen3:4b --use`;
- by hand — the user layer needs no trust decision, so this works in any
  directory:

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

### Providers, instances and keys

A `[providers.<name>]` table is one **setup**. Its `kind` is the provider that
serves it, and defaults to the table name — so `[providers.gemini]` needs none.
A provider that may be set up more than once (a generic OpenAI-compatible
endpoint) gets a table per setup, each with its own name, endpoint and key:

```toml
[providers]
default = "groq"

[providers.gemini]
apiKey = "$GEMINI_API_KEY"         # a variable's name: the file never holds the key
model = "gemini-2.5-flash"

[providers.groq]
kind = "openai-compat"             # a second setup of a provider
baseUrl = "https://api.groq.com/openai/v1"
apiKey = "gsk_…"                   # or the key itself — user layer only
model = "llama-3.3-70b"

[providers.ollama]
contextLength = "16384"            # a setting the provider declares
```

- **`apiKey`** is the key itself or `"$VAR"`. A literal key is accepted in the
  user layer only; a workspace `orrery.toml` gets committed, so it may only
  name a variable, and a literal there is refused with the fix in the message.
  `config explain` shows a literal as `••••`.
- **Where a key comes from**, first match wins: the table's `apiKey`, then a
  sign-in stored in `~/.orrery/credentials` (OAuth tokens), then the variables
  the provider declares (`GEMINI_API_KEY`, …) — the last only for the
  provider's own table, not a named setup.
- `/model`, `--provider <name>:<model>` and `[providers].default` name setups.

From the command line — the same keys, checked the same way (the provider is
asked for its models before anything is saved; a refused key saves nothing):

```powershell
& $orrery providers add gemini --api-key '$GEMINI_API_KEY' --model gemini-2.5-flash --use
& $orrery providers add openai-compat --name local --base-url http://localhost:11434/v1 --model qwen3:4b
& $orrery providers add ollama --set contextLength=16384    # a declared setting
& $orrery providers remove local                            # the table, and any stored sign-in
& $orrery providers status gemini --json
```

`--no-verify` saves without asking the provider (no network, or a key for
later). `orrery providers` lists every kind and setup:

```
PROVIDER       KIND           KEY                  SET UP  MODELS  WHAT IT IS
gemini         gemini         $GEMINI_API_KEY      in use  1       Google Gemini
local          openai-compat  none needed          set up  1       Any OpenAI-compatible endpoint
ollama         ollama         none needed                          Ollama, on its own machine
```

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
provider has no key.

## 6 · Ollama, interactive

### In a terminal

Bare `orrery`, with no subcommand, is the conversation — **whatever is set up**:

```powershell
& $orrery
```

It always opens, and always shows a banner first: the version, the workspace
(and whether it is trusted), and the model in use. Then:

- **Nothing set up yet** — it opens `/providers`: pick a provider, answer its
  steps, pick one of the models it lists. The setup is saved to
  `~/.orrery/config.toml` (§5), so the next start goes straight to the prompt.
- **Providers set up, none in use** — it opens `/model`.
- **A model in use** — you are at the prompt.

| Type | What it does |
|---|---|
| `/model [provider]` | One list of every model across every provider you set up; the one in use is marked. Pick one and the **same conversation** carries on with it. Each provider also offers **`+ add a model…`**: type the id as the provider names it, and it is saved to that provider's `models` and used. |
| `/providers [name]` | The one place providers are set up. Lists every kind and setup — `gemini ✓ set up · 3 models`, `ollama · not set up`, `openai-compat · 2 setups` — and opens one's page: set up, use it, change key, change endpoint, models (add), advanced settings, sign in again, sign out, remove. `/providers gemini` goes straight to that page. |
| `/mcp [add \| remove <name>]` | The MCP servers declared, and adding or removing one (saved to the user layer). A server connects when a session starts, so an added one is there after a restart. |
| `/skills [add]` | The skills the model is given, and adding one (`~/.orrery/skills/<name>/SKILL.md`). The model sees it from the next message. |
| `!<command>` | Run a shell command in the workspace. Its output is shown, and goes to the model with your next message. |
| `/help` · `/quit` | What you can type · leave. |
| Tab | Completes a command. Typing `/` lists them with their arguments; a whole name shows its own. |
| ↑ ↓ Enter | Answer a question with choices. |
| Esc | Close a question, or stop the turn running. |
| ^C · ^D | Stop a turn · quit. |

**Setting a provider up** asks only what that provider declares, one step at a
time, each titled `Set up <provider> · step N of M`:

1. **name** — only for a provider that may be set up more than once (Enter keeps
   the suggestion);
2. **endpoint** — only when it has none of its own; one with a default offers a
   different one on its page, under "change endpoint";
3. **how to sign in** — only when it has more than one way;
4. **key** — the field says `<Provider> API key`, with where to get one. Paste
   the key, or type `$NAME` to keep only the variable's name in the file. It is
   checked by listing the provider's models; a refused key says why and asks
   again, and nothing is saved until it passes;
5. **model** — one it lists, or one typed by id.

Esc goes back out; nothing is written until the last step. Everything lands in
`[providers.<name>]` — `kind` (only when the name is not the provider),
`baseUrl`, `apiKey`, `model`, `models` and any declared setting — so the file
alone reproduces it. Only an OAuth sign-in goes elsewhere: its tokens are
runtime state in `~/.orrery/credentials`.

The commands are a registry the host keeps (`orrery-cli/src/flows/commands.rs`,
one `Command` implementation each): it dispatches through it, `/help` lists it,
and it is published to the client with the banner — so what the input box
suggests is exactly what the host will run.

**Where a question waits.** Whatever a step asks — a list of choices, a
question, a form — is drawn in the **dock**, directly above the input box,
under a rule carrying its title (`── Set up gemini · step 2 of 3 ──`), not in
the conversation. Once answered it closes into one `✓` line in the thread
(`✗` when dismissed). The input box says what it wants: a **label** before the
value (`Gemini API key › ••••`), and a **hint** on the line under the box —
what to type or paste and what the keys do (`paste the key · enter to save ·
esc cancel`). Esc cancels the whole setup, and nothing is saved until its last
step. A steady caret (decision 0018) sits where typing goes; it is hidden while
the keys answer a list or a consent prompt instead. The consent bar stays
directly above the input, the dock above it. Decision
[0004](decisions/0004-prompt-dock-and-caret.md).

A question with no choices, and a form, are answered by typing in the input
box; a key is masked as you type or paste it and never enters history. A prompt
sent with no model set up opens the picker instead of failing. Something typed
while a turn runs is **queued** and sent when it ends, shown as `⎿ queued: …`.

While a turn runs, the agent's state is pinned to the last element of the turn:
under the element, what it is doing — `thinking · 3s`, `running  shell · 5s`,
`needs approval`, `needs your answer`, `working · 1s` for a command — over a dim
`esc to interrupt`, and beside those two lines, like a spinner, the design's
13 px pixel mark (`harness/clients/conformance/anim/source/orrery-pixel.js`) pooled to 7 × 7
dots and drawn as braille: 4 × 2 cells in a 5-column gutter. A finished turn
stays live while `done · 12s` or `error · …` plays once, then goes to
scrollback. A long reply follows its tail, so the mark stays under the newest
line. Without colour, or with fewer than two rows, a spinner glyph leads the
words instead. The banner is the 13 px mark beside the pixel wordmark
"Orrery", as the design's terminal has it; the mark traces itself as the
session opens. The frames are not in the client: the host sends the mark as
an animation definition (`orrery.ui.anim`, decision 0043) and the client draws
it through `orrery-anim` as an image where the terminal can show one, as the
pixel mark on truecolor, as a glyph elsewhere (`ORRERY_GRAPHICS=kitty|iterm2|
sixel|none` overrides the probe).

Every tool call — the main agent's and every sub-agent's — is **one folded
line**: its state, its name and its main argument (`● bash git diff --stat`,
`● read src/lib.rs`, `● glob **/*.rs`), cut with `…` when long. Its output is
not drawn until you open the line: click it, or press `ctrl+o`, which opens
or folds the **last** expandable item in the thread — a call, an agent's
result, or reasoning. Open, a call shows its arguments and its whole output,
once, inside the call (decision 0024).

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

### Keys, overlays and themes (decision 0007)

The screen is the design's (`harness/clients/conformance/design/source/`): banner and thread, the
overlay and dock over the input, the footer with the permission mode, key
hints, tokens, cost and model.

| Key | Does |
| --- | --- |
| `enter` · `shift+enter` | send · newline (while a turn runs, `enter` queues) |
| `/` | commands, with a popup: `↑↓` move, `tab` complete, `enter` run |
| `?` on an empty input | every key, filtered as you type |
| `ctrl+k` | the palette: commands and settings |
| `ctrl+r` | search what you sent before |
| `1`–`3` on the welcome | put a suggestion in the input |
| `shift+↑` | select your last prompt: `c` copy, `r` retry, `e` edit |
| `ctrl+o` · a click | open or fold the last expandable item — a tool call's line, an agent's result, or reasoning; a click on a line or a block's header toggles that one |
| `pgup` / `pgdn` · `end` · `esc` | scroll the thread · follow again · back to the input |
| a click · a drag on the scrollbar | jump there · follow the pointer (both clients; shift+drag still selects text in most terminals) |
| `y` · `a` · `n` · `e` | the consent bar: once, always, deny, the whole request |
| `esc` · `ctrl+c` · `ctrl+d` | stop · stop (twice on an empty input: quit) · stop and quit |

`/theme` previews `graphite`, `paper`, `ansi-16` and `mono` as you move;
`ORRERY_THEME=<name>` starts in one, and `NO_COLOR` (or `TERM=dumb`) is mono.
`/cost` lists what each prompt cost. On the way out the session's summary is
printed to the normal screen, so it stays in scrollback.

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
& $orrery providers add anthropic --api-key '$ANTHROPIC_API_KEY' --model claude-sonnet-4-5 --use
& $orrery run -p "summarise README.md"
```

`providers status` says where you stand; `providers remove <name>` forgets a
setup and any sign-in stored for it. In a session, `/providers anthropic` does
the same, and its page offers "sign in again" / "sign out" for a provider with
an OAuth method (whose client id is configuration: `oauthClientId`).

**How hard the model thinks** is one key on any provider (decision 0049):

```toml
[providers.anthropic]
reasoning = "medium"   # off | low | medium | high; unset leaves it to the provider
```

Anthropic turns it into a thinking budget (1024 / 8192 / 32768 tokens),
OpenAI into `reasoning.effort` (`off` sends `none`), Gemini into its
`thinkingConfig`, Ollama into `think` (off, or on at any level).
`openai-compat`, `vllm` and `fixture` have no such parameter: the key is
accepted and ignored. The older keys (`thinking`, OpenAI's `effort`, `think`)
are still read when `reasoning` is unset; Anthropic's `effort` (adaptive
thinking) still wins over both. The `/providers` page offers it under
"advanced", and Orrery Cloud's Agent defaults set the same key.

**Files with a prompt** (decision 0050): `--attach` sends a file with the
turn. A text file goes into the model's context inline, under its name; an
image goes as an image when the model reads images, and is refused (naming
`/model`) when it does not. Up to 5 MB a file, 10 MB a message.

```powershell
& $orrery run -p "what does this config do?" --attach .\orrery.toml --attach .\shot.png
```

Over the wire, a client sends the files as AG-UI content parts in
`turn.submit`'s `input.parts` (`@orrery/client`: `session.submit(text, [filePart(name, type, base64)])`).

---

## 9 · Runs, agents and extensions (decisions 0008–0011)

**Steer a run while it works.** Type while the agent is busy and press Enter:
the line joins the run in flight (`↳ steer: …` in the thread) and lands in the
agent's next step. The input says `Turn running · enter steers`. A script
does the same over the control wire:

```
POST /control {"t":"run.send","session":"<id>","input":{"text":"use vitest"},"target":"steer"}
```

`target` is `steer` (next step), `queue` (after the current task) or
`inject` (context, no wake). The answer names what happened: `started` when
no run was going, `delivered` when it joined one.

**Sub-agents.** The built-in `subagents` extension gives the model a
`spawn_agents` tool. They run **in the background** (decision 0032): the
call returns at once, main's turn ends, and you keep talking to main. Each
reports back to its producer when done — joining main's turn if one is
running, or opening a turn of its own (`sub-1 finished · completed`, then
main's answer). `wait_for` is only for when the model cannot go on without
the result. `run -p` stays open until every sub-agent has reported and main
has answered. Caps are config, and a request above one stops the run naming
the key (exit 3):

```toml
[extensions.subagents]
max_children = 3        # sub-agents one spawn may start (default 4)
max_depth = 2           # how deep they nest (default 2)
model = "local/small"   # when the request names none
effort = "medium"       # when the request names none
maxTurns = 10           # a sub-agent's turns when neither the call nor its brief says (default 16)
maxUsd = 0.5            # its cost cap in dollars, likewise (default: none)

[tree]                  # core's ceiling; can only lower the built-in one
maxDepth = 4
maxChildren = 8
maxConcurrent = 8
maxAgents = 32
```

**Extensions are declared in one table** and register what they offer when
they load: `[extensions.theme]` with `default = "dark"`, then
`orrery ext show theme` lists its tools — each with its command, when it has
one — and its state. **Everything callable is a tool** (decision 0020):
`theme.show` is `/theme`, `theme.toggle` is `/theme toggle`, `theme.set`
takes `to`. The model calls them like any tool; a person's command goes
through the same checks (policy, audit, budget), and an `ask` rule is
answered by the command itself — the person typed it. A command with text
the tool cannot take says what to type:

```
/theme pink
✗ `/theme` takes nothing after its name, not `pink`. Try: /theme, /theme toggle
```

A built-in command wins a clash with a tool's. Its `current` is public state that
anyone may **watch** — the same call in every runtime (decision 0016):
`ctx.watch("theme", "current", cb)` in a Rust or Node extension, or
`session.watch(…)` in a client. Each returns its unsubscribe. Over the wire:

```
POST /control {"t":"state.watch","id":"…","session":"<id>","ext":"theme","key":"current"}
→ {"watch":1,"value":"dark"}          then CUSTOM orrery.state.changed {watch,ext,key,value}
POST /control {"t":"state.unwatch","id":"…","session":"<id>","watch":1}
```

Ink and ratatui watch `theme.current` at start: `light` draws the paper
palette, `dark` graphite, pixel mark included (decision 0017). Mono and
ansi-16 terminals stay as they are, and `ORRERY_THEME` wins over the
extension's first value, not over its changes. With the extension declared,
the clients' own palette picker is ctrl+k → `ui.theme`. The old
`extensions = ["theme"]` still works this release and says what to write.
`driver = "<name>"` and `router = "<name>"` pick a loop driver and a
delegation router an extension registered; a name nothing registered fails
at start, listing what exists. `{{agent_tools}}` in a `systemPrompt` expands
to the internal agent tools' reference (`docs/reference/agent-tools.md`).

**Continue a session.** `orrery --continue` opens this workspace's latest
session; `orrery --resume <id-prefix>` a named one. A run the last process
was cut off in carries on at once, in every client, and a tool call that was
mid-flight is answered `interrupted`, never re-run. Sub-agents are **not**
respawned by default (decision 0014 §7): the thread says which were
interrupted — `[resumed] … sub-1 (created by main) …` — and the model
delegates again what it still needs. An extension that wants its agents back
asks for them (`on_resume`). A session open in another live `orrery` is
refused, naming its pid.

**Stopping agents (decision 0014 §6).** Esc stops the run. When sub-agents
are working, each extension that started them is asked first: by default
they are cancelled at once; one that asks to wind down gets
`[agents] closeGrace` (5 s), and the panel says `closing N agents… esc again
to force`. A second Esc forces it. Nothing is left running either way.

```toml
[agents]
closeGrace = 5      # seconds an extension's agents get to wind down (lowers only)
waitTimeout = 600   # seconds an ask, a wait_for or a lock waits at most (lowers only)
```

**The watchdog.** Every wait has a timeout, a wait that would close a cycle
(asks, `wait_for` and locks alike) is refused naming the agents in it, and a
run where every agent waits with nothing left to wake them is stopped:
`nothing in the run can make progress: main waits on sub-1 (ask) — …`.

**The panel** shows lineage: an agent created by another sub-agent reads
`by sub-1 · <what it does>`.

**For extension authors.** The same context API everywhere (decision 0016):
`ctx.events().subscribe(&[EventKind::Agent, …])` (Rust) or
`ctx.events.subscribe(["agent"], cb)` (Node) observes the run — `run`,
`agent`, `message`, `wait`, `lock`, `state` — and a subscriber that falls
behind is told `lagged`. `ctx.agents()` (Rust) / `ctx.agents` (Node) reaches
the agents the extension spawned (decision 0032 §2): `children()`,
`inspect(id)` (`{ thread: true }` adds its thread), `message(id, text)`
(steers a working one, wakes an idle one) and `stop(id)`; any other id is
refused, naming the ones it has. `ctx.lifecycle(…)` says how its agents close
(`on_close`, `on_force_close`) and resume (`on_resume`). Core's agent tools
(`agent_done`, `report`, …) cannot be registered by an extension; a
built-in such as `builtin.bash` can still be shadowed by name from a closer
layer.

## 9b · Agents (decisions 0021, 0022)

An agent is a Markdown file: a header, then its system prompt.

```markdown
---
name: code-reviewer            # optional: the file's name otherwise
description: Reviews a change for bugs. Use after code changes.   # required
tools: [builtin.read, builtin.grep, builtin.bash(readonly)]
model: small                   # optional
effort: low                    # optional
context: fresh                 # optional: fresh (default) or fork
---
You are a code reviewer…       # its system prompt
```

- Put it in `~/.orrery/agents/<name>.md` or `<workspace>/.orrery/agents/<name>.md`
  (a trusted workspace's wins over yours), and declare the extension once:
  `[extensions.agents]` (with `dirs = ["…"]` for more folders).
- **Run one yourself:** `/code-reviewer review the last commit`, or
  `/agents run code-reviewer …` for any agent. It runs attached to the main
  thread — the main agent waits — and its result comes back folded:
  `▸ code-reviewer · done · 12s` over its first line (ctrl+o opens it). The
  main agent is told the result with your next message.
- **Let the model choose:** "review my code" — the model reads each agent's
  `description` and calls `agents.spawn { name, task }`.
- **`fresh`** (default): it starts with its system prompt and the task,
  none of the conversation. **`fork`**: it sees what was said before it.
- `/agents` (or `orrery ext show agents`) lists them with their command.
  `/agent` (singular) is the same everywhere.
- **`/agents create <what it is for, or its name>`** runs the
  **agent-creator** (decision 0023), an agent whose system prompt is
  `orrery-ext-agents/prompts/agent-creator.md`:
  - it infers the name, the description, the tools this harness really
    has, and a whole system prompt (role, workflow, input, output, limits,
    examples);
  - it asks you only what it cannot decide, "global or local?", as a
    question in the dock;
  - it saves the file with `agents.write`, which writes nowhere but the two
    agent folders and refuses a file that would not load, saying what to
    fix.
- **Non-interactive:** its question is refused ("nobody can answer…"), with
  what to do instead.
- **Explicit fields, no model:** `agents.create` still writes a file from
  explicit fields. The main agent uses it when you ask without the command,
  and a script can type `/agents create {"name":"doc-writer","description":"Writes docs"}`.
- A new file is an agent from the next session.
- **The thread shows what an agent returns, never what it did on the way.**
  Its tool calls and their output stay on its own branch (and in the
  log); the agents panel shows what it is doing; only its result block
  reaches the thread. The agent-creator's block opens to its report: the
  file, the description, the tools, an outline of the system prompt, and
  how to run it. It does not list or read the project unless the request
  needs it.
- `builtin.glob` lists at most 200 paths (`max_results` changes it) and
  says how many more there were.
- An agent only narrows: its tools and grant are a subset of its creator's.
  `builtin.bash(git diff *, git log *)` is an allowlist; `readonly` is a
  shipped one. A command outside it, or any chain (`;`, `|`, `&&`, `>`), is
  denied: "`code-reviewer` may run `builtin.bash` only for: readonly".
- An agent with `subagents` allowed can fan out itself (`spawn_agents`).
- A bad file fails the extension's load, naming the file, the line and the
  key; the rest of the harness starts. A worked example ships in
  `extensions/crates/orrery-ext-agents/examples/code-reviewer.md`.

## 10 · What it costs, and coming back (decision 0019)

**Cost is real.** Each provider declares what its models cost, with the page
it read and the date: Gemini, Anthropic and OpenAI from their pricing pages;
Ollama and vLLM run on your machine and cost `$0`; a generic
`openai-compat` endpoint declares nothing (it could be any gateway). The
footer, each turn's outcome line, `/cost`, `orrery telemetry` (`cost=`) and
`--json`'s `RUN_FINISHED.result.micro_usd` all show it; under a cent it
keeps four decimals (`$0.0042`).

A model nothing prices shows `$ —`, never a guess. Price it, or override a
provider's price, with a key (micro-USD per million tokens):

```toml
[prices."gemini-3-flash-preview"]
inputPerMillion = 500000     # $0.50 / MTok
outputPerMillion = 3000000   # $3.00 / MTok
cachedPerMillion = 50000     # $0.05 / MTok, cache hits; else billed as input
```

**Coming back.** Quitting prints the session's id with the exact command:

```
orrery · default · session ended
  duration  4m 12s
  cost      $0.0831 · 41.2k tokens
  turns     6
  resume    orrery --resume 01a0df68-2f95-7863-9f0e-034c2be5dde0
```

`run -p` prints the same on stderr (`session <id> · $0.0008 · 823 tokens ·
resume: orrery --resume <id>`), so stdout stays the answer.

**Budgets (decision 0029).** The main agent has **no limit** unless you set
one; you stop it with Esc, or the provider's own limits do. Set one per run
with a flag, or once in `~/.orrery/config.toml` — the flag wins:

```powershell
& $orrery --max-turns 40 run -p "…"     # model passes per run (one prompt)
& $orrery --budget 3.5                  # $3.50 per run, priced from real usage
```

```toml
[budget]
maxTurns = 40
maxUsd = 3.5          # dollars; maxMicroUsd = 3500000 is the exact form
# maxTokens, wallClockMs
toolTimeoutMs = 600000   # one tool call's wall clock; 300000 (5 min) by default
```

A cost cap needs a price: on a model nothing prices (`$ —`) it is inert.
A budget stop is exit 3 and says which limit and how to raise it.

**One tool call** (a `bash` command, say) runs for up to **5 minutes** by
default (decision 0032 §3); `[budget] toolTimeoutMs` changes that for every
call, and the model may pass `timeout_ms` to shorten or lengthen one call.
Esc stops a call at once. A command still running at its limit is stopped
with everything it started and reported as `timed out after …`, with what it
printed so far. A misspelt key (`toolTimeoutMS`) fails at load with its file,
its line and the keys there are.

A **sub-agent** is always capped: 16 turns, no cost cap, unless a level says
otherwise — most specific first: the spawn call (`max_turns`, `max_usd` on
`spawn_agents` / `agents.spawn`), a closing `budget: max_turns=8 max_usd=0.5`
line in its brief, then `[extensions.subagents]` / `[extensions.agents]`
`maxTurns` / `maxUsd`. The brief states a budget line only when the
producer asked for a limit; it never picks one (decision 0032 §4). It never
gets more than a capped parent: its turns
narrow to the parent's, its money to what the parent has left. Every
sub-agent is told when to stop and to report with `agent_done` /
`agent_fail`, saying what it found. One that wrote no message reports its
last tool outputs (trimmed) as `found so far`, and a report lists the
background processes it started that still run (task id and log file), so the
producer can read the log or stop them (decision 0032 §5).

A **rate limit or quota** (429, `RESOURCE_EXHAUSTED`) is retried with
back-off (`[retry] maxAttempts`, default 3); a wait the provider asks for
beyond a minute is not sat out. The run then stops with, e.g.,
`rate-limited by gemini · retried 2× · try again in 40s`.

## 11 · The node: one kernel, many sessions, many terminals (decision 0044)

`orrery node` is the kernel as a daemon: one per machine, holding many
sessions, reachable from any terminal on this machine without a token, and
from elsewhere only with one.

```powershell
& $orrery --provider fixture:$streams\text-turn.jsonl node up   # detached; --install also starts it at login
& $orrery node status            # pid, endpoints, sessions (--json for a script)
& $orrery attach                 # the whole TUI on the node's first session
& $orrery attach new             # ...on a new one
& $orrery attach <session-id>    # ...on that one, from a second terminal too
& $orrery node token --name phone  # a token for a client on another machine
& $orrery node down
```

What `attach` takes (`orrery attach --help` says the same):

| Argument | Reaches |
|---|---|
| nothing | this machine's node, its first session |
| `<session>`, `new`, `local/<session>` | that session on this machine's node, over its pipe |
| `<machine>/<session>`, `<machine>/` | a session on another machine, through the relay (`orrery login` first; section 12) |
| `http(s)://[token@]host:port` | a node's (or `serve`'s) listener: `attach` speaks its WebSocket, `/ws`; `?session=<id\|new>` picks a session |
| `ws(s)://host:port[/path]` | a WebSocket as given (`/ws` when there is no path), e.g. `wss://<relay>/client/<machine>/<session>` |
| `pipe:<name>` | a node's or `serve`'s pipe |

Anything with `://` is an endpoint, never a machine name; `host:port`
without a scheme is refused with the `http://` URL it probably meant. When a
URL answers nothing or refuses, the message names the WebSocket it tried and
the forms above.

`orrery attach` at a terminal is the same TUI bare `orrery` draws: typing
submits to the node's session, Esc cancels, and a consent prompt can be
answered from **any** attached terminal (the first answer wins). With `-p`,
`--json` or a pipe it watches one run and exits, as it always did.

**Manual check (interactive, both terminals).** No ConPTY driver is
committed, so this is the step to run by hand after a change to the node,
`attach` or consent:

1. In a fresh home, put `ask = ["write(./docs/**)"]` under `[permissions]`
   in `~/.orrery/config.toml`, make `docs/` in the workspace, and
   `orrery trust grant .`.
2. `orrery --provider fixture:<streams>/tool-call-write-docs.jsonl --provider fixture:<streams>/text-turn.jsonl node up`.
3. Terminal A: `orrery attach new`. Terminal B: `orrery attach <the id
   `node status` lists>`. Both draw the banner; `node status` shows 2 clients.
4. In A type `write it`. Both draw the run; B shows the consent bar. Press
   `y` in B: `docs/notes.md` is written and both draw the run ending.
5. `Ctrl+D` in each leaves; `node status` still lists the session.
   `orrery node down` stops it.

What was checked on 2026-10-12 with pywinpty + pyte driving two ConPTYs:
steps 3-5, the composer clearing after Enter, and both clients drawing each
other's turns.

Non-interactive coverage: `cargo test -p orrery-cli --test node` and
`cargo test -p orrery-transport --test node`.

### A restart keeps the host sessions (decision 0048)

`node down`, an upgrade, a reboot or a crash no longer ends the sessions a
host node held. The node writes them to `~/.orrery/node/host-sessions.json`
(rewritten whole on every session start and end, every run, every wake, and
at shutdown), and the next `node up` puts them back on its table
**hibernated**, after its fresh first session (a bare `attach` still lands on
that one):

```powershell
& $orrery node status                 # <id>  hibernated
& $orrery attach <id>                 # resumes it: its earlier turns drawn, then `resumed`
& $orrery attach <id> -p "carry on"   # or a message resumes it and runs
```

The first attach or message opens the kernel with `--resume` on the session
store, replays the turns into the session (a late joiner sees the
transcript), and the session runs as before; its runs ended `closed` at the
`down` (decision 0028). `sessions.list`, the heartbeat and the web app say
`hibernated` until then (a container session whose container is stopped says
the same). Not brought back: a session where nothing ran on no repository,
and one whose workspace is gone. A hibernated session past
`node.retain_days` is removed by the sweep when nothing in its worktree is
unpushed (flagged otherwise), as a container session is. The file is the
node's runtime state, like the session store: not a configuration key.

Non-interactive coverage: `cargo test -p orrery-cli --test node_sessions
survives` (down + up, and a crash, through the real binary) and the unit
tests `host_` in `cmd::node_sessions`; `scripts/stack/drill.py` checks it on
the stack (node and cloud say `hibernated`, attach through the relay replays
the turn, a new message runs).

## 12 · Through the relay, on a repository, in containers (decisions 0045, 0046)

A node joined to a relay is reachable from any machine signed in to the same
account; `sessions.new` starts a session on a repository; a node with
`[node] sessions = "container"` runs each session in its own Docker container.

```powershell
& $orrery node join https://<relay>        # device code; --env-file on an instance (also starts the node)
& $orrery login https://<relay>            # this terminal
& $orrery machines                         # presence; `--json` for a script
& $orrery attach <machine>/<session>       # the whole TUI, through the relay
```

A session on a repository, from any control path (HTTP shown; the same body
on the pipe or the WebSocket):

```powershell
curl.exe -s -X POST http://127.0.0.1:<port>/control -H "content-type: application/json" `
  -d '{"t":"sessions.new","id":"r1","repo":"https://github.com/o/r.git","branch":"main","prompt":"fix the build"}'
# {"id":"…","machine":"…","repo":"…","branch":"agent/<id>","workspace":"…"}
curl.exe -s -X POST http://127.0.0.1:<port>/control -H "content-type: application/json" `
  -d '{"t":"sessions.end","id":"e1","session":"<id>"}'
```

Sessions in containers (`~/.orrery/config.toml`; cloud-init writes the first
line on an instance):

```toml
[node]
sessions = "container"
idle_minutes = 15                       # then the container hibernates
keep_workspace = false                  # sessions.end removes the clone
orrery_binary = "/usr/local/bin/orrery" # Linux only; on Windows/macOS name a Linux build
max_sessions = 3                        # running at once; memory per session follows
reserve_memory = "1.5g"                 # kept for the host
retain_days = 14                        # a hibernated session is removed after this long

[session]                               # every container session; a repo's [resources] overrides
memory = "2g"                           # unset: (RAM - reserve_memory) / max_sessions
cpus = 2
pids = 4096
disk = "10g"                            # layer + workspace; measured where the driver refuses a quota
stall_minutes = 10                      # a run with no frame this long is cancelled
network = "open"                        # "open" | "trusted" | "none" | ["host", ...]
worktree = true                         # false: a host session on a repo works in it in place (decision 0051)
```

The limits keys are platform decision 0009 (`docs/limits.md` §3). Unset
`max_sessions`, `reserve_memory` and `[session]` values come from the
machine's memory: under 6 GiB 2 sessions and 1 GiB reserved, under 12 GiB 3
and 1.5 GiB, else 5 and 2 GiB. Cloud-init writes `max_sessions`,
`reserve_memory`, `idle_minutes`, `retain_days` and `[budget] wallClockMs =
3600000`, `toolTimeoutMs = 600000`, `maxUsd = 10` on an instance; writing
them by hand does the same. A wrong value fails naming the key and an
example (`node.reserve_memory = "lots"`: write a size like "1.5g"). Today
`network = "none"` is refused by a node (it reaches `serve` through a
published port) and `trusted` / a host list are recorded but not enforced
(`orrery-runner` README, "Network"). **Status:** the keys parse and validate
and `orrery-runner` derives the limits from them; the node's admission,
`retain_days` sweep and stall timer still have to read them (decision 0009,
phase 2) — until then a container session runs `Limits::default()` (the
Medium row).

A client attached to such a session sees `orrery.session.setup` events while
the container starts and installs (`resolving` → `started` → `install` lines →
`setup` → `ready`), then the session as usual. A setup that fails seeds the
first turn with a brief to fix it and write `.orrery/environment.toml`.

**Manual checks run on 2026-10-13** (Windows 11, Docker Desktop 29, fixture
provider only):

| Check | How | Result |
|---|---|---|
| Relay on localhost, node joins (device code against a mock cloud), `orrery attach box/<session>` in two real terminals | `.claude/skills/manual-testing/scripts/relay.py` (pywinpty + pyte, two ConPTYs, the real `orrery-relay`) | pass: both draw the banner; a turn typed in A is drawn in A and B |
| Kill the node → offline → back | same script: the node killed by its own handle, then started again | pass: `orrery machines` says `offline`, then `online`; a third terminal attaches through the relay and runs a turn. The two attached terminals end with the session summary when the node goes; they do not wait and re-attach (open question in 0046) |
| `git.commit` asks in the TUI | `.claude/skills/manual-testing/scripts/git_consent.py` | pass: the bar shows the exact command and `tool(git.commit)`; `y` commits, `n` leaves the repository as it was |
| `orrery attach http://127.0.0.1:<port>` on a node holding no session (its first ended with `sessions.end`) | `.claude/skills/manual-testing/scripts/attach_picker.py <orrery.exe> 80` and `40` (pywinpty + pyte, three ConPTYs, the real node) | pass at 80 and 40 columns: `-p` and `--json` refuse with exit 2, `?session=new` first; A shows the picker (the refusal line, `new  start one`, `attach to [new] (q leaves):`), Enter starts a session and the TUI replaces the prompt with one clear, no picker line left; a fixture turn draws; B on the same URL joins that session directly (the node now holds one, so no picker) and its turn draws in A; `q` at the picker leaves with 0. At 40 columns the refusal line wraps mid-word, as any plain line does |
| A container session end to end | `ORRERY_RUNNER_DOCKER=1 ORRERY_NODE_LINUX_BIN=<linux orrery> cargo test -p orrery-cli --test node_container` (a Linux build from `docker run rust:1.95-bookworm cargo build --release -p orrery-cli`) | pass: setup fails → self-heal brief → `serve` in the container answers through the node → a change on the host reaches the client → idle → hibernated (container stopped) → a message resumes it and the turn runs → `sessions.end` removes container and clone; nothing left in Docker |

Non-interactive coverage: `cargo test -p orrery-cli --test node_sessions`
(`sessions.new` on a repository, live changes, `sessions.end`, json never
carries changes), `--test cloud` (heartbeat shape, config hint, queued
`start_session`, `join --env-file` starts the node), `--test git_permissions`.

### Starting at login on Windows (`node up --install`)

`node up --install` registers a per-user scheduled task named after the
node's home (`orrery-node-<hash>`, the same name as its pipe), so two homes
on one machine (a test's, a person's) get two tasks and two nodes side by
side. No administrator: the task is created from XML with a logon trigger
for this user only (the old `schtasks /SC ONLOGON` is an any-user trigger and
answered `Access is denied` without elevation). At logon it runs
`cmd.exe /d /s /c "set "HOME=<home>"&& "<this orrery.exe>" --workspace <ws> node up"`
in the workspace: `node up` starts the node detached and ends, so a console
flashes for a second and none stays open; a node that already runs is left
alone. `node down` stops the node and keeps the task, and says so in one
line ("it starts again at login (scheduled task `orrery-node-<hash>`);
`orrery node down --uninstall` stops that too"); `node down --uninstall`
removes it. `node status` shows it: "startup  at login: scheduled task
`orrery-node-<hash>`" or "startup  none". (On Linux and macOS the same lines
name the systemd unit or the launchd agent.)

```powershell
$env:HOME = "$env:TEMP\node-home-a"                   # a sandbox home, never your own ~/.orrery
& $orrery node up --install                           # ... scheduled task `orrery-node-<hash>`
schtasks /query /fo list | Select-String orrery-node  # the task
schtasks /query /tn orrery-node-<hash> /xml           # trigger, user, cmd line, working dir
Stop-Process -Id <node pid>                           # by pid, never by name
schtasks /run /tn orrery-node-<hash>                  # what a logon does
& $orrery node status --json                          # running again, same fingerprint
& $orrery node status                                 # startup  at login: scheduled task ...
& $orrery node down                                   # stopped; the task stays, says --uninstall
& $orrery node down --uninstall                       # task removed
```

Run 2026-10-13 on Windows 11 (non-admin, the debug build): two sandbox homes
→ two tasks and two nodes; `up --install` twice → one node, the task
re-registered in place; the node killed by pid, then `schtasks /run` → back
with a new pid and the same fingerprint, the task `Ready` with result 0 and
the node outliving it; `schtasks /run` with the node running → the same pid;
`down --uninstall` on both → no task, no process. The same run is the
ignored test `cargo test -p orrery-cli --test node windows_logon_task -- --ignored`;
the task's XML and command line are unit-tested
(`the_windows_task_is_per_home_and_runs_node_up_with_that_home`). A real
logoff/boot was not run.

`node up` with its output captured (`out=$(orrery node up)`, `.output()`,
the install script, `stack.py`) returns as soon as the node listens. On
Windows a child gets every inheritable handle its parent holds, so a node
spawned straight from such an `up` held the caller's pipe until it stopped.
Now an `up` whose stdout or stderr is not a terminal starts a hidden copy of
itself through PowerShell's `Start-Process` (`ShellExecute`: no handles
passed, about half a second), and that copy starts the node with
`node.log` as its output. From a terminal nothing changes. Test:
`cargo test -p orrery-cli --test node node_up_returns_when_its_output_is_captured`
(about 2 s; before the fix it waited for the node).

## Child processes

Everything `orrery` starts — a tool's shell, an MCP server, a language
server, the `--ui` client — is its child in one Windows job that ends
with it: killed, crashed or closed, nothing is left running on its own,
and the task manager shows them under `orrery`. A cancelled tool call
still ends only its own tree.

## If something goes wrong

| Symptom | Cause |
|---|---|
| `` `ollama` is not a provider `` | Built without `--features openai-compat`, or a `cargo test` rebuilt over it. The message lists what the build *does* have. |
| `no model named`, from `run -p` | Nothing is set up. `orrery providers add <kind> …`, or bare `orrery` and `/providers`, or pass `--provider ollama:<model>`. |
| `no_such_model: model 'fixture' not found` | A provider is named with no model. `/model` picks one, or add `model =` to its `[providers.<id>]` table. |
| `/model` says `could not ask: not reachable` | That provider's server is not running. Its configured model is still listed. |
| `connection` / refused, on a local model | Ollama is not running, or is not on `11434`. `curl http://localhost:11434/api/tags`. |
| `is not trusted, so its own configuration is not in force` | `orrery trust grant <path>` — or put the setting in `~/.orrery/config.toml`. |
| `no key for <x>` | `/providers <x>` → change key, or `orrery providers add <kind> --api-key <KEY\|$VAR>`, or set the variable it names. Never needed for `ollama`. |
| `$VAR (not set)` in `providers status` | The table names a variable this shell does not have. Set it, or write the key itself (user layer only). |
| `branch … is busy: one turn at a time per branch` | Two prompts submitted at once down a pipe. Wait for `RUN_FINISHED`. |
| `unrecognized subcommand` | Stale binary — rebuild. `orrery auth` is gone: it is `orrery providers` now. |
| It hangs on a prompt | `--json` refuses to prompt on purpose; run without it to answer interactively. |
| `degraded` beside a provider in `ext list` | Expected. Each provider asks for `net` (and a hosted one for `creds`) and the default rules grant neither; a local model works regardless. |

`orrery telemetry` reads Ollama's token counts back (`prompt_eval_count`,
`eval_count`) and prices them at `$0` (decision 0019).
