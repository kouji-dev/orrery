---
title: Config keys
section: Reference
order: 2
---

# Config keys

Every setting is a key in a `config.toml` ([layers](../use/config.md)). Set one by hand or with `orrery config set <dotted.key> <value>`; `orrery config explain <dotted.key>` says where its value came from. A misspelt key in a checked table fails at load, naming the file, the line and the keys that exist.

Secrets are written `"$VAR"` (the file holds only the variable's name) or, in the user layer only, as the literal value.

## Top level

| Key | Meaning |
|---|---|
| `model` | The model a turn runs, over the setup's own `model`. |
| `consent` | `once`, `always` or `never`. See [consent](../use/permissions.md#consent). |
| `driver` · `router` | A loop driver and a delegation router an extension registered, by name. A name nothing registered fails at start. |

## `[providers]`

| Key | Meaning |
|---|---|
| `providers.default` | The setup in use. |
| `providers.<name>.kind` | The provider kind. Defaults to `<name>`. |
| `providers.<name>.baseUrl` | The endpoint, when not the provider's own. |
| `providers.<name>.apiKey` | The key, or `"$VAR"`. |
| `providers.<name>.model` | The model to use with it. |
| `providers.<name>.models` | Extra model ids `/model` offers. |
| `providers.<name>.reasoning` | `off`, `low`, `medium` or `high`. |
| `providers.<name>.oauthClientId` | The OAuth client id, for a provider with a sign-in. |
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
| `permissions.shell` | `allow`, `ask` or `deny` for `tool(builtin.bash)`. |
| `permissions.network` | The same, for `net(domain: *)`. |
| `permissions.commit` · `push` · `pr` | The same, for `tool(git.commit)`, `tool(git.push)`, `tool(git.pr)`. |

## `[budget]`

Limits for one run of the main agent. Unset means no limit.

| Key | Meaning |
|---|---|
| `budget.maxTurns` | Model passes. |
| `budget.maxUsd` | Dollars. `maxMicroUsd` is the exact form. |
| `budget.maxTokens` | Tokens. |
| `budget.wallClockMs` | Wall clock. |
| `budget.toolTimeoutMs` | One tool call's wall clock. 300000 (5 minutes) by default. |

## `[retry]`

| Key | Meaning |
|---|---|
| `retry.maxAttempts` | Attempts on a rate limit or quota error. Default 3. |

## `[prices]`

A price for a model nothing prices, or an override, in micro-USD per million tokens:

```toml
[prices."gemini-3-flash-preview"]
inputPerMillion = 500000      # $0.50 / MTok
outputPerMillion = 3000000    # $3.00 / MTok
cachedPerMillion = 50000      # cache hits; otherwise billed as input
```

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

## `[mcp_servers.<name>]`

| Key | Meaning |
|---|---|
| `mcp_servers.<name>.command` | The program to start. Required. |
| `mcp_servers.<name>.args` | Its arguments. |

## `[skills.<name>]`

| Key | Meaning |
|---|---|
| `skills.<name>.scope` | Which agents may load it. Empty means all. |
| `skills.<name>.grant` | What its `scripts/` may do. Absent means they do not run. |

## `[trust]`

| Key | Meaning |
|---|---|
| `trust.auto` | `true` trusts every workspace. Read from the managed, organisation and user layers only. |
| `trust.mode` | `always` trusts every workspace; a managed `never` trusts none. |

## `[registry]`

Usually in the managed layer.

| Key | Meaning |
|---|---|
| `registry.index` | The signed index bare names resolve against: a path or an `https://` URL. Default: Orrery's public index. |
| `registry.key` | The public key the index is signed with, as hex. |
| `registry.public` | `false` (managed) forbids Orrery's public index. |
| `registry.unpinned` | `allow` (default), `warn` or `refuse` for extensions not in the index. |

## `[ui]`

| Key | Meaning |
|---|---|
| `ui.default` | The client to use, by id. |
| `ui.refuse_grants` | Client grants no client may hold, such as `["consent"]`. |

## `[node]` and `[session]`

For the node and the sessions it runs.

| Key | Meaning |
|---|---|
| `node.sessions` | `"container"` runs each session in its own container. |
| `node.allowed_origins` | Browser origins the node's HTTP listener accepts. |
| `node.idle_minutes` | Then a container session hibernates. |
| `node.keep_workspace` | Keep a session's clone after `sessions.end`. |
| `node.max_sessions` · `reserve_memory` | Sessions running at once; memory kept for the host. |
| `node.retain_days` | A hibernated session is removed after this long. |
| `session.worktree` | `false`: a session on a repository works in it in place. Default `true`. |
| `session.memory` · `cpus` · `pids` · `disk` · `network` · `stall_minutes` | A container session's limits. |

## `[cloud]` and `[handoff]`

| Key | Meaning |
|---|---|
| `cloud.tls_ca` | One more certificate authority to trust for the relay and the control plane. User layer only. |
| `handoff.untracked` | `ask`, `include` or `skip` for untracked files on a handoff. |
