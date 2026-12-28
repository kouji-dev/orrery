---
title: Providers and models
section: Use
order: 2
---

# Providers and models

A **provider** is where the model runs: a hosted API (Anthropic, OpenAI, Gemini), a local server (Ollama, vLLM) or any OpenAI-compatible endpoint. Each provider is an extension. A fresh install has only `openai-compat`; Orrery's other providers install when you set one up. The list shows the ones installed:

```bash
orrery providers
```

```text
PROVIDER       KIND           KEY          SET UP  MODELS  WHAT IT IS
gemini         gemini         missing                      Google Gemini
ollama         ollama         none needed  in use  1       Ollama, on its own machine
openai-compat  openai-compat  none needed                  Any OpenAI-compatible endpoint
```

`KEY` says where the key comes from (`in config.toml`, `$VAR`, `from GEMINI_API_KEY`, `signed in`, `missing`, `none needed`), never the key itself.

## Set one up

![List the providers and their keys](../media/providers-cli.mp4)

Three routes, one result. Whichever you take, what is saved is keys in `~/.orrery/config.toml`.

**In the TUI:** type `/providers`, pick one, answer its steps. Orrery's own providers that are not installed are listed as `ollama · not installed`: picking one asks once, installs it, attaches it to the session (no restart) and goes on to its steps. `/providers ollama` does the same.

![Set up a provider in the TUI](../media/providers-tui.mp4)

**From a script:**

```bash
orrery providers add gemini --api-key '$GEMINI_API_KEY' --model gemini-2.5-flash --use
orrery providers add openai-compat --name groq --base-url https://api.groq.com/openai/v1 --api-key '$GROQ_API_KEY' --model llama-3.3-70b
orrery providers add ollama --set contextLength=16384
echo "$KEY" | orrery providers add anthropic --api-key-stdin --model claude-sonnet-4-5
```

| Flag | Meaning |
|---|---|
| `--name <name>` | A name for a second setup of the same kind. Defaults to the kind. |
| `--base-url <url>` | The endpoint, when not the provider's own. |
| `--api-key <KEY\|$VAR>` | The key, or `$VAR` to keep only the variable's name in the file. |
| `--api-key-stdin` | Read the key from stdin, so it never shows in a process list. |
| `--model <model>` | The model to use with it. |
| `--use` | Also make it the one in use. |
| `--set key=value` | A setting the provider declares. Repeatable. |
| `--no-verify` | Save without asking the provider first. |

`<kind>` may be one of Orrery's own providers that is not installed yet (`ollama`, `gemini`, `anthropic`, …): `providers add` installs it first, the way `orrery install <kind>` does, prints `installing <kind> · one of Orrery's own providers, not installed yet` on stderr, then carries on. A kind that is neither installed nor Orrery's own fails with exit 2 and lists every kind you can add, installed or not.

### Limits

- **Needs the network the first time.** The provider comes from Orrery's releases at this Orrery's version, and the list of Orrery's own providers from the extension list (cached after the first read).
- **Offline, or the download fails:** nothing is installed and nothing is saved. It exits 6 with the reason and the two commands to retry: `orrery install <kind>`, then `orrery providers add <kind> …`. Offline with no cached list, the kind is not recognised as Orrery's own and the error lists only what is installed.
- **Consent.** At a terminal it shows what the provider asks for and waits for `y`; anything else declines and exits 4. With no terminal, or with `--json`, it never asks: one of Orrery's own is installed with what it declares granted, as the first run's defaults are. `claude-code` is not on the list, so it is never installed this way: `orrery install claude-code` first.
- **Into your user layer only** (`~/.orrery/extensions`). `orrery install <kind> --to workspace` puts it in a workspace.
- **In the TUI**, the list is read when `/providers` opens: on a fresh install with no cached copy that is one request, up to 20 seconds when the network hangs. Esc during the install's question cancels it; the download itself cannot be stopped.
- A provider you removed (turned off) is listed as `not installed` again; adding or picking it turns it back on, with no download.

**By hand:**

```toml
[providers]
default = "groq"                   # the setup in use

[providers.gemini]
apiKey = "$GEMINI_API_KEY"         # a variable's name; the file never holds the key
model = "gemini-2.5-flash"

