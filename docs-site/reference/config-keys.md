---
title: Config keys
section: Reference
order: 2
---

# Config keys

Every setting is a key in a `config.toml` ([layers](../use/config.md)). Set one by hand or with `orrery config set <dotted.key> <value>`; `orrery config explain <dotted.key>` says where its value came from. A name nothing reads, or a value of the wrong type, is said when Orrery starts, and `config set` refuses it; a limit that cannot be read stops the start ([mistakes](../use/config.md#mistakes-fail-loudly)).

Secrets are written `"$VAR"` (the file holds only the variable's name) or, in the user layer only, as the literal value.

## Top level

| Key | Meaning |
|---|---|
| `model` | The model a turn runs, over the setup's own `model`. |
| `systemPrompt` | The base text of the system prompt, in place of Orrery's. Instructions and skills still follow it. Also under `[profile.<name>]`. Read at the start and at each compaction. |
| `systemPromptAppend` | Text added after the base. Also under `[profile.<name>]`. |
| `consent` | `once`, `always` or `never`. See [consent](../use/permissions.md#consent). An editor's Mode picker writes it ([Orrery in Zed and JetBrains](../use/editors.md#the-mode-picker-asking-or-not)). |
| `driver` · `router` | A loop driver and a delegation router an extension registered, by name. A name nothing registered fails at start. |
| `context` | The context builder an extension registered, by name, in place of the harness's assembly ([Context, compaction and memory](../extend/context-and-memory.md)). |
| `compactor` | The compactor an extension registered, by name. Unset, compaction uses the `summariser` role. |
| `compaction.at` | The share of the window at which it compacts, from 0 to 1. Default `0.95`. A notice appears five points before. |
| `instructions.files` | Which file counts in a folder, first found wins. Default `["AGENTS.md", "CLAUDE.md"]`; an empty list reads none ([Project instructions](../use/instructions.md)). |
| `instructions.share` | Their part of the window, from 0 to 1. Default `0.10`. Past it the farthest are cut. |
| `skills.indexShare` | The skill index's part of the window, from 0 to 1. Default `0.01`. Past it, descriptions go first ([Skills](../extend/skills.md)). |
| `memory` | The memory an extension registered, by name. Unset, no memory tools are offered. |
| `maxOutputTokens` | The most tokens one model pass may write. Unset: the model's own limit when its provider's listing gives one, else `16384`. A larger value is capped by the model's limit and the provider's. Also under `[profile.<name>]`. |
| `contextReserveTokens` | Tokens kept free for the answer. Unset: the model's output limit (see `maxOutputTokens`), capped at a quarter of the model's window. A value you write replaces that default, and is capped at a quarter of the window too. |

**Limits of `maxOutputTokens`:**

- An answer cut at the limit ends the run with exit 6, "the answer was cut off at the model's output limit": raise the key, or ask for less at once.
- A model's own limit is known only from its provider's listing: Anthropic's `max_tokens` and Gemini's `outputTokenLimit`. OpenAI, OpenAI-compatible servers, Ollama and vLLM list none, so `16384` applies, capped by what the provider declares (Ollama at most 4096).
- A model whose limit is below `16384` and is not listed (an older model on an OpenAI-compatible server) refuses the request: set the key to its limit.
- A larger limit costs nothing until it is used, but a long answer is billed at the output rate.

## `[tools]`

| Key | Meaning |
|---|---|
| `tools.selector` | The selector an extension registered, which decides which tools are declared in the prompt and which only searchable ([Which tools the model sees](../extend/tool-offer.md)). Unset, every visible tool is declared. |

| Key | Meaning |
|---|---|
| `tools.deferAt` | Past this share of the window, a group is found by search. Default `0.10`. |
| `tools.outputShare` | One tool result's cap, as a share of the window. Default `0.10`. |
| `tools.outputMaxTokens` | One tool result's cap, in tokens; the smaller of the two applies. Default `20000`. What is left out can be read in parts ([Tool output](../extend/context-and-memory.md#tool-output)). |
| `tools.repeatLimit` | End a run once the same calls gave the same results this many times in a row. Default `5`, at least `2`; `0` turns it off ([how](../automate/run.md#an-agent-that-goes-in-circles)). |
| `tools.clearAt` | Past this share of the window, old results are cleared. Default `0.70`; `1` turns it off ([Tool output](../extend/context-and-memory.md#tool-output)). |

A share outside 0 to 1 fails at load, naming the file and the line.

## `[roles]` and `[agents.<name>]`

| Key | Meaning |
|---|---|
| `roles.summariser` | The agent that summarises history when a session compacts, by its `[agents]` name. |
| `agents.<name>.prompt` | The agent's system prompt. For `summariser` and `compactor` it replaces the base prompt. |
| `agents.<name>.model` | The model the agent runs on. |
| `agents.<name>.tools` | The tools it may see. |

```toml
[agents.summariser]
prompt = "Summarise the conversation so the work can continue."
model = "claude-haiku-5-5"

[roles]
summariser = "summariser"
```

## `[keys]`

| Key | Meaning |
|---|---|
| `keys.<name>` | Overrides a key an extension declares with `[[provides.keys]]` ([Input, timers and questions](../extend/run-and-person.md#keys)). Esc, Ctrl+C, Ctrl+D, Enter and Tab are reserved. |

## `[providers]`

| Key | Meaning |
|---|---|
| `providers.default` | The setup in use. |
| `providers.<name>.kind` | The provider kind. Defaults to `<name>`. |
| `providers.<name>.baseUrl` | The endpoint, when not the provider's own. |
| `providers.<name>.apiKey` | The key, or `"$VAR"`. |
| `providers.<name>.model` | The model to use with it. |
| `providers.<name>.models` | Extra model ids `/model` offers. |
| `providers.<name>.reasoning` | `off`, `low`, `medium` or `high`. `--reasoning <level>` overrides it for one run. |
| `providers.<name>.oauthClientId` | The OAuth client id, for a provider with a sign-in. |
| `providers.<name>.headers.<name>` | A header sent on every request, a literal or `"$VAR"`. Not `x-api-key`, `authorization`, `anthropic-version`, `anthropic-beta`, `accept` or `content-type`. |
| `providers.<name>.query.<name>` | A query pair appended to every request, a literal or `"$VAR"`. |
| `providers.<name>.compat."cache_control"` | Anthropic: `false` when the endpoint refuses `cache_control`. Default `true`. |
| `providers.<name>.compat."cache_control.ttl"` | Anthropic: `false` when the endpoint refuses a `1h` lifetime. Default `true`. |
| `providers.<name>.compat."thinking.type"` | Anthropic: `adaptive`, `enabled` (a budget) or `disabled`. Default: as asked. |
| `providers.<name>.compat."output_config.effort"` | Anthropic: `false` when the endpoint refuses `output_config`. Default `true`. |
| `providers.<name>.compat.anthropic-beta` | Anthropic: the betas the endpoint accepts, comma-separated. `""` for none. Default: all. |
| `providers.<name>.options."output_config.effort"` | Anthropic: `low`, `medium`, `high`, `xhigh` or `max`. Replaces `effort`. |
| `providers.<name>.options."thinking.display"` | Anthropic: `summarized` or `omitted`. |
| `providers.<name>.options."cache_control.ttl"` | Anthropic: `5m` or `1h`. Replaces `cacheTtl`. |
| `providers.<name>.options.service_tier` | Anthropic: `auto` or `standard_only`. |
| `providers.<name>.options.speed` | Anthropic: `fast`, which adds the fast-mode beta. |
| `providers.<name>.options.inference_geo` | Anthropic: sent as written. |
| `providers.claude-code.command` | The `claude` program, a path or a name on the search path. Default `claude`. |
| `providers.claude-code.allowUsageCredits` | `true` lets a response draw on usage credits. Default `false`: the turn stops and says so. |
| `providers.<name>.<setting>` | Any setting the provider declares, such as Ollama's `contextLength`. |

## `[profile.<name>]` and `[profiles]`

| Key | Meaning |
|---|---|
| `profiles.default` | The profile a session runs without `--profile`. |
| `profile.<name>.model` | Its model. |
| `profile.<name>.extensions` | Its extensions, MCP servers included as `mcp.<name>`. |
| `profile.<name>.skills` | Its skills. |
| `profile.<name>.consent` | Its consent mode. |
| `profile.<name>.env` | Environment variables, as references. |
| `profile.<name>.permissions` | Shorthands: `read`, `write`, `net`, `spawn`, `creds` = `true` / `false`. |
| `profile.<name>.budget` | A `[budget]` table for this profile. |

## `[permissions]`

| Key | Meaning |
|---|---|
| `permissions.deny` · `ask` · `allow` | Lists of rules, such as `"write(./docs/**)"`. |
| `permissions.shell` | `allow`, `ask` or `deny` for `tool(builtin.bash)`; `allow` also allows its commands. `listed`: only the commands your `spawn(…)` rules name, the others refused and not asked ([how](../use/permissions.md#shell-commands)). |
| `permissions.network` | The same, for `net(domain: *)`. |
| `permissions.commit` · `push` · `pr` | The same, for `tool(git.commit)`, `tool(git.push)`, `tool(git.pr)`. |
| `permissions.deny` · `ask` · `allow` as `"ui(<placement>)"` | Where a surface may go: `ui(pane.right)`, `ui(band)`, or `ui(*)` for all. The placements are `inline`, `footer`, `band`, `pane.left`, `pane.right`, `hidden`; any other name fails at start. With no rule, a placement is allowed. Also written under `[permissions."ext:<id>"]`. |

## `[budget]`

Limits for one run of the main agent. Unset means no limit, except `maxTurns` under `orrery run -p`.

| Key | Meaning |
|---|---|
| `budget.maxTurns` | Model passes. Unset: no limit in an interactive session, `200` under `orrery run -p`, where nobody is there to press Esc on a loop. `0` written in a layer is no limit there too. `--max-turns <n>` beats both. |
| `budget.maxUsd` | Dollars. `maxMicroUsd` is the exact form. |
| `budget.maxTokens` | Tokens. |
| `budget.wallClockMs` | Wall clock. Stops a model pass that is still streaming too. |
| `budget.toolTimeoutMs` | One tool call's wall clock. 300000 (5 minutes) by default. |

**Limits:** each is a number from 0, whole except `maxUsd`. Anything else, such as `maxUsd = "3"`, stops the start with its line, here, under a profile and in `[agents.<name>.budget]`.

## `[limits]`

Bounds on what extensions may do. Each has a default; a managed layer can only lower one. A value that is not a positive whole number fails at start and names its file and line.

| Key | Meaning |
|---|---|
| `limits.extensionRuns` | Runs an extension starts with no person's input in between. 3 by default. |
| `limits.holdMs` | How long an extension's hold may keep a run alive. 600000 (10 minutes) by default. |
| `limits.interceptorsPerPhase` | Interceptors from processes on one phase. 8 by default. |
| `limits.interceptorMs.<phase>` | One interceptor's answer, in milliseconds. `tool.before` 1000 · `tool.after` 2000 · `context.build` 2000 · `context.top` 2000 · `memory.recall` 2000 · `provider.before` 1000. |
| `limits.phaseMs.<phase>` | All of a phase's interceptors together, in milliseconds. Three times `interceptorMs.<phase>` by default. |
| `limits.inFlight` | Requests one extension has in flight. 16 by default. |
| `limits.modelCalls` | Model calls one extension makes in a turn. 8 by default. |
| `limits.componentBytes` | Serialized size of one A2UI surface's components, in bytes. 65536 (64 KiB) by default. |
| `limits.dataBytes` | Serialized size of one surface's data model, in bytes. 262144 (256 KiB) by default. |
| `limits.dataUpdatesPerSec` | Data updates one surface may apply per second. Extra updates are coalesced, not dropped. 10 by default. |
| `limits.feedBytes` | The most bytes one fetch or read of a mod's feed takes ([Mods](../extend/mods.md#feeds)). 1048576 (1 MiB) by default. A bigger answer is an error and the last rows stay. |
| `limits.feedRows` | The most rows a feed keeps, after its own `limit`. 500 by default. |
| `limits.feedEverySecs` | The least seconds between two fetches of a remote feed. 15 by default, and never under 15; `localhost` takes 3. |
| `limits.rulesPerExtension` | The most rules (`on`) one extension's mods hold together; more are refused at load. 32 by default. |
| `extensions.<id>.maxUsd` | Dollars an extension may spend when no run pays for it. No limit unless set. `maxUsd` is in dollars, as in `[budget]`. |

An unknown key, or an unknown phase, fails at start and lists the valid ones.

**Limits of `componentBytes`, `dataBytes` and `dataUpdatesPerSec`:**

- Components over `componentBytes` are refused when they are created or updated, and the refusal names the size and the key. Nothing is drawn from them.
- A data update that takes a surface over `dataBytes` is refused. The last good surface stays drawn.
- Updates over `dataUpdatesPerSec` are coalesced: the last value wins at the next allowed moment. Nothing is dropped, but a fast-changing value is shown late, not in real time.
- Each of the three is a positive whole number. `0` fails at start, naming the file and line. `0` would mean no structure, no data or no updates ever, which is never what is meant.
- A managed layer can lower each value and cannot raise it. The user's value wins only below the managed one.
- The sizes are of the serialized JSON, so a few bytes of formatting count against the limit.
- There is no upper bound checked here. A very large `dataBytes` is allowed, and every accepted update is written to the session log, so a large value grows the log faster.

## `[retry]`

| Key | Meaning |
|---|---|
| `retry.maxAttempts` | Attempts on a rate limit or quota error. Default 3. |
| `retry.baseMs` · `maxMs` | The first wait between two attempts and the longest one, in milliseconds. Default `250` and `8000`. |
| `retry.jitter` | `false`: waits are not spread at random. Default `true`. |

## `[prices]`

A price for a model nothing prices, or an override, in micro-USD per million tokens:

```toml
[prices."gemini-3-flash-preview"]
inputPerMillion = 500000      # $0.50 / MTok
outputPerMillion = 3000000    # $3.00 / MTok
cachedPerMillion = 50000      # cache hits; otherwise billed as input
```

**Limits:** whole numbers only, in millionths of a dollar: for $0.50 write `500000`, not `0.5`. `inputPerMillion` and `outputPerMillion` are both needed: `orrery config set` writes one at a time, and nothing starts until both are there. Anything else stops the start with its line.

## `[windows]`

How many tokens a model holds: where the harness compacts, and what the footer's context percentage is measured against. An exact id or a `prefix*`, in any layer:

```toml
[windows."claude-haiku-5-5"]
tokens = 200000               # compact at 200K instead of the model's 1M
```

Without one, a model's window is the one the provider runs it at (Ollama's `contextLength`), else what the provider's model list reports (Anthropic's `max_input_tokens`), else what its extension declares, else the provider's one default. A model that comes in two sizes counts at the one Orrery's requests get: Claude Sonnet 4 and 4.5 reach 1M only behind a beta header Orrery does not send, so they count as 200K. A value that is not a positive whole number fails at load, naming the key. `orrery config explain 'windows."<model>".tokens'` says where a window came from.

## Agents and sub-agents

| Key | Meaning |
|---|---|
| `extensions.subagents.max_children` | Sub-agents one spawn may start. Default 4. |
| `extensions.subagents.max_depth` | How deep they nest. Default 2. |
| `extensions.subagents.maxTurns` · `maxUsd` | A sub-agent's caps when nothing closer says. Default 16 turns, no cost cap. |
| `extensions.agents.dirs` | More folders of agent files, beyond `~/.orrery/agents` and `.orrery/agents`. |
| `tree.maxDepth` · `maxChildren` · `maxConcurrent` · `maxAgents` | Core's ceiling on the agent tree. Can only lower the built-in one. |
| `agents.closeGrace` | Seconds an extension's agents get to wind down on Esc. Default 5. |
| `agents.waitTimeout` | Seconds an ask, a `wait_for` or a lock waits at most. |

## `[extensions.<id>]`

Declaring the table loads the extension; its keys are settings that extension reads. For example `[extensions.theme]` with `default = "dark"`. The older top-level list, `extensions = ["theme"]`, still works and says what to write instead.

| Key | Meaning |
|---|---|
| `extensions.<id>.enabled` | `false` turns an installed extension off in every layer: Orrery's agent does not load it, and a running one drops its tools within seconds. Unset or `true`, it is on. `ratatui` cannot be turned off (`orrery remove` refuses it, and so does the desktop's switch). Written by `orrery remove` for one of Orrery's own and by the desktop's Loaded switch ([Turning one off](../use/desktop-extensions.md#turning-one-off)). Must be `true` or `false`. |
| `extensions.<id>.model` | The model an extension's `{ config: "model" }` model call uses ([Models and sessions](../extend/models-and-session.md#which-model)). |
| `extensions.<id>.maxUsd` | Dollars the extension may spend when no run pays. See [Limits](#limits). |
| `extensions.<id>.deferred` | `true` makes its tools always searchable, and `false` always declared. Unset, they are declared until they pass `tools.deferAt`. See [Which tools the model sees](../extend/tool-offer.md). |
| `extensions.<id>.source` · `extensions.<id>.version` | Where an extension was installed from and which version: written by `orrery install`. |
| `extensions.<id>.granted` | What you said yes to at install, one `aspect(target)` each (`["net(api.github.com)", "creds(github)"]`, `aspect(*)` for a whole aspect): a load grants these and no more. Written by `orrery install`; read from the user, organisation and managed layers only. Unset, everything the manifest asks for. See [Grants](../extend/install.md#grants). |
| `extensions.changes.list` | How the desktop's Changes dialog lists the changed files: `"tree"` (folders, the default) or `"flat"` (one row a file, its folder after it). Written by the dialog's Tree / Flat switch and by Settings · Changes · Changes list; written by hand, the dialog shows it the next time it opens. Any other value reads as `"tree"`. |
| `extensions.changes.diff` · `extensions.review.diff` · `extensions.git-graph.diff` | How each view shows a file's diff: `"unified"` (one column, the default) or `"split"` (side by side). Written by the view's Unified / Side by side switch, and remembered per view: Changes, Review and Git graph each keep their own. Written by hand, the view reads it the next time it opens. Any other value reads as `"unified"`. When the write is refused, the pick still holds until the view closes, and a notice says why it was not saved. |
| `extensions.files.autosave` | When the Files File tab saves by itself: `"off"` (the default: only `ctrl+s`), `"focus"` (when the text or its tab loses the focus) or `"delay"` (a second after the last edit). Never a file that is not UTF-8, over 2 MB, an image, or changed on disk since it was read. Read when the File tab starts. Any other value reads as `"off"`. See [Files](../use/desktop-extensions.md#what-each-one-shows). |
| `extensions.<id>.<key>` (a view's own) | A key an extension's view writes itself, from its own screen (as Changes writes `list`): only a key its `orrery.toml` declares under `[settings]` (`list = ["tree", "flat"]`), with one of the values listed there, in your home's config.toml. Anything else is refused with the fix. |
| `extensions.lsp.servers.<ext>` | The language server for files ending `.<ext>` (`[extensions.lsp.servers.go]`): `command` (required: the program, on `PATH` or a full path), `args` (a list), `language` (the server's language id, default `<ext>`). It comes before the built-in ones (`rs` rust-analyzer, `ts` `tsx` `js` `jsx` typescript-language-server, `py` pyright-langserver), so it also replaces one. A row with no `command` is skipped. Read at each call; a server already running keeps its program until the extension stops. See [Editor and language servers](../use/desktop-extensions.md#editor-and-language-servers). |
| `extensions.<id>.resident` | `true` keeps the extension's process running for the whole session; `false` lets it park after a quiet spell. Default: the manifest's `resident` (false unless it says otherwise). Must be `true` or `false`. |

**Limits of `resident`:**

- A resident extension keeps one process for the session. It costs memory even when idle (about 1 to 16 MB, by language).
- A parked extension's surfaces stop updating without saying so. Resident keeps them current.
- An extension that holds a subscription or a watch is never parked, resident or not.

## `[mcp_servers.<name>]`

| Key | Meaning |
|---|---|
| `mcp_servers.<name>.command` | The program to start over stdio. Set this or `url`, not both. |
| `mcp_servers.<name>.args` | Its arguments. |
| `mcp_servers.<name>.url` | A remote server, over streamable HTTP (or SSE, detected). Set this or `command`, not both. |
| `mcp_servers.<name>.headers` | Headers sent on every request to `url`. A `"$VAR"` value is read from the profile's `env`, then the process. Sent only to the `url` they were written for; `Host` is refused, and a workspace cannot set some of them for your server: see [MCP servers](../extend/mcp.md). |
| `mcp_servers.<name>.oauth` | `true` signs in with OAuth (`url` only). Tokens are kept outside the file, one per `url`; sign in with `orrery mcp login <name>`. |
| `mcp_servers.<name>.deferred` | `true` makes its tools always searchable, and `false` always declared. Unset, they are declared until they pass `tools.deferAt`. |

## `[mcp]`

| Key | Meaning |
|---|---|
| `mcp.connector` | The extension that connects MCP servers instead of the in-process default. |

## `[skills]`

| Key | Meaning |
|---|---|
| `skills.install` | For which agent CLIs Orrery's own skill and its marked block are installed ([What agents can do in the app](../automate/agents-in-the-app.md#install-the-skill)): `"all"` (every agent found, also one found later), `"off"` (none), or a list of ids such as `["claude", "codex"]` (`claude`, `codex`, `copilot`, `pi`, `gemini`). Unset: nobody was asked yet. `orrery skills install` and uninstall write it, and so does the desktop app's first-start dialog and Settings › Skill. A wrong value fails with the three shapes. Default: unset. |

Limits: a desktop start installs, for the agents the key names, any skill that is not there yet, so an agent installed later is picked up at the next start only when the key is `"all"`; a start of `orrery` in a terminal installs nothing. The agents' own folders are in your real home, whatever `ORRERY_HOME` says.

## `[skills.<name>]`

| Key | Meaning |
|---|---|
| `skills.<name>.scope` | Which agents may load it. Empty means all. |
| `skills.<name>.grant` | Parsed and shown. Nothing runs through it: scripts run through `builtin.bash`. |

## `[trust]`

| Key | Meaning |
|---|---|
| `trust.auto` | `true` trusts every workspace. Read from the managed, organisation and user layers only. |
| `trust.mode` | `always` trusts every workspace; a managed `never` trusts none. |

## `[registry]`

Usually in the managed layer.

| Key | Meaning |
|---|---|
| `registry.index` | The index bare names resolve against: a path or an `https://` URL. Ending in `.json`, a list like Orrery's (unsigned, names a source); otherwise a signed `index.toml`. Default: Orrery's list, `https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json`. |
| `registry.key` | The public key a signed index is signed with, as hex. Required for a signed index; not used for a list. |
| `registry.extensionSources` | Folders Orrery's own extensions come from instead of the release on GitHub, searched in order: each holds `<id>/orrery.toml` folders (what `cargo xtask dev-extensions --shipped --no-install` stages). The first run, `orrery install <id>`, updates and the list's built-in entries use them; third parties' entries still come from the list. A dev build's scripts set it ([Install and manage](../extend/install.md#local-extensions)). Unset: GitHub. Read from your user, organisation or managed config only; a repository's is ignored. |
| `registry.autoUpdate` | `true` (default): a start updates Orrery's own extensions from its releases to this Orrery's version, granting nothing new. `false` leaves them as they are. Also `orrery config set registry.autoUpdate false`. A repository's value is ignored. |
| `registry.public` | `false` (managed) forbids Orrery's list. |
| `registry.unpinned` | `allow` (default), `warn` or `refuse` for extensions not in the index. |

## `[ui]`

| Key | Meaning |
|---|---|
| `ui.default` | The client to use, by id. |
| `ui.refuse_grants` | Client grants no client may hold, such as `["consent"]`. |
| `ui.placements."<id>".placement` | Moves the surface with that id to a placement: `inline`, `footer`, `band`, `pane.left`, `pane.right` or `hidden`. Default: where the surface's owner put it. |
| `ui.<element>.show` | `false` hides a Tier 1 element (for example `ui.toast.show = false`); `true` shows it. Default `true`. |
| `ui.motion` | `"full"` (default) or `"reduced"`: no animated mark, spinner, banner intro or blinking; the elapsed count still updates once a second. Wins over `ORRERY_REDUCED_MOTION`. See [Motion and screen readers](../use/tui.md#motion-and-screen-readers). |
| `ui.screenReader` | `true`: the terminal clients draw inline (scrollback, no fullscreen redraw), in mono, with reduced motion, and say each state change as one new line (`thinking`, `done · 4s`). Default `false`. Wins over `ORRERY_SCREEN_READER`. |

**Limits of the chrome keys:**

- A placement moves only a surface that exists. An id nothing has placed does nothing, and says nothing.
- `input`, `consent` and `trust` cannot be shown, hidden or moved from config. The host draws them alone; a key naming one fails at start.
- Only Tier 1 elements take `show`. Any other name fails at start and lists the ones that do.
- Every placed surface is labelled with its owner on screen. Config can move it, but cannot remove that label.

## `[views."<event>"]`

Where the surface an event produces goes. Each event kind has one binding; this table moves it.

| Key | Meaning |
|---|---|
| `views."<event>".placement` | `inline`, `footer`, `band`, `pane.left`, `pane.right` or `hidden`. The event kinds are `run`, `agent`, `message`, `wait`, `lock`, `state`, `session`, `turn`, `tool` and `context`. |

**Limits of `[views]`:**

- Only the placement can be set here. Which surface an event shows, and when, stays in the code that bound it.
- The event name is not checked at load. A misspelt name matches no event, so its binding keeps the default placement.
- A placement written here is still subject to `ui(<placement>)` rules: a deny wins.

## `[attach]`

For [a session of the app](../automate/serve-attach.md#a-session-of-the-app) opened with `orrery attach`. Read from your own `config.toml` only.

| Key | Meaning |
|---|---|
| `attach.leave` | The key that leaves the session running: Ctrl with a letter, `]` or `\`. Default `"ctrl+q"`. Ctrl with C, D, H, I, J, M or Z is refused: programs and terminals use them. |

## `[node]` and `[session]`

For the node and the sessions it runs.

| Key | Meaning |
|---|---|
| `node.sessions` | `"container"` runs each session in its own container, on its own copy of the repo (never hard-linked to yours). A commit or push from the person runs in that container, and waits until it is awake. |
| `node.allowed_origins` | Browser origins the node's HTTP listener accepts. |
| `node.idle_minutes` | Then a container session hibernates. |
| `node.keep_workspace` | Keep a session's clone after `sessions.end`. |
| `node.max_sessions` · `reserve_memory` | Sessions running at once; memory kept for the host. |
| `node.retain_days` | A hibernated session is removed after this long. |
| `node.default` | The node a command reaches when neither `--node` nor `ORRERY_NODE_ID` names one: a node's id, as `orrery node list` shows it. The first node started writes it; `orrery node default <id>` changes it. A wrong value fails with the fix. Default: unset until a node starts. Limit: one node per Orrery home; several on one machine need one `ORRERY_HOME` each. |
| `session.worktree` | `false`: a session on a repository works in it in place. Default `true`. |
| `session.memory` · `cpus` · `pids` · `disk` · `network` · `stall_minutes` | A container session's limits. |

## `config-ade.toml`

[Orrery Desktop](../use/desktop.md)'s own file, beside `config.toml`: `~/.orrery/config-ade.toml` and
`<workspace>/.orrery/config-ade.toml`, layered as `config.toml` is. The app writes its own setup only here, never in
`config.toml`. The **Layout** command writes `[layout]`; writing the keys by hand does the same.

| Key | Meaning |
|---|---|
| `layout.left` · `layout.right` · `layout.below` | The views in that block, in order, each `"<extension>:<surface>"` (`["changes:panel"]`). A view named nowhere goes where its manifest's `place` says. Default: empty. |
| `layout.sidebar-top` · `layout.sidebar-bottom` | The views in the sidebar's sections, over and under the folders, in order, each `"<extension>:<surface>"`. A view whose manifest says `place = "sidebar.top"` or `"sidebar.bottom"` is there until you name it elsewhere. The Layout dialog cannot move a view into the sidebar: edit this. A hand edit takes a restart. Default: empty. |
| `layout.folded` | Sidebar sections shown as their header only, each `"<extension>:<surface>"`. Default: empty. |
| `layout.height."<extension>:<surface>"` | A sidebar section's height over the view's own `height`: `"30%"` of the sidebar (1% to 100%) or `"240px"` (1px to 10000px). A wrong value is dropped with a notice, and the default applies. Default: the view's `height`, else `"25%"`. |
| `layout.lines."<session id>"` | The line you wrote for a session, by its `[[sessions]] id` ([where it shows](../use/desktop.md#a-line-for-a-folder-and-for-a-session)). **Description…** in the session's menu writes it, 120 characters at most; a longer one written by hand is cut at 300, and line breaks and hidden characters are taken out. Read from your file only. A line whose session is gone is removed the next time the app saves one. Default: none. Orrery Desktop 0.30.21 names it and ignores it; a version before it does not start with it. |
| `layout.open.<ending>` | How files with that ending open in the Files pane: `"text"`, or a viewer as `"<extension>:<pane>"`, like `csv = "tables:table"` ([Table and Text](../use/desktop.md#table-and-text)). The ending is in small letters, with no dot. A press on the switch over the file writes it. Default: none, so the one viewer that opens the ending shows it, and with two it is text. A viewer that is not installed counts as none. Taken as soon as you save. Read from your file only. Orrery Desktop 0.30.21 names it and ignores it; a version before it does not start with it. |
| `layout.hidden` | Views hidden in layout mode, each `"<extension>:<surface>"`: drawn nowhere, whatever `place` or a block says, until shown again. Layout mode writes it; a workspace's list replaces yours. Default: empty. |
| `layout.rail` | `"full"` (default) shows each folder as a row; `"icons"` shows a 48-point rail of the folders, each its initial and its strongest state (its name and count in the tooltip). The top bar's Sidebar button writes it. A wrong word fails with the two it takes. |
| `layout.mode` | The mode it opens in. `"ide"` (default) puts the sessions as tabs in the top bar and docks the panes; `"agent"` shows one session, large. The top bar's Agent / IDE switch writes it. A wrong word fails with the two it takes. |
| `layout.motion` | Its own motion (the sidebar's slide, the working mark's turn, the logo's fade). `"system"` (default) follows the computer's reduce-motion setting; `"on"` always moves; `"off"` never does. Settings › Appearance › Motion writes it. A wrong word fails with the three it takes. |
| `layout.size.left` · `layout.size.right` | The block's width in columns, 8 points each. |
| `layout.size.below` | The block's height in rows. |
| `keys.leader` | The leader key, `"ctrl+space"` by default. Pressed twice, it goes to the agent. |
| `keys.preset` | Direct chords beside the leader. `"orrery"` (default): the leader, `ctrl+b` for the sidebar and `ctrl+w` close; `"vscode"`: VS Code's (`ctrl+p` Go to, `ctrl+shift+p` Commands, `ctrl+w` close, `ctrl+b` sidebar, `alt+1`-`alt+9` tabs…); `"intellij"`: IntelliJ's (`ctrl+shift+a` Commands, `ctrl+w` close, `alt+1` sidebar); `"mac"` (Settings offers it on macOS only): VS Code's with ⌘ where it has ctrl (`⌘P` Go to, `⇧⌘P` Commands, `⌘B` sidebar, `⌘1`-`⌘9` tabs, `⌘,` Settings), keeping `ctrl+w` close, the `ctrl+alt` pane and folder keys and the `alt` ones. Limit: a ⌘ chord works only while the window itself or a terminal has the keys, never while a view (Files, Changes, a file's tab) has them, because the window's key monitor leaves Command to the menu; the `ctrl`/`alt` chords work everywhere. Not yet tried on a Mac. `ctrl+w` closes the focused pane, or the shown tab (a file's, a view's, or a session's with one pane), in every preset; a terminal keeps it, and `ctrl+b` too (`keys.terminal`). Settings > Keys lists every chord. |
| `keys.terminal` | Commands whose chord is left to the program while a session's terminal has the keys, `["back", "forward"]`; anywhere else the chord runs as usual. Unset: `["close", "sidebar"]`, so `ctrl+w` reaches the shell or the agent's CLI (delete a word) and `ctrl+b` reaches it too (Claude Code's background key, tmux's prefix); elsewhere `ctrl+w` closes a file's or a view's tab and `ctrl+b` folds the sidebar. A list you write replaces that default: `["back"]` gives `ctrl+w` and `ctrl+b` back to the window in a terminal too, and `[]` takes every chord, `ctrl+w` closing the session's tab from its terminal. Any command of `keys.bind` but `find` (it already runs only in a terminal); an unknown one is refused with the list. Settings > Keys writes it (each row's In a terminal switch). |
| `keys.bind.<command>` | A chord for one command, over the preset's: `goto = "ctrl+p"`. `""` takes the preset's chord away. Commands: `new-agent`, `close`, `goto`, `commands`, `keys`, `settings`, `extensions`, `machines`, `next-tab`, `previous-tab`, `next-folder`, `previous-folder`, `pin-folder` (pin or unpin the folder in front; no preset gives it a chord; Orrery Desktop 0.30.21 and earlier refuse the whole file when it is bound), `tab-1`-`tab-9`, `pane-left`, `pane-right`, `pane-up`, `pane-down` (the focused pane of a group; every preset has `ctrl+alt` and an arrow), `sidebar`, `mode` (Agent mode and IDE mode), `quit`, `commit` and `push` (open Changes; pressed while it shows, commit or push), `graph` (the Git graph tab), `performance` (the processes), `split` (split the focused pane, or unsplit it), `find` (the find row over the shown session's terminal; a `ctrl` and one letter, VS Code's and IntelliJ's `ctrl+f`, works only while a terminal has the keys), `next-waiting` (show the next session that needs you), `back` and `forward` (what was shown before and after; every preset has `alt+shift+left` and `alt+shift+right`). Deprecated: `terminal`, `terminal-new` and `terminal-split` (the bottom Terminal is gone) are still accepted so an older file loads; their chord only says to start a shell with New session. They go in a later release. A chord is modifiers then one key: `ctrl+shift+p`, `alt+1`, `f2`. |
| `look.theme` | `"dark"` (default), `"light"`, or `"system"` (follows your computer while Orrery runs). Settings > Appearance applies it at once. |
| `welcome.seen` · `welcome.version` | Written by the app: `seen = true` once the first screen was shown or skipped; `version` is the last version whose notes What's new showed. Delete either to see that screen again. |
| `updates.mode` | `"notify"` (default) says when a new version is out and installs it when you ask; `"auto"` installs it; `"off"` never looks. |
| `updates.channel` | `"stable"` (default) or `"beta"`. |
| `updates.extensions` | `true` (default): a start updates the installed extensions the list has a newer version of, one at a time, on the loading screen. Never a linked folder, a built-in one, or one that asks for a permission it does not have. `false` leaves them to Extensions. Also Settings › Updates › Extensions. |
| `updates.service` | What an update does to the node that holds your sessions. `"restart"` (default) restarts it once its agents are idle, and each session continues with its agent's resume command (its screen is lost). `"ask"` never restarts by itself: the older node keeps the sessions until you restart it. A wrong word fails at load with the two it takes. Settings › Updates writes it. |
| `notifications.needs-you` · `notifications.done` | `true` (default) shows a system notification when an agent needs you, or is done; `false` does not. |
| `notifications.sound` | `true` (default) plays the system's notification sound with each notification; `false` shows it silently. See [Notifications](../use/desktop.md#notifications). |
| `notifications.when` | `"unfocused"` (default) notifies only while another window is in front; `"always"` also while Orrery is (never for the agent in view); `"never"` turns them all off. See [Notifications](../use/desktop.md#notifications). |
| `feedback.url` | Where [Send feedback](../use/desktop.md#send-feedback) posts, a form-to-mail endpoint over https. Default: unset, Web3Forms, `"https://api.web3forms.com/submit"`, with the Orrery team's key. `""` turns sending off: Send feedback opens your mail app instead. Not `https://` fails at load with the fix. Read at each send, so a change needs no restart. |
| `feedback.key` | The service's access key, posted as `access_key`. Default: unset, the Orrery team's key, shipped in the app: feedback and error reports go to the team. `""` sends nothing with the default `url`: Send feedback opens your mail app and no error report goes. With another `url`, an empty key sends none. Never shown in a message or the log. |
| `machines.<name>.ssh` | Reach a machine as `user@host`, with your own SSH config and keys (`ssh <host> orrery node --stdio`). No password is stored. `orrery machine add <name> <ssh-address>` writes it after checking the machine answers; `orrery machine remove <name>` removes it. |
| `migration.old-ade` | `"imported"` or `"skipped"`: your answer to bringing over the old ADE. Set, the app never asks again; `orrery ade import` writes the first, `orrery ade import --skip` the second; the desktop app's **Import** and **Don't ask again** write them too. |
| `migration.cmux` | `"imported"` or `"skipped"`: the same answer for cmux. Unset with cmux's saved session found (macOS), the desktop app's first start asks. `orrery ade import --source cmux` writes the first, `--skip` the second; Settings › Migrations' **Import** writes the first too. Set, cmux's row still imports what is new since. |
| `[[projects]]` `name` · `path` | A saved project: a unique name and its folder. |
| `[[agents]]` `name` · `launcher` · `folder` | A saved agent: a unique name, a launcher's id (`claude`, `codex`, …) and the folder it runs in. |
| `[[agents]]` `project` · `branch` · `session` | Optional: a `[[projects]]` name; the branch, shown only; the CLI's session id, reopened through the launcher's [`resume`](../extend/launchers.md#resume). |
| `terminal.shell` | The default shell, a `[[shells]]` `name` in the same file. Default: unset, the system's shell. Settings › Terminals writes it. |
| `[[shells]]` `name` · `command` · `args` | A shell a session can run. `name` unique in the file and not empty; `command` the program (`pwsh.exe`), not empty; `args` optional, default `[]`. |
| `[[folders]]` `name` | A group of sessions in the rail, no directory. `name` unique in the file and not empty. The file's order is the order inside each of the sidebar's [groups](../use/desktop.md#groups-in-the-sidebar) (pinned folders, places, others), and in the top bar. `open = true`: the folder has a tab in the top bar (unset: closed; a new folder is written open). `shown = true`: the folder in front, on one folder at most. `pinned = true`: open in every start, first in the top bar, and not closed or deleted until unpinned ([Pin a folder](../use/desktop.md#pin-a-folder)); unset by default, ignored in a repository's file; written by the folder's menu, taken at the next start when written by hand. Orrery Desktop 0.30.21 ignores it; a version before it does not start with it. |
| `[[folders]]` `description` | What the folder is, in one line, shown under its name ([A line for a folder](../use/desktop.md#a-line-for-a-folder-and-for-a-session)). **Description…** in the folder's menu writes it, 120 characters at most; a longer one written by hand is cut at 300, and line breaks and hidden characters are taken out. Unset: the row shows the folder its sessions share. With one described folder every row has two lines. A repository's file may set it for its own folders. Taken at the next start when written by hand. Orrery Desktop 0.30.21 names it and ignores it; a version before it does not start with it. |
| `[[folders]]` `ask` | `false`: nothing of this folder or its sessions is sent to your agent for a line, and lines written before are not shown. The folder's menu, **Descriptions by your agent**, writes it and takes it out. Default: unset, as `[new-session.ask]` says. A value other than `true` or `false` fails at load. Orrery Desktop 0.30.21 names it and ignores it; a version before it does not start with it. |
| `[[folders]]` `view` | The pane that [fills the folder](../use/desktop.md#a-folder-an-extension-fills), as `"<extension>:<pane>"`, like `"browser:page"`. The app writes it when it makes an extension's folder. Such a folder holds no session: those that name it move to `home`. A pane whose extension is off or gone hides the folder and keeps the row; a value that is no such pair is named in a notice, and the folder is an ordinary one. Orrery Desktop 0.30.21 names it and ignores it; a version before it does not start with it. |
| `[[folders]]` `account` | The account New session picks here, for each agent: `{ claude = "Work" }`, a launcher's id and a `new-session.accounts` name. Create writes it, and takes it out for the usual account. Default: unset, the usual one. Read from your file only. |
| `[[sessions]]` `name` | A terminal you keep. `name` unique in the file and not empty; its terminal has the same name. The file's order is the rail's, within its folder. |
| `[[sessions]]` `id` | What a session is known by through a rename, an edit or a move. The desktop app writes one (`s-` and 8 characters) for a row that has none; you may write your own: 1 to 32 of `a-z 0-9 -`, a letter or digit first, not starting with `n-`. Of two rows with one id, the first keeps it and the other gets a new one; so does an id that does not fit. The log says so. |
| `[[sessions]]` `folder` · `dir` · `branch` | Optional: a `[[folders]]` name in the same file (unset: it goes to a `home` folder, added first when missing); the directory it starts in (unset: your home folder); the branch, shown. |
| `[[tabs]]` `panes` · `split` · `name` · `shown` · `folder` | Written by the app as tabs change: a top bar tab, in order. `panes`: 1 to 3 entries, each a `[[sessions]]` name, a web page (saved as `"browser:page <address>"`, the Browser extension's pane; a bare `http://`, `https://` or `file:///` address from an older version is still read), or an extension's pane (`"<ext>:<pane>"`, like `"files:editor"`, or `"<ext>:<pane> <state>"`: the text after the first space is the pane's own saved state, kept as written); `split`: `"row"` or `"column"` (with two or three panes); `name`: a group's name (unset: "first +N"); `shown = true`: the tab in front, one per folder. `folder`: the `[[folders]]` name the tab belongs to. |
| `[[tabs]]` `file` · `from` | Deprecated, read only: a file's tab from an older version (the file's path, and the session it was opened from; no `panes`). The desktop reads it as a Files pane (`"files:editor"`) holding that file, and writes it as one: it never writes `file` again. Use `[tabs.items]` for a file. |
| `[[tabs]]` `view` | A view's tab (a view placed `tab`, like Review, Git graph or Search), by the view's key, `"<ext>:<view>"` (`view = "review:review"`). Alone in its tab: no `panes`, no `file`. With `folder` and `shown` like any tab. A view whose extension is no longer installed is left out at start, said in a line; installed again, open it again. |
| `[tabs.items]` · `[tabs.item]` | What an extension pane of the tab holds, by its kind (a quoted key). `[tabs.items] "files:editor" = ["src/a.ts", "src/b.ts"]` is the pane's items (its sub-tabs, in order, by id); `[tabs.item] "files:editor" = "src/b.ts"` is the one shown, which must be one of them. Each key is a kind in the tab's `panes`. Writing them by hand opens the same panes and files. |
| `[[sessions]]` `run` · `shell` · `session` · `machine` | Optional: a launcher's id, an agent's CLI runs in it (unset: a shell); a `[[shells]]` name in the same file (unset: `terminal.shell`); the CLI's session id, resumed through its launcher; a `[machines.<name>]` (unset: this computer). |
| `[[sessions]]` `account` | Optional: the account its `run` starts on, a `new-session.accounts` name of that agent ([Two accounts of one agent](../use/desktop.md#two-accounts-of-one-agent)). Unset: the usual one. A name that is not there, or a session on another machine or of a repository's file, does not start and says why: never on another account. |
| `[[sessions]]` `worktree` | `true` when Orrery made `dir` as a git worktree on `branch` for this session (New session writes it). Then deleting the session may run `git worktree remove <dir>` and `git branch -d <branch>`, never forced: git keeps a worktree with changes and a branch not merged, and says why. Needs `dir` and `branch`. Read from your file only: a repository's `.orrery/config-ade.toml` cannot mark a folder for removal. Kept through a rename; dropped when `dir` or `branch` changes. Not for a folder another session also uses. |
| `new-session.run` | What New session's **Run** starts picked on, a launcher's id or a `[[shells]]` name. Not empty. Default: unset, the default shell; one not installed or not in `[[shells]]` falls back to it. Settings › New session writes it. |
| `new-session.branch` | Proposed for a new branch; `{name}` is the session's typed name, slugged. Must be a branch name once `{name}` is put in. Default: unset, nothing proposed. |
| `new-session.worktrees` | Where **In a new worktree** makes it, as `<this>/<branch>`; `{repo}` is the repository's folder, a leading `~` your home folder. A whole path: a relative one is refused. Default: unset, `{repo}-worktrees`. |
| `new-session.model` | The model New session starts picked on, while **Run** is `run`'s agent. One that agent does not list: its own default, said once. Default: unset, the CLI's own. Settings › New session writes it, and clears it when `run` changes. |
| `new-session.effort` | The effort New session starts picked on, while **Run** is `run`'s agent. One that agent does not list: none added, said once. Default: unset, none. Settings › New session writes it, and clears it when `run` changes. |
| `[[new-session.accounts]]` `agent` · `name` · `folder` · `key` · `usual` | An account of an agent beside its usual one: a launcher's id; what you call it, one line of 1 to 32 characters, one of a kind for the agent whatever the case, and not `Usual` when it has a folder; its own folder, `~/…` or a whole path with no `..`. `usual = true` in place of `folder`: the row only names the usual account, one row for each agent. A row with neither, or both, is wrong. The folder may not be the usual one of any agent, any other account's or Orrery's, nor be in one or hold one: two agents in one folder may share a sign-in. On Windows it may not be on a share (`\\server\…`). `key`, beside `folder`, says where the account's key comes from: a list of words, run at each start with no shell, which prints the key and nothing else (`["gh", "auth", "token", "--user", "me-work"]`), or `"$NAME"`, a variable of the environment Orrery was opened in. Never the key itself: another text is refused without being shown. Needed for GitHub Copilot and Gemini CLI, and wrong for an agent whose sign-in is in the folder. Read from your file only. |
| `new-session.ask.agent` | The agent that writes [the descriptions of folders and sessions](../use/desktop.md#lines-your-agent-writes): a launcher's id (`"claude"`) whose extension says how to [ask](../extend/launchers.md#ask) it. Naming it is the yes: text goes to its company from then on. Default: unset, nothing is asked. Settings › Your agent, or **Describe it with your agent…** in a menu, writes it with your first yes. |
| `new-session.ask.on` | `false`: nothing is asked, whatever the other keys say. Default `true`, which does nothing without `agent`. Settings › Your agent's **Use my agent** writes it. |
| `new-session.ask.lines` | When a line is asked for: `"finish"` (default; a session is done, or needs you with no words of its own), `"start"` (the first time it works) or `"never"` (only when you press **Describe it with your agent**). |
| `new-session.ask.timeout` | The seconds a question may take, 5 to 300. Default 60. Settings has no control for it. |
| `new-session.ask.simple.agent` · `.model` · `.effort` | Who does simple work (the lines). Unset: `new-session.ask.agent`, and the model and effort its launcher proposes. A model or effort the launcher does not list is refused when a question is asked. |
| `new-session.ask.intelligent.agent` · `.model` · `.effort` | The same for hard work. Nothing in Orrery uses it yet. |
| `welcome.sessions` | Written by the app: `true` once `[[projects]]` and `[[agents]]` were imported as folders and sessions, or the list was first changed. Set, the import never runs again. |

```toml
[layout]
right = ["changes:panel"]

[layout.size]
right = 39

[keys]
leader = "ctrl+space"
preset = "vscode"             # or "orrery" (default), "intellij", "mac"

[keys.bind]
goto = "ctrl+e"
sidebar = ""

[look]
theme = "system"

[updates]
mode = "notify"
channel = "stable"
service = "restart"           # or "ask": nothing restarts by itself after an update

[notifications]
needs-you = true
done = true
when = "unfocused"
sound = true
cue = "system"                # or "ping", "chime", "pop", "glass", "submarine": Orrery's own, the toast silent
volume = 70                   # 0 to 100, Orrery's cue only

[log]
trace = false                 # true: every event and call of the desktop's window in logs/desktop.log

[feedback]
url = ""
key = "your-web3forms-access-key"
errors = true                 # false: no error reports

[machines.devbox]
ssh = "me@devbox"

[migration]
old-ade = "imported"
cmux = "skipped"

[[projects]]
name = "shop"
path = "/home/me/projects/shop"

[[agents]]
name = "checkout-fix"
project = "shop"
launcher = "claude"
folder = "/home/me/worktrees/checkout-fix"
branch = "feat/checkout-fix"
session = "0b6c1f2e"

[terminal]
shell = "pwsh"
copy-on-select = false   # the desktop: a selection let go is not copied by itself (unset: true)

[[shells]]
name = "pwsh"
command = "pwsh.exe"
args = ["-NoLogo"]

[[folders]]
name = "payments"
description = "Card payments and refunds"
pinned = true

[[sessions]]
id = "s-7f3a"
name = "stripe-retry"
folder = "payments"
dir = "/home/me/code/payments"
branch = "agent/stripe-retry"
run = "claude"

[layout.lines]
s-7f3a = "Retry Stripe webhooks with a backoff"

[layout.open]
csv = "tables:table"          # or "text"

[new-session]
run = "claude"
branch = "agent/{name}"
worktrees = "{repo}-worktrees"
model = "opus"
effort = "high"

[[new-session.accounts]]        # a second account of an agent
agent = "claude"
name = "Work"
folder = "~/.claude-work"

[[new-session.accounts]]        # one whose agent needs a key for it
agent = "gemini"
name = "Work"
folder = "~/.gemini-work"
key = "$WORK_GEMINI_KEY"        # or a command: ["gh", "auth", "token", "--user", "me-work"]

[new-session.ask]               # your agent describes folders and sessions
agent = "claude"
lines = "finish"                # or "start", "never"

[new-session.ask.simple]
model = "haiku"
```

**Limits of `config-ade.toml`:**

- **An unknown key is ignored,** and a notice names it with its table (`layout.rihgt`); the rest of the file applies. This
  is not so in `config.toml`. An unknown table or top-level key also turns error reports and updates off, and an unknown key in
  `[feedback]` or `[updates]` that one. A session or a shell with an unknown key in its row does not start.
- **A wrong value or bad TOML ("fails at load" below) never keeps the app closed:** your last setup that did read applies, the
  footer says the line and why, and nothing is saved until the file reads
  ([what happens then](../use/desktop.md#when-config-adetoml-does-not-read)).
- A view named in `[layout]` that is not installed draws nothing; install the extension, or remove the name.
- `machines.<name>.ssh`: what `ssh` takes (`me@box`, a `Host` of your SSH config). The app connects with your own
  `ssh`, runs `orrery node up` there, and says SSH's own words when that fails.
- The desktop app's Settings writes `keys.leader`, `keys.preset`, `keys.bind.<command>`, `keys.terminal`, `look.theme`, `updates.mode`, `updates.channel`, `updates.service`, `updates.extensions`, the
  `notifications` keys, `log.trace`, the five `new-session` keys and those of `new-session.ask` but `timeout` to your file, never the
  workspace's, and nothing else: every other key is written by its own screen or by hand. A workspace's value still
  wins over what Settings wrote.
- **Editing the file while the desktop app is open:** a saved edit is taken within about a second, with no restart
  and no view loaded again. Taken live: `keys.preset`, `keys.bind`, `keys.terminal`, `layout.mode`, `layout.motion`,
  `layout.rail`, `layout.folded`, `layout.open`, `look.theme` (`dark` or `light`) and what Settings shows.
  - Needs a restart still: `keys.leader`, `look.theme = "system"`, where views are placed (`layout.left`, `right`,
    `below`, `hidden`, the sidebar sections), `layout.lines`, `[[sessions]]`, `[[folders]]`, `[[tabs]]` and `[machines]`.
  - A file that does not read changes nothing: the footer says the file, the line and why, and the setup before
    stays until you fix it and save again. Then `[[sessions]]`, `[[folders]]` and `[[tabs]]` are read again too.
  - A workspace file made after the app started, in a `.orrery` folder that did not exist yet, is seen at the next
    start.
- `[[new-session.accounts]]`: a row that breaks a rule, or has a key that is not one of the five, is left out and named with why,
  and the other rows stay; its sessions do not start until it is right. Two rows of one name are both left out. Removing a row leaves the
  folder on the disk. A repository's rows, and `account` on its folders, are ignored. Orrery Desktop 0.30.21 names these keys and
  ignores them, but does not start a session that has `account`.
- `[new-session.ask]`: read from your file only; a workspace's is ignored. A wrong value or an unknown key in it, or a file that does
  not read, turns asking off until you fix it, with a notice: a mistake is never a yes. Taken live. An app before 0.30.22 ignores
  the table and names it in a notice.
- `[[folders]] view`: written by hand it holds only for an extension you installed whose manifest has `[app.folder]`. Deleting the row
  of an extension that is on makes the folder again at the next start: turn the extension off instead.
- `[updates]`: a build that was not installed (a dev build) never updates itself, whatever the mode.
- `[notifications]`: read when an agent changes state, so a change needs no restart. `"yes"` for `needs-you` or a
  `when` that is not one of the three fails at load, saying what it takes. On Windows a toast needs the Start-menu
  shortcut to show Orrery's name, and Focus Assist hides it; the focus check is Windows only. `cue` other than
  `"system"` plays Orrery's own cue at `volume` (0 to 100; `volume = 150` or an unknown `cue` fails at load); no sound device or a failed play is silence and one log line.
- `[log] trace`: applied at once from Settings; it stops by itself at 20 MB written. Each line is
  an event's direction, name and size: payloads are never written.
  See [Trace events](../use/desktop.md#trace-events).
- `[feedback] errors`: on unless `false`. The desktop app posts its errors and its own warnings to the `[feedback]`
  service after 30 minutes, or sooner once 16 KB wait. On by default, with the shipped key. Nothing is sent with `key = ""` or `url = ""`. A report
  that fails waits for the next one. `false` also drops what waits. While the file cannot be read nothing is sent, no
  update is looked for or installed by itself, and no service restarts by itself. The Welcome screen's **Send error reports** tick and Settings › About write it.
  Masked in each line, in the log too: a URL's `user:pass@`, the value after `token`, `password`, `secret`, `api_key`
  or `key`, bearer tokens, `sk-`, `ghp_`, `gho_`, `ghs_`, `github_pat_`, `glpat-`, `xox?-`, `AKIA`/`ASIA` keys, JWTs, and
  the home folder (as `~`). Limit: a secret in a shape not on that list is not masked.
  See [the desktop app](../use/desktop.md#error-reports).
- `[feedback] url` and `key`: the post goes to that address as it is, with the version and the system; a service
  other than Web3Forms must take the same JSON (`access_key`, `subject`, `from_name`, `replyto`) and answer `success`.
  The key is readable by anyone with the file. Settings writes neither.
- `[migration] cmux`: written when you answer; an import also writes `[[folders]]`, `[[sessions]]` and, for a cmux
  workspace split into two or three terminal panes one way, a `[[tabs]]` group (no sizes: it opens at even sizes).
  cmux is macOS only; the key is accepted on every system. The answer holds no date.
- A chord needs `ctrl`, `alt` or `meta`, or is an F-key: a bare key would be taken from the agent as it types.
  Refused, with the fix: an unknown command, a key that is not one, two commands on one chord in a file (both named),
  a chord that is the leader, and `ctrl+q`, `alt+f4`, `f11` (the window's), `ctrl+c`, `ctrl+d`, `ctrl+v` (the
  agent's).
- A bound chord runs everywhere but in a screen or a menu (they keep their own keys), an agent's terminal included:
  that agent never gets the chord. `ctrl+p` in a preset hides it from a shell or a CLI that uses it; take one
  away with `""`, or leave it to the terminal with `keys.terminal` (`ctrl+w` and `ctrl+b` are by default).
- While an extension's view has the keys:
  - the app catches every bound chord before the view hears it and runs the command (`ctrl+w` closes
    a file's or a view's tab). A view beside a session leaves the keys with its terminal: a chord of
    `keys.terminal` then goes to that view, which drops it. The leader works everywhere.
- `ctrl+w`, `ctrl+b` and `keys.terminal`: unset is not empty. Unset keeps `ctrl+w` and `ctrl+b` in a terminal;
  `terminal = []` takes them there too. Settings writes the whole list on every switch, so after one change the default no longer applies: turn
  Close's In a terminal off again to get it back, or delete the key.
- With `ctrl+w` left to a terminal, a session's tab closes from it only by the leader's `w`, the tab's ✕ or its
  menu.
- IntelliJ's `ctrl+f4` close is gone: a command has one chord per preset. Bind it back with
  `keys.bind.close = "ctrl+f4"` (then `ctrl+w` is free again).
- A workspace's `keys.terminal` replaces yours whole, default included.
- Your bind takes its chord from the command the preset gave it to. Two binds on one chord in two files (yours and
  a workspace's) are not refused: only one of them runs.
- `look.theme`: an agent's terminal keeps the colours its program draws. `"system"` on a computer with no light or
  dark setting is dark.
- `[[projects]]` and `[[agents]]`: a name twice in one file fails at load. A workspace's list replaces yours
  rather than adding to it. An agent's `project` is not checked against `[[projects]]`.
- An agent's `launcher` that is not installed is listed and cannot be opened until it is.
- `[[sessions]] id`: a row in a workspace's file is never written, nor is any row while your file does not read or
  cannot be written. Such a row is listed with an id made from its name (`n-…`), which changes when the name does.
  An app from before `id` does not start a row that has one: to go back to it, remove the `id` lines.
- `[[shells]]`, `[[folders]]`, `[[sessions]]`: a name twice in one file, an empty name or `command`, a session's
  `folder` or `shell` or a `terminal.shell` that names nothing in the same file each fail at load with the fix. A
  workspace's list replaces yours rather than adding to it, so a workspace file cannot name a shell from yours.
- The desktop writes folders, sessions and shells to your file only, never a workspace's: one set in a workspace's
  file is shown and cannot be changed from the app. An edit or a rename keeps the row's place; renaming a folder or
  a shell renames it in its sessions; removing a folder leaves its sessions in no folder; removing a shell gives its
  sessions the default, and clears `terminal.shell` when it was the default.
- The one-time import reads your file only, the first time the desktop lists sessions with neither `[[folders]]`
  nor `[[sessions]]`: each project becomes a folder, each saved agent a session (`dir` its folder, `run` its
  launcher). `[[projects]]` and `[[agents]]` stay in the file; after the import the two lists no longer follow each other.
- `[[tabs]]`: the desktop writes the whole list about 300 ms after a change, to your file only. A file and `panes` in
  one tab, no panes, more than 3, `from` without `file`, or `shown` on two tabs fail at load with the fix. So do two
  entries of an extension pane's items:
  - `[tabs.items]` or `[tabs.item]` for a kind that is not in the tab's `panes`: `add "<kind>" to panes, or remove the entry`;
  - `[tabs.item] "<kind>" = "<id>"` where `<id>` is not in `[tabs.items] "<kind>"`: `add "<id>" to [tabs.items] "<kind>", or pick one of them`.

  A pane naming a session that is gone is not an error: its pane is dropped at start (said in a warning), and a tab left
  with none. A session named like a pane kind (`files:editor`) is a session, not a pane. An extension's pane that is not
  installed keeps its place and says so, with the fix; an entry whose pane is dropped goes with it. Panes' sizes in a group are not saved: they last the run. A workspace's list replaces yours.
  A `view` with `panes` or `file`, or a `view` that is not `"<ext>:<view>"`, fails at load with the fix. A view tab
  whose extension is gone is dropped at start with a line; one view is restored once, however often it is listed.
  An older app that does not know `view` does not read a file with it: such a tab has no panes.
- A new `dir` or `run` applies when the session's terminal starts again. `dir` is the directory as written: the
  shell's own `cd` afterwards does not change it.

## `[cloud]` and `[handoff]`

| Key | Meaning |
|---|---|
| `cloud.tls_ca` | One more certificate authority to trust for the relay and the control plane. User layer only. |
| `handoff.untracked` | `ask`, `include` or `skip` for untracked files on a handoff. |
