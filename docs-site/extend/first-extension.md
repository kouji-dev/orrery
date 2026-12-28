---
title: Write your first extension
section: Extend
order: 3
---

# Write your first extension

This page builds a small Node extension with one tool, tests it, and installs it. You need `orrery` and Node.js.

## Or start from a scaffold

`orrery ext new` writes a working extension in `./<name>`: its `orrery.toml` with a `[listing]`, one tool `hello` that greets, a test and a README.

```bash
orrery ext new word-count                 # Node: index.mjs, hello.mjs, test/hello.test.mjs
orrery ext new word-count --lang python   # main.py speaking the protocol itself, test/test_hello.py
orrery ext new word-count --lang rust     # a Cargo project on orrery-ext-sdk, its test in src/main.rs
node --test word-count/test/hello.test.mjs
orrery ext test ./word-count
orrery install ./word-count --link
```

The report it prints, and the README, give the commands for the language chosen: Rust builds first (`cargo build --release --manifest-path word-count/Cargo.toml`, then the executable copied beside `orrery.toml`).

**Limits**
- **A folder that exists is refused**, never overwritten; pick another name or move it aside.
- **The name is the extension id:** lowercase words joined by `-`, starting with a letter, 2 to 32 characters, never `orrery-…`. Anything else is refused with an example.
- **Three languages:** `node` (the default), `rust` and `python`. Another language speaks the protocol itself ([Without an SDK](without-an-sdk.md)).
- **The description is a placeholder** that passes the listing rules; replace it before you publish.
- **Nothing is built or installed.** Rust needs `cargo` and the SDK from crates.io; Python needs `python` 3.8 or newer on PATH; Node needs Node 20 or newer.

### A view instead of a tool

`orrery ext new <name> --view tsx` (or `--view rust`) writes an extension with one view for Orrery Desktop and no process: `orrery.toml` and `views/panel.tsx`. `orrery ext dev ./<name>` links it, and [Orrery Desktop](../use/desktop.md) shows it. How a view is written: [Views](views.md).

### Types for a view's editor

A view imports `@getorrery/app` and `@getorrery/app/ui`. The app provides both when it loads the view, so **a view needs nothing installed to run**. Types only help your editor:

