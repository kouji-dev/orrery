# 0015 · Extensions and clients watch an extension's state

**Status.** accepted — settled with the user on 2026-09-26; the open questions below are not
**Date.** 2026-09-26
**Amends.** decision [0010](0010-extensions-register-at-runtime.md) §3 (others could read shared state, not follow it); the theme extension's command (`/toggle-theme` becomes `/theme [toggle]`); the clients' own `/theme` (it yields to an extension's)

## Context

Decision 0010 gave extensions shared state that others may **read**. To
follow a change, a reader would have to poll. The theme extension toggles
light and dark, but nothing can react when it does, and the clients — which
draw the theme — never hear of it.

The user's direction:

- `/theme` says the theme as text (`dark`, `light`), and `/theme toggle`
  switches it by changing the extension's state.
- Ink and ratatui rely on that state: they subscribe to it and redraw.
- So extensions need a way to subscribe to another extension's state, **one
  key of one extension per subscription**, by the extension's name.
- Cycles (A watches B, B writes because of it, …) are to be dealt with later.
- The light theme's colours come from the design later. Until then a client
  hooks the change with a placeholder.

## Decision

### 1. An extension watches one key of one extension

```rust
ctx.watch("theme", "current", Arc::new(|v| { /* v is the new value */ }))?.keep();
```

- One watch is one `(extension, key)`. Watching several keys means several
  watches.
- The watcher is told the value **at once**, then every value written after.
- A private key is its own extension's only: another extension's watch on it
  is refused, as a read is (`NoState`). A key that does not exist is refused.
- A watch returns a disposer (decision 0010 §2). Unloading the watching
  extension removes its watches.
- A watcher runs on the writer's thread. It must be short, and must not write
  back into the key it watches.

### 2. Clients watch through the document

> **Superseded by [decision 0016](0016-one-context-api-every-runtime.md):** clients call the same `watch` as extensions, over the control wire; `UiDoc.ext` is removed.

- The host mirrors every **public** state key into the UI document, as
  `ext.<extension>.<key>` (`UiDoc.ext`).
- The document carries the values at declaration, and each later write as
  one RFC 6902 op (`/ui/ext/theme/current`).
- A client follows a key by reading it from its document when the document
  changes. No new wire request: the document is already the contract every
  client implements (decision 0002).
- Private and `run`-visible keys are not mirrored.

### 3. The theme extension

- `/theme` → `theme: dark`. `/theme toggle` → `theme is now light`. Anything
  else → an error saying to type `/theme` or `/theme toggle`.
- The same action is exposed (`command`), beside `toggle` and `set`.
- `current` is public, so clients see it.

### 4. A client's own command yields to the host's

Ratatui and Ink each had a client-side `/theme` (the palette picker) and
`/cost`. When the host publishes a command of the same name — an extension
registered it — the host's runs, and the client's does not intercept it. The
picker stays reachable from ctrl+k → `ui.theme`.

### 5. Clients hook the theme, the palette waits for the design

Both clients keep the theme extension's `current` (`ext_theme()` /
`extTheme()`). The palette does not change yet: a `TODO(design)` at the hook
marks where `light` / `dark` map to palettes once the design has the light
theme's colours.

## Consequences

- `ExtRegistry` gains `watch`, `public_state` and `is_public`; `ExtCtx` gains
  `watch`.
- `UiDoc` gains `ext`; the protocol types are regenerated.
- `/toggle-theme` is gone; `/theme [toggle]` replaces it.
- Ruled out: polling for state; clients reading private state; a client
  command shadowing an extension's.

## Open questions

1. **Cycles.** A watcher that writes, causing another watcher to write back.
   Deferred by the user. A depth guard, or refusing a write from inside a
   watcher to the key being watched, are the candidates.
2. **Watching over RPC.** A Node extension cannot watch yet; the RPC protocol
   needs a `state/watch` request and a notification.
3. **The light palette.** Waits on the design. Then `light` / `dark` pick the
   palettes, and `ORRERY_THEME`, the picker and the extension need one order
   of precedence.
4. **Watching when a key appears.** A watch on a key not yet registered is
   refused today. Whether it should wait for the key instead is not decided.
