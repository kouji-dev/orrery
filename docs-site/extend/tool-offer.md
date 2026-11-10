---
title: Which tools the model sees
section: Extend
order: 14
---

# Which tools the model sees

Every tool's definition costs tokens on every call, so not every tool is declared. Some are found when they are needed, and stay once found.

## The default

| Group | Offered |
|---|---|
| `builtin`, `tools.search`, `context.compact`, the agent tools, and `skill.load` when there is a skill | Always declared. |
| Any other extension or MCP server | Declared until its definitions pass `tools.deferAt` of the window, 10% by default. Past it, the whole group is found by search. |
| `ui.show`, `ui.hide` | Always found by search. |

The offer is decided at the start and at each [compaction](context-and-memory.md#compaction), so it leaves the provider's cache alone in between.

To set it by hand:

```toml
[tools]
deferAt = 0.05

[mcp_servers.github]
command = "github-mcp-server"
deferred = true      # always found by search

[extensions.jira]
deferred = false     # always declared, whatever it costs
```

## Finding a tool

The top of the prompt holds one line for each searchable group, so the model knows what exists:

```text
# Tools to search for
- mcp.github: 41 tools. Issues, pull requests and code search on GitHub.
```

The core tool `tools.search { query, limit? }` answers each match's name, description and input schema, 5 by default and 20 at most. It matches words in the name, the description and the argument names, and only within what this agent may see.

![Find a tool by searching for it](../media/tool-search.mp4)

A found tool is callable from the model's next step until the next compaction. After one, the tools used since the last stay declared, and the rest need a new search.

## Hide and show

```ts
await ctx.tools.hide(["mcp.github.*"]);   // hide from this session
await ctx.tools.show(["mcp.github.*"]);   // lift it again
```

Rust: `tools_hide(names)` and `tools_show(names)` on the host handle.

- An extension lifts only its own hides. It cannot show a tool the visible set excludes: a role never widens what a step is granted.
- The offer changes at turn boundaries only, never in the middle of a pass.

## Your own selector

A selector replaces the default:

```toml
[tools]
selector = "lazy"
```

```ts
toolSelector: {
  name: "lazy",
  select(visible, host) {
    const declared = visible.filter((t) => t.name.startsWith("builtin.")).map((t) => t.name);
    const searchable = visible.filter((t) => !declared.includes(t.name)).map((t) => t.name);
    return { declared, searchable };
  },
},
```

It returns two lists, both subsets of the visible set. Anything else it names is dropped. It runs once per turn, so it costs one round trip per turn, and a change of its answer changes the top of the prompt.

## Cost

- A searchable tool costs one more model call, once.
- The list goes out once: in the request's tools, or as text in the prompt only for a provider with no native tools.
- On Claude's newer models a found tool is declared up front as `defer_loading` and loaded by reference, so finding one leaves the cache alone. On any other provider it joins the request's tools, which misses the cache once.

## Config keys

`tools.deferAt`, `tools.selector`, `mcp_servers.<name>.deferred` and `extensions.<id>.deferred` are in [Config keys](../reference/config-keys.md).

## Limits

- **Only the model has to search.** A slash command, a client or an extension names its tool outright, so it never needs a `tools.search` first. Policy still checks the call.
- **Search is by words,** so a badly described tool can be missed. There is no semantic search.
- **No match answers an empty list** and says so. A tool removed after it was found fails with what to do.
- **A search never reaches outside the visible set,** and a found tool is checked by policy like any other.
- **`tools.deferAt` counts one group at a time,** not all of them together, so many small groups can still fill a window.
- **A group at the threshold changes the offer at the next compaction,** and the model has to search for it after that.
- **A server that is down still answers from its cached list;** the call then fails with the reason.
- **A selector runs once per turn.** A change of its answer rewrites the cache, and on Claude's newest models it can drop earlier reasoning.
- What the agent places with `ui.show` stays in its history, and costs tokens on later turns ([The agent's route](placements.md#the-agents-route)).