- **From npm:** `pnpm add -D @getorrery/app` in the extension's folder gives the types of `@getorrery/app`, `@getorrery/app/ui` and `@getorrery/app/testing`. The package is for the editor and the tests only: `orrery ext pack` leaves `node_modules` out of an extension with no Node program.
- **No types:** write the view as it is. The editor marks the two imports, and `If` and `Each`, as unknown; `orrery ext dev` still compiles and loads it, and a mistake shows in the view's block (`orrery ext check` does not compile views).
- **Inside an Orrery checkout** (Orrery's own extensions, `harness/extensions/views/*`): `"@getorrery/app": "workspace:*"` in `package.json`, and in `tsconfig.json` `"jsx": "preserve"`, `"jsxImportSource": "nsh"` and the stand-in declarations of nsh in `include`:

```json
{
  "compilerOptions": { "strict": true, "noEmit": true, "skipLibCheck": true, "moduleResolution": "bundler", "jsx": "preserve", "jsxImportSource": "nsh" },
  "include": ["views", "../../../clients/app-sdk-ts/types/nsh.d.ts"]
}
```

- **Outside the checkout, with access to it:** `pnpm add -D link:<checkout>/harness/clients/app-sdk-ts`, and the same `tsconfig.json` with `<checkout>/harness/clients/app-sdk-ts/types/nsh.d.ts` in `include`.

**Limits**
- **The npm version follows harness releases:** an API newer than the published `@getorrery/app` is not in its types yet; the app you run may already have it.
- **The npm package has no JSX declarations for nsh:** the stand-in `types/nsh.d.ts` is in the checkout only, so outside it the editor may still mark JSX tags as unknown.
- **The stand-in types are loose:** nsh's component props are `any`, so a wrong prop is caught only when the app compiles the view.
- **A linked package follows the checkout,** not the app you run: after an Orrery update the two can disagree on a name until you pull.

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
import { defineExtension } from "@getorrery/ext";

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

You do not install `@getorrery/ext` yourself: the SDK travels inside the `orrery` binary, and the host puts it in `node_modules/@getorrery/ext` beside your extension before starting it.

Three things to notice:

- **`requires: ["read"]` is per tool.** Without a `read` grant, `count_files` is disabled (never offered to the model) and `greet` keeps working.
- **No `fs`, no `child_process`.** Files, processes and the network come through `ctx`: `ctx.fs`, `ctx.proc`, `ctx.net`, `ctx.creds`. Each call is checked by the policy engine, budgeted, cancellable and audited.
- **`ctx.ui.table(...)` describes a table; it does not draw one.** Every client draws it its own way, and `--json` emits it as data.

## 3. Test it

![Test and install your first extension](../media/first-extension.mp4)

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
| `ctx.fs.list(path, { recursive, limit })` | What is under a folder. A path this call may not read is not named. Rejects when the folder is not there or is a file. |
| `ctx.fs.read(path, { limit, offset })` | At most `limit` bytes, from byte `offset`: `{ text, eof, total }`, and `bytes_b64` with the exact bytes when a piece is not whole text, as when it ends inside a character. |
| `ctx.fs.write(path, text, { atomic })` | All or nothing by default; reverted if the call is cancelled. |
| `ctx.proc.run(program, args, { cwd, timeoutMs, own })` | Run a program, contained and time-limited. A command an agent asked for is asked by default. Pass `own: true` (Rust: `SpawnRequest::own()`) only for your extension's own machinery, such as the CLI it wraps: with `spawn` declared and accepted at install, that start is not asked, until the person's rules name commands: then it is asked like the others, and refused where only named commands may run. A `cwd` outside the workspace needs a rule that names the folder or allows every command, and a network path is refused ([permissions](../use/permissions.md)). Output ends at the call's ceiling (`truncated`), and the program then finds its pipe closed. In Rust, `both_ends: true` on the `SpawnRequest` keeps the first and the last part with a line between them, and the program's own exit code: for text a model or a person reads, not for a parser. |
| `ctx.net.fetch(url, { method, headers, body })` | One HTTP request, policy-checked. |
| `ctx.creds.get(name)` | A named credential. |
| `ctx.ui.table` · `.text` · `.markdown` | Describe a surface. There is no `.chart`, `.raster` or `.image`: write those as objects ([surface kinds](placements.md#surface-kinds)). |
| `ctx.budget` | What the call may use. `result_bytes` is how large its result may be, as JSON, before the model gets only part of it: size a page to it. Absent on an Orrery before 0.6. |
| `ctx.config` · `ctx.config.get(key)` | The extension's `[extensions.<id>]` table, live; `get` reads one key. |
| `ctx.agents.spawn({ task, name, tools, model, maxTurns, attached, … })` | Start an agent under the calling one; answers its id. |
| `ctx.agents.join(id)` | Wait for one of its agents to end; answers its report. When the call is cancelled or cut at its limit, the agent goes on and its report goes to the agent it works for ([sub-agents](../use/sub-agents.md)). |
| `ctx.agents.children()` · `.inspect(id)` · `.message(id, text)` · `.stop(id)` | The agents it spawned, and only those. `message` answers `{ to, mode, asAsked, resumed? }`: `resumed` is why the agent had stopped, when the message started it again. It rejects for one that was stopped: only the person continues it. |
| `ctx.person.ask(question, choices?)` | Ask the person; answers their answer. Rejects in a non-interactive run (`orrery run -p`). |
| `ctx.person.ask(question, { kind: "confirm", detail })` | Ask for a kind of answer: `choose { choices, many }`, `confirm`, `text { placeholder, multiline }`, `form { fields }`. |
| `ctx.model.complete({ prompt, system, model, maxOutputTokens }, { onEvent })` | One completion through the host, no tools: the caller's model unless `model` names `"session"`, `{ config: key }`, `{ role }` or `{ named }`. Answers `{ text, model, usage, … }`; `onEvent` streams it. `ctx.model.list()` lists what it may name. |
| `ctx.session.info()` · `.read({ limit })` · `.append(text)` | What session this is; its messages since the last compaction; a message the model sees from the next pass. |
| `ctx.run.send(text, { target })` · `ctx.run.status()` | Send input to the run (`steer`, `queue`, `inject`), shown as the extension's; the run's state. |
| `ctx.timer.set(ms, tag)` · `.cancel(id)` | A timer the host holds; `onTimer(tag, host)` in the definition runs when it fires. |
| `ctx.tools.hide(globs)` · `.show(globs)` | Hide tools from this session, or lift its own hides. |
| `ctx.ui.notify(text, level)` · `ctx.ui.status(key, text)` | The host's own toast, and one segment of its status line, labelled with the extension. |
| `ctx.ui.show({ id, placement, surface, fallback?, title? })` · `ctx.ui.hide({ id })` | Place a surface in the thread's band, a pane or the footer, or take it away ([Show things: placements](placements.md)). |
| `ctx.signal` | An `AbortSignal` that fires when the call is cancelled. |

A denied call throws `BrokerDenied`. Catch it if the tool can do something better; otherwise let it through and the client shows a `denied` outcome.

A tool may also carry a command a person types: `tools: { toggle: { command: "theme toggle", run } }`.

## Hooks

An extension can also answer the host at points of the loop, as fields of the definition. A `tool.before` gate that refuses a force-push:

```js
export default defineExtension({
  interceptors: {
    "tool.before": {
      name: "no-force-push",
      mode: "gate",                 // allow or deny; "rewrite" may change the input
      tools: ["builtin.bash"],      // the host asks only for these calls
      run: ({ input }) => (/push .*--force/.test(input.command) ? { deny: "push a new branch instead" } : null),
    },
  },
  contextSections: [{ name: "recap", fromState: "recap" }], // a state key shown each pass, no call
  async onTimer(tag, host) {
    await host.run.send(`timer ${tag} fired`, { target: "queue" });
  },
});
```

A `contextBuilder` may answer the top of the prompt, and a `compactor` the top after a compaction: [`node-review-mode`](context-and-memory.md#replace-the-top) shows both. Seeing or changing calls needs `[requires] intercept = ["tool.before:builtin.bash"]`. The other hooks — `driver`, `contextBuilder`, `memory`, `compactor`, `toolSelector`, `mcpConnector`, `subscribes` with `onEvent` — follow the same shape; the SDK's README lists what each is given and answers. The worked example is `harness/extensions/examples/node-every-call`; a `driver` with a gate and a context section that change the flow is [`node-plan-act-verify`](the-loop.md#change-the-flow-plan-act-verify).

## Other languages

Only the `runtime` line and the binding change:

- **Any program:** `runtime = "process"` and a `[process]` table naming the command.
- **Rust, as a process:** `runtime = "process"` with the `orrery-ext-sdk` crate and `fn main() { orrery_ext_sdk::serve(MyExtension::default()) }`. The same calls under Rust names: `ctx.agents_handle()` for spawn, join and the rest, `ctx.ask_person(question, choices)`, and `orrery_ext_sdk::config()` / `config_get(key)` for the configuration.

The worked examples, one per runtime, are in [`harness/extensions/examples`](https://github.com/kouji-dev/orrery-releases/tree/main/examples).

## Next

- [Manifest reference](manifest.md)
- [Publish an extension](publish.md)
