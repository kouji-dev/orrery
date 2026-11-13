# 0135 · What "down to the loop" and "any language" mean, and what proves each

**Status.** accepted for §1, §3 and §4 · 2026-11-12 (the user, in session: "our proposal compares to Pi is that you
can use any language … for now I kept it strict for Rust and TypeScript"; "down to the loop. Yes, we need to make
that work correctly"). §2 is proposed: it reads the user's words against decisions 0008 and 0078 and awaits review.
**Date.** 2026-11-13
**Amends.** nothing. It states what the site may claim under decisions [0008](0008-run-and-agents.md),
[0066](0066-every-extension-is-a-process.md) and [0078](0078-extensions-drive-the-run.md).

## Context

The site says "Shape every level, down to the loop" and showed a `flow` key that does not exist; no example used a
driver ([the audit](../audits/2026-11-12/product-and-positioning.md), items 78 and 86). It also said "any Wasm
language", and Wasm does not run. Pi's extensions are TypeScript modules inside Pi's process.

## Decision

1. **The pitch against Pi is "extensions in any language".** An extension is a process that speaks the protocol.
   SDKs exist for Rust and TypeScript; any other language works without one, and a new SDK is added when asked for.
   The site and the docs say which is which, in a table.
2. **"The loop" is what an extension shapes through the seams that exist** (proposed): the top, the log each pass,
   the tools offered, compaction, the request's options, each tool call, memory, and what happens between turns
   (`driver`, `run.send`, timers, holds). The pass itself, the policy check, the budgets and the recording stay
   core's, as decisions 0008 and 0078 §6 say: nothing returns "continue".
3. **Each claim has a worked example in the repository, tested and replayable with no model:**
   - `harness/extensions/examples/node-plan-act-verify`: a driver, a context section and a `tool.before`
     interceptor turn one prompt into plan, act and verify;
   - `harness/extensions/examples/python-hello-raw`: an extension in Python with no SDK.
4. **The site shows only keys and commands that exist.** `driver`, not `flow`.

## Consequences

- `docs-site/extend/the-loop.md` walks the first example; `docs-site/extend/without-an-sdk.md` the second.
- Measured (the checklist, items 78 and 86): with `driver = "plan-act-verify"` one run gives five model answers
  (plan, three steps, verify); without it, one. The Python extension passes `orrery ext test` and answers a call.
- Drawbacks, said on the pages: a driver costs one more turn per step; an extension with no SDK has no hooks, typed
  context or retries; no runtime that runs today is a real boundary.

## Open questions

- Whether a seam inside the pass is wanted (an extension that decides whether the pass repeats). It would reverse
  0008 and 0078 §6, so it needs its own decision.
- A Python SDK.
- An extension is not told that a run started, so a run cancelled midway leaves the example's plan behind.
