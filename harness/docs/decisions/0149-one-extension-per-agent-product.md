# 0149 · One extension per agent product

**Status.** accepted · 2026-11-22 (decided in session under the user's direction "always think extension")
**Date.** 2026-11-22
**Amends.** decision [0148](0148-every-agent-cli-comes-from-an-extension.md) §2 (where the first-party launchers live)

## Context

- Decision 0148 named five launcher extensions: `claude-code`, `codex`, `pi`, `gemini`, `orrery`.
- `claude-code` and `gemini` are already extension ids: the providers that let Orrery's own agent use a Claude
  Code login and the Gemini API. Two extensions with one id would overwrite each other on install.

## Decision

1. **An agent product is one extension.** Its launcher (the CLI in an ADE tab) and its provider (Orrery's agent
   using it) sit in the same `orrery.toml` when both exist.
2. **`claude-code` and `gemini` gain `[[provides.launchers]]`** beside their provider; they are listed in both groups
   of decision 0144, each with its sentence. Their `[requires] spawn` names the CLI.
3. **`codex`, `pi` and `orrery` stay launcher-only extensions** (`runtime = "none"`) until they have a provider.

## Consequences

- `harness/extensions/launchers/` holds `codex`, `pi` and `orrery`; the `claude-code` and `gemini` launchers move
  into `harness/extensions/crates/orrery-ext-provider-claude-code/orrery.toml` and `-gemini/orrery.toml`.

**Limits.**
- Installing the Claude Code launcher installs its provider's executable too (about one process binary). It runs
  only when Orrery's agent picks that provider, so a person who only wants the tab pays disk space, not memory.

## Open questions

- None.
