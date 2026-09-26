# Setup

## 1 · Build

From the repo root (cargo's target dir is shared: `$env:CARGO_TARGET_DIR`).

```powershell
cargo build -p orrery-cli --features openai-compat   # + gemini, ollama, vllm, openai-compat
pnpm -C harness/clients/ink run build                # Ink bundle → harness/clients/ink/dist/index.js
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

## 3 · The Ink client

Ink is started by `--ui ink`, found through a `[ui.ink]` table in a config
layer. The user layer (`~/.orrery/config.toml`) needs no trust:

```toml
[ui.ink]
label = "Ink"
command = "node"
args = ["dist/index.js"]
cwd = "<repo>/harness/clients/ink"
probe = ["node", "--version"]
```

- [ ] `& $orrery --ui ink` → the Ink TUI opens (Node ≥ 20.19).
- Standalone, against a running kernel:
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
