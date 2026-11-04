# 0109 · The Anthropic provider reaches gateways: endpoint headers and query, `compat` for what an endpoint accepts, `options` for what the person chose

**Status.** accepted · 2026-11-02 (the user, in session). Amended by [0112](0112-a-key-leaves-its-providers-hosts-only-once-a-person-says-so.md): the host half of its Consequences.
**Date.** 2026-11-02
**Amends.** nothing. It extends decision [0003](0003-config-is-the-setup.md) (every setting is a
config key, with both routes) and decision [0049](0049-reasoning-is-one-key.md) (`reasoning` stays
the budget key; `effort` and `cacheTtl` keep working under their old names).

## Context

The Anthropic provider dialled `https://api.anthropic.com` with three fixed headers and a fixed set
of betas. A gateway or a compatible endpoint (an API-management product, a corporate proxy, a
third-party Messages endpoint) needs three things the provider could not say:

- **Extra headers and query pairs on every request**: a team header, a subscription key, an
  `api-version` query.
- **What the endpoint accepts.** Some refuse `cache_control`, a one-hour lifetime, `output_config`,
  or a beta. Before this, the only answer was to not use the endpoint.
- **Anthropic's own options by their own names.** `effort`, `cacheTtl` and `thinking` were this
  provider's invented names. `output_config.effort`, `thinking.display`, `cache_control.ttl`,
  `service_tier`, `inference_geo` and `speed` are what the API takes, and a person reading the API
  docs expects them.

## Decision

1. **`headers` and `query` tables** under `[providers.<name>]`. Each value is a literal or `"$VAR"`
   (read from the environment when the provider is built). Both apply to every request: messages
   and the model list.
2. **Refused headers.** A config may not set `x-api-key`, `authorization` or `anthropic-version`
   (any case), nor `anthropic-beta`, `accept` or `content-type`, which the provider sets on each
   request. Each refusal names the key and what to use instead.
3. **`compat` says what the endpoint accepts.** A key left out means Anthropic's behaviour.
   - `compat.cache_control` (bool): `false` sends no `cache_control` at all.
   - `compat."cache_control.ttl"` (bool): `false` never sends a `1h` lifetime.
   - `compat."thinking.type"`: `adaptive`, `enabled` (a budget) or `disabled`. It shapes the thinking
     the person asked for and never turns thinking on by itself; `disabled` sends none.
   - `compat."output_config.effort"` (bool): `false` never sends `output_config`.
   - `compat.anthropic-beta` (list): the betas allowed through. `[]` means none. Absent means all.
4. **`options` are the person's choices, under Anthropic's names.**
   - `options."output_config.effort"`: `low`, `medium`, `high`, `xhigh`, `max`. Wins over `effort`.
   - `options."thinking.display"`: `summarized` or `omitted`.
   - `options."cache_control.ttl"`: `5m` or `1h`. Wins over `cacheTtl`.
   - `options.service_tier`: `auto` or `standard_only`.
   - `options.inference_geo`: sent as written.
   - `options.speed`: `fast`. Sends `speed` and adds the fast-mode beta itself.
5. **Old names keep working, deprecated:** `effort` (now `options."output_config.effort"`),
   `cacheTtl` (now `options."cache_control.ttl"`), `thinking` and `reasoning` (budgets).
6. **Tool input streams eagerly.** Each tool definition carries `eager_input_streaming: true`, and
   the `fine-grained-tool-streaming-2025-05-14` beta is no longer sent.
7. **Errors fail loudly.** An unknown key under `options` or `compat` lists the keys that exist. An
   invalid value names the key and the values it takes.
8. **Secrets.** A literal header or query value is written in the user layer only, the same rule
   `apiKey` follows. A `"$VAR"` is the only form a committed file may hold.

## Consequences

- The provider reads the flat settings it is handed (decision 0003). Its settings are strings, so a
  boolean is `"true"` or `"false"`, and a list is comma-joined. Where a table is nested, the provider
  takes the dotted name (`compat."cache_control.ttl"`) with or without its quotes.
- **Host consent is not part of this decision.** A `baseUrl` on a host other than
  `api.anthropic.com` needs a `net` grant for that host and the key's grant. That is decision
  0109's host half, to be written with the consent work. The URL is built at one place in
  `orrery-ext-provider-anthropic`, which carries a `shortcut:` comment for it.
- The config route needs the host to carry what the provider reads: booleans and lists through
  `settings_under` (`orrery-harness/src/config.rs`), header and query names without the snake-casing
  it applies today, and the literal-secret check (`orrery-config`'s validation) extended to
  `headers` and `query`. These are host changes, outside this extension, and until they land a
  gateway set up by file works only for string values with lower-case names.
- The `fine-grained-tool-streaming` beta is gone from requests. An endpoint that needed it must
  accept tools without it, which Anthropic's own API does.

## Open questions

- `options.inference_geo` takes any non-empty value. Anthropic's accepted values are not pinned in
  this decision; a stricter check waits for the API's list.
- `options.speed` takes only `fast`. Off is leaving it unset.
- A refused header list is short on purpose. A name not on it is sent as written.
