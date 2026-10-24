# `@orrery/ext`

Write an Orrery extension in Node. The host starts `node index.mjs`, speaks
JSON-RPC over its stdio, and this package is the other half of that
conversation.

```js
import { defineExtension } from "@orrery/ext";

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

`@orrery/ext` ships a loader hook that makes `fs`, `fs/promises` and
`child_process` fail to resolve, with an error naming the brokered call to use
instead. An extension asks for it in its own manifest, because the host starts a
bare `node index.mjs`:

```toml
[process]
command = "node"
args    = ["--import", "@orrery/ext/strip", "index.mjs"]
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
| `ctx.fs.list(path, { recursive, limit })` | What is under a directory. A path this call may not read is **not named**. |
| `ctx.fs.read(path, { limit, offset })` | At most `limit` bytes. There is no "read the whole file". |
| `ctx.fs.write(path, text, { atomic })` | All-or-nothing by default; reverted if the call is cancelled. |
| `ctx.proc.run(program, args, { cwd, timeoutMs })` | Contained, under the call's wall clock, output capped. |
| `ctx.net.fetch(url, { method, headers, body })` | One HTTP request, policy-checked. |
| `ctx.net.fetchStream({ method, url, headers, body }, { cred, signal })` | `{ status, headers, body }`; `body` is a `ReadableStream` of `Uint8Array`s (`for await` works). The host dials and signs with `cred` — `{ kind: "header", name, header, scheme? }` or `{ kind: "oAuth", name }`, a name, never a value. A break-off errors the body; aborting `signal` or `ctx.signal`, or cancelling the body, stops the host. |
| `ctx.creds.get(name)` | A named credential. |
| `ctx.ui.table / .text / .markdown` | **Describes** a surface; never draws one. |
| `ctx.signal` | An `AbortSignal` that fires on `$/cancel`. One call, not the connection. |
| `ctx.budget` | `{ wall_clock_ms, output_bytes, memory_bytes }`. |
| `ctx.config` | The extension's `[extensions.<id>]` table. Live: a change is seen by the next call. |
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
import { defineExtension } from "@orrery/ext";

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

## Writing a client

A package can also ship a terminal UI (`[[provides.clients]]`, plan 36). The host
starts it, names the channel in `ORRERY_ENDPOINT` and a one-time secret in
`ORRERY_TOKEN`, and the client speaks `orrery-client/1`:

```js
import { defineClient } from "@orrery/ext";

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
`connectClient` from `@orrery/client`.
