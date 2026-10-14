# 23 · Provider setup — configuration is the setup, one extension per vendor, prompts at the input

**Goal.** Setting a provider up is one place (`/providers`, mirrored by
`orrery providers`), driven by what each provider declares, saved entirely as
`config.toml` keys a person can also write by hand. Each vendor is its own
extension on its native wire. Flow prompts dock above the input, which shows a
caret, a label and a hint. Decisions [0003](../decisions/0003-config-is-the-setup.md)
and [0004](../decisions/0004-prompt-dock-and-caret.md).

**Crates.** `orrery-config`, `orrery-harness`, `orrery-ext-api`, `orrery-proto`,
`orrery-cli`, `extensions/orrery-ext-provider-{ollama,gemini,openai,anthropic,openai-compat}`,
`extensions/orrery-oauth`, `clients/{ratatui,ink,sdk-ts,json,conformance}`.

**Depends on.** [`03`](03-provider-layer.md), [`21`](21-onboarding-and-model-switching.md), [`22`](22-declarative-ui-tree.md).

---

## Impact check

- **Reverses plan 21's "No key is ever written here":** allowed, because the user decided it. It is recorded as a decision.
- **Invariant 2 (extensions never hold a secret):** kept. The host resolves `apiKey` into the credential store and strips it from the `ProviderSettings` handed to the extension.
- **Invariant 10 (the extension API is stable):** kept. New `ProviderDef` fields are additions on `#[non_exhaustive]` types.
- **Invariant 12 (only the host declares the chrome):** kept. The dock and the input's label and hint are Tier 1 and host-declared. A provider declares data, and the host renders it.
- **Decision 0002 (the layout):** amended by a new decision that adds a dock region between the thread and the input.
- **Workspace layer:** a literal key is refused there, loudly, with the fix in the message. Workspace config gets committed, so only `$VAR` is allowed there.
- **UX:**
  - one step per screen, with a header like "Set up gemini · step 2 of 3";
  - the field's label sits inside the input and a hint line sits under it;
  - Esc cancels the setup (nothing is saved before the last step); going back one step is open: it needs a "back" signal every client sends;
  - a wrong key is caught when the models are listed, then the step is asked again;
  - checked at 80 and 40 columns;
  - a secret is always masked.
- **DX:**
  - `ProviderDef::with_endpoint(..)` and `with_key_help(url)` are declarative;
  - `orrery providers add` mirrors the flow;
  - a fixture provider exercises every kind of step.

## Steps

### 0. Docs first (same change as the code)
- **Root `CLAUDE.md`:** new section "Configuration is the setup — always":
  - everything a command, flow or UI sets is a `config.toml` key, and hand-editing it does the same thing;
  - no hidden state except runtime state (OAuth tokens, sessions);
  - every feature shows both routes and tests them.
- **`vision.md`:** principle 7 (same rule), plus index rows for 0003 and 0004.
- **`decisions/0003-config-is-the-setup.md`:** the rule, keys (literal or `$VAR`), named instances with `kind`, setup declared by the provider. Amends plan 21's "Keys" section.
- **`decisions/0004-prompt-dock-and-caret.md`:**
  - the dock region;
  - Input gains `label` and `hint`;
  - every client shows a caret;
  - amends decision 0002's layout.
- **`plans/23-provider-setup.md`:** these steps and their status. Plan 21 gets a "superseded in part" note.