[providers.groq]
kind = "openai-compat"             # a second setup of a provider
baseUrl = "https://api.groq.com/openai/v1"
apiKey = "$GROQ_API_KEY"
model = "llama-3.3-70b"

[providers.ollama]
model = "qwen3:4b"
models = ["qwen3:8b"]              # extra models /model offers
```

A `[providers.<name>]` table is one **setup**. Its `kind` defaults to the table name. A literal key (`apiKey = "sk-..."`) is accepted only in the user layer, never in a workspace file.

## Where a key comes from

First match wins:

1. the table's `apiKey`;
2. a sign-in stored in `~/.orrery/credentials` (OAuth);
3. the variables the provider declares, such as `GEMINI_API_KEY` (only for the provider's own table, not a named setup).

A variable is not read for a provider you are signed in to: `ANTHROPIC_API_KEY` left in your shell does not take over from `/providers anthropic`. Set `apiKey = "$ANTHROPIC_API_KEY"` in the table, or `auth = "api-key"`, to use the key anyway.

```bash
orrery providers status          # exits 0 when every setup is ready, 5 when one needs a key
orrery providers remove groq     # the table, and any stored sign-in
```

## Pick a model

![Pick a model in the TUI](../media/model-switch.mp4)

```bash
orrery models                            # every model across your setups, in one list
orrery models add ollama qwen3:8b --use  # add a model id, save it, use it
```

In the TUI, `/model` shows the same list. Pick one and the same conversation carries on with it.

For one run only, without saving: `--provider <id>:<model>[@<url>]`.

```bash
orrery --provider ollama:qwen3:4b run -p "hello"
orrery --provider openai-compat:my-model@http://localhost:8080/v1 run -p "hello"
```

`--provider ?` lists the ids this build has.

**Precedence.** Provider: `--provider`, then `[providers] default`. Model: the `--provider` spec, then a top-level `model =`, then the setup's own `model`.

**Limits:** one answer holds at most the model's own output limit when its provider lists one (Anthropic, Gemini), else 16,384 tokens; `maxOutputTokens` asks for less ([config keys](../reference/config-keys.md#top-level)).

## How hard it thinks

One key on any provider:

```toml
[providers.anthropic]
reasoning = "medium"   # off | low | medium | high
```

Each provider maps it to its own parameter. Providers without one (`openai-compat`, `vllm`) accept the key and ignore it.

## Gateways and compatible endpoints

Anthropic's provider can sit behind a gateway or a compatible endpoint. Four tables say what to send and what it accepts (`headers` and `query` work on any provider in its own process; `compat` and `options` are Anthropic's):

```toml
[providers.work]
kind = "anthropic"
baseUrl = "https://gateway.example.com/anthropic"
apiKey = "$GATEWAY_KEY"
auth = "bearer"                        # bearer (Authorization) | apiKey (x-api-key, the default)
headers = { "x-team" = "infra", "Ocp-Apim-Subscription-Key" = "$APIM_KEY" }
query = { "api-version" = "2025-01-01" }

[providers.work.compat]                # what the endpoint accepts; left out = Anthropic's behaviour
"cache_control" = true
"cache_control.ttl" = true
"thinking.type" = "adaptive"           # adaptive | enabled | disabled
"output_config.effort" = true
"anthropic-beta" = ["interleaved-thinking-2025-05-14"]

