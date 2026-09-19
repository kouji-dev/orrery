# orrery-ext-provider-gemini

Google Gemini over its OpenAI-compatible endpoint, as an Orrery provider: one host, one credential.

**Manifest field.** `providers` — this crate is a first-party implementation of
`ExtensionDefinition.providers`, and it loads through `orrery-host` like any
third-party extension: the ledger shows it, a deny rule disables it,
`orrery ext test` runs it. It contributes **one** provider id, and
[`orrery.toml`](orrery.toml) declares exactly that one.

## What it asks for, and why

| Capability | Why |
|---|---|
| `net = ["https://generativelanguage.googleapis.com/**"]` | There is exactly one host: Google publishes the OpenAI-compatible surface there and nowhere else. This used to be covered by `https://**`, which is the same grant as "every server on the internet". |
| `creds = ["gemini"]` | This endpoint answers 401 without a key, so the key is **required**: a missing one is `NeedsLogin` rather than the `Anonymous` a local server reports. Read from `GEMINI_API_KEY`, then `GOOGLE_API_KEY`. |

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
cargo test -p orrery-ext-provider-gemini
```

The wire itself is covered in `orrery-openai-wire`, where every case replays a
committed `.sse` file through `RecordedTransport` and opens no socket. What the
grants say is covered in `orrery-harness/tests/gemini.rs`.
