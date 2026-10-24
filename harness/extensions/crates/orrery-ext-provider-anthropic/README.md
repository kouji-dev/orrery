# orrery-ext-provider-anthropic

The Anthropic Messages provider: request builder, SSE parser, tool-use blocks, cache_control and usage.

Hand-written: `reqwest` on the workspace's rustls setup, a `POST /v1/messages` body built
out of `serde_json`, and a fifty-line SSE splitter. No vendored SDK — the whole client is
smaller than the translation layer one would need, and it fails in this harness's
vocabulary instead of somebody else's.

Three things it does that are easy to get wrong:

- **It never sleeps and never retries.** A 429 becomes `ProviderError::RateLimited` and
  the kernel decides what that is worth. A provider that retried on its own would spend a
  budget nobody agreed to.
- **It never sees a credential it was not issued.** `auth::Signer` asks the `anthropic`
  grant for one of three: an API key (`x-api-key`, `ANTHROPIC_API_KEY`), an auth token
  (`Authorization: Bearer`, `ANTHROPIC_AUTH_TOKEN`, stored as `anthropic.token`), or an
  OAuth token (`Authorization: Bearer` plus the `oauth-2025-04-20` beta, stored as
  `anthropic.oauth`). `auth = "api-key" | "token" | "oauth"` pins one.
- **It borrows no identity** (decision 0003). OAuth is authorization code + PKCE through
  [`orrery-oauth`](../orrery-oauth), with the person's own client id from `oauthClientId`.
  No shipped client id, no other client's user-agent, nothing added to the system prompt.
- **Dropping the stream aborts the request.** The response lives in a task owned by a
  child `CancellationToken` with a drop guard, so a cancelled turn closes the socket
  rather than quietly finishing at full price. `tests/cancel.rs` proves it against a
  loopback server that watches for the close.

SSE is parsed by hand rather than with `eventsource-stream`; the reasoning is recorded in
[the plan](../../../docs/plans/03-provider-layer.md), task 5.

**No test makes a network request.** The `.sse` fixtures under `tests/fixtures/` are
recorded responses, committed, and replayed in 1-, 7-, 13- and 64-byte chunks to prove the
parser does not depend on framing.

**Manifest field.** `providers` — this crate is a first-party implementation of
`ExtensionDefinition.providers`, and it loads through `orrery-host` like any third-party
extension: the ledger shows it, a deny rule disables it, `orrery ext test` runs it.

**A community provider is exactly this shape.** An `orrery.toml` naming what it provides
and what it requires — here `net = ["https://api.anthropic.com/**"]` and
`creds = ["anthropic"]`, and the host holds it to both — plus one type implementing
`orrery_provider::Provider`. There is no privileged path a first-party provider takes and
a third-party one cannot. The smallest worked example is
[`orrery-ext-provider-fixture`](../orrery-ext-provider-fixture/README.md).

See [`orrery.toml`](orrery.toml) for what it provides and what it requires.
Implementation plan: [`harness/docs/plans/03-provider-layer.md`](../../../docs/plans/03-provider-layer.md).

## What it asks for, and why

| Capability | Why |
|---|---|
| `net = ["https://api.anthropic.com/**", "https://console.anthropic.com/v1/oauth/token"]` | The API, and the one token endpoint OAuth exchanges and refreshes at. A provider that asked for `net = true` could be pointed anywhere by a config change; this one cannot. |
| `creds = ["anthropic"]` | The key arrives from the broker by name at the moment of the call. It is never read from disk, from config or from this crate's own memory, and it never reaches the transcript. |

**It is not linked into `orrery`.** It ships as its own executable in
`extensions/` beside the binary (plan 39 P9). `orrery-harness`'s `anthropic`
feature only links it in-process for that crate's own tests.

## Tests

```
cargo test -p orrery-ext-provider-anthropic
```

Settings: `thinking` (off, low 1024, medium 8192, high 32768 budget tokens), `effort`
(adaptive thinking with `output_config.effort`; wins over `thinking`), `cacheTtl` (`5m`,
`1h`), `oauthClientId`. Signed thinking (`signature_delta`, `redacted_thinking`) is kept and
sent back with the next request of a tool loop; tool ids are sanitised to `[A-Za-z0-9_-]`,
64 characters.

**Not one test makes a request to the network**. The SSE parser is fed
committed byte streams, the request builder is asserted against committed JSON,
and rate limits and cancellation are driven through a stub. There is no API key in
this repository and no test needs one.