[providers.work.options]               # your choices, under Anthropic's names
"output_config.effort" = "high"        # low | medium | high | xhigh | max
"thinking.display" = "summarized"      # summarized | omitted
"cache_control.ttl" = "1h"             # 5m | 1h
"inference_geo" = "us"
"service_tier" = "auto"                # auto | standard_only
"speed" = "fast"                       # adds the fast-mode beta itself
```

- `headers` and `query` go on every request, the model list too. A value is a literal or `"$VAR"`, the variable's value.
- `auth` picks how the key goes out: `"apiKey"` as `x-api-key` (the default), `"bearer"` as `Authorization: Bearer`, or `"oauth"` for a sign-in.
- `compat` is a promise about the endpoint. A `false` removes that field from every request; a missing key keeps Anthropic's behaviour.
- `options` are your choices. The older names still work: `effort` is `options."output_config.effort"`, `cacheTtl` is `options."cache_control.ttl"`.

### Limits

- **Refused headers:** `x-api-key`, `authorization`, `anthropic-version`, `anthropic-beta`, `accept` and `content-type` are set by the provider. Setting one fails at start, naming the key and what to use instead (`apiKey`, `auth`, or `compat.anthropic-beta`).
- **`"$VAR"` is read when the provider starts.** An unset variable (or one that is blank) fails at start, naming the key. To change a value, restart: `/extensions reload` starts only what was installed or updated.
- **No commands.** A value starting with `!` is refused; write the value, or `"$VAR"` for a variable.
- **Refused options come from the endpoint.** An endpoint that rejects `cache_control`, a `1h` lifetime, `output_config` or a beta answers with an error. Set the matching `compat` key to `false` and the field stops being sent.
- **Literal values belong in your user config.** A literal `apiKey`, `headers` or `query` value is accepted only in the user layer. In a workspace file it is refused, and `config explain` masks these values.
- **Your key waits for your answer.** The first request to a `baseUrl` on another host asks whether your key may go there. Without an answer it is refused and nothing is sent: see [Endpoints a key may go to](../work-safely/trust.md#endpoints-a-key-may-go-to).
- **Only the key asks.** A `"$VAR"` in `headers` or `query` goes to that endpoint with no question when the setup has no key, so check the `baseUrl` of a setup you did not write.
- **On the endpoint only.** `headers` and `query` go only to the configured `baseUrl`, and never to another URL the provider calls. A setup with no `baseUrl` sends them nowhere.
- **Redirects stay on the endpoint.** A redirect to the same scheme, host and port is followed; one to anywhere else comes back as the redirect, and your key does not go with it.
- **Commands never see these variables.** A variable named as `"$VAR"` anywhere in config is removed from the environment of every command the agent runs, so `env` in `bash` cannot print it. A tool that needs one (`gh` with `GITHUB_TOKEN`) must get it another way.
- **Errors leave the query out.** A failed request names the URL without its query, so a `"$VAR"` in `query` is not shown.
- **The fine-grained tool-streaming beta is no longer sent.** Tools stream their input without it, as `eager_input_streaming` on each tool. An endpoint that needs that beta has to accept tools without it.
- **Thinking shapes only what you asked for.** `compat."thinking.type"` never turns thinking on; with no `reasoning` or `effort`, nothing is sent.
- `options.inference_geo` takes any value and is sent as written; `options.speed` takes only `fast`.

## Your Claude Code login (experimental)

With Claude Code installed and logged in, the `claude-code` provider runs Orrery's own agent on that login. `claude` only makes the model calls, on your plan's limits. Orrery runs the agent, its tools and your approvals. It is opt-in, a second route beside `anthropic`, and never offered as a default.

```bash
claude auth login                 # Claude Code's own login; Orrery never sees or stores it
orrery install claude-code        # or pick it in /extensions; asks that it may start the claude program; --yes where no one can answer
orrery providers add claude-code --model sonnet --use
```

**By hand**, the same:

```toml
[providers]
default = "claude-code"

