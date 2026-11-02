# Setup

## 1 · Build

From the repo root; the commands are in `harness/docs/manual-testing.md`. A dev home
(`ORRERY_HOME`, default `~/.orrery-dev`) keeps the installed Orrery's `~/.orrery` apart:

```powershell
pnpm orrery:build                       # orrery + every extension, staged in <target>/debug/extensions
pnpm orrery:dev ext list                # once: extensionSources + the first run's defaults
pnpm orrery:where                       # the dev home and the binary
$env:ORRERY_HOME = "$HOME\.orrery-dev"  # every orrery command of the session uses it
$orrery = "<the debug binary orrery:where printed>"
& $orrery install anthropic             # any other provider, from the build
& $orrery providers                     # openai-compat (and what you installed) must be listed
pnpm -C harness/clients/ink run package # only for the Ink client
```

Providers are not cargo features: each is an extension in
`$env:ORRERY_HOME\extensions` (decision 0069). `pnpm orrery:dev [args]` is the same binary with the
dev home already set.

- [ ] `& $orrery ext list` lists `ratatui`, `openai-compat`, `builtin` as `user`, nothing else → the dev home installs only what is asked.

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
& $orrery install ratatui              # writes $env:ORRERY_HOME/extensions/ratatui/
& $orrery ext list                     # ratatui, native, a client
```

- [ ] Fresh home (`pnpm orrery:reset`, then `pnpm orrery:dev`): `& $orrery`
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
