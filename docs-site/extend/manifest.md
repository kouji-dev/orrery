---
title: Manifest reference
section: Extend
order: 4
---

# Manifest reference

Every extension has an `orrery.toml` at its root. It is the contract: what the extension provides, what it asks for, and how it runs. Nothing outside it is available at runtime.

```toml
[extension]
api     = "orrery-ext/1"
name    = "buildgraph"
version = "1.2.0"
runtime = "node"

[provides]
tools = ["impacted", "deps"]

[requires]
read  = ["$WORKSPACE/**"]
spawn = ["java"]
net   = false

[listing]
homepage = "https://example.com/buildgraph"
image    = "docs/card.png"
```

## `[extension]`

| Key | Required | Meaning |
|---|---|---|
| `api` | Yes | The extension API major, `"orrery-ext/1"`. Another major is refused at load. |
| `name` | Yes | The extension id: the namespace of every tool it provides. |
| `version` | Yes | Its own semver version. |
| `runtime` | Yes | `native`, `wasm`, `node`, `python` or `process`. Another name is looked up among the runtimes an extension registered. |
| `resident` | No | `true` keeps its process running for the whole session, so it is never parked. Default `false`. `[extensions.<id>] resident` in config overrides it. Costs one process while the session lasts ([Show things: placements](placements.md#limits)). |

An older spelling, with `api` and `runtime` at the top level and `id` instead of `name` under `[extension]`, is also accepted.

## `[provides]`

Lists of names. Each tool becomes `<name>.<tool>`.

| Key | Contributes |
|---|---|
| `tools` | Callable tools. |
| `providers` | Model providers. |
| `agents` | Role agents. |
| `workflows` | Multi-step orchestrations. |
| `interceptors` | Hooks around a call. |
| `lifecycle` | Session start and stop handlers. |
| `graders` | Eval verdicts. |
| `commands` | CLI subcommands. |
| `views` | Loop event to surface bindings. |
| `renderers` | Deprecated, and unused: an extension never draws. Still accepted, so no manifest stops loading, and `orrery install` warns that it is ignored. Use `[[provides.elements]]` with a `fallback`, or place a surface with `ui.show` ([Show things: placements](placements.md)). |
| `skills` | Prompt-level capabilities. |
| `mcp` | MCP servers exposed as tools. |

Singletons, one string each. Exactly one extension may hold each; a second claim is a load error:

| Key | Replaces |
|---|---|
| `memory` | The memory backend. |
| `session` | The session store. |
| `permissions` | The permission decision point. |
| `router` | Model routing. |

Tables, for UI packages (see [Clients](clients.md)):

- `[[provides.clients]]`: `id`, `label`, `role` (`human`, `machine` or `named`), `entry`, `draws`, `fixtures`.
- `[[provides.elements]]`: `id`, `props` (a JSON schema path), `fallback`, `fixture`.
- `[[provides.placements]]`: `id`, `placement` (`band`, `pane.left`, `pane.right` or `footer`), `title`. The host draws each one in its loading state before the extension is up, and the extension fills it with `ui.show` under the same id ([Show things: placements](placements.md#default-placements-and-resident)).

## `[requires]`

What the extension asks for, by aspect. Each key takes `true` (the whole aspect), `false` (nothing) or a list of names or patterns:

| Key | Asks for |
|---|---|
| `read` · `write` | Paths, such as `"$WORKSPACE/**"`. |
| `spawn` | Programs it may start, such as `"git"`. |
| `net` | Hosts it may reach. |
| `creds` | Named credentials. |
| `mem.read` · `mem.write` | Memory scopes. |

Install shows these requests and you grant or deny each. A denied request disables only the tools that need it.

## `[grants]`

What a client package is handed beyond `[requires]`:

```toml
[grants]
client = ["draw", "consent", "tty"]   # also: handoff
```

| Grant | Lets it |
|---|---|
| `draw` | Receive frames and send intents. |
| `consent` | Answer a consent prompt. |
| `tty` | Be handed the terminal. |
| `handoff` | Move a session to another machine. |

## `[process]`

Required for `runtime = "process"`:

```toml
[process]
command  = "bin/my-ext"     # relative to the extension's folder, or on PATH
args     = ["--stdio"]
protocol = "orrery-ext/1"
env      = { RUST_LOG = "warn" }
```

## `[listing]`

Optional. Only the extension gallery reads it.

| Key | Meaning |
|---|---|
| `image` | A card image: an `https://` URL or a path inside the package. |
| `homepage` | The project's page, `https://` only. |

## Errors

A manifest that does not load names its file and what to write instead. Check one without a session:

```bash
orrery ext test ./my-extension
```
