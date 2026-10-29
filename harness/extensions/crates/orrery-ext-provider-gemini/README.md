# orrery-ext-provider-gemini

Google Gemini on its native API, as an Orrery provider: one host, one credential.

**Manifest field.** `providers` — this crate is a first-party implementation of
`ExtensionDefinition.providers`, and it loads through `orrery-host` like any
third-party extension. It contributes **one** provider id, `gemini`, and
[`orrery.toml`](orrery.toml) declares exactly that one.

## The wire

| What | Request |
|---|---|
| A turn | `POST https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse`, key in `x-goog-api-key` |
| The picker | `GET …/v1beta/models?pageSize=1000`: models that support `generateContent`, `models/` stripped |

- **Request.** `contents` (`user` / `model`), `systemInstruction`,
  `generationConfig` (`maxOutputTokens`, `temperature`, `stopSequences`,
  `thinkingConfig`), `tools[].functionDeclarations[]` with
  `parametersJsonSchema`, `toolConfig.functionCallingConfig.mode = AUTO`.
  Every result of one tool round goes back in one user turn, as
  `functionResponse` parts (`{output}` or `{error}`).
- **Thinking.** Streamed as thinking (`thought: true` parts). Gemini 3 takes a
  `thinkingLevel`, 2.5 a `thinkingBudget`, 2.0 no `thinkingConfig` at all.
- **Thought signatures.** A `thoughtSignature` on any part is remembered by the
  provider and sent back on the same part, to the same model only, and only
  when it is valid base64. The transcript has no field for it, so the memory
  lasts as long as the provider instance.
- **Call ids.** Gemini 3 and later get `id` on `functionCall` and
  `functionResponse`, sanitised to `[A-Za-z0-9_-]`, at most 64. A call Gemini
  sent without an id, or with a duplicate, gets `<name>_<n>`.
- **Usage.** Emitted once, at the end (Gemini repeats it on every chunk).
  `input_tokens = promptTokenCount` (cached tokens included, as `Usage` counts
  them), `cache_hits = cachedContentTokenCount`,
  `output_tokens = candidatesTokenCount + thoughtsTokenCount`.
- **Stop.** `STOP` → end turn (tool use after a call), `MAX_TOKENS` → max
  tokens, safety / recitation / blocklist → refusal; `MALFORMED_FUNCTION_CALL`,
  `OTHER` and anything unknown are errors, as is a stream with no finish
  reason.
- **Errors.** 400 `API_KEY_INVALID` and 401/403 → auth (the message says
  `/providers gemini`), 400 "input token count … exceeds" → context too long
  with its numbers, 404 → no such model, 429 → rate limited (`Retry-After`, or
  `RetryInfo.retryDelay`), 5xx → server error.

## Setup (decision 0003)

```toml
[providers.gemini]
model = "gemini-2.5-flash"
apiKey = "$GEMINI_API_KEY"   # or the key itself, in the user layer only
thinking = "medium"          # off | low | medium | high; unset lets the model decide
```

The endpoint is `Endpoint::Fixed` — the setup never asks for it; `baseUrl` can
still point at a proxy. The key step links to <https://aistudio.google.com/apikey>.
`GEMINI_API_KEY`, then `GOOGLE_API_KEY`, are read when no key is configured.

## What it asks for, and why

| Capability | Why |
|---|---|
| `net = ["https://generativelanguage.googleapis.com/**"]` | There is exactly one host. |
| `creds = ["gemini"]` | The API refuses a request without a key, so the key is **required**: a missing one is `NeedsLogin`, not `Anonymous`. |

## Shared code

The transport seam (`ChatTransport`, `RecordedTransport`), the SSE splitter
and `OptionalKeyAuth` come from [`orrery-openai-wire`](../orrery-openai-wire).
Its chat-completions builder and mapper are not used.

## Tests

```
cargo test -p orrery-ext-provider-gemini
```

Every case replays a hand-written file under `tests/fixtures/` through a
recording transport; no socket is opened and no key is real. What the grants
say is also covered in `orrery-harness/tests/gemini.rs`.
