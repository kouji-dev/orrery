# orrery-ext-provider-openai-compat

Any OpenAI-compatible chat-completions endpoint you configure — a gateway, llama.cpp's server, LM Studio, a local server nobody wrote a crate for.

**Manifest field.** `providers` — this crate is a first-party implementation of
`ExtensionDefinition.providers`, and it loads through `orrery-host` like any
third-party extension: the ledger shows it, a deny rule disables it,
`orrery ext test` runs it. It contributes **one** provider id, and
[`orrery.toml`](orrery.toml) declares exactly that one.

## What it asks for, and why

| Capability | Why |
|---|---|
| `net = ["http://localhost/**", "https://**"]` | The one endpoint of the four that genuinely cannot be named here: this id exists for "whatever you are running", so the address is configuration. It is the honest cost of that, and it is now the cost of **this id alone**. There is also no default `base_url`, so the grant covers nothing until somebody types `--provider openai-compat:<model>@<url>`. Pin the host in policy, where the address is known. |
| `creds = ["openai-compat"]` | A hosted gateway wants a bearer token. Optional: a local server that wants none is `Anonymous`, not a login prompt. |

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
cargo test -p orrery-ext-provider-openai-compat
```

The wire itself is covered in `orrery-openai-wire`, where every case replays a
committed `.sse` file through `RecordedTransport` and opens no socket. What the
grants say is covered in `orrery-harness/tests/gemini.rs`.
