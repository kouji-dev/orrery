# Changelog

## Unreleased

- `OptionalKeyAuth`'s missing-key message says `/providers <grant>` (or
  `orrery providers add <grant>`) instead of the removed `orrery auth login`
  (decision 0003).
- `orrery-ext-provider-gemini` no longer speaks this wire: it is on Gemini's
  native API and uses only the transport, the SSE splitter and the auth.
- Split out of `orrery-ext-provider-openai-compat`, which was one extension
  contributing four provider ids and therefore asking for the union of what all
  four needed: `https://**` and a Gemini credential, granted to somebody running
  ollama on localhost. The four are now four extensions with four manifests;
  this crate is the wire they share and is not an extension.
- `OpenAiCompatProvider` speaks `POST /v1/chat/completions` to ollama, vllm,
  llama.cpp's server, LM Studio and any hosted gateway with the same shape, over
  an injectable `ChatTransport`.
- Streaming chunks map to `ModelEvent`, including tool-call fragments keyed by
  `index`, exposed reasoning under both spellings, and usage with cached prompt
  tokens.
- An unknown `finish_reason` is an error, never `EndTurn`.
- A 400 whose message is a context overflow becomes `ContextTooLong`, so the
  kernel compacts instead of failing the turn.
- `OpenAiCompatProvider::gemini`, `GEMINI_GRANT`, `GEMINI_BASE_URL`,
  `GEMINI_VARS` and `GEMINI_METHODS` moved to `orrery-ext-provider-gemini`; the
  ollama and vllm default ports moved to their own extensions.
- Tests replay committed `.sse` files through `RecordedTransport` and open no
  socket.