[providers.claude-code]
model = "sonnet"                  # an alias Claude Code offers: /model lists them
# command = "/opt/bin/claude"     # when it is not on the search path
# allowUsageCredits = true        # default false: see below
```

**Usage credits.** A response marked as drawing on usage credits fails the turn and says so, before any further model call. `orrery config set providers.claude-code.allowUsageCredits true` allows it. That one response is already charged: the signal comes with it. Once seen, every later request in that session is refused the same way, whether or not it reuses the same `claude` process.

**When it stops working**, the message says what to do:

| You see | Do |
|---|---|
| `not logged in · run claude auth login` | Run `claude auth login` in any terminal, then send your message again. `claude auth logout` is how you log out. |
| `Claude Code not found · /providers` | Install it from <https://code.claude.com/docs>, or set `command`. |
| `Claude Code 2.1.318 sent … which this build cannot read` (a frame it needs; one it has no use for is ignored) | A `claude` update changed its wire. Update Orrery, or use another provider. |

### Limits

- **Not supported by Anthropic.** Anthropic's legal page does not address wrapping `claude -p`. A `claude` update can break this route, and Anthropic can change how this use is billed or whether it is allowed. Nothing has been verified on a real subscription yet: every check so far ran against a local mock.
- **Narrow terminals.** At 40 columns an error line is cut before its fix, as for every provider. Run `orrery run -p` or widen the terminal to read it.
- **No fallback.** The wire is what Anthropic's own SDK speaks, not a documented contract. A change fails the turn, naming the version found.
- **Installed by name only.** It is on no list: not `/extensions`, `orrery ext browse` or Orrery Desktop's Add-ons. It installs at this Orrery's version.
- **A longer wait for models.** Listing them starts `claude` three times, so this provider gets 30 seconds where a server gets 4. A `claude` that hangs holds `/model` open that long.
- **Sign-in keys.** `/providers claude-code` shows `claude auth login` and rechecks every 5 seconds: each check starts `claude` two or three times, for about a second each. Enter checks at once and Esc stops. The screen has no copy key yet: select the command with your terminal.
- **`orrery providers add claude-code`** refuses with the command as its fix when not logged in, and writes the table when logged in. `--no-verify` writes it unchecked.
- **What Orrery cannot remove:** a one-line `claude` agent preface, the billing header line and an environment note with the working directory, platform, OS version and date. A few hundred tokens on every call.
- **A replay loses thinking and the cache.** A tool call stays open while Orrery works, so a tool loop keeps both. Anything else replays the history into a fresh process: a crash, an edit, compaction, a change of model, prompt, tools or output limit, or a process closed while idle. The model then does not see its earlier thinking, and that call is uncached.
- **Memory:** about 210 MB for each live process, measured on Windows. At most three stay open; idle ones close after five minutes.
- **Startup:** about 3 s to the first request of a fresh process. Opening `/model` starts one too, and makes no model call.
- **Long waits.** Orrery parks an extension after 10 idle minutes, which ends its processes, so a long approval or tool run costs a replay.
- **The prompt is written to a temp folder** (`orrery-claude-code-*`) for `claude` to read. Quitting while a process is still open leaves it there; the next start removes folders older than a day.
- **Only the login comes across.** Your Claude Code settings, hooks, MCP servers and skills do not apply. `CLAUDE_CONFIG_DIR`, proxy and custom-certificate variables do not reach the extension, so those setups fail.
- **`ANTHROPIC_API_KEY` in your shell is not a login.** It is removed from both the status check and the live process, so with no login of Claude Code's own the route says not logged in.
- **Not contained by the broker.** The live process is a child of the extension, outside per-call broker checks. The extension holds no credential, but `claude` has the network. Denying `spawn` to `ext:claude-code` stops the route.
- **Ignored here:** `temperature` and stop sequences. A tool result reaches the model as text; an image in one does not arrive as an image.
- **No price or exact window.** `/model` shows `sub` and spend counts as zero, and the windows come from a small sheet (`sonnet`, `opus` and `haiku` at 200K; another alias has none until `[windows]` names it).
- **Windows first.** Tested on Windows with `claude` 2.1.318. macOS and Linux, including a keychain login, are untested.

## What each model does for the context

A long session costs less on a provider that can change the context without resending it ([what each provider does](../extend/context-and-memory.md#what-each-provider-does)):

| Models | `system` messages and one-turn reminders | Load a found tool by reference, clear old results on the server |
|---|---|---|
| `claude-opus-5*`, `claude-opus-4-8`, `claude-fable-5*`, `claude-mythos-5*`, `claude-sonnet-5-5` | Yes | Yes |
| `claude-sonnet-5`, `claude-haiku-5*`, `claude-sonnet-4-6`, other `claude-opus-4*` | No | Yes |
| Any other, and any setup with its own `baseUrl` | No | No |

Where a model does not, Orrery falls back to text in a message and to editing the request, which costs one cache miss each time.

### Limits

- The Anthropic beta headers these need go through `[providers.<name>.compat] "anthropic-beta"` like any other: a list that leaves one out turns off that part of the request and not the kernel's expectation, so leave it unset unless a gateway requires it.

## Rate limits

A 429 or quota error is retried with back-off, 3 attempts by default (`[retry] maxAttempts`). Then the run stops and says when to try again.
