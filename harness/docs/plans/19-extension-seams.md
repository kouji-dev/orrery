# 19 · Extension seams — core knows the trait, never the vendor

**Goal.** A third party adds a provider, a client, a runtime, a session store, an eval adapter or a config importer **without editing a core crate, without a cargo feature, and without our knowing what they built**. When this is done, no core crate names an implementation, and every first-party extension is registered through the same door a stranger's would be.

**Covers.** The extensibility objective, as a contract rather than an aspiration. §4.7's distribution step and §6.7's contribution floor already assume this; the code does not yet honour it.

**Crates.** `orrery-ext-api` (the door), `orrery-host`, `orrery-host-rpc`, `orrery-harness`, `orrery-cli`, `orrery-provider`, `orrery-registry`, `orrery-eval`, `orrery-config`, `orrery-agui`, and every `extensions/crates/*` that takes back what core gives up.

**Depends on.** [`03`](03-provider-layer.md), [`06`](06-extension-host.md), [`10`](10-config-layers.md), [`15`](15-registry-supply-chain.md), [`17`](17-cli.md), [`18`](18-writing-an-extension.md).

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

## The groups

Deep core is clean: `orrery-kernel`, `orrery-proto`, `orrery-policy`, `orrery-broker`, `orrery-session`, `orrery-tools`, `orrery-memory`, `orrery-router`, `orrery-grader`, `orrery-transport`, `orrery-surface`, `orrery-mcp`, `orrery-orchestrator`, `orrery-host-wasm`. Their enums are concept taxonomies, not implementation names.

| Group | Where | What |
|---|---|---|
| **A** seam | `orrery-ext-api/src/tool.rs` · `orrery-host/src/native.rs:219`, `node.rs:308` | no contribution method but `tools()`; declared non-tools kept unconditionally |
| **B** providers | `orrery-harness` build/features/config · `orrery-cli` cmd/mod, cmd/auth | `ProviderChoice::{Anthropic,OpenAiCompat}`, `StoreChoice::Sqlite`, vendor fns, two copies of the parser table, grant-name dispatch |
| **C** clients | `orrery-cli/src/ui.rs`, `term.rs`, `render.rs` | closed `Ui`; Ink's privileged launcher; `ratatui::Buffer` in shared helpers |
| **D** runtimes | `orrery-ext-api/src/manifest.rs` · `orrery-host-rpc/src/node.rs`, `sdk.rs` | closed `RuntimeKind`; hardcoded interpreters and entrypoints; `@orrery/ext` |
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

## Done when

- [x] **H1.** The grep test is green and every allowlist entry has a written reason. *(41 entries at `ef069b6`; `the_allowlist_only_shrinks` pins the count so it cannot grow by accident.)*
- [ ] **A.** `NativeExtension` has the contribution methods; a declared contribution nothing holds is reported rather than claimed; `NativeRegistry` resolves by id.
- [ ] **B.** `ProviderChoice`/`StoreChoice` name no vendor; one lookup serves both the flag and the table; `orrery auth login <id>` works for a provider core has never heard of.
- [ ] **C.** `--ui <stranger>` selects a third-party client; `orrery-cli` has no direct `ratatui` dependency.
- [ ] **D.** A non-node, non-python runtime loads and answers a tool call with no core edit.
- [ ] **E.** A provider whose key is not `<GRANT>_API_KEY` is reachable from the environment.
- [ ] **F.** An index signed before the change still verifies; a scheme core never heard of resolves.
- [ ] **G.** Eval adapters and config importers are contributed, not listed.
- [ ] **H2.** The allowlist is empty, and plan 18's walkthrough adds a working provider without editing anything under `core/`.
