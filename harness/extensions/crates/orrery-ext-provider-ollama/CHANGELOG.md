# Changelog

## Unreleased

- Split out of `orrery-ext-provider-openai-compat`, which contributed four
  provider ids under one manifest and therefore asked for the union of what all
  four needed. This extension contributes `ollama` and asks only for what `ollama`
  needs. The wire it speaks lives in `orrery-openai-wire`.