### 1. Config: instances and keys
- **Instances:**
  - `[providers.<name>]` gains `kind` (the def id). It defaults to the table name, so `[providers.gemini]` keeps working.
  - Code: `orrery-harness/src/config.rs` (`configured_providers`, `provider_choice`) and `features.rs:238` (look the def up by `kind`, then build it with the instance's settings and give it the instance name via `with_id`).
  - The credential grant becomes the instance name, so each instance has its own key.
- **Keys:**
  - `apiKey = "…"` or `apiKey = "$GEMINI_API_KEY"`, resolved by the host.
  - Precedence: the config `apiKey`, then `~/.orrery/credentials` (kept for OAuth tokens and older logins), then the def's declared env vars.
  - Code: the credential layering in `features.rs:338-360`, plus stripping `apiKey` from `ProviderSettings`.
  - A `$VAR` that is not set is `NeedsLogin`, and the message names the variable.
- **Writing and showing:**
  - `orrery-config/src/edit.rs`: `UserConfig::set_key` and `set_kind`.
  - `config explain` masks `apiKey` literals as `••••`; a `$VAR` is shown as written.
  - Workspace-layer literal keys are refused.

### 2. Providers declare their setup
- **`ProviderDef`** (`orrery-ext-api/src/def.rs`) gains:
  - `endpoint: Endpoint`, one of:
    - `Fixed(url)`: never asked (Gemini);
    - `Default(url)`: asked only under "advanced" (ollama, vllm);
    - `Required`: always asked (openai-compat).
  - `key_help: Option<&str>`: where to get a key, shown on the key step.
  - `multi: bool`: may have several named instances (openai-compat).
- **Providers:**
  - Gemini: `Fixed(BASE_URL)` plus `key_help`.
  - openai-compat: `Required`, `multi`, and an optional key through `OptionalKeyAuth` (today it has no `with_auth`).
  - ollama and vllm: `Default`.
  - Anthropic: key or OAuth as today, plus `key_help`.

### 2b. One extension per provider, wired natively (reference: pi `packages/ai/src/providers`, `api/`, `auth/`)
Each provider is its own crate with its own manifest (`net` limited to that one host, `creds` for that one grant). `openai-compat` is kept only for generic endpoints and no longer serves Gemini. Shared code lives in a small new `orrery-oauth` crate in `extensions/` (PKCE S256, local callback plus pasting the URL, refresh with less than 5 min left). It contributes nothing itself.

| Crate | Wire | Auth | Params, quirks |
|---|---|---|---|
| `orrery-ext-provider-ollama` (exists, native `/api/chat`) | NDJSON | none, or an optional Bearer | Add the `think` param and `tool_name` on tool results. `endpoint = Default(localhost:11434)` |
| `orrery-ext-provider-gemini` (**rewritten**, native) | `POST /v1beta/models/{m}:streamGenerateContent?alt=sse`, header `x-goog-api-key` | `GEMINI_API_KEY`/`GOOGLE_API_KEY`; OAuth (Google, the user's own client) as a second method | `generationConfig.maxOutputTokens`, `systemInstruction`, `thinkingConfig{includeThoughts, thinkingLevel/Budget}`, `functionDeclarations[].parametersJsonSchema`, round-trip `thoughtSignature`, function-call ids for Gemini 3+ (sanitised to 64 chars), function responses merged into one user turn, usage (`promptTokenCount − cachedContentTokenCount`, `thoughtsTokenCount`) |
| `orrery-ext-provider-openai` (**new**) | Responses API `POST /v1/responses`, SSE | `OPENAI_API_KEY` as Bearer; OAuth method (the user's own client) | `max_output_tokens` (at least 16), `store:false`, `reasoning{effort, summary:"auto"}` plus `include:["reasoning.encrypted_content"]` replayed, `prompt_cache_key` = session id, tools `{type:"function", name, parameters, strict}`, the full `response.*` event set, usage including `reasoning_tokens` and `cached_tokens` |
| `orrery-ext-provider-anthropic` (**fixed**) | Messages API, SSE | Three methods: `x-api-key` (`ANTHROPIC_API_KEY`); `ANTHROPIC_AUTH_TOKEN` as Bearer; OAuth auth-code plus PKCE sending `Authorization: Bearer` | Remove the fake device-code flow. Add thinking (`enabled` with a budget, or `adaptive` plus `output_config.effort`), `interleaved-thinking` and `fine-grained-tool-streaming` betas, replay `signature_delta`, sanitise tool ids (`[^A-Za-z0-9_-]` → `_`, max 64), 1h cache TTL as an option |

**OAuth rule (all providers):**
- Orrery ships **no borrowed client ids and no impersonation**: no Claude Code or Codex client id, no `claude-cli` user-agent, no "You are Claude Code" prompt.
- Each provider declares its OAuth *shape*: authorize and token URLs, scopes, the PKCE redirect port.
- The client id is a config key: `[providers.<name>] oauthClientId = …`. When it is not set, the method is shown but says what to set.
- Tokens are runtime state in `~/.orrery/credentials` (`{access, refresh, expires}`). The config records `auth = "oauth"`.

Params go through the config the same way:
- `thinking` / `effort`, `contextLength` (ollama) and `cacheTtl` are `[providers.<name>]` keys;
- the provider page offers them under "advanced", so both routes stay the same (per decision 0003).

### 3. `/providers` flow and CLI parity (`orrery-cli/src/flows.rs`, `flows/manage.rs`, `flows/commands.rs`)
- **`/providers`:** a list node of kinds and instances, `gemini ✓ set up · 3 models`, `ollama · not set up`, `openai-compat · 2 setups`. Choosing one opens its page:
  - existing setup: its settings, then change key, change endpoint, add model, remove;
  - not set up, or `+ new setup…`: the steps.
- **Steps, driven by the def:** name (only when `multi`) → endpoint (per `Endpoint`) → auth method (only when there is more than one) → key (typed literally or as `$VAR`) → model (listed; a failure asks the key again). Each step is saved to config as it is answered.
- **`/login` and `/logout` are removed.** "Login" reads as signing in to Orrery, and Orrery has no account. `/providers [name]` is the one entry point:
  - `/providers gemini` jumps straight to that provider's page;
  - the page offers sign in again, sign out, and remove.
- **Onboarding** (nothing set up) opens `/providers`, not `/login`.
- **Every message that says "run `orrery auth login X`" or "/login"** now says `/providers X`, or `orrery providers add X` for the CLI. Change the grep hits in `cmd/auth.rs`, `openai-wire/src/auth.rs`, the Anthropic auth, `flows.rs`, the placeholder text and the banner hint.
- **`/model`** is unchanged: it picks from instances that are set up.
- **CLI:**
  - `orrery providers add <kind> [--name N] [--base-url U] [--api-key K|$VAR] [--model M]`
  - `orrery providers remove <name>`
  - `orrery providers status [name]`
  - **`orrery auth` is removed entirely:** no alias. That means `AuthCommand` in `args.rs`, `cmd/auth.rs` and the dispatch in `cmd/mod.rs` go. Its reusable parts (status reporting, the hub login context) move into `cmd/providers.rs`. `tests/auth.rs` is ported to `tests/providers.rs`, and the `journey.rs` steps that use `auth` are updated.
  - `orrery providers` gains `KIND` and `MODELS` columns (in `cmd/providers.rs`).

### 4. UI: dock, label and hint, caret
- **Proto** (`orrery-proto/src/ui.rs`):
  - a `Dock{}` Tier 1 node in the layout, between the thread and the input;
  - `Input` gains `label: Option<String>` and `hint: Option<String>`;
  - regenerate typegen.
- **Host** (`orrery-cli/src/view.rs`, `flows.rs` `input_for` at `:1016`): while a flow is asking, the active question, form or list goes into the dock with a step header. When it is answered, it collapses to a `✓` line in the thread. `input_for` sets the label (for example "Gemini API key") and the hint ("paste the key · enter to save · esc cancel").
- **ratatui:**
  - `fullscreen.rs` `draw_fullscreen` (`:514`): draw the dock above the composer, using the same `question`, `form` and `node` widgets;
  - `composer.rs:269` `render_boxed`: label prefix, a hint line, and a returned caret position;
  - `host.rs:206`: `f.set_cursor_position(..)`;
  - `terminal.rs`: `SetCursorStyle::BlinkingBar`, restored when the program exits.
- **Ink:**
  - `fullscreen.tsx`: the dock;
  - `composer.tsx`: label, hint, and a caret (an inverse cell).
- **Stores and fixtures:**
  - the Rust and TS stores round-trip the new fields;
  - new conformance fixture `ui-dock.jsonl` (`SCENARIO_COUNT` 22 → 23);
  - ratatui snapshots.

### 5. Separate first
The pending uncommitted work from the auth subagent goes in its own commits, after you review it:
- the Gemini `max_tokens` fix;
- the kernel token refresh;
- the cross-process credential lock.

### Execution
Execution order:
1. Docs.
2. Config.
3. Def setup.
4. Provider crates. Each is built by its own subagent, in parallel. The crates don't touch each other, and each writes its own recorded `.sse`/`.ndjson` fixtures, hand-written from the public API docs, with no live calls.
5. Flows and CLI.
6. UI.

Every provider is tested against recorded fixtures through a `RecordedTransport`. No paid calls. Ollama is also checked live against the local server.

## Verification
- **Unit and spec tests, only the ones touched:**
  - `orrery-config` edit;
  - `orrery-harness` config and creds (instances, `$VAR`, precedence, masking, workspace-literal refusal);
  - `orrery-ext-api` def;
  - `orrery-cli` `tests/onboarding.rs` and `tests/providers.rs` (`/providers` flow, `providers add`);
  - `orrery-proto` ui;
  - ratatui `fullscreen` and `conformance`;
  - Ink `fullscreen` and `composer`;
  - sdk-ts conformance.
- **Non-interactive:**
  - `orrery providers add openai-compat --name local --base-url http://localhost:11434/v1 --model qwen3:4b`, then `run -p` against local ollama;
  - hand-edit `config.toml` with `apiKey = "$X"` and confirm `auth status` agrees;
  - the json client answers the `/providers` steps.
- **Interactive, through ConPTY (`tui_drive.py`):**
  - `/providers` → gemini: no URL step, the input says "Gemini API key", the caret is visible, and the dock sits above the input;
  - check at 80 and 40 columns.
- No paid calls: Gemini is checked only up to the key step, using the fixture or a `$VAR` pointing to an unset variable.
- Clippy `-D warnings` on the touched crates, and `no_vendor_names`.

## Status

Done, except the open items at the end.

- **Step 0 — done.** Root `CLAUDE.md` "Configuration is the setup",
  `vision.md` principle 7 and index, decisions 0003 and 0004, this plan, the
  note on plan 21.
- **Step 1 — done.** `orrery-harness/src/instance.rs`: `Instance::split`
  (`kind`, `apiKey` taken out before the provider sees its table), `KeyRef`
  (literal or `$VAR`, never printed), the store order (configured key → stored
  grant → the provider's variables, the last for its own table only), a named
  setup's own grant, a named provider answering to its setup's name;
  `features::named_provider` / `named_auth` resolve through it.
  `orrery-config`: a literal `apiKey` in a workspace or project layer is
  refused with the fix in the message; `config explain` shows it as `••••`.
- **Step 2 / 2b — done.** `ProviderDef` gains `endpoint`, `key_help`, `multi`,
  `settings`. Gemini on its native API (`streamGenerateContent`,
  `x-goog-api-key`, thinking, thought signatures, Google OAuth); a new `openai`
  extension on the Responses API; Anthropic with API key, `ANTHROPIC_AUTH_TOKEN`
  and OAuth (the fake device-code flow removed), thinking, effort, cache TTL;
  ollama `think` and `contextLength`; `orrery-oauth` (PKCE, loopback callback
  and paste fallback, refresh). No borrowed client id anywhere.

- **Step 4 — done.** `orrery-proto::ui`: Tier 1 `NodeKind::Dock {}` (host
  only: `is_structure`, `check_contributed`), `Input { label, hint }` (both
  optional and omitted when absent, so older documents parse); `protocol/`
  regenerated. Host: `View` declares `banner, thread, dock, input, footer`;
  `View::input_labelled` / `Publisher::ui_input_labelled`; `flows.rs`
  `input_for` labels the box with the form's one field (or its one secret) and
  gives each kind of question its hint, the placeholder kept short. Placement
  is the clients' rule when the layout declares a dock: the live run's
  pending question or form (a stack's title becomes the dock's header), else
  the dock's own children and the node the host waits on, drawn above the
  consent bar and the input and left out of the thread. ratatui: `draw_dock`,
  `Composer::render_boxed(.., &Boxed)` returns the caret, the host sets the
  terminal cursor, `terminal.rs` sets a blinking bar and restores the user's
  shape; the caret is hidden while a list, a node or consent takes the keys.
  Ink: the dock in `fullscreen.tsx`, `composer.tsx` label, hint and an inverse
  caret; a question inside a stack now takes the keys and answers to the
  stack. Conformance `ui-dock.jsonl` (`SCENARIO_COUNT` 23). Tests: proto `ui`,
  `view`, ratatui `fullscreen` (dock at 80 and 40 columns, caret position,
  masking, the `✓` line, a docked list), Ink `fullscreen` and `composer`,
  conformance in Rust, sdk-ts, ratatui, Ink and json. Checked in the real TUI
  through ConPTY at 80 and 40 columns: `/providers` → gemini, the step's
  header over the question, `Google Gemini API key › ••••` with the caret
  after the dots, the hint under the box.

- **Step 3 — done.** `/providers [name]` (`orrery-cli/src/flows/setup.rs`) is
  the one entry point: a list of every kind and setup (`gemini ✓ set up · 3
  models`, `ollama · not set up`, `openai-compat · 2 setups`, `+ new setup…`
  for a `multi` kind), and a page per setup: use it, change key, change
  endpoint (not for `Fixed`), models (add), advanced settings (from
  `def.settings`), sign in again, sign out, remove. Setup steps come from the
  def — name (`multi` only, a suggestion kept on Enter) → endpoint (`Required`
  only) → method (more than one only) → key (`<Label> API key`, literal or
  `$VAR`, `key_help` shown; checked by listing models, a refusal asks again;
  optional when the provider's sign-in is anonymous without one) → model —
  each titled `Set up <label> · step N of M` (a titled `stack` surface, which
  the dock draws as its header). Nothing is written until the last step; it is
  all `[providers.<name>]` keys in the user layer (`kind` only when the name
  is not the kind). A method with no variables (OAuth) runs the provider's own
  login through the hub, with the method pre-answered, and records `auth`.
  `/login`, `/logout` and `orrery auth` are gone; the CLI mirror is
  `orrery providers [list | add | remove | status]` (`cmd/providers.rs`; `add`
  takes `--name`, `--base-url`, `--api-key K|$VAR`, `--model`, `--use`,
  `--set key=value` for declared settings, `--no-verify`), and the list has
  `KIND` and `MODELS` columns. Onboarding opens `/providers`. Tests:
  `tests/providers.rs` (hand-written table → `run -p` and `status`; `add` /
  `remove` write and take back config keys; the json client answers the
  `/providers` steps and a fresh `run -p` reads the file alone; `add` checks
  before saving), `tests/onboarding.rs`, `journey.rs`, `messages.rs`.

- **Found on the way, and fixed.** The trust question was asked after the
  fullscreen renderer had opened: its own renderer left the alternate screen
  when answered, and the session drew on the main screen over the answer's
  confirmation. Trust is settled before the renderer opens, and entering
  fullscreen clears the screen. A one-field form is asked once, in the input,
  not again as a row and a button in the dock.

**Open.**

- Esc cancels a setup; going **back one step** needs a "back" signal that
  every client sends, so the hint says `esc cancel` until then.
- Gemini's thought signatures, OpenAI's encrypted reasoning and Anthropic's
  signed thinking are kept in the provider's memory: the transcript has no
  field for them, so a resumed session sends the turn without them.
- `Usage` has no reasoning field: reasoning tokens are counted in output.
- OpenAI has no OAuth method: it publishes no user OAuth for its API.
- Ink's dock still draws a one-field form's row (Ink's form takes its own
  keys; the ratatui composer answers it).

---

## Addendum · Reasoning is one key (decision [0049](../decisions/0049-reasoning-is-one-key.md), 2026-10-14)

Every provider had its own word for how hard the model thinks (`thinking`,
`effort`, `think`), so a client that sets it — Cloud's Agent defaults, the
`/providers` page — had to know each vendor's vocabulary. One key now:
`[providers.<name>] reasoning = "off" | "low" | "medium" | "high"`.

### Impact check

- **Levels:** Providers (each crate maps the key to its own parameter),
  Config (a new `[providers.<name>]` key), UI (Cloud's Agent defaults).
- **Invariant 4 (core names a capability, not an implementation):** kept.
  `orrery-ext-api` names the capability (`reasoning`, four levels); which
  wire parameter it becomes is each provider crate's.
- **Invariant 10 (stable extension API):** kept. `ProviderSettings::reasoning`
  and `SettingSpec::reasoning` are additions; nothing changes meaning.
- **Decision 0003 (configuration is the setup):** applied. The key is in
  `config.toml`; the `/providers` page offers it under "advanced" (declared
  `SettingSpec`), Cloud writes it through the pending change, and writing it by
  hand does the same. The older keys stay read (`thinking`, `effort`, `think`)
  so no existing file changes meaning; `reasoning` wins over its alias.
- **Decision 0001 / 0009:** untouched; the loop does not change.
- **UX:** Cloud shows a select (default · off · low · medium · high) on the
  Agents tab, with the key line under it; a provider kind with no reasoning
  parameter shows the note "no reasoning parameter: the key is ignored" in
  place of the control. TUI: the provider page lists it like `contextLength`.
  A bad value fails at provider build with the accepted values in the message.
- **DX:** `settings.reasoning()?` and `SettingSpec::reasoning(help)` are the
  whole of it for a third-party provider; a test per provider pins the
  mapping.
- **ADE:** its Settings "Reasoning effort" is per external CLI (Claude Code's
  `--effort`, Codex's config override). There is no harness-session tool in
  that list, so it does not map to this key and is left alone.

### Mapping

| Kind | `reasoning` becomes | Alias still read |
|---|---|---|
| `anthropic` | `thinking{type:"enabled", budget_tokens}` (1024 / 8192 / 32768); `off` sends none | `thinking`; `effort` (adaptive) still wins over both |
| `openai` | `reasoning.effort` (`off` → `none`) | `effort` |
| `gemini` | `thinkingConfig` level/budget (`off` → the model's lowest) | `thinking` |
| `ollama` | `think: true` for low/medium/high, `false` for off | `think` |
| `openai-compat`, `vllm`, `fixture` | nothing: no parameter on the generic wire. Accepted and ignored; the docs and Cloud say so | — |

### Status

- [x] `ProviderSettings::reasoning`, `SettingSpec::reasoning` (`orrery-ext-api`).
- [x] Anthropic, OpenAI, Gemini, Ollama read it and declare it.
- [x] Cloud Agent defaults: a real control through the pending change.
- [x] `running-locally.md` documents the key.
