# 0035 · Agent mode draws sessions that other agents run through ACP

**Status.** proposed · 2026-11-07 (from the user's session; accepted when the user validates [plan 20](../plans/20-ade-other-agents-through-acp.md))
**Date.** 2026-11-07
**Amends.** [0011](0011-agent-mode-is-the-harness.md) §1 and §3 (Agent mode also lists harness sessions whose loop
is another agent) and its "Later" note on ACP, now settled by harness decisions
[0125](../../harness/docs/decisions/0125-orrery-acp-serves-editors.md) and
[0126](../../harness/docs/decisions/0126-other-agents-through-acp.md).

## Context

- Decision 0011 keeps Agent mode to harness sessions drawn as a chat, never a CLI agent, because a CLI agent gives
  the ADE terminal bytes rather than a stream it can draw.
- Harness decision 0126 runs an ACP agent (Claude Code, Codex, Pi and others) as a harness session. The harness
  turns what the agent says into ordinary session events, so it reaches the ADE as a stream the chat already draws.

## Decision

1. **Agent mode lists harness sessions, whoever runs their loop:** Orrery's own, or another agent through ACP.
   Each is drawn as a chat. A terminal never appears.
2. **New session:** machine → repository → **agent** (Orrery, or an installed ACP agent) → provider (for Orrery
   only; an ACP agent brings its own sign-in and models) → first message.
3. **The rail row and the session header** show the agent's name and icon, mark that its own tools run outside
   Orrery's rules, and show "not reported" for cost when the agent sends none.
4. **Agents are installed in Add-ons → Extensions, through the harness** (harness decision 0101), with the
   harness's consent card.
5. **Sign-in:** an agent that signs in through a terminal opens the system's terminal, outside the ADE, since Agent
   mode has none.
6. **IDE mode does not change** here. Whether it stays is a separate question.

## Consequences

- ADE: the New session dialog, the deck's rail and header, and Add-ons; `@getorrery/chat` and `@getorrery/bind`
  bumped once the harness publishes them. Mockups first, in `design/`.
- Rules out: drawing another agent's terminal in Agent mode.
- Drawbacks: Agent mode now holds sessions whose tools Orrery does not police, and the mark is the only signal.

## Open questions

- Whether the ADE's own CLI adapters (`src-tauri/src/agents`) go. That depends on IDE mode's future.
