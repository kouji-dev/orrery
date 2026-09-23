# Changelog

## Unreleased

- New. OpenAI on its native Responses API (`POST /v1/responses`, SSE), split
  from the generic `openai-compat` endpoint per decision 0003: reasoning effort
  and summaries, encrypted reasoning replayed with `store: false`, the full
  `response.*` event set, cached-token usage, and `GET /v1/models`. Its own
  manifest: one host, one grant.
