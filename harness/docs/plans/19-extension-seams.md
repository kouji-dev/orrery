# 19 · Extension seams — core knows the trait, never the vendor

> **Amended by [decision 0010](../decisions/0010-extensions-register-at-runtime.md):** every kind an extension offers is registered at runtime through `ExtCtx`, so the facade's hand-wiring listed here goes away kind by kind ([`plans/27`](27-runs-agents-extensions.md) step 5). Sub-agents and workflows join that list until plan 27 moves them (decision 0009).

**Goal.** A third party adds a provider, a client, a runtime, a session store, an eval adapter or a config importer **without editing a core crate, without a cargo feature, and without our knowing what they built**. When this is done, no core crate names an implementation, and every first-party extension is registered through the same door a stranger's would be.

**Covers.** The extensibility objective, as a contract rather than an aspiration. §4.7's distribution step and §6.7's contribution floor already assume this; the code does not yet honour it.

**Crates.** `orrery-ext-api` (the door), `orrery-host`, `orrery-host-rpc`, `orrery-harness`, `orrery-cli`, `orrery-provider`, `orrery-registry`, `orrery-eval`, `orrery-config`, `orrery-agui`, and every `extensions/crates/*` that takes back what core gives up.

**Depends on.** [`03`](03-provider-layer.md), [`06`](06-extension-host.md), [`10`](10-config-layers.md), [`15`](15-registry-supply-chain.md), [`17`](17-cli.md), [`18`](18-writing-an-extension.md).

---

## State

**Wave 1 landed.** 518 tests green across the groups below; the vendor allowlist
is at **34**, down from 41.

| Group | State |
|---|---|
| **A** seam | **Done.** `NativeExtension::{providers,runtimes}` (defaulted, so nothing broke), `AuthVar` in proto, `ProviderDef`/`ProviderSettings`/`ProviderCtx` in ext-api, the generic honesty check, `NativeRegistry::{provider,providers,clashing_providers}`. |
| **B** providers | **Not started.** `ProviderChoice` still names vendors; `Provider` is deliberately not yet in `CHECKED` (see below). |
| **C** clients (*mechanism amended by [decision 0037](../decisions/0037-a-client-is-an-extension.md): a client is a contribution of an extension; `[ui.<id>]` and `orrery-client-spec` go, [plan 36](36-clients-are-extensions.md)*) | **In progress.** Ink's privileged launcher deleted and replaced by a `[ui.ink]` table; `orrery-client-spec` published. Round 2 removes the last concrete client from core. |
| **D** runtimes | **Done.** `RuntimeKind::Custom`, `Launcher`/`RuntimeDef`/`DeclaredRuntime`, the interpreter match deleted, `sdk.rs` moved to `orrery-ext-runtime-node`. A `runtime = "stub"` extension loads with no core edit. |
| **E** creds | **Done.** `AuthKind` deleted, `AuthMethod.vars`, `EnvCredStore` reads the declared list with the derived name as fallback. A key in `GOOGLE_APPLICATION_CREDENTIALS` is reachable. |
| **F** registry | **Done.** `Source::Scheme` + `SourceResolver`, `EntrySource` an open struct that serialises byte-identically. |
| **G** tail | **Done except G4.** Adapters, importers and isolation are contributed; the agui dialect is skipped as speculation (open question 3). |

### Three things the work found that review had not

1. **`Entry::signed_bytes` rendered `EntrySource` through `Display`.** A
   multi-key locator — an OCI repository *and* digest — would have left the
   digest **unsigned and swappable**. `Display` now emits every key when there
   is more than one; single-key kinds stay byte-identical, so the golden index
   still verifies.
2. **A vendoring regression.** With `sdk.rs` moved out, `RpcHost::node()` no
   longer wrote `@getorrery/ext`, and the node tests passed *only because*
   `node_modules` was already on disk — they fail on a clean tree. The facade
   now registers `orrery_ext_runtime_node::def()`, which is the one crate
   allowed to link both halves.
3. **The allowlist went stale faster than it was read.** Seven entries stopped
   being real hits within one wave. `a_stale_exception_is_deleted_rather_than_left`
   now fails on a stale entry, because an exception nobody removes quietly
   re-excuses the name when it comes back.

### Why `Provider` is not yet in `CHECKED`

Eight first-party bundles declare non-tool contributions — views, agents,
graders, memory, session and three providers — that `orrery-harness` wires
**directly** rather than through the seam. They work. Checking them before B3
gives them suppliers would report all eight as broken, which is the same lie
pointing the other way. The assertion is written and `#[ignore]`d with the
reason, so B3 cannot forget to flip it.

### The facade keeps linking extensions, deliberately

