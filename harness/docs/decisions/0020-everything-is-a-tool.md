# 0020 · Everything an extension offers to be called is a tool

**Status.** accepted — settled with the user on 2026-09-27
**Date.** 2026-09-27
**Amends.** decision [0008](0008-run-and-agents.md) §4 (`list_actions`, `call_action` leave the internal agent tools); decision [0010](0010-extensions-register-at-runtime.md) §2 and §4 (actions are gone; commands belong to tools) and open question 4 (answered); decision [0015](0015-watching-extension-state.md) §3 (the theme extension's actions)

## Context

Plan 27 gave extensions two ways to offer something callable:

| | Tools | Actions |
| --- | --- | --- |
| Type | `ToolDef` + `NativeExtension::call`, the tool registry | `ActionDef` + `ActionHandler`, the extension registry (`ctx.expose` / `ctx.private`) |
| Checks on a call | Capability token, policy, consent, audit, output budget | The policy only |
| Reached by the model | Directly, as a tool | Only through the generic `call_action`, found with `list_actions` |
| Reached by a person | — | Through a command (`ctx.command(name, action)`) |

The two do the same job: a named operation with a description, typed input
and a handler. Two concepts meant two registries, two wire shapes (RPC `tool/call`
and `action/call`) and two paths for the model. They also had two sets of
checks, where the weaker set was a gap, not a feature. Asked "why both?", the
user settled on one concept.

## Decision

### 1. One concept: the tool

```
tool {
  name, description, input schema,   // what it is, what it takes
  handler,                           // what it does
  command?: "theme"                  // optional: a person can type /theme …
}
```

- An extension defines tools. `bash`, `read`, `write`, the theme toggle and
  spawning an agent are all tools.
- **"Action" is retired**, in code and docs: `ActionDef`, `ActionHandler`,
  `ctx.expose`, `ctx.private`, `ActionInfo`, RPC `action/call`, the Node SDK's
  actions.
- **A tool may carry a command.** Typing `/<command> <text>` calls the tool,
  with what follows the name parsed into its input. `ctx.command` as a
  separate registration goes away.

### 2. One path, one set of checks, whoever calls

The model, a person through a command, another extension, and a client all
call a tool through the tool registry's dispatch. Every call gets the same
checks:

- capability token (invariant 1);
- policy, including extension narrowing policies (decisions 0009, 0012);
- consent;
- audit;
- output budget.

The caller is the call's subject, so a rule or an audit line can tell the
person, an agent and an extension apart.

### 3. Every tool is visible to the model, for now

What the model is shown is part of **context building**: which tools, when,
and how that updates as the harness changes. It is deferred to its own
decision. Until then every registered tool is offered, subject only to the
existing offer filter.

### 4. What replaces the action-specific pieces

| Was | Becomes |
| --- | --- |
| `list_actions`, `call_action` (internal agent tools) | Removed: the model calls the tool itself |
| `ctx.call(ext, action, args)` | `ctx.call(tool, input)`, through the registry's dispatch |
| `ctx.command(name, description, action)` | The tool's `command` field |
| RPC `offers.actions`, `offers.commands`, `action/call` | The guest's tools (already on the wire) with their `command`; `tool/call` |
| Theme: actions `toggle`, `set`, `command`; command `/theme` | Tools `theme.toggle` (command `/theme toggle`), `theme.set`, `theme.show` (command `/theme`) |

`read_state` stays a core agent tool: state is not a call.

## Consequences

- One registry for everything callable. Commands are listed from the tools
  that declare one.
- A person's command is now audited and can meet consent, like the model's
  call. Toggling the theme is harmless, so the default rules must allow it
  without asking.
- A tool with a command must accept its command text: either a one-string
  schema, or a parser the tool declares. A mismatch fails at registration,
  naming the tool.
- `docs/reference/agent-tools.md` loses `list_actions` and `call_action`.
- The API break is additive for tools and removes actions. Actions existed
  only since plan 27 (unreleased), so no released extension depends on them
  (invariant 10).
- Ruled out: a callable thing that skips the tool checks; a second callable
  concept beside tools.

## Open questions

1. **Context building.** Which tools the model is offered, when, and how the
   offer updates mid-session. Deferred by the user to its own decision.
2. **Command text → input.** One string field by default. Whether a tool can
   declare a richer parse (positional arguments, flags) is left to the plan.
3. **Personas as skills** (discussion open). A skill that runs as an agent
   would be a tool too; this decision does not settle it.
