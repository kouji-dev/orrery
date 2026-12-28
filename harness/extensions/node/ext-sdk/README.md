# `@getorrery/ext`

Write an Orrery extension in Node. The host starts `node index.mjs`, speaks
JSON-RPC over its stdio, and this package is the other half of that
conversation.

```js
import { defineExtension } from "@getorrery/ext";

export default defineExtension({
  tools: {
    impacted: {
      description: "Modules impacted by the current diff",
      input: {
        type: "object",
        properties: { since: { type: "string", description: "A git revision." } },
      },
      requires: ["spawn"],
      async run({ since = "HEAD~1" }, ctx) {
        const out = await ctx.proc.run("java", ["-jar", "bg.jar", "--since", since], {
          timeoutMs: 30_000,
        });
        return ctx.ui.table({
          columns: ["module", "reason"],
          rows: parse(out.stdout),
        });
      },
    },
  },
});
```

`defineExtension` both declares the extension **and** serves it: the host runs
your entry point and expects it to answer, so there is nothing else to call.
Pass `serve: false` (or set `ORRERY_EXT_NO_SERVE=1`) to get the definition back
without starting, which is how a test calls a tool directly.

## The threat model — read this one

**Stripping `fs` is a convenience, not a guarantee.**

`@getorrery/ext` ships a loader hook that makes `fs`, `fs/promises` and
`child_process` fail to resolve, with an error naming the brokered call to use
instead. An extension asks for it in its own manifest, because the host starts a
bare `node index.mjs`:

```toml
[process]
command = "node"
args    = ["--import", "@getorrery/ext/strip", "index.mjs"]
```

That it is opt-in is the honest shape for it. The hook exists to catch honest
mistakes and to make the brokered path the path of least resistance. It is
**not** a sandbox, and it must never be described as one:

- A Node extension runs as a child process of the harness, with **the harness's
  own OS privileges**. It can read whatever you can read and run whatever you
  can run.
- A determined extension gets around the hook trivially — a native addon,
  `process.binding`, a subprocess of its own, a `node` started without the
  `--import`. The hook stops mistakes, not intent.
- What a child process *does* buy is real: file descriptors and the harness's
  memory are genuinely out of reach, and a crashed guest degrades its extension
  instead of ending your session.
- The capability model is what constrains an extension that *does* go through
  the broker: `ctx.fs`, `ctx.proc`, `ctx.net` and `ctx.creds` are policy-checked
  per call, budgeted, cancellable and audited. Nothing that goes around them is.

**The wasm runtime (plan 14) is the one with a real boundary.** If you are
choosing a runtime because you do not trust the code you are running, choose
that one. If you are choosing Node because the extension is yours and you want
npm, you are choosing convenience — which is a fine thing to choose knowingly.

