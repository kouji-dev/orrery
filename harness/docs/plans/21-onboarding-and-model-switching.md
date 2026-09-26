# 21 · Onboarding and model switching — bare `orrery` always opens

> **Amended by [decision 0010](../decisions/0010-extensions-register-at-runtime.md):** the `Command` registry accepts commands an extension registers at runtime, alongside the built-ins.

> **Amended by [decision 0003](../decisions/0003-config-is-the-setup.md).**
> Keys may now live in `config.toml` (literal or `$VAR`); `/login`, `/logout`
> and `orrery auth` are replaced by `/providers` and `orrery providers`;
> providers are named instances. See [`23`](23-provider-setup.md).

**Goal.** Bare `orrery` opens the interactive client **whatever is configured**, shows a banner first, and — when nothing is set up — walks the person through setting a provider up. `/model` switches between every model of every configured provider in one list; `/login` adds a provider or signs in to one again. Every choice is saved, so the next start is the one they left.

**Covers.** First run, and the everyday "which model am I on / put me on another one".

**Crates.** `orrery-config` (writing the user layer), `orrery-harness` (`[providers]` resolution, user-level credentials, model listing), `orrery-provider` (`Provider::models`), `orrery-openai-wire` and `orrery-ext-provider-anthropic` (listing), `orrery-kernel` (a swappable model), `orrery-client-host` (`Control::command`), `orrery-cli` (the flows), `clients/ratatui` and `clients/json` (answering them).

**Depends on.** [`03`](03-provider-layer.md), [`08`](08-protocol-transport.md), [`10`](10-config-layers.md), [`17`](17-cli.md), [`19`](19-extension-seams.md).

---

## What was wrong

- `orrery` with no `--provider` and no `[provider]` table exited `no model named` **before any UI** — after the TUI had already put the terminal in raw mode, which `process::exit` never undid.
- One provider per configuration. Switching meant editing a file.
- A login landed in `<workspace>/.orrery/credentials`: signed in once **per project**.
- Nothing could list a provider's models.
- The interactive client could send `intent`, but nothing routed it; `cancel` and `consent` were dropped too.

## The shape

### Settings — the user layer, `~/.orrery/config.toml`

```toml
[providers]
default = "ollama"                 # the one in use

[providers.ollama]
model = "qwen3:4b"                 # that provider's model
# baseUrl = "http://host:11434/v1" # only when not the provider's default

[providers.gemini]
model = "gemini-2.5-flash"
```

- Many set up, one in use. Each `[providers.<id>]` table is `ProviderSettings`, handed over unread.
- Precedence for the provider: `--provider` → a legacy `[provider]` table → `[providers].default`. For the model: `--provider <id>:<model>` → top-level `model =` → the provider table's `model`.
- `orrery_config::UserConfig` writes it: `toml_edit`, comments kept, sibling file then rename. A legacy `[provider]` table is folded into `[providers.<kind>]` on the first write; a top-level `model =` is removed when a choice is made, because it would outrank it.
- **No key is ever written here.**

### Keys — `~/.orrery/credentials`

`UserGrants` reads the user-level file first and the old per-workspace one behind it, writes only the user-level one, and clears both on logout. One login, every workspace. The file is the broker's, not configuration: `config explain` never reads it.

### Model discovery — `Provider::models`

A default method returning `Ok(None)` ("cannot list"). The OpenAI wire implements it once as `GET {base_url}/models`, so ollama, vllm, gemini and openai-compat all list; Anthropic uses `/v1/models`. `orrery_harness::models::list` asks every configured provider **concurrently, each under a timeout**; a provider that is down is a row saying so, and its configured model stays pickable.

### Switching — a slot, not a rebuild

The kernel is handed a `Switchable` provider (a slot, possibly empty) and gains `set_model`. `/model` swaps both; the session, its branch and its history carry on. An empty slot refuses a turn through the same path a signed-out provider does, with words that say what to type.

### Flows — the host's, over surfaces

A command (`command` on the control channel) runs a flow **in the host**, never in a renderer. Each step it needs an answer for is a `Question` or `Form` surface on the hub; the answer comes back as an `intent`. Every renderer gets the flows for free:

| | TUI | json client |
|---|---|---|
| command | `/model` in the composer (Tab completes) | a `/model` line on stdin |
| question with choices | arrows, Enter | `{"intent":{"surface":…,"value":{"choice":…}}}` |
| free text | type in the composer, Enter | `…"value":{"text":…}` |
| form | one field at a time in the composer; a secret is masked and never enters history | `…"value":{"<field>":…}` |
| dismiss | Esc | — |

A flow is wrapped in a `RUN_STARTED`/`RUN_FINISHED` envelope so every client knows where its surfaces live and when it is over. **One at a time, never beside a turn**: a client settles "the live run", so interleaving would close the wrong one. Both refusals are runs of their own, so a client counting runs sees them end.

