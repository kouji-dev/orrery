# 0136 · A model's output limit, an unattended run's pass limit, and `net` for an agent

**Status.** accepted · 2026-11-13 (the user, in session: asked for every item of the 2026-11-12 audit to be fixed and
its decision written; these are items 74, 81 and 103)
**Date.** 2026-11-13
**Amends.** decision [0070](0070-each-model-has-its-own-context-window.md) (a model's entry gains its output limit);
decision [0029](0029-budgets-main-free-children-capped.md) (main's run is unlimited: no longer under `run -p`);
decision [0132](0132-a-shell-command-is-asked.md) §4 (the load-time grant, now for `net` too).

## Context

Measured on harness 0.4.0 ([the audit](../audits/2026-11-12/README.md)):

- every request asked for `max_tokens: 4096`, whatever the model, and an answer cut at that cap ended the run with
  exit 6 (item 74). The context reserve, 4,096 by default, capped it a second time;
- `orrery run -p` with a model that keeps calling a tool ran until it was killed (item 103);
- there was no way to fetch a web page (item 81), and when a `web` extension was written its tool was never offered:
  the main agent's capability ceiling had no `net`, so a tool that needs it was dropped at load.

## Decision

1. **A model's entry carries its output limit beside its window.** A provider fills it when its listing says so
   (Anthropic, Gemini); otherwise it is unknown.
2. **A request asks for the model's limit, else 16,384, never more than a quarter of the window.** `maxOutputTokens`
   in config wins, capped by the model's limit. With `contextReserveTokens` unset, the reserve is that same number.
3. **`orrery run -p` stops at 200 passes** when no layer sets `budget.maxTurns` and `--max-turns` is not passed. A
   written `maxTurns = 0` means unlimited, as before. At a terminal, main's run stays unlimited.
4. **The main agent's ceiling includes `net`.** The rules still decide every request: with no `net` rule, a request
   is refused, and the refusal names the rule that allows that host.
5. **A `net` requirement is granted when an extension loads unless a deny covers it whole**, as `spawn` is. Each
   request is checked per host when it is made. The streaming fetch stays pre-granted only for Orrery's own
   extensions.
6. **`web` is one of Orrery's own extensions, not a default.** It has one tool, `web.fetch`. It has no search: a
   search needs a provider or a key, which is a decision of its own.

## Consequences

- A long file write no longer dies at 4,096 tokens. Measured: the request to a mock endpoint asks for 8,192 for a
  model with no listed window, 16,384 for a 200K window.
- A script that relied on `run -p` running past 200 passes sets `maxTurns`.
- A person who wants the agent to read the web installs `web` and adds a `net` rule, or an `ask`.
- Drawbacks: an older model whose real limit is below 16,384 and that its provider does not list will refuse the
  request, until `maxOutputTokens` is set for it; `ask = ["net(domain: *)"]` also asks before a provider's own
  requests where rules decide those.

## Open questions

- A search tool, and which provider it uses.
- Whether `web` joins the first-run defaults.
- The entry for `web` in `extensions.json` and its release zip, which live in another repository.
