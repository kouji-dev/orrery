# 0010 · Declaring an extension is one line; it registers what it offers at runtime

**Status.** accepted — settled with the user on 2026-09-26; the open questions below are not
**Date.** 2026-09-26
**Amends.** `plans/06-extension-host.md` (`[provides]` is no longer the contract); `plans/19-extension-seams.md`; `plans/21-onboarding-and-model-switching.md` (the `Command` registry opens to extensions); decision [0003](0003-config-is-the-setup.md) (adds a per-extension table)

## Context

Today an extension's package manifest (`orrery.toml`) lists what it offers in
`[provides]` — 12 collections and 4 singletons
(`orrery-ext-api/src/manifest.rs:342-363`). Only tools and providers are
checked against what the code hands over (`orrery-host/src/host.rs:134`); the
rest is wired by hand in the facade or not consumed. Over RPC only tools cross
the boundary (`orrery-host-rpc/src/protocol.rs:99-107`). There is:

- no per-extension settings table in `config.toml`;
- no extension state, no actions, no call from one extension to another;
- no per-registration disposer — unload marks tools `Dead`, the registry has
  no remove (`orrery-host/src/unload.rs:97`);
- no way for an extension to add a command: the eight built-ins are hard-coded
  (`orrery-cli/src/flows/commands.rs:53-85`).

The user's direction: keep declaring an extension simple, and let it register
what it exposes at runtime — the same registry pattern as tools.

## Decision

### 1. `config.toml` declares an extension and its parameters, nothing more

```toml
[extensions.theme]              # declared, so it loads
default = "graphite"            # its own parameters, if it has any

[extensions.subagents]
max_depth = 2
max_children = 3
```

No list of what it exposes, uses or shares. Parameters are keys like any other
(decision 0003): settable by hand, reachable from a command or a flow.

### 2. The extension registers everything it offers, at runtime

```rust
async fn activate(ctx: &ExtCtx) -> Result<()> {
    let cfg: ThemeConfig = ctx.config()?;                     // typed; a bad key fails here, naming it
    let current = ctx.state.shared("current", cfg.default)?;  // shared state
    let recent  = ctx.state.private("recent", vec![])?;       // private state
    ctx.actions.expose("toggle", Toggle { current })?;        // exposed action
    ctx.actions.private("reload", Reload)?;                   // only the extension itself
    ctx.tools.register(...)?;  ctx.commands.register(...)?;  ctx.ui.register_element(...)?;
    Ok(())
}
```

- One registry per kind — tools, providers, commands, elements, prompt
  sections, routers, drivers, agent definitions, policies, actions, state —
  filled at runtime through `ExtCtx`.
- **Every registration returns a disposer.** Unloading an extension undoes all
  of them; hot reload is unload then load.
- The same calls exist on the wire, so an out-of-process extension registers
  the same way (the RPC `LoadReply` grows beyond tools).

### 3. Extension state: private and shared

- **Private** state is the extension's own. **Shared** state is readable by
  other extensions and agents, with a visibility of `run` or `public`.
- The extension is the only writer; others read or watch. A write of the wrong
  type fails, naming the key.
- Every write is a session entry (0006's `ext.state`), so replay, attach and
  resume show the same state.
- Runtime facts only. A choice the user makes is a config key (decision 0003):
  the theme extension's `toggle` writes the theme key, and the host re-renders.

### 4. Actions: private and exposed

An **exposed action** is one declared operation with typed arguments, surfaced
everywhere it is allowed:

| Caller | How |
| --- | --- |
| An agent | `list_actions()` / `call_action(ext, action, args)` (decision 0008 §4) |
| The person | A slash command or a key binding the extension registers |
| Another extension | `ctx.extensions.get("theme").call("toggle", args)` |
| A client | A wire call |

Every call passes the policy and is audited. A wrong argument fails, naming
the field. **Example:** "toggle the theme" → the main agent calls
`call_action("theme", "toggle", {})` → the extension writes the theme key →
every client redraws.

### 5. Discovering what is registered

Nothing in a file lists what an extension offers, so the live registry is
inspectable: `orrery ext show <name>` lists its tools, commands, actions,
state keys and elements, and `list_actions()` gives agents the same view.

### 6. Tool arguments resolve in layers; a config value is a cap

When an extension's tool is called with arguments the model took from the
person's words ("split it, max 2 agents, small model"), each setting resolves:

1. the tool call's argument;
2. else the extension's config value;
3. else the extension's own choice (by task, or inherited from the parent).

A **config value is a cap**. A request above it is refused and **stops the
run** with `LimitExceeded` (decision 0008 §1), naming the key and the file:

```
✗ Stopped: asked for 5 sub-agents, the limit is 3
  set by [extensions.subagents] max_children in ~/.orrery/config.toml
  raise it there, or ask for 3 or fewer
```

Core's own ceilings apply on top, whatever the extension does. Each resolved
value is recorded with where it came from.

## Consequences

- `ExtCtx` gains the registries, `state`, `actions`, `extensions`, `config`;
  `NativeExtension` and the RPC protocol grow to carry them (plan 20's T3).
- `[provides]` becomes optional and informational; an old manifest stays
  valid, so the API major does not move (invariant 10).
- The top-level `extensions = ["a", "b"]` array read by discovery
  (`orrery-config/src/discover.rs:20-64`) cannot coexist with
  `[extensions.<id>]` tables in TOML. The tables replace it; an empty table
  declares an extension with no parameters. The array is still read for one
  release, with a warning that shows the table to write instead.
- `CommandRegistry` accepts extension commands.
- `orrery ext show` is new; `orrery ext list` shows declared vs loaded.

## Open questions

1. **What an extension may touch.** Proposed: keep `[requires]` static in the
   package manifest, so install-time review (the grant diff, plan 15) still
   sees it; everything an extension *offers* is registered at runtime.
2. **Registering after `activate`.** May an extension register new actions
   later? Then an agent's action list changes mid-run.
3. **Overriding a cap.** Letting the person exceed a configured cap through a
   permission prompt — parked by the user for later.
4. **Actions, commands and tools as one primitive.** A slash command and a tool
   could be surfaces of an action. Bigger change; not decided.
5. **Naming.** The user says "plugin"; code and docs say "extension". This
   decision keeps "extension".
