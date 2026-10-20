---
title: Write your first extension
section: Extend
order: 3
---

# Write your first extension

This page builds a small Node extension with one tool, tests it, and installs it. You need `orrery` and Node.js.

## 1. Declare it

Make a folder and write its manifest, `hello/orrery.toml`. The manifest is the contract: nothing outside it is available at runtime.

```bash
mkdir hello
```

```toml
[extension]
api     = "orrery-ext/1"
name    = "hello"
version = "0.1.0"
runtime = "node"

[provides]
tools = ["greet", "count_files"]   # → hello.greet, hello.count_files

[requires]
read = ["$WORKSPACE/**"]           # count_files lists the workspace
```

## 2. Implement it

`hello/index.mjs`:

```js
import { defineExtension } from "@orrery/ext";

export default defineExtension({
  tools: {
    greet: {
      description: "Say hello to someone.",
      input: {
        type: "object",
        properties: { name: { type: "string", description: "Who to greet." } },
        required: ["name"],
      },
      async run({ name }, ctx) {
        return ctx.ui.text(`hello, ${name}`);
      },
    },

    count_files: {
      description: "How many files are under a directory.",
      input: {
        type: "object",
        properties: { path: { type: "string" } },
        required: ["path"],
      },
      requires: ["read"],
      async run({ path }, ctx) {
        const listing = await ctx.fs.list(path, { recursive: true, limit: 1000 });
        const files = listing.entries.filter((e) => !e.is_dir);
        return ctx.ui.table({ columns: ["what", "count"], rows: [["files", files.length]] });
      },
    },
  },
});
```

You do not install `@orrery/ext` yourself: the SDK travels inside the `orrery` binary, and the host puts it in `node_modules/@orrery/ext` beside your extension before starting it.

Three things to notice:

- **`requires: ["read"]` is per tool.** Without a `read` grant, `count_files` is disabled (never offered to the model) and `greet` keeps working.
- **No `fs`, no `child_process`.** Files, processes and the network come through `ctx`: `ctx.fs`, `ctx.proc`, `ctx.net`, `ctx.creds`. Each call is checked by the policy engine, budgeted, cancellable and audited.
- **`ctx.ui.table(...)` describes a table; it does not draw one.** Every client draws it its own way, and `--json` emits it as data.

## 3. Test it

```bash
orrery ext test ./hello
```

This runs the extension against the mock broker that ships in the binary: the same ledger and the same denials as a real session, with no model and no network.

## 4. Install it

For development, link the folder so your edits apply without reinstalling:

```bash
orrery install ./hello --link
orrery ext show hello
```

Then ask for it in a session:

```bash
orrery run -p "Use hello.greet to greet Ada"
```

A linked install is always unpinned and marked `Development` in the ledger.

## What `ctx` offers

| Call | What it does |
|---|---|
| `ctx.fs.list(path, { recursive, limit })` | What is under a folder. A path this call may not read is not named. |
| `ctx.fs.read(path, { limit, offset })` | At most `limit` bytes. |
| `ctx.fs.write(path, text, { atomic })` | All or nothing by default; reverted if the call is cancelled. |
| `ctx.proc.run(program, args, { cwd, timeoutMs })` | Run a program, contained and time-limited. |
| `ctx.net.fetch(url, { method, headers, body })` | One HTTP request, policy-checked. |
| `ctx.creds.get(name)` | A named credential. |
| `ctx.ui.table` · `.text` · `.markdown` | Describe a surface. |
| `ctx.signal` | An `AbortSignal` that fires when the call is cancelled. |

A denied call throws `BrokerDenied`. Catch it if the tool can do something better; otherwise let it through and the client shows a `denied` outcome.

A tool may also carry a command a person types: `tools: { toggle: { command: "theme toggle", run } }`.

## Other languages

Only the `runtime` line and the binding change:

- **Rust, sandboxed:** `runtime = "wasm"` with the `orrery-guest` crate.
- **Any language with WebAssembly:** `runtime = "wasm"` with `wit-bindgen` and the published `.wit`.
- **Any program:** `runtime = "process"` and a `[process]` table naming the command.

The worked examples, one per runtime, are in [`harness/extensions/examples`](https://github.com/kouji-dev/orrery/tree/main/harness/extensions/examples).

## Next

- [Manifest reference](manifest.md)
- [Publish an extension](publish.md)
