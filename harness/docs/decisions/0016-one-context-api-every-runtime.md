# 0016 · One context API, every runtime

**Status.** accepted — settled with the user on 2026-09-26
**Date.** 2026-09-26
**Amends.** decision [0015](0015-watching-extension-state.md) §2 (superseded: clients no longer watch through the UI document) and its open question 2 (answered: watching over RPC); decision [0010](0010-extensions-register-at-runtime.md) §3

> **Amended by decision [0073](0073-the-context-api-lists-every-call.md):** `context-api.json` lists every call between host and extension, the host's own calls included.

## Context

Decision 0015 gave native Rust extensions `ctx.watch(ext, key, on_change)`.
Clients followed extension state differently: the host copied every public
key into the UI document (`UiDoc.ext`), and a client read it from there.
Nothing called `ctx.watch` in the product.

The user's point: the context API is the plugin contract, and a client is a
plugin (declared in `[ui.<id>]`, its own process). Rust, Node or any other
runtime must have the **same** context API, and a client subscribes itself —
it is not pushed everything. A watch should also give back a way to stop it.

## Decision

### 1. The context API is one list of calls

`harness/protocol/context-api.json` lists the calls, with who may make them:

| Call | Extension | Client | Does |
| --- | --- | --- | --- |
| `state.get` | ✓ | — | read one of its own state keys |
| `state.set` | ✓ | — | write one of its own state keys |
| `state.watch` | ✓ | ✓ | watch one key of one extension: its value now, then every change |
| `state.unwatch` | ✓ | ✓ | stop a watch |

A client never writes state (invariant 2), so it has no `state.get`/`set`:
it reads through the document and writes through intents, as before.

**Every binding has a test that fails when it lacks a call the file lists.**
Adding a call means adding it to the file, and then to every binding.

### 2. `watch` is the same call everywhere, and returns its unsubscribe

| Runtime | Call | Unsubscribe |
| --- | --- | --- |
| Rust, native extension | `ctx.watch(ext, key, on_change)` | the `Disposer` it returns: `dispose()` (or dropping it) |
| Node extension (`@orrery/ext`) | `await ctx.watch(ext, key, onChange)` on the action and tool context | the `stop()` it resolves to |
| TS client (`@orrery/client`, Ink) | `await session.watch(ext, key, onChange)` | the `stop()` it resolves to |
| Rust client (`orrery-client-host`, ratatui) | `watches.watch(control, ext, key, on_change)` | `watches.unwatch(control, handle)` |

- `on_change` is called with the value **at once**, then with each new value.
- A key that does not exist, or is another extension's private key, is
  refused, naming the key.
- A watch also ends without an explicit stop when the watcher goes away:
  - a native or Node extension unloads, or its connection closes;
  - a Rust client's renderer ends (`unwatch_all`);
  - an Ink `<App>` unmounts.

### 3. The wire

**RPC (host ↔ Node guest):**

- `state/watch {ext, key}` → `{watch, value}`
- `state/unwatch {watch}` → `{stopped}`
- The host notifies `state/changed {watch, ext, key, value}` down the guest's
  own connection.

**Client control wire (`POST /control`):**

- `state.watch {session, ext, key}` → `{watch, value}`
- `state.unwatch {session, watch}` → `{stopped}`
- Each change is an event `state.changed {watch, ext, key, value}`, which
  reaches clients as AG-UI `CUSTOM` `orrery.state.changed`.

**Limitation, stated:** the control wire has no identity per connection
(`POST /control` is a request/response, and the event stream is per session).
A `state.changed` event therefore goes to every client of the session. The
client that made the watch recognises its id; the others ignore it. A client
that disconnects without `state.unwatch` leaves its watch on the host until
the session ends. Routing to one attachment needs a connection id on the
control wire; not built.

### 4. The UI document no longer carries extension state

`UiDoc.ext`, the host's forwarding of public state into it, and the ops that
went with it are removed. A client that wants an extension's state watches it
(§2).

### 5. Ink and ratatui watch the theme

Both call `watch("theme", "current", …)` when they start:

- Ink from `<App>`, through its connection.
- Ratatui from its host loop, through `Control`.

When no theme extension is declared, the watch is refused, which means there
is no theme to follow; nothing is shown. The value reaches the same
`TODO(design)` hook as before (`follow_ext_theme` / `setExtTheme`); the
palette waits for the light theme's colours.

### 6. WASM

The WIT world has no extension state API at all (`state.get`/`set` included),
so WASM extensions have none of these calls yet. When state reaches WIT, all
four calls come with it, and the conformance file makes that checkable.

## Consequences

- `orrery-proto`: `Request::StateWatch` / `StateUnwatch`,
  `Event::StateChanged`; `UiDoc.ext` removed; protocol types regenerated.
- `orrery-agui`: `STATE_CHANGED` custom event.
- `orrery-cli`: `KernelControl::watch` / `unwatch`, answered on the control
  wire and through the in-process `Control`.
- `orrery-client-host`: `Control::watch` / `unwatch`, `Watches`.
- `orrery-host-rpc`: `state/watch`, `state/unwatch`, `state/changed`.
- `@orrery/ext`: `ctx.watch`. `@orrery/client`: `AguiSession.watch`.
- Ruled out: a client being sent state it did not ask for; a binding that
  silently lacks a call of the list.

## Open questions

1. **Per-connection routing** on the control wire (§3's limitation).
2. **Cycles** (0015 open question 1) — still deferred.
3. **A Node extension's `activate`**: today it watches from an action or a
   tool; a hook that runs once at load would let it watch from the start.
4. **`action.call` in every runtime**: native extensions can call another
   extension's action; Node guests and clients cannot yet. It joins the list
   when they can.