- **Banner** (drawing clients only): version, workspace and trust, the model in use.
- **Onboarding** (drawing clients only): nothing set up → `/login`; set up but none in use → `/model`.
- **A prompt with no model** opens the picker instead of failing.
- `/login` → provider (every one in the build, set-up ones marked) → endpoint (empty keeps the provider's own default) → the provider's own `ProviderAuth::login`, answered through the hub, if it takes a key → one of its models.

`run -p` is unchanged: with nothing set up it is still a usage error. A one-shot has nobody to ask.

### CLI

- `orrery models` — the same flat list, `--json` supported.
- `orrery models add <provider> <model> [--use]` — add a model by id to a
  provider that is set up: `models = [...]` in its table, the same list
  `/model`'s `+ add a model…` writes. The listing offers added models beside
  what the provider lists, and one the provider does not list says
  `not on the server yet`.
- `orrery providers` — gains a `SET UP` column (`in use` / `set up`), and `KEY` counts a stored key, not only an environment variable.

## Commands are a registry

A `Command` trait (`name`, `aliases`, `args`, `summary`, `async run`) and a
`CommandRegistry` (`orrery-cli/src/flows/commands.rs`). Dispatch, `/help` and
the client's completion all read it; the host publishes `specs()` with the
banner, so the input box completes and hints from what the host will run —
typing `/lo` lists `/login [provider]` and `/logout [provider]` with what each
does, and a whole name shows its own arguments. Registered today: `/model`,
`/login`, `/logout`, `/providers`, `/mcp [add | remove <name>]`,
`/skills [add]`, `!<command>`, `/help`, `/quit`.

- **Skills** reach the next message: the kernel's skills section is settable
  (`Kernel::set_skills`), and `/skills add` rediscovers and sets it.
- **MCP servers** connect when a session starts; `/mcp add` writes
  `[mcp_servers.<name>]` and says to restart, and `/mcp` shows which declared
  servers this session connected.
- **`!command`** runs in the workspace; its output is shown and goes to the
  model with the next message.

## The client, made to read like Claude Code

- Your message echoed as `> …`; the model's prose marked `⏺`; answered
  questions collapse to one `✓` line; errors are the message, wrapped, without
  the code.
- A boxed input with a placeholder that says what the keys do right now.
- The agent's state pinned to the live turn's last element: `thinking · 3s`
  and `esc to interrupt` under it, and beside those two lines the design's
  13 px mark pooled to 7 × 7 dots, as braille in 4 × 2 cells
  (`design/orrery-pixel.js`: thinking, executing, waiting, loading, then done
  or error once), a text line's spinner. Esc interrupts.
- Typing during a run **queues** (`⎿ queued: …`); it is sent when the run ends.
- The footer: hints on the left, the model in use on the right.
- The banner: the design's 13 px mark beside the pixel wordmark "Orrery"
  (`design/Orrery Marks.html` §05), frames generated from
  `design/orrery-pixel.js` by `tools/pixel_frames.mjs` into
  `widgets/pixel_frames.rs`; the mark plays `loading` as the session opens.

## Found on the way, and fixed

- The terminal was a **fullscreen** ratatui viewport, on which `insert_before`
  is a no-op: every settled turn dropped off the screen. Inline now.
- `select!` recreated the frames read each iteration; a tick or a key that won
  dropped a coalesced batch, and a run's `RUN_STARTED` with it. One read is
  kept pending across iterations, in both clients.
- A question inside a stack (the trust prompt) took no keys.
- The trust prompt's key reader outlived it and swallowed the next keystroke.
- `tool.started` was never published for a short tool name, so no client saw a
  tool run. The publisher now resolves names through the registry.
- A tool's markdown output was encoded as an assistant message, and drawn twice
  (live and in the result). `SurfaceEmit::emit_id` puts the live id on the
  returned surface; the store folds the two (conformance `tool-output-folded`).
- Listing a hosted provider's models sent no key (the cache is only filled
  inside a turn); Gemini's 400 "valid API key" is now an auth failure, and a
  refused key is taken back with nothing saved.
- `/login` accepted anything as an endpoint and saved a provider it could not
  reach. The endpoint must be an `http(s)://` URL, and an unreachable one is
  not saved.

## Status

Done: everything above.

**Known, not done:**

- A question's attribution names its surface id; a generated (UUID) id is no longer printed, since it names nobody, but there is still no provenance field a surface cannot forge, so a question cannot say "asked by orrery" either.
- The Ink client does not send `command` yet, and does not draw the banner's icon (it draws the fallback).
- MCP servers are connected at session start only: `/mcp add` needs a restart.
- Under the workspace starter rules (`orrery init`), `spawn` is `ask`, which for an *extension* grant means denied — so the agent's `bash` tool is disabled rather than asking. With the built-in defaults it is allowed.
- A provider configured only in a workspace layer is listed by `/model`; choosing it writes `[providers].default` and its `model` to the user layer. In another workspace it is then in use with the user layer's settings alone — the workspace's `baseUrl`, say, does not follow it.
