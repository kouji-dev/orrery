# orrery-ext-provider-vllm

vLLM, as an Orrery provider: `localhost:8000`, no credential, and a grant that asks for nothing else.

**Manifest field.** `providers` — this crate is a first-party implementation of
`ExtensionDefinition.providers`, and it loads through `orrery-host` like any
third-party extension: the ledger shows it, a deny rule disables it,
`orrery ext test` runs it. It contributes **one** provider id, and
[`orrery.toml`](orrery.toml) declares exactly that one.

## What it asks for, and why

| Capability | Why |
|---|---|
| `net = ["http://localhost:8000/**"]` | vLLM's default `--port`, which is the port this provider defaults to. The port is the endpoint, so the grant is the port. |
| *(no `creds`)* | A server you started yourself wants no key, so a missing one is `Anonymous`, not a login prompt. |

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
cargo test -p orrery-ext-provider-vllm
```

The wire itself is covered in `orrery-openai-wire`, where every case replays a
committed `.sse` file through `RecordedTransport` and opens no socket. What the
grants say is covered in `orrery-harness/tests/gemini.rs`.