`orrery-harness` naming twelve extension crates behind cargo features is **not**
a violation of the rule: it is the composition root, and a native extension in
Rust must be linked at compile time. The alternative is dynamic loading, which
is a different plan. What the rule forbids is core *encoding* an extension —
a `match` over vendor ids, a base URL, a default model — not the composition
root wiring one up.

---

## The rule

> **Core may name a capability. It may not name an implementation.**
>
> First-party and third-party reach the kernel by the **same** path. If ours has a shortcut, the shortcut is the bug.

**Corollary — mechanism, not taxonomy.** Where core enumerates the *kinds* a thing may be — `AuthKind { ApiKey, OAuth }`, `RuntimeKind`, `Source`, `Ui` — it forces a shape on people who have a different one. Provide the API for what matters and let the extension declare the rest.

`ContributionKind` is the deliberate exception: it names *capabilities* (a tool, a provider, a view), which is exactly what the rule permits.

## Why this is not tidying

**Of 16 declarable contribution kinds, exactly one — `Tool` — can be instantiated.**

`[provides]` accepts `providers`, `agents`, `workflows`, `interceptors`, `lifecycle`, `graders`, `commands`, `views`, `renderers`, `skills`, `mcp` and four singletons. `NativeExtension` has `tools()` and nothing else. An extension can declare a provider the host has no way to hold.

And it fails silently. `orrery-host/src/native.rs:219` (and `node.rs:308`):

```rust
.filter(|c| c.kind != ContributionKind::Tool || live.contains(&c.name))
```

Non-`Tool` contributions are kept **unconditionally**, so `ext list` reports them as live with nothing behind them. Same class of defect as `90d25e2` — *"the listing may not claim a guest it never started"* — one layer deeper.

Two things this already cost, both found by the sweep rather than by review:

- `FORMS` in `orrery-cli/src/cmd/mod.rs` was never taught `gemini`, so the `--provider` help lies about what the build can do. The table exists twice (`cmd/mod.rs` and `harness/src/config.rs`) and the copies have drifted — which `build.rs:774` predicted in as many words: *"Two matches on this enum is how a flag comes to reach fewer providers than a config file."*
- `orrery-ext-provider-openai-compat` registers `gemini` as a provider id its **manifest never declares** (`providers = ["openai-compat"]`). Nothing checks, because nothing can.
  - Fixed twice. First by declaring all four and holding the code to them. Then by splitting: declaring four ids in one manifest fixed the lie and kept the real problem, because **a manifest is granted whole** — one `[requires]` for four endpoints is the union of what all four need, so an ollama user was granted `https://**` and a Gemini credential. It is now four extensions over one non-extension library, `orrery-openai-wire`, each declaring the one id it contributes and asking for the one endpoint it dials.

## The groups

Deep core is clean: `orrery-kernel`, `orrery-proto`, `orrery-policy`, `orrery-broker`, `orrery-session`, `orrery-tools`, `orrery-memory`, `orrery-router`, `orrery-grader`, `orrery-transport`, `orrery-surface`, `orrery-mcp`, `orrery-orchestrator`, `orrery-host-wasm`. Their enums are concept taxonomies, not implementation names.

| Group | Where | What |
|---|---|---|
| **A** seam | `orrery-ext-api/src/tool.rs` · `orrery-host/src/native.rs:219`, `node.rs:308` | no contribution method but `tools()`; declared non-tools kept unconditionally |
| **B** providers | `orrery-harness` build/features/config · `orrery-cli` cmd/mod, cmd/auth | `ProviderChoice::{Anthropic,OpenAiCompat}`, `StoreChoice::Sqlite`, vendor fns, two copies of the parser table, grant-name dispatch |
| **C** clients | `orrery-cli/src/ui.rs`, `term.rs`, `render.rs` | closed `Ui`; Ink's privileged launcher; `ratatui::Buffer` in shared helpers |
| **D** runtimes | `orrery-ext-api/src/manifest.rs` · `orrery-host-rpc/src/node.rs`, `sdk.rs` | closed `RuntimeKind`; hardcoded interpreters and entrypoints; `@getorrery/ext` |
| **E** creds | `orrery-ext-api/src/creds.rs` · `orrery-provider/src/auth.rs` | `var()` derives `<GRANT>_API_KEY`; `AuthKind` closed; `AuthMethod.env` declared and unread |
| **F** registry | `orrery-registry/src/source.rs`, `index.rs` | closed `Source`, `EntrySource` |
| **G** tail | `orrery-eval` adapter/isolate · `orrery-config` import + `orrery-cli/args.rs` · `orrery-agui/drift.rs` | `known_adapter` argv; git-only isolation; `ImportFrom` + literal dotfiles; pinned schema URL |

