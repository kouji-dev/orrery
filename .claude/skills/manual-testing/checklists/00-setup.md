# Setup

## 1 · Build

From the repo root (cargo's target dir is shared: `$env:CARGO_TARGET_DIR`).

```powershell
cargo build -p orrery-cli --features openai-compat   # + gemini, ollama, vllm, openai-compat
pnpm -C harness/clients/ink run package              # Ink bundle + package → harness/clients/ink/pkg/
```

Add `anthropic` / `openai` / `providers` to `--features` for those providers.
A `cargo test -p orrery-cli` rebuilds the binary **without** features: rebuild
after it.

```powershell
$orrery = if ($env:CARGO_TARGET_DIR) { "$env:CARGO_TARGET_DIR\debug\orrery.exe" } else { ".\target\debug\orrery.exe" }
& $orrery --version        # the features line must list openai-compat
& $orrery providers        # gemini, ollama, … must be listed
```

- [ ] `--version` lists `openai-compat` → right binary.

## 2 · Providers

| Provider | When | How |
| --- | --- | --- |
| fixture | Anything Claude drives; deterministic flows | `--provider fixture:<stream.jsonl>` (repeatable, one per model pass). Streams: `harness/clients/conformance/streams/` (`text-turn`, `tool-call`, `tool-call-consent`, `max-tokens`, `retryable-error`, `never-ends`) |
| Gemini | The person tests with a real model | `GEMINI_API_KEY` in the environment; `[providers.gemini]` in `~/.orrery/config.toml` with `model = "…"`; `[providers] default = "gemini"` |
| Ollama | Real model, free, local | `ollama pull qwen3:4b`; `--provider ollama:qwen3:4b` |

- [ ] `& $orrery providers status` → the one in use says where its key comes
  from (`from GEMINI_API_KEY`), never the key.

## 3 · The clients are packages

ratatui and Ink are extensions (plan 36 task 6): each has an `orrery.toml`
declaring its client. **ratatui** is installed for you — by the first run of
bare `orrery` / `attach` / `replay`, or by hand:

```powershell
& $orrery install ratatui              # writes ~/.orrery/extensions/ratatui/
& $orrery ext list                     # ratatui, native, a client
```

- [ ] Fresh home (`$env:USERPROFILE` pointed at an empty dir): `& $orrery`
  installs ratatui and opens it. `& $orrery remove ratatui`, then `& $orrery`
  again → `no client installed — orrery install ratatui, or set [ui] default`
  (a removal sticks; `install ratatui` puts it back).

**Ink** is a `node` package: build the package directory, then install it
(a directory install copies; `--link` needs symlink rights on Windows).

```powershell
pnpm -C harness/clients/ink run package
& $orrery install ./harness/clients/ink/pkg
```

- [ ] `& $orrery --ui ink` → the Ink TUI opens (Node ≥ 20.19), over
  `orrery-client/1` on `ORRERY_ENDPOINT=tcp://127.0.0.1:PORT`.
- [ ] `[ui] default = "ink"` in `~/.orrery/config.toml` does what `--ui ink`
  does.
- [ ] A `[ui.ink]` table (the old route) → exit 2, `[ui.ink] is retired —
  declare the client in an extension …`. (A leftover `[ui.ink]` in
  `~/.orrery/config.toml` fails `attach` and bare `orrery` this way: delete
  the table and install Ink as above. `serve` still starts.)
- Standalone against `orrery serve` (HTTP listener, no package needed):
  ```powershell
  & $orrery serve --listen 127.0.0.1:0          # prints the endpoint
  node harness/clients/ink/dist/index.js --endpoint http://127.0.0.1:PORT
  ```

## 4 · A scratch workspace

```powershell
$ws = "$env:TEMP\orrery-manual"; mkdir $ws -Force; cd $ws
"hello from notes" > notes.txt; git init -q
& $orrery trust grant $ws
```

Use it for anything that writes files or reads the workspace.