The same caveat is written into the host's own documentation
(`orrery-host-rpc`'s module docs) and the security docs. Three places, on
purpose: a caveat that lives in one file is a caveat somebody will not read.

## What a tool is given

`run(input, ctx)` gets the validated input and a context that is entirely
brokered. Nothing in it is a handle — there is no `open`, no `Child`, no socket
— because a handle, once given, cannot be budgeted, cancelled or audited.

| | |
|---|---|
| `ctx.fs.list(path, { recursive, limit })` | What is under a directory. A path this call may not read is **not named**. A recursive list skips `.git` and what `.gitignore` names (root and nested); a one-folder list shows everything. Rejects when the folder is not there or is a file. |
| `ctx.fs.read(path, { limit, offset })` | At most `limit` bytes, from byte `offset`: `{ text, eof, total }`, and `bytes_b64` when a piece is not whole text. There is no "read the whole file". |
| `ctx.fs.write(path, text, { atomic })` | All-or-nothing by default; reverted if the call is cancelled. |
| `ctx.proc.run(program, args, { cwd, timeoutMs })` | Contained, under the call's wall clock, output capped. |
| `ctx.net.fetch(url, { method, headers, body })` | One HTTP request, policy-checked. |
| `ctx.net.fetchStream({ method, url, headers, body }, { cred, signal })` | `{ status, headers, body }`; `body` is a `ReadableStream` of `Uint8Array`s (`for await` works). The host dials and signs with `cred` — `{ kind: "header", name, header, scheme? }` or `{ kind: "oAuth", name }`, a name, never a value. A break-off errors the body; aborting `signal` or `ctx.signal`, or cancelling the body, stops the host. |
| `ctx.creds.get(name)` | A named credential. |
| `ctx.ui.table / .text / .markdown` | **Describes** a surface; never draws one. |
| `ctx.signal` | An `AbortSignal` that fires on `$/cancel`. One call, not the connection. |
| `ctx.budget` | `{ wall_clock_ms, output_bytes, memory_bytes, result_bytes }`. `result_bytes`: what one result may be, as its JSON in bytes, before the model gets only part of it; absent on an older host. |
| `ctx.config` · `ctx.config.get(key)` | The extension's `[extensions.<id>]` table. Live: a change is seen by the next call. `get` reads one key. |
| `ctx.agents.spawn({ task, … })` · `.join(id)` | Start an agent (the Rust `AgentSpawnParams`, camelCase; `parent` defaults to the calling agent) → its id; wait for it → its report. |
| `ctx.person.ask(question, choices?)` · `ctx.person.ask(question, { kind, … })` | Ask the person → their answer. A kind (decision 0083): `choose { choices, many }`, `confirm { detail }`, `text { placeholder, multiline }`, `form { fields }`; JSON for `many` and `form`. Rejects in a non-interactive run or when they cancel. |
| `ctx.model.complete({ prompt \| messages, system, model, effort, maxOutputTokens, fallback }, { onEvent })` | One completion through the host, no tools (decision 0075) → `{ events, usage, model, fell_back?, text }`. `model`: `"caller"` (default), `"session"`, `{ config: key }`, `{ role }`, `{ named }`. `onEvent` gets each event as it streams. `ctx.model.list()` → the models it may name. |
| `ctx.session.info()` · `.read({ branch, after, limit })` · `.append(text, { shown })` | What session this is; its branch from the last compaction, paged (`{ messages, next? }`); an `ext.message` the model sees from the next pass → its entry id (decisions 0074, 0079). |
| `ctx.run.send(input, { target, shown, to })` · `ctx.run.status()` | Input to the run as a client sends it: `steer` (default), `queue`, `inject`; `shown`: `"message"`, `"hidden"`, `{ lead }` (decision 0078). Status → `{ state, pending }`. |
| `ctx.timer.set(afterMs, tag, { hold })` · `.cancel(id)` | A timer the host holds → its id; `onTimer(tag, host)` runs when it fires, starting a parked extension. |
| `ctx.tools.hide(globs)` · `.show(globs)` | Hide tools from this session's visible set, or lift its own hides → the visible set (decision 0082). |
| `ctx.ui.notify(text, level?)` · `ctx.ui.status(key, text?)` | The host's toast (`info`, `warn`, `error`) and one status-line segment, labelled with the extension; no text clears it (decision 0083). |
| `ctx.ui.show({ id, placement, surface \| a2ui \| declared, data?, fallback?, title? })` · `ctx.ui.hide({ id })` | Place a surface in a placement (`inline`, `footer`, `band`, `pane.left`, `pane.right`, `hidden`), or replace the one placed under `id`; `hide` removes it. Labelled with the extension. Refused, naming the rule, when the person or policy denies it (decision 0088). |
| `ctx.ui.a2ui(message)` · `ctx.ui.onAction(surfaceId?, handler)` · `a2ui.surface(…)`, `a2ui.set(…)` | Code mode (decision 0122): send one A2UI message for a surface it owns (`createSurface`, `updateComponents`, `updateDataModel`, `deleteSurface`), built with `a2ui`; hear A2UI's `action` (`{ name, surfaceId, sourceComponentId, timestamp, context }`) for each press that is not one of the host's events; `onAction` answers `stop()`. `ctx.ui.show` also takes `a2ui` (a `createSurface` body) or `declared` (`<ext>.<id>`) with `data`. The message and action types are A2UI's own, from `@a2ui/web_core/v1_0` (a dependency of this package). See docs-site `extend/components.md`. |
| `ctx.at` | Where it runs: `{ session, branch, turn?, agent }` (decision 0074). |
| `ctx.callTool("<ext>.<tool>", input)` | Another extension's tool (or its own) through the host, checked as a call by `ext:<id>`; a parked callee is started. Resolves to its value; a refusal throws `BrokerDenied`, anything else `ExtCallError` (`kind`: `no-such` with `hint`, `bad-argument` with `field`, `failed`). `ctx.call` stays this call's id. |
| `ctx.register(offers)` | Register more while loaded (`ext/register`): resolves to a disposer that unregisters all of it (`ext/unregister`). Lives as long as the process. |
| `ctx.dataDir` | A folder of its own for bigger files, made by the host; `null` if there is none. |

`defineExtension({ onConfigChanged(config) {} })` runs when the configuration
changes while the extension is loaded. Nothing else is inherited from the
host's environment: a secret reaches a guest only through `ctx.creds`.

What an extension offers has one shape, in its definition or in a later
`register`: `tools`, `state`, `agents`, `promptSections` (`{ name: text }`),
`views` (`ViewDecl`s), `policies` and `routers`. `onLoad({ register, call })`
runs once `ext/load` is answered, for registrations that are not a tool's.

Policies and routers (decision 0067). A policy written as data — a command
allowlist `{ agent, tool, patterns, written }` — is evaluated by the host on
every call with no round trip; prefer it. A policy written as a function
`({ agent, subject, tool, input }) => reason | undefined` is asked as
`policy/check`, and a router `({ from, to, mode, text, agents }) =>
"deliver" | "queue" | { redirect } | { reject }` as `router/route`. The host
waits 5 s: a policy that does not answer, throws or crashes **denies**; a
router that does not answer delivers as asked. Each one starts a parked
extension and costs a round trip per call, so keep them fast.

A denial comes back as a `BrokerDenied` — `catch` it if the tool has something
better to do than fail, and let it through otherwise: the SDK turns it into the
`denied` outcome every client already renders, rather than a crash.

## Hooks the host asks

Each is a definition field; the host asks it by name, and only for what its
filter matches. Every hook gets its arguments and a `host`: the calls above
(`session`, `model`, `run`, `timer`, `tools`, `ui`, `person`), plus `at`,
`agents`, `events`, `watch` and `config`. Arguments the SDK names are
camelCase; a payload the host hands through is the wire's JSON, so a rewrite
answers the shape it was given.

| Field | Asked as | Answers |
|---|---|---|
| `interceptors: { "tool.before" \| "tool.after" \| "context.build" \| "memory.recall" \| "provider.before": { name, mode, tools?, agents?, run(payload, host) } }` (one or an array per point) | `interceptor/run` | nothing (carry on), `{ deny: reason }`, `{ rewrite: payload }`, `{ handled: value }` (decision 0081). `mode` is `rewrite` (chained) or `gate` (allow/deny, fails closed). |
| `rules: [{ t: "refuse", tools, reason } \| { t: "default", tool, pointer, value }]` | no call | applied by the host in process. |
| `driver: { name, afterTask({ last, tasks }, host) }` | `driver/afterTask` | the next input (text), or nothing and the run ends (decision 0078). |
| `contextBuilder: { name, build(view, host) }` | `context/build` | edits: `{ t: "omit" \| "replace" \| "insert", … }` (decision 0080). |
| `contextBuilder: { name, everyTurn?, top({ reason, agent, sections, focus, summary }, host) }` | `context/top` | the top's sections, or nothing to keep them (decision 0115). Both `build` and `top` are optional. |
| `contextSections: [{ name, fromState } \| { name, render(host) }]` | none (from state) or `context/section` | text for this pass, or nothing. |
| `memory: { name, save, search, forget, recall? }` | `memory/*` | an id; entries; nothing; entries. |
| `compactor: { name, compact({ plan, upto, focus, instructions }, host) }` | `compactor/compact` | the kernel's `Compacted`. |
| `toolSelector: { name, select(visible, host) }` | `tools/select` | `{ declared, searchable }` (decision 0082). |
| `mcpConnector: { name, connect, tools, call, prompts?, resources?, disconnect? }` | `mcp/*` | a link; tools; a value or outcome (a throw is `failed`) (decision 0084). |
| `subscribes: [kinds]`, `onEvent(received, host)` | — | the host starts it when a session opens; `onEvent` gets each event of those kinds. |
| `onTimer(tag, host)` | `timer/fired` | — |

A hook that would fail when first asked (no `mode`, an unknown point, a
missing function, a section with neither `fromState` nor `render`) is refused
by `defineExtension`, saying what to write. `onLoad` gets the same `host`
beside `register` and `call`. `harness/extensions/examples/node-every-call/`
uses a model call, `run.send`, the session, a `tool.before` gate, a context
section from state, a timer and a confirm.

## Structures in code

`catalog` builds a structure over the catalog `orrery/1` for
`ctx.ui.show({ structure })`; `bind` builds its bindings (decision 0092 §2).
The result is plain JSON.

```js
import { bind, catalog as c } from "@getorrery/ext";

const ci = c.box({ title: "CI" }, [
  c.text(bind.fmt("${/failed} failed")),
  c.table({
    columns: ["Job", "Took"],
    rows: bind.each("/runs", (row) => [row.data("/name"), row.data("/ms", { format: "duration" })]),
  }),
  c.button({ label: "Rerun", action: "rerun", visible: bind.gt("/failed", 0) }),
]);
await ctx.ui.show({ id: "ci", placement: "pane.right", structure: ci, data: { failed: 0, runs: [] } });
```

- `c.<id>(props)` for all 32 ids; `row`, `column`, `box` take `(children)` or
  `(props, children)`, `collapsible` `(props, children)`; `text`, `heading`,
  `badge`, `markdown`, `divider`, `code` take their main value first.
- `bind.data(ptr, {format, ...ops})`, `bind.each(ptr, template | (b) => template)`,
  `bind.when(cond, then, else?)`, `bind.eq/ne/gt/ge/lt/le/in/empty(ptr, value)`,
  `bind.all(...)`, `bind.any(...)`, `bind.fmt(string)` (returns it: `${…}` is
  already bound in any string).

Limits:

- Checked only by the types (TypeScript, or `// @ts-check`): a wrong id or
  prop, a missing required prop, a pointer without `/`, an unknown format.
  Plain JavaScript passes anything through and the host refuses it, naming the
  JSON path.
- The types are written by hand from `harness/protocol/protocol.d.ts` (this
  package ships without `@getorrery/protocol`); a new catalog prop needs them
  updated.
- Data is not checked here: a missing pointer or a number in a text prop is the
  host's refusal when it binds.

Full page: docs-site `extend/components.md#code-mode-build-the-structure`.

## What a tool returns

Whatever is easiest, in this order:

- a **surface** from `ctx.ui.*` → an `ok` outcome showing it;
- a plain value → an `ok` outcome carrying it (plus the last surface described);
- an **outcome** built by hand with `outcome.ok / .failed / .denied / .truncated`
  when you want to say exactly which it is;
- a **throw** → `failed`, unless the call was cancelled, in which case
  `cancelled`.

## Testing without a harness

```js
import { defineExtension } from "@getorrery/ext";

const ext = defineExtension({ serve: false, tools: { /* … */ } });
const answer = await ext.tools.impacted.run({ since: "HEAD~2" }, fakeCtx);
```

For the real thing — the real ledger, the real denials — use `orrery ext test`,
which loads the manifest and runs the extension against the mock broker the
harness itself ships. No model, no network.

## Also see

- `harness/docs/plans/06-extension-host.md` — the contract this implements.
- `harness/docs/plans/18-writing-an-extension.md` — the walk-through.
- `harness/extensions/examples/node-hello/` — a worked example.
- `harness/extensions/examples/node-every-call/` — every plan 40 call and a hook.

## Writing a client

A package can also ship a terminal UI (`[[provides.clients]]`, plan 36). The host
starts it, names the channel in `ORRERY_ENDPOINT` and a one-time secret in
`ORRERY_TOKEN`, and the client speaks `orrery-client/1`:

```js
import { defineClient } from "@getorrery/ext";

export default defineClient({
  draws: ["toast"],                      // every element id it draws (the manifest's `draws` is the default)
  async run(client) {
    await client.submit("hello");
    for await (const frame of client.frames()) draw(frame);   // AG-UI events, in order
  },
});
```

`client.submit / cancel / consent / intent / uiIntent / command / reattach`
are the `control/*` calls; `client.watch(ext, key, onChange)` is `state/watch`.
A call outside the manifest's `[grants] client` rejects with the grant named.
`connect()` is the same channel without the wrapper. TypeScript clients use
`connectClient` from `@getorrery/client`.
