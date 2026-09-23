# 0003 · Configuration is the setup; providers are named instances that declare their own setup

**Status.** accepted
**Date.** 2026-09-24
**Amends.** `plans/21-onboarding-and-model-switching.md` ("Keys", "No key is ever written here", `/login`); `plans/03-provider-layer.md` (one extension per vendor, native wires)

## Context

Setting a provider up went through a flow (`/login`) whose result was spread
over three places — `config.toml` for the provider and model,
`~/.orrery/credentials` for the key, the environment for anything else — and
parts of it could only be reached one way: a key could never be written by
hand into the configuration, and settings such as `contextLength` could only
be written by hand. The flow asked every provider for an endpoint URL,
because core had no way to know that Gemini's is fixed. One table per
provider id meant one setup per provider: two OpenAI-compatible endpoints
could not coexist. And Gemini rode on the OpenAI-compatible wire, which cost
it everything its native API has (thinking, thought signatures, cached-token
usage) and broke on the first field the two disagree on (`max_tokens`).

`/login` also named the wrong thing: Orrery has no account to sign in to.

## Decision

1. **Configuration is the setup.** Everything a command, a flow or the UI
   configures is a key in `config.toml`, and writing that key by hand has the
   same effect. The two routes are interchangeable and neither has a
   capability the other lacks. The only state outside configuration is
   runtime state: OAuth tokens and their refresh, sessions, trust answers.
2. **Keys live in the configuration.** `[providers.<name>] apiKey` is either
   the value itself or `"$VAR"` — the name of an environment variable holding
   it, in which case the file never holds the secret. A literal key is
   accepted in the **user** layer only; a workspace layer (which gets
   committed) may only reference a variable, and a literal there is refused
   with the fix in the message. The host resolves the key into the credential
   store and strips it from the settings handed to the extension, so an
   extension still never holds a secret (invariant 2). Precedence: the
   configured `apiKey`, then `~/.orrery/credentials` (OAuth tokens, earlier
   logins), then the provider's declared environment variables.
3. **A provider setup is a named instance.** `[providers.<name>]` carries
   `kind`, the provider id that serves it; `kind` defaults to the table name,
   so `[providers.gemini]` means what it always did. `/model`, `--provider`
   and `[providers].default` name instances. Each instance has its own
   credential grant.
4. **A provider declares its setup.** `ProviderDef` says whether it needs an
   endpoint (`Fixed`, `Default`, `Required`), where to get a key, whether it
   may have several instances, and its auth methods. The host draws the steps
   from that declaration and asks nothing a provider did not declare.
5. **`/providers` is the one entry point.** It lists every provider kind and
   instance with its state and model count, and opens a provider's page:
   set up, change the key, the endpoint, the models, sign out, remove.
   `/login`, `/logout` and `orrery auth` are removed. The CLI mirror is
   `orrery providers add | remove | status`.
6. **One extension per vendor, on its native wire.** Ollama (`/api/chat`),
   Gemini (`streamGenerateContent`), OpenAI (Responses API) and Anthropic
   (Messages API) are separate crates; `openai-compat` stays for generic
   endpoints only.
7. **No borrowed identities.** A provider's OAuth method declares its shape
   (authorize and token URLs, scopes, redirect); the client id is
   configuration (`oauthClientId`). Orrery ships no other product's client id
   and never presents itself as another client.

## Consequences

- `plans/23-provider-setup.md` builds it.
- Every flow that saves something saves config keys; a test per flow checks
  that the file alone reproduces the state.
- Error messages that said `orrery auth login X` or `/login` now say
  `/providers X` or `orrery providers add X`.
- `config explain` masks a literal key.

## Open questions

- A `/config` command that sets any key by path, for settings no page covers.
- Whether OAuth tokens should also be representable in configuration for
  headless machines.
