# 0036 · Video takes run a real model

**Status.** accepted, settled with the user on 2026-11-09
**Date.** 2026-11-09
**Amends.** [0035](0035-videos-from-scripts.md) §5 ("the fixture provider forced"; "a video's model replies are its own,
written in its script") and plan 20's target "no paid model call". Build steps: [plan 20](../plans/20-videos-pipeline.md).

## Context

The first docs clips replayed answers written in their scripts through the fixture provider. On screen that is not
the real flow: no tool call ran, nothing was read, and the answer appeared whole. The owner asked for clips of a real
model working on a sample project, with Anthropic's Claude Haiku 5.5, inside a stated budget (100 USD in total).

## Decision

1. **A world runs a real model unless it has `replies:`.** `world.model` is `provider:model`, by default
   `anthropic:claude-haiku-5-5`. The pipeline writes it into the sandbox config as a person would (`[providers]
   default`, `[providers.<id>] model`), with a cap per run (`[budget] maxTurns = 20`, `maxUsd = 0.25`).
2. **The key is the render shell's variable, never a file.** The take keeps exactly one key, the provider's own
   (`ANTHROPIC_API_KEY`, derived as the host derives it), and drops every other `*_API_KEY`. A world's own `config:`
   still names no provider and no key. A missing key fails before anything runs, naming the variable.
3. **A turn is shown live, for a fixed time.** The `reply: <time>` step cuts to the turn's start, shows that much of it
   at real speed (tool calls, streaming), then cuts to its end. The visible time stays fixed, so captions and zoom are
   still placed before recording.
4. **The workspace is a sample project**, `scripts/shared/worlds/sample-rust` (`greet`, a small CLI with a library and
   no tests), so what the model reads and says is about a plausible project.
5. **Authored replies stay** for a take that must not call a model (no key, no cost, the same every time). A world
   has `model` or `replies`, never both.

## Consequences

- Every render costs money: a docs clip's turn is about 18K tokens, 0.001 USD on Haiku 5.5. The per-run cap stops a
  looping take.
- Takes differ from render to render. A clip waits for text the product shows (the consent choices, the hint under
  the input), never for the model's words, and every render is checked by eye before it is committed.
- The model can choose another path (another tool, a parallel call). The script's prompt is written to keep it on
  the flow the page explains (`Do not run it.`); a take that leaves it fails on its wait.
- A render needs the network and the provider's key. Without them, only `replies:` worlds render.

## Open questions

- Whether launch videos keep a real model or authored replies for their story beats (plan 20, phase 4).
