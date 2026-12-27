# 0153 · A view types into an agent only after the person says yes

**Status.** accepted · 2026-11-22 (decided in session while building [plan 53](../plans/53-one-product-on-native-shell.md) wave 3);
§1, §3 and §5 amended by [0197](0197-text-sent-to-an-agent-never-answers-its-questions.md)
**Date.** 2026-11-22
**Amends.** decision [0143](0143-the-client-runtime-getorrery-app.md) §1 (the `run` command `agent.send`); decision
[0145](0145-the-node-hosts-terminals.md) §3 (only the person opens a terminal: only the person lets a view type in one)

## Context

- The Review extension sends a person's comments to the agent with `run("agent.send", [agent, text])`, which pastes
  the text into that agent's terminal and presses Enter.
- An agent's terminal runs with the person's rights. Text typed there is a prompt to Claude Code, or a command to a
  shell. A view that could type into it without asking could make an agent do anything, which the policy engine
  would never see: the agent's own tools are not Orrery's.

## Decision

1. **`agent.send` asks the person every time**, in a panel the ADE draws (never a view): which extension, which
   agent, the text (its first six lines), and three buttons: Cancel, "Always for `<extension>`", Send.
2. **Nothing is typed before Send.** The view's `run` answers when the person decides: `ok` after Send, a refusal
   ("the person declined to send it") after Cancel.
3. **"Always" holds for that extension until the ADE closes.** It is not written to `config-ade.toml` or anywhere
   else, so a new session asks again.
4. **An unknown or exited agent is refused at once**, with no panel.
5. **One question at a time:** a second `agent.send` while a panel is open declines the first.

## Consequences

- `harness/clients/app/ui/panels.tsx` draws the panel; `tests/wave3.rs` proves each rule.
- `docs-site/extend/views.md` and `docs-site/use/ade-extensions.md` say that sending asks.

**Limits.**
- A person who chose "Always" can be sent anything by that extension until they close the ADE.
- The panel shows the first six lines, 70 columns each; longer text is summarised as a count of the lines left out.

## Open questions

- A persistent per-extension allowance, declared in `[requires]` and shown at install.
