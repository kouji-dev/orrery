# Changelog

## Unreleased

- Declares its setup (decision 0003): `Endpoint::Default("http://localhost:11434")`
  — offered only under "advanced" — and two settings, `contextLength` and
  `think` (`on` | `off`). `BASE_URL` is now the server root, since the provider
  speaks `/api/chat`; a `…/v1` base URL is still read as its root.
- `think` goes on the request when set; unset leaves it to the model. An
  unknown value fails the build with the choices in the message.
- A tool result carries `tool_name`, the name of the call it answers.
- Split out of `orrery-ext-provider-openai-compat`, which contributed four
  provider ids under one manifest and therefore asked for the union of what all
  four needed. This extension contributes `ollama` and asks only for what `ollama`
  needs. The wire it speaks lives in `orrery-openai-wire`.
