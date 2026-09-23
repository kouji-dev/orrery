# Changelog

## Unreleased

- Declares its endpoint as `Endpoint::Default(BASE_URL)`: offered only under
  "advanced" in the setup (decision 0003).
- Split out of `orrery-ext-provider-openai-compat`, which contributed four
  provider ids under one manifest and therefore asked for the union of what all
  four needed. This extension contributes `vllm` and asks only for what `vllm`
  needs. The wire it speaks lives in `orrery-openai-wire`.
