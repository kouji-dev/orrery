# orrery-ext-provider-openai

OpenAI on its native Responses API, as an Orrery provider: one host, one credential,
reasoning replayed.

`POST {base}/v1/responses` over SSE with `Authorization: Bearer`, and `GET /v1/models`
for the picker. The generic chat-completions endpoint stays in `openai-compat`
(decision 0003: one extension per vendor, on the vendor's own wire).

**Manifest field.** `providers` — this crate is a first-party implementation of
`ExtensionDefinition.providers`, and it loads through `orrery-host` like any third-party
extension. It contributes **one** provider id, `openai`, and [`orrery.toml`](orrery.toml)
declares exactly that one.

## What it asks for, and why

| Capability | Why |
|---|---|
| `net = ["https://api.openai.com/**"]` | One host. `baseUrl` can still point it at a proxy by hand, and the host holds the proxy to the same grant. |
| `creds = ["openai"]` | The Responses API answers 401 without a key, so the key is **required**: a missing one is `NeedsLogin`, and the message says `/providers openai`. Read from `OPENAI_API_KEY`. |

## Setup

```toml
[providers.openai]
model = "gpt-5"
apiKey = "$OPENAI_API_KEY"
effort = "medium"   # none | low | medium | high; unset leaves the model's default
```

The endpoint is `Fixed`, so setup never asks for it; the key step links to
<https://platform.openai.com/api-keys>; `effort` is offered under "advanced".

## What goes on the wire

- `instructions` (the system prompt), `input` items (`message`, `function_call`,
  `function_call_output`, `reasoning`), `max_output_tokens` (at least 16), `store: false`,
  `stream: true`, tools as `{type: "function", name, description, parameters, strict: false}`.
- With `effort` set: `reasoning: {effort, summary: "auto"}` and
  `include: ["reasoning.encrypted_content"]`; `effort = "none"` sends `{effort: "none"}` alone.
- Not sent: `stop` (the API has none) and `prompt_cache_key` (`ModelRequest` carries no
  session id yet; OpenAI's automatic prefix cache still applies).

## Reasoning replay

With `store: false` OpenAI keeps nothing, so reasoning carries over only if it is sent
back. A `Thinking` block holds text and a `CallId` is a uuid, so neither can carry the
encrypted item or the server's `call_…`/`fc_…`/`msg_…` ids. `replay::Replay` keeps them
beside the transcript, in memory, keyed by the minted `CallId` (or the streamed text for
a response with no call), and replays them — same model only — in server order before
the items they preceded. What it cannot find (another provider's turn, a restart,
another model) goes out plain: valid, without the reasoning. Foreign call ids become
`call_<32 hex>`, the same for a call and its result.

## Usage

`input_tokens` includes the cached tokens (as `Usage::input_tokens` does);
`input_tokens_details.cached_tokens` is `cache_hits`. `output_tokens` includes
`output_tokens_details.reasoning_tokens`, which are billed as output.

## Tests

```
cargo test -p orrery-ext-provider-openai
```

**No test makes a network request.** Hand-written `.sse` fixtures under `tests/fixtures/`
(text, reasoning summary, function call with encrypted reasoning only on the terminal
response, truncation, refusal, `response.failed`, `error`, a stream cut off) are replayed
through `RecordedTransport` in 1-, 7-, 64-byte and whole chunks. Request bodies are
asserted key by key, including the two-request reasoning round trip.
