---
title: Extensions
section: Extend
order: 1
---

# Extensions

Orrery is a harness you shape. **Extensions** are how: tools, model providers, commands, UI clients, MCP servers, memory and more. The built-in harness is made of the same parts anyone else gets. Most of what ships with `orrery` (each provider, the git tools, the theme, the agents) is itself an extension.

## What an extension can provide

One package can provide several things at once. Many extensions may contribute to each of these:

| Field | What it adds |
|---|---|
| `tools` | Tools the model (and a person, through a command) can call. |
| `providers` | Model providers. |
| `agents` · `workflows` | Role agents and multi-step orchestrations. |
| `interceptors` · `lifecycle` | Hooks around a call; session start and stop handlers. |
| `commands` | CLI subcommands. |
| `skills` | Prompt-level capabilities. |
| `mcp` | MCP servers exposed as tools. |
| `clients` · `elements` | A UI, and UI elements. |
| `views` · `graders` | Surface bindings for loop events, and eval verdicts. Show things with `ctx.ui.show` and the other `ctx.ui.*` calls ([Show things: placements](placements.md), [Tell the person](run-and-person.md#tell-the-person)). `renderers` is accepted and unused: an extension never draws. |

Exactly one extension may hold each of these: `memory`, `session`, `permissions`, `router`. A second claim is a load error, not a silent override.

The rule behind the list: **if a subsystem can be replaced, it is a field here.** If it is not a field, it is part of the kernel's boundary.

## Runtimes

The manifest's `runtime` line says how the code runs. The rest is the same in every language: the same manifest, the same grants, the same namespacing.

| Runtime | How it runs | Boundary |
|---|---|---|
| `wasm` | A WebAssembly component. Not runnable yet: skipped with "no host". | Planned as a real sandbox. |
| `node` | A Node.js child process, using `@getorrery/ext`. | Capabilities are withheld, not sandboxed. |
| `python` | A Python child process. | Same as `node`. |
| `process` | Any program that speaks the protocol, started by a `[process]` table. | Same as `node`. |
| `native` | Rust compiled into the harness. | No process boundary. |
| `none` | No process: a manifest that only provides mods (`[surface.<id>]`), placements, keys, elements and skills ([Mods](mods.md)). | Nothing runs; it reads only the files its `read` grant covers. |

`node`, `python` and `process` extensions get no file, process or network handles: everything goes through `ctx`, which the policy engine checks. But nothing at the operating-system level stops an extension in those runtimes, or a command it starts, from opening files, starting processes or connecting out on its own: the checks cover only what goes through `ctx`. No runtime that runs today is a real boundary. See [Grants and the supply chain](../work-safely/supply-chain.md).

## Languages

An extension is a program that speaks JSON-RPC over stdin and stdout, so any language can write one. What differs is how much is done for you:

| Language | How | Status |
|---|---|---|
| Rust | SDK: the `orrery-ext-sdk` crate | Supported |
| TypeScript / JavaScript | SDK: `@getorrery/ext`, `runtime = "node"` | Supported ([first extension](first-extension.md)) |
| Python | No SDK: the raw protocol, `runtime = "python"` | Works; a worked example, [Without an SDK](without-an-sdk.md) |
| Any other language | No SDK: the raw protocol as a `process` | Works; same page, with a `[process]` table |
| Wasm | `runtime = "wasm"` | Not runnable yet: skipped with "no host" |

Limits:

- Without an SDK you write every request yourself: no typed `ctx`, no hooks, no retries. [Without an SDK](without-an-sdk.md#limits) lists what that costs.
- No SDK is promised for another language. One would be a new package; the protocol does not change.

## Tools are namespaced

A tool's name is always `<extension id>.<tool>`: `buildgraph.impacted`, `git.commit`, `mcp.github.search_issues`. Two extensions cannot claim the same name, and a name in a transcript says where it came from.

## Where extensions live

| Layer | Folder |
|---|---|
| User | `~/.orrery/extensions/<id>/`, in every project |
| Workspace | `<workspace>/.orrery/extensions/<id>/`, committed with the repository |

Each folder holds an `orrery.toml` manifest. Both folders are scanned at session start. A workspace's extensions load only once you trust the workspace.

Settings for an extension go under its id:

```toml
[extensions.theme]
default = "dark"
```

## See what loaded

```bash
orrery ext list          # loaded, degraded and skipped, with reasons
orrery ext show theme    # what one registered: tools, commands, state
```

`degraded` means a grant it asked for was not given. The tools that need it are disabled and the rest work. It is not a failure.

## Next

- [Install and manage](install.md)
- [Write your first extension](first-extension.md)
- [Without an SDK](without-an-sdk.md)
- [Manifest reference](manifest.md)
