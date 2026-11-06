# 0118 · Finding tools: core tools declared, the rest found and kept

**Status.** accepted · 2026-11-06 (the user, in session; built by [plan 49](../plans/49-the-context-the-model-is-sent.md))
**Date.** 2026-11-06
**Amends.** [decision 0082](0082-which-tools-the-model-is-offered.md) §2 (the default offer), §3 (what a search
answers, how long a find lasts). Built on [decision 0115](0115-context-core-default-override.md).

## Context

- **Recorded from v0.3.2:** the tool list goes out twice, in `system` and in `tools`, about 570 tokens on every
  call. `tools.search` answers names and descriptions with no input schema (`core_tools.rs:426`), what it
  found lasts one turn, and a found tool is not in the next request's `tools`.
- **Measured:** declaring the six file and shell tools costs about 640 tokens, or $0.00013 per call at Opus 5.5's
  cached price. Hiding them costs at least one more model call, about $0.0011 and a wait.
- **Anthropic's guidance:** tool choice degrades past 30 to 50 tools; a typical setup of several servers costs
  about 55k tokens; keep the 3 to 5 most used tools loaded; describe the categories to search.
- **Others:** Pi has an `exposure` setting per tool (`deferred` behind a built-in `tool_search`) and appends
  tool changes to the transcript. Claude Code defers MCP tools, and loads core tools up front.

## Decision

### 1. What is declared by default

- **Always:** the `builtin` tools, `tools.search`, `context.compact`, the agent tools and `skill.load` when there
  is a skill.
- **Any other group,** meaning one extension or one MCP server: declared until its definitions pass
  `tools.deferAt` of the window, 10% by default. Past it, the whole group is found by search.
- **Set per group:** `deferred = true` or `false` in `[mcp_servers.<name>]` or `[extensions.<id>]`.

The default offer is decided at the start and at each checkpoint, so it does not touch the cache in between.

### 2. The model knows what exists

The top holds one line for each searchable group: its id, how many tools, and its listing description. A
pure "there is a discovery tool" fails, because a model does not search for what it does not know is there.

### 3. A search answers schemas

`tools.search {query, limit?}` answers name, description and input schema, 5 by default. It searches names,
descriptions and argument names, within the caller's visible set.

### 4. What is found stays

A found tool is callable from the next pass until the next checkpoint, in every turn between, so the model
never searches twice for it. After a checkpoint, the tools used since the last one stay, and the rest need a
new search.

### 5. How a found tool reaches the model

Through the provider operation in decision 0115 §6: `defer_loading` and `tool_reference` where a provider has
them, else added to `tools` with one cache miss, as Pi does.

### 6. The list goes out once

The `# Tools` section is sent only to a provider with no native tools.

### 7. Three caches

| Cache | Holds | Lives |
|---|---|---|
| The provider's prompt cache | What was loaded, since it is in the log | The provider's lifetime |
| The catalog on disk | Each server's and extension's tools, already there (`orrery-mcp/src/cache.rs`; offers, decision 0066) | Until the version, config or `list_changed` moves it |
| The session | What is loaded now, read from its rows | Until a checkpoint |

### 8. Overrides stay

`[tools] selector` still decides, once per turn as decision 0082 §4 says, and may choose by task. That change
goes in the top and pays for it.

## Consequences

- **`orrery-tools`:** the search answers schemas; `found` lives until a checkpoint and is read back from a resumed
  session's rows; a default selector behind the same trait as a named one, which gains `select_offered` so a
  selector can decide by group.
- **`orrery-kernel`:** `shape.rs` drops the tool section when the provider has native tools.
- **Every client:** a search is one folded tool line naming what it loaded (`H2-Agent-13-toolcard`).
- **Costs and drawbacks:**
  - using a searchable tool costs one more model call, once;
  - search is by words, so a badly described tool can be missed;
  - a group at the threshold changes the offer at the next checkpoint, and the model searches for it after that.
- **Edge cases:** no match answers an empty list and says so; a tool removed after it was found fails with what
  to do; a server that is down still answers from the catalog, and the call fails with its reason.
- **Restrictions:** a search never reaches outside the visible set, and a found tool is checked like any other.

## Open questions

- Whether the share in §1 should count all groups together rather than one at a time.
- Semantic search. Words first.
