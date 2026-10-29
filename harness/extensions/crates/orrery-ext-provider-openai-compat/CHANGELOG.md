# Changelog

## Unreleased

- Declares its setup (decision 0003): `Endpoint::Required` (always asked),
  `multi` (several named setups, `[providers.<name>] kind = "openai-compat"`),
  and an optional key through `OptionalKeyAuth` — a gateway's bearer token,
  `Anonymous` when there is none.
- **Split.** This crate used to contribute four provider ids — `openai-compat`,
  `ollama`, `vllm`, `gemini` — under one manifest, and a manifest is granted
  whole: it asked for `net = ["http://localhost/**", "https://**"]` and
  `creds = ["openai-compat", "gemini"]` because some of its four needed each.
  `ollama`, `vllm` and `gemini` are now `orrery-ext-provider-ollama`, `-vllm`
  and `-gemini`, each with its own narrow `[requires]`; the shared wire moved to
  `orrery-openai-wire`, which is a library and not an extension.
- What is left here is the generic id: no default base URL, an optional
  credential, and the only `net` grant in the family that still has to be
  narrowed by policy.
