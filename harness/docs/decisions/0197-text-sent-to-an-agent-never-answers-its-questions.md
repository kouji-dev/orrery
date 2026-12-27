# 0197 · Text sent to an agent never presses keys, and never answers its questions

**Status.** proposed · written by the builder loop (run4) with the change that acts on it; its row in the decision
index is added when the maintainer accepts it
**Date.** 2026-12-27
**Amends.** decision [0153](0153-a-view-types-into-an-agent-only-after-yes.md) §1 (the text shown), §3 ("Always") and
§5 (a second question)

## Context

- Text sent with `agent.send` was written to the terminal as it came: control characters in it were keys, and could end
  the paste and press Enter.
- The Enter after it answered whatever the agent was asking, a permission included. With "Always", nobody saw it.
- A second send took the open question's place, so a click meant for the first text could approve the second.

## Decision

1. **Text is text.** A paste, a dropped file's path, or a text sent by a view, an extension or New session reaches a
   program without control characters, tab and line breaks excepted.
2. **Nothing is sent while the agent is known to be asking**, "Always" or not. The node checks it as it writes, not the
   app.
3. **"Always" still asks** when the agent may be asking, when the tab runs a shell, and when part of the text cannot be
   seen. Amends 0153 §3.
4. **The panel shows the whole text**, 20,000 characters and 2,000 lines at most, and says when something is left out or
   invisible. Amends 0153 §1.
5. **A second send while a question is open is refused**; the first keeps its question. Amends 0153 §5.
6. **A new session's first prompt asks too**, once its program takes a paste, or after 10 seconds.

## Consequences

- `terminal.input` has a `guard`, and two refusal codes; `docs-site/automate/wire.md` describes them.
- A send that would answer a permission has to be sent again once the person has answered it.
- `docs-site/use/desktop.md` says what a person sees; `harness/clients/desktop/tests/send_text.rs` proves the rules.

**Limits.**
- An agent that reports no state cannot be guarded: the panel warns only of what is known.
- After a question, every send asks until the agent's turn ends: no hook says that the question was answered.
- An older service checks nothing; the app then checks what it knows itself.
- A view that sent two texts at once and relied on the second now gets a refusal for it.

## Open questions

- 0153's: a per-extension allowance declared in `[requires]`.
