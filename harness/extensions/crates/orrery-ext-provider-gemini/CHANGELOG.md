# Changelog

## Unreleased

- **Native API.** Rewritten on Gemini's own `streamGenerateContent` (SSE,
  `x-goog-api-key`) instead of the OpenAI-compatible surface (decision 0003
  §6): thinking with a level or a budget (`thinking` setting), streamed
  thoughts, `thoughtSignature` round-tripped to the same model, Gemini 3
  function-call ids, one user turn per tool round, cached and thinking tokens
  in usage, finish reasons mapped without guessing. The model list is
  `GET /v1beta/models`, filtered to models that generate content.
- Declares its setup: `Endpoint::Fixed`, a key-help link, the `thinking`
  setting. A `…/v1beta/openai` base URL from an older configuration is read as
  the origin.
- Messages point at `/providers gemini` instead of `orrery auth login gemini`.
- Split out of `orrery-ext-provider-openai-compat`, which contributed four
  provider ids under one manifest and therefore asked for the union of what all
  four needed. This extension contributes `gemini` and asks only for what
  `gemini` needs.
