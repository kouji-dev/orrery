# 0049 · Reasoning is one provider key

**Status.** accepted
**Date.** 2026-10-14
**Amends.** `plans/23-provider-setup.md` §2b ("Params go through the config the same way": `thinking` / `effort` / `think` become aliases of one key)

## Context

How hard a model thinks was configurable on every provider that has such a
parameter, each under its own word: Anthropic `thinking` (a budget) and
`effort` (adaptive), OpenAI `effort`, Gemini `thinking`, Ollama `think`. A
client that wanted to set it for "the default provider" — Cloud's Agent
defaults, a settings page in any client — had to know each vendor's key, and
a provider without one gave no way to say so. Cloud showed a note row
instead of a control ("no harness config key").

## Decision

1. **One key.** `[providers.<name>] reasoning = "off" | "low" | "medium" | "high"`.
   Unset leaves it to the provider (its own default, or its older key).
2. **The capability is named in core, the parameter is the provider's.**
   `orrery-ext-api` gives `ProviderSettings::reasoning()` (parse, with the
   accepted values in the error) and `SettingSpec::reasoning(help)`. Each
   provider crate maps the level to its own wire parameter and declares the
   setting, so `/providers` offers it under "advanced".
3. **Older keys stay as aliases.** `thinking`, `effort` (OpenAI) and `think`
   are still read when `reasoning` is unset; `reasoning` wins when both are
   set. Anthropic's `effort` (adaptive thinking, a different parameter with a
   `max` level) is not an alias and still wins over both.
4. **A provider with no parameter ignores it, and says so where it is set.**
   `openai-compat`, `vllm` and `fixture` declare no `reasoning` setting; the
   key is accepted and has no effect. Cloud draws the note in place of the
   control for such a kind.
5. **Configuration is the setup** (decision 0003): Cloud writes the key
   through its pending change, the `/providers` page writes the key, and the
   file alone reproduces either.

## Consequences

- The mapping table lives in `plans/23` (addendum) and `running-locally.md`.
- A third-party provider supports it with one call and one declaration.
- The ADE's per-CLI "Reasoning effort" (Claude Code `--effort`, Codex's
  override) is not this key: external CLIs are not harness providers.

## Open questions

- Per-request override (a `/reasoning` command for the next turn) — a run
  parameter, not a setup key; not decided here.
- `reasoning_effort` on the generic Chat Completions wire: some servers take
  it, some 400 on it; left off until a server can declare it.
