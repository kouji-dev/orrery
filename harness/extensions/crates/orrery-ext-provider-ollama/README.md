# orrery-ext-provider-ollama

Ollama, as an Orrery provider: `localhost:11434`, no credential, and a grant that asks for nothing else.

**Manifest field.** `providers` — this crate is a first-party implementation of
`ExtensionDefinition.providers`, and it loads through `orrery-host` like any
third-party extension: the ledger shows it, a deny rule disables it,
`orrery ext test` runs it. It contributes **one** provider id, and
[`orrery.toml`](orrery.toml) declares exactly that one.

## What it asks for, and why

| Capability | Why |
|---|---|
| `net = ["http://localhost:11434/**"]` | The port ollama ships on, which is the port this provider defaults to. One address on this machine — not `localhost/**`, and certainly not `https://**`. |
| *(no `creds`)* | A model on your own laptop wants no key, so a missing one is `Anonymous`, not a login prompt. Asking for a credential grant "just in case" is how an ollama user came to hold a Gemini key. |

## Why four crates

`openai-compat`, `ollama`, `vllm` and `gemini` used to be four ids inside one
extension, and a manifest is granted whole. That one asked for
`net = ["http://localhost/**", "https://**"]` and
`creds = ["openai-compat", "gemini"]` — the union of what all four needed — so
running a model on localhost granted blanket outbound HTTPS and a Gemini key
you never use. Four manifests, four honest grants.

The bytes are still one crate: [`orrery-openai-wire`](../orrery-openai-wire),
which ships no `orrery.toml`, contributes nothing and is never loaded.

## Tests

```
cargo test -p orrery-ext-provider-ollama
```

The wire itself is covered in `orrery-openai-wire`, where every case replays a
committed `.sse` file through `RecordedTransport` and opens no socket. What the
grants say is covered in `orrery-harness/tests/gemini.rs`.
