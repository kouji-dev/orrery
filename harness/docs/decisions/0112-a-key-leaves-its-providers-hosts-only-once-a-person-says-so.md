# 0112 · A key leaves its provider's hosts only once a person says so; the host carries `headers` and `query`

**Status.** accepted (the user, 2026-11-04)
**Date.** 2026-11-04
**Amends.** [0109](0109-anthropic-provider-endpoint-compat-and-options.md): this is the host half its
Consequences left open, and `headers` and `query` move from the Anthropic provider to the host, so any
provider in a process has them.

## Context

Decision 0109 let the Anthropic provider sit behind a gateway, but left two things to the host. A `baseUrl`
on another host needs the key to go there, while invariant 2 says a credential goes only where its manifest
says. And a process provider has a cleared environment, so it could not read a `"$VAR"` in `headers` or
`query`, and should not hold those values anyway.

## Decision

1. **The question.** A key whose manifest binds it elsewhere, going to the endpoint its setup names, needs an
   answer for that origin. The origin is `scheme://host[:port]`, lower case.
2. **What the person sees.** The consent bar, reading `<key>: send your key to <origin>, which is not one of
   the provider's own hosts`, with the usual four answers:
   - allow once and deny hold for the session, asked once per origin;
   - allow always and deny always are kept.
3. **Where an answer lives.** `~/.orrery/trust.toml`, `[endpoints]` beside `[paths]`, in the user folder only,
   so a project cannot approve its own endpoint.
4. **The commands.** `orrery trust endpoint <url>` is the same answer as allow always, for a run that cannot
   ask. `orrery trust forget-endpoint <url>` asks again. `orrery trust list` shows them, in `--json` too.
5. **Nobody to ask means refused.** `orrery run`, `--consent never`, no answer in time, and a model list (it
   runs under a timeout, often before any turn). The refusal names the command, and nothing is sent.
6. **`--consent always`** allows it for that run and keeps nothing.
7. **Typing it is the answer.** A `baseUrl` typed into `orrery providers add --base-url` or the setup flow is
   approved as if a session had asked. A `baseUrl` written in a file is not: that route is what this guards.
8. **This machine asks nobody.** `localhost`, `127.0.0.1` and `[::1]`: the key stays here.
9. **The host carries the tables.** It reads `headers` and `query` once, when the provider is built, and adds
   them to each request to the configured endpoint, as it adds the key. A process receives its settings
   without them. An unset `"$VAR"`, a refused header or a `!command` fails at build, naming the key.
10. **Secrets follow `apiKey`** (0109 §8, now enforced): a literal under `headers` or `query` is refused in a
    workspace file, and `config explain` masks these values.

## Consequences

- **Existing setups change.** A provider whose manifest binds its key (Anthropic), with a `baseUrl` written in
  a file, now asks. A CI run or `orrery run` fails until `orrery trust endpoint <url>` has run, and the failure
  says so.
- A manifest whose key signs for whatever its `net` allows is not asked: `openai-compat` declares `https://**`,
  because its endpoint is the person's to name.
- A provider linked into the host dials by itself and does not pass this check (the `shortcut:` in
  `orrery-ext-provider-anthropic`). It goes with the in-process providers, plan 39 P9.
- Answers are per origin, not per provider or key: an origin allowed for one setup is allowed for any other.
- `http://` and `https://` of one host are two origins, asked separately.
- `orrery-host-rpc` is where it is checked, in the same place as invariant 2. A deny rule still wins, in the
  broker.

## Open questions

- **Only a key asks.** A `"$VAR"` in `headers` or `query` also goes to the endpoint, with no question, when the
  setup has no key. A trusted workspace could name both the endpoint and the variable.
- **Variables and running agents (direction from the user, 2026-11-04, not built).** A variable's value belongs in
  `config.toml` and stays out of what an agent receives: what is shared with a running agent is stripped of them,
  unless the person consents. That consent is a feature of consent like any other, and its answers are tracked.
  It needs its own decision, covering where the answers live and every route a value takes to an agent.
- Whether an answer should also bind the key, not only the origin.