**Deliberately not violations**, and allowlisted as permanent: a grant *name* in a test (caller data, not coupling) and a model id in scaffold or fixture prose (a starter config with no model teaches nothing).

## Decisions

- **Stay on `api = "orrery-ext/1"`.** Escape variants (`RuntimeKind::Custom(String)`, `Source::Scheme`), not a version bump. A defaulted trait method is already established as non-breaking — `orrery-ext-api/src/broker.rs:343`.
- **A provider declares its own credential variables.** `AuthMethod.vars` replaces the derived `<GRANT>_API_KEY`, with the derived form kept as the fallback so nothing breaks. `AuthKind` is deleted rather than versioned: nothing in `src/` ever matched on it.
- **`ProviderCtx` carries `Arc<dyn CredStore>`, not a state-dir path.** A path invites a provider to write *beside* the grants instead of into them.
- **`Fixture` and `Custom` stay in `ProviderChoice`.** The first is a testing facility that opens no socket and the suite must not depend on the extension host being up; the second is the embedder's escape.

## Tasks

### A · the seam

- **A1** — defaulted contribution methods on `NativeExtension`: `providers()`, `session_stores()`, `clients()`, `runtimes()`, `adapters()`, `importers()`. Each returns `Vec::new()`, so every existing extension compiles unchanged.
- **A2** — **one generic honesty check for all kinds, forever.** At load, diff what was actually supplied against `manifest.contributions()`; the difference is reported. Driven by the set of kinds the host *can* hold, so each kind joins the check as A1 gives it a seam — and a kind with no seam is never claimed as live.
- **A3** — by-id lookup on `NativeRegistry`, which today resolves no finer than `ExtId`. A duplicate id across two extensions is a load error naming both.

**A1 lands before A2.** Eight first-party bundles declare non-tool contributions today — agents, graders, views, memory, session and three providers. Checking them before they can be supplied would report every one of them as broken, which is a lie in the other direction: they work, they are merely wired directly rather than through the seam.

### B · providers and stores

- **B1** — `ProviderChoice::Named { id, settings }` and `StoreChoice::Named` replace the vendor variants.
- **B2** — `ProviderSettings` is the `[provider]` table as opaque data, handed over **unread**. A provider with no `base_url` applies its own default, which is the one place that default belongs.
- **B3** — `ProviderDef { id, label, build, auth }`; the provider crates take back their base URLs, grants, default models and auth.
- **B4** — the two parser tables collapse into one lookup and the duplicate is **deleted**. `FORMS` is generated from what is registered, so the help cannot drift from the build again.
- **B5** — `auth` resolves through the registry. `SIGNS_IN` becomes "every registered provider whose `auth` is `Some`".
- **B6** — **the proof:** `openai-compat` registers `openai-compat`, `ollama`, `vllm` and `gemini` as four `ProviderDef`s from one crate, and declares all four in its manifest. Four ids, one implementation, no core involvement.

### C · clients

`Ui::{InProcess(Builtin), External(Arc<ClientSpec>)}`; a published `orrery-client-spec` with `ClientRegistry::discover` reading `[ui.<id>]`; `--ui` becomes a string that lists what is registered when unknown. Ink's privileged path is deleted in favour of a shipped `client.toml`. `term.rs` and `HeadlessScrollback` move into `clients/ratatui`, and `orrery-cli` drops its direct `ratatui` dependency. `ORRERY_ENDPOINT`/`ORRERY_SESSION` stay — `ui.rs:108` already calls the endpoint *"the whole contract"*.

### D · runtimes

`RuntimeKind::Custom(String)` with hand-written serde, as `ApiVersion` already does. A `Launcher` trait plus `RuntimeDef`/`Launch`/`LaunchCtx` in the **published** `orrery-ext-api`, and `DeclaredRuntime` for a zero-Rust tier. `sdk.rs` moves out to `orrery-ext-runtime-node`. `is_child_process()` is deleted: it has no honest answer for `Custom` before the registry is consulted.

### E · credentials

`AuthVar { name, key, required, secret }` in `orrery-proto`; `AuthMethod { id, label, kind: &str, vars }`. `EnvCredStore` consults the declared list and falls back to the derived name when nothing is declared — that fallback is what makes it non-breaking.

### F · registry sources

`Source::Scheme` plus a `SourceResolver` trait; `github:` expansion and the scheme list become a data table so adding GitLab is a row. `EntrySource` becomes an open struct that **serialises byte-identically**, so every signed index stays valid and every hash stays correct.

### G · the tail

`AdapterCatalog`, `Isolator`, `ImporterDef`, `AguiDialect`. `--from claude-code` keeps working because the builtins register under those exact ids.

### H · enforcement and documentation

