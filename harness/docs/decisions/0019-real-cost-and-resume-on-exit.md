# 0019 · Providers price their models; the exit says how to resume

**Status.** accepted — asked for by the user on 2026-09-26
**Date.** 2026-09-26
**Amends.** `plans/10-config-layers.md` (`[prices.<model>]` becomes an override, not the only source); `plans/03-provider-layer.md` (a provider declares its prices); the exit summary element (L2·35) in both clients

## Context

Cost was always `$ —`. The kernel could price usage (`PriceTable`), but the
only prices were `[prices.<model>]` tables a person wrote by hand, and nobody
had. Providers already read token usage back (Gemini `usageMetadata`,
OpenAI-compatible `usage` with `stream_options.include_usage`, Ollama
`prompt_eval_count` / `eval_count`, Anthropic `usage`), so the tokens were
there and the money was not.

On quit, the exit summary printed duration, `$ —` and turns, but not the
session's id, so nobody could type `orrery --resume <id>` without looking it
up in `orrery session list`.

## Decision

### 1. A provider declares what its models cost

- `ProviderDef` gains a price sheet: per model, **micro-USD per million
  tokens** for input, output and cached input, with the page it came from and
  the date it was read.
- A pattern is a model id, or a prefix ending in `*` for ids with a dated
  suffix (`claude-haiku-4-5*`). An exact id wins over a prefix, and a longer
  prefix wins over a shorter one.
- A local server (Ollama, vLLM) declares every model free: `*` at $0.
- A generic endpoint (`openai-compat`) declares nothing: it could be anyone's
  gateway at any price.
- Core has no vendor prices. The sheet lives in each provider's crate, beside
  the code that talks to that vendor.

### 2. Configuration overrides it — both routes

`[prices."<model>"]` (plan 10's key: `inputPerMillion`, `outputPerMillion`,
and new `cachedPerMillion`, in micro-USD) wins over any provider's price for
that model. It is how a negotiated rate, a gateway, or a model the sheet does
not know yet is priced (decision 0003).

### 3. Unknown means unknown

A model neither the provider nor configuration prices costs `—`, never a
guess. The exit summary and `run -p` say which model and which key would
price it.

### 4. How cost is computed

```
(input − cached) × input + cached × cached_input + output × output
```

Per pass, with the model in use for that pass, then summed per turn and per
session. A price the provider reports itself (`Usage.micro_usd`) wins over the
sheet. Cost appears in the footer, each turn's outcome line, `/cost`,
`--json`'s `RUN_FINISHED.result`, `run -p`'s stderr line and `orrery telemetry`
(`cost=` on each model request). A cost under a cent keeps four
decimals (`$0.0042`) instead of rounding to `$0.00`.

### 5. The exit says how to come back

The banner node carries the session's id (`session`). On quit, both clients
print it in the exit summary as `resume  orrery --resume <id>`, with the
session's total cost and tokens. `run -p` prints `session <id> · $cost ·
N tokens · resume: orrery --resume <id>` on stderr, with or without
`--json`: stdout stays the answer, or pure AG-UI, whose `RUN_FINISHED.result`
already carries the priced usage (`micro_usd`).

## Consequences

- `PriceTable` gains cached-input prices, patterns and an overlay; the kernel
  holds the table for the provider in use and swaps it on `/model`.
- `AuditEvent::ModelRequest` gains `micro_usd`.
- `NodeKind::Banner` gains `session`.
- Prices go stale. Each sheet names its source and date; a price change is a
  one-line edit in the provider's crate, or a `[prices]` key until then.

## Open questions

1. **Tiered prices.** Gemini Pro and older Claude long-context requests cost
   more above 200k tokens; the sheet prices the lower tier.
2. **Cache writes.** Anthropic charges 1.25× for writing the prompt cache;
   usage does not report writes separately yet, so they are priced as input.
3. **Scheduled changes.** Gemini 3.6–3.8 Flash double on 2027-01-01; the
   sheet has today's price and says so.
