# 0143 · The client runtime: `@getorrery/app`

**Status.** accepted · 2026-11-22 (the user, in session: "an equivalent of herdr runtime in js, that communicates with our orrery runtime")
**Date.** 2026-11-22
**Amends.** nothing (new); applies invariant [1](../vision.md) (a capability only through a token) and invariant
[11](../vision.md) (denial is a value) to views

## Context

- A view (decision 0142) needs the app's state, a way to run commands, and access to the machine its agent runs on.
- Herdr gives a mod `exec`, `readTextFile`, `watchFolder` and `run` with no check. Its `watchFolder` works only on
  the local machine, so remote mods poll.

## Decision

1. **A view imports `@getorrery/app`**, in four groups:

   | Group | Calls |
   |---|---|
   | State (reactive) | `agents()`, `tabs()`, `focused()`, `machines()`, `theme()`, `settings()` |
   | Commands | `run(name, args)`, `command(name, handler)`, `openTab(surface, props)` |
   | Machine | `exec(cmd, args, {cwd})`, `readTextFile(path)`, `writeTextFile(path, text)`, `listDir(path)`, `watch(path, onChange)` |
   | Extension | `call(method, params)`, `shared(key)`, `setShared(key, value)`, `notify(text)` |
2. **Machine calls go to the node of the machine the focused agent runs on**, as node requests `view.exec`,
   `view.read`, `view.write`, `view.list` and `view.watch`. Each carries the extension id and the surface id.
3. **The node checks every call against the extension's `[requires]`** (`spawn` for `exec`, `read` for read, list
   and watch, `write` for write) and the person's grant, then runs it. Anything undeclared is refused with the fix,
   and nothing runs.
4. **`watch` runs on the node**, so it works on a remote machine as on this one.
5. **`call` reaches the extension's own process** (when it has one) through the host's JSON-RPC (decision 0066).
6. **Types ship as the npm package `@getorrery/app`** (with `@getorrery/app/ui`, the nsh components re-exported and
   pinned) and a test double; the bridge itself is built into the app.

## Consequences

- The node gains the five `view.*` requests (plan 53, step A2).
- The names above are the extension API: invariant 10 (stable by rule) applies to them from their first release.

**Limits.**
- `exec` returns when the process ends (stdout, stderr, exit code), capped at 4 MiB of output; it is not a terminal.
- A watch reports that something changed under a path, not what; the view reads again.
- A machine that drops refuses every call with "not connected" until it returns.

## Open questions

- Streaming `exec` output to a view.