- **H1** — the grep test over core `src/`, with an allowlist carrying a reason per entry. **Landed**, 41 entries, each naming the task that removes it.
- **H2** — [`18`](18-writing-an-extension.md) gains a provider walkthrough that never edits a core crate. **This is the acceptance test:** if it cannot be followed without touching `core/`, the plan is not done.

## Open questions

1. **Do `ollama` and `vllm` stay inside `openai-compat`?** Four defs from one crate is the cheap answer and is what B6 assumes. A crate each is more honest that they are separate products, and costs three manifests to say so.
2. **A `[runtime]` or `[ui.<id>]` table is argv built from configuration.** It must expand only `{root}`/`{entry}`/`{endpoint}`/`{session}`, never shell-interpolate, and inherit the trust tier of the layer it came from — otherwise "install an extension" becomes "run arbitrary argv". This is the one genuinely dangerous part of the plan.
3. **Is G-agui worth doing at all?** A pinned schema URL for a protocol with exactly one dialect is speculation until a second exists. Recommended cut order if the diff grows: G-agui, G-isolate, the rest of G, then F-source. Never E.

## Follow-on: a third-party client cannot speak AG-UI at all

Found while relocating `orrery-client` out of `clients/` and into `core/crates`,
which removed `deps-check`'s binary exception and left `FACADE` as the only one.

`orrery-client` is `publish = false`, so a client outside this repository cannot
depend on it — and it is the *only* way to hold an `AguiSession` or a
`SurfaceStore`. Plan 19 makes a stranger's client **selectable**; this is what
still stops one being **writable** in Rust.

The crate's own comment proposes splitting the store from the session, and that
is not sufficient: `store.rs` imports `orrery_agui::{AguiEvent, Frame, PatchOp}`
and `orrery-agui` is `publish = false` too. The split only avoids publishing
`orrery-transport`.

Publishing both is mechanically smaller — every dependency already carries a
`version` and neither reaches outside `orrery-proto`, which is already
published, so it is two flag flips and no code movement. The cost is scope, not
mechanics: `orrery-transport` is seq authority, the replay ring, the per-client
coalescer and every listener, and publishing it commits that to a public API.

**Sequencing:** publish `orrery-agui` first — it is a pure encoder with a small
surface — then decide separately whether a third party gets the *session*
(publish `orrery-transport`) or only the *projection* (do the split). Its own
plan, not this one.

## Done when

- [x] **H1.** The grep test is green and every allowlist entry has a written reason. *(41 entries at `ef069b6`; `the_allowlist_only_shrinks` pins the count so it cannot grow by accident.)*
- [x] **A.** `NativeExtension` has the contribution methods; a declared contribution nothing holds is reported rather than claimed; `NativeRegistry` resolves by id. *(`NativeExtension::{providers,runtimes,stores,graders}`; the generic honesty check with `ContributionKind::Provider` in `CHECKED`; `NativeRegistry::{provider,store,grader,runtime}` + `clashing_providers`.)*
- [x] **B.** `ProviderChoice`/`StoreChoice` name no vendor; one lookup serves both the flag and the table; `orrery auth login <id>` works for a provider core has never heard of. *(`ProviderChoice::Named`/`StoreChoice::Named`; the duplicate parser table deleted and `--provider` help generated; `auth` resolves through the registry. `wires_not_encodes` is at 0.)*
- [x] **C.** `--ui <stranger>` selects a third-party client; `orrery-cli` has no direct `ratatui` dependency. *(`orrery-client-host`; ratatui and json are contributions the facade registers; `cargo tree -p orrery-cli -i ratatui` reaches it only through `orrery-harness`.)*
- [x] **D.** A non-node, non-python runtime loads and answers a tool call with no core edit. *(`RuntimeKind::Custom`, `Launcher`, `DeclaredRuntime`; `host-rpc/tests/declared_runtime.rs` loads a `runtime = "stub"` extension and calls its tool.)*
- [x] **E.** A provider whose key is not `<GRANT>_API_KEY` is reachable from the environment. *(`AuthVar`; `EnvCredStore` reads the declared list; `a_key_that_is_not_grant_api_key_is_reachable`.)*
- [x] **F.** An index signed before the change still verifies; a scheme core never heard of resolves. *(`EntrySource` open and byte-identical, `tests/golden.rs`; `Source::Scheme` + `SourceResolver`, `tests/resolver.rs`.)*
- [x] **G.** Eval adapters and config importers are contributed, not listed. *(`AdapterCatalog` and `ImporterDef`. G4, the agui dialect, is deliberately skipped - see open question 3.)*
- [ ] **H2.** The allowlist is empty, and plan 18's walkthrough adds a working provider without editing anything under `core/`.
