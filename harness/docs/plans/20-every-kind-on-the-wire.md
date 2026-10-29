# 20 · Every kind on the wire — `native` becomes packaging, not privilege

**Goal.** Every contribution kind reaches the kernel **over the extension protocol**, so a first-party extension can ship as an ordinary installed one. When this is done `register_native` is deleted, `runtime = "native"` is a performance choice rather than the only route, and a provider somebody wrote this morning is installed, pinned, removed and superseded exactly like ours.

*Amended by [decision 0066](../decisions/0066-every-extension-is-a-process.md): every extension
runs in its own process behind a supervisor. T1–T6 continue in
[plan 39](39-every-extension-a-process.md). T4's answer: the session store stays as it is for
now. Open question 1 is measured there. Open question 3: ratatui is a process. Open question 4 is
re-asked there.*

**Covers.** The extensibility objective at the *distribution* layer. [`19`](19-extension-seams.md) made a contribution declarable and readable **in process**; this makes it readable **across one**.

**Crates.** `orrery-host-rpc` (the wire), `orrery-ext-api` (what a guest implements), `orrery-harness` (loses `register_native`), and every `extensions/crates/*` that stops being `native`.

**Depends on.** [`06`](06-extension-host.md), [`14`](14-wasm-wit.md), [`15`](15-registry-supply-chain.md), [`19`](19-extension-seams.md).

---

## The gap

`orrery-host-rpc/src/protocol.rs:102`:

```rust
pub tools: Vec<ToolWire>,
```

That is the whole of what a child process may contribute. `ExtensionHost` exposes `tools()` and `call()` and nothing else. So a `process`, `node` or `wasm` extension can contribute **tools, and nothing else** — while `[provides]` accepts twelve collections and four singletons.

This is plan 19's defect one layer out. There, `providers` was declarable in a manifest and unreadable by the host. Here it is declarable *and* instantiable in process, and unreachable across one. Changing a provider to `runtime = "process"` today produces an extension that loads cleanly and contributes nothing.

**It is also why `register_native` cannot simply be deleted.** Roughly half of what it registers — six providers, the session store, views, agents, graders — has no other route.

## What this is not

Not a rewrite of the wire. Four things already point the right way:

- **`ModelEvent` is already a wire type.** `#[derive(Serialize, Deserialize)]`, `#[serde(tag = "t")]` — and the fixture provider replays exactly those frames from `.jsonl`. A provider over RPC is mostly *forwarding frames that already have a shape*, not inventing one.
- **Streaming already works.** `RpcHost` carries a tool call's output as a stream today; a token stream is the same machinery with a different payload.
- **`ProviderDef`, `StoreDef`, `GraderDef` exist** from plan 19 task A. The wire needs to carry what they hold, not decide what they are.
- **An arbitrary runtime already loads.** `host-rpc/tests/declared_runtime.rs` starts a `runtime = "stub"` extension and calls its tool with no core edit.

## Tasks

### T1 · The tool extensions move first, and are measured

`tools-builtin`, `git`, `lsp` and the three examples need **no protocol work** — they contribute tools, which the wire already carries. Convert them, and **measure before committing**: `read`, `grep` and `glob` are called many times per turn, and this puts IPC on that path. A number decides whether the rest of the plan pays a subprocess or targets wasm.

*Done when:* they load as `process`, the tool suites pass unchanged, and the per-call cost is written down here.

### T2 · A provider on the wire

The large one, and the one that unblocks six extensions.

- `ProviderWire` alongside `ToolWire`: id, label, grant, vars, capabilities, and the settings a build takes.
- `stream` proxies `ModelEvent` frames, which already serialise. Cancellation rides the existing token: dropping the stream must abort the guest's request, as it does for a tool call.
- `ProviderAuth` over the wire is `state`/`login`/`refresh`/`logout`, and `login` already speaks in [`Surface`]s — so the prompt crosses the boundary as data, which is what surfaces are for.

*Done when:* `orrery-ext-provider-ollama` is `runtime = "process"`, installed rather than linked, and answers a real turn.

### T3 · The data-shaped kinds

`views`, `agents`, `graders`. Each is a description plus a call, and none streams. Cheap once T2 sets the pattern.

### T4 · The session store, deliberately

Last, and the one with a real argument on both sides. It is on the hot path of every turn **and** the kernel needs it before extensions load — a store that is itself an extension is a bootstrap problem, not just a performance one.

Two honest answers, and this plan must pick one rather than drift:

1. **It stays `native`**, as a stated exception with its reason written here, the way `Fixture` is kept in `ProviderChoice`.
2. **It becomes an extension** and the kernel opens a minimal built-in store first, then swaps — which is more machinery than the problem may deserve.

### T5 · Seeding, and the death of `register_native`

First-party extensions ship **beside the binary** and are installed on first run into `~/.orrery/extensions/` with ordinary receipts. From that moment they are indistinguishable from a community extension: listed, pinned, removable, upgradable.

`register_native` is deleted here, not earlier.

### T6 · Layer precedence for contributions

Today two bundles claiming one id is reported as a **clash** (`NativeRegistry::clashing_providers`). Once ours are ordinary installs, the honest rule is the one configuration already uses: **a nearer layer wins**. An installed `ollama` shadows the shipped `ollama`.

This is what makes "the same logic as community ones" true in the way that matters — not that ours are unprivileged in principle, but that yours can *replace* ours.

## Open questions

1. **What does T1 measure, and what is the budget?** If a brokered `read` over IPC costs more than a turn can afford, T2 and T3 should target `wasm` rather than `process`, and this plan changes shape. Nothing else should be decided before that number exists.
2. **The session store** — T4's two answers. It should be argued here and recorded, not discovered.
3. **The in-process renderer.** `client-ratatui` is linked so it can draw without a subprocess; Ink already proves the out-of-process path. That is a performance choice and should be stated as one rather than left looking like a privilege.
4. **Where do shipped extensions live on disk?** Beside the binary, or embedded in it and extracted on first run. The second survives a `cargo install` of a single file; the first is easier to inspect and to sign.

## Done when

- [ ] **T1.** The tool extensions load as `process`, their suites pass unchanged, and the per-call cost is recorded above.
- [ ] **T2.** A provider is contributed over the wire, and `ollama` answers a real turn as an installed `process` extension.
- [ ] **T3.** Views, agents and graders are contributed over the wire.
- [ ] **T4.** The session store's answer is argued and implemented.
- [ ] **T5.** First-party extensions are installed on first run; `register_native` is deleted.
- [ ] **T6.** An installed extension shadows a shipped one of the same id.
- [ ] A provider written outside this repository, in Rust, is installed from a git URL and answers a turn — with no cargo feature and no rebuild.
