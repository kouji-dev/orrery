# 20 · The ADE: sessions that other agents run through ACP

Proposed 2026-11-07, for the user's validation. **Nothing is built.** Covers decision
[0035](../decisions/0035-agent-mode-draws-acp-agents.md). The harness side, harness
[plan 51](../../harness/docs/plans/51-acp-in-and-out.md) part B, comes first.

## Target

- In Agent mode, a person starts a session with Orrery or with any installed ACP agent, and sees it as a chat like any
  other, labelled with the agent.
- Agents are installed from Add-ons → Extensions, through the harness.

## Steps

- [ ] Mockups in `design/` first: the New session dialog's Agent step, the rail row and header marks, the sign-in
      state.
- [ ] New session dialog (`src/app/harness-chat/new-session-dialog.component.ts`, `new-session-flow.ts`): the Agent
      step; the provider step for Orrery only.
- [ ] Deck (`src/app/deck/`): the agent's name, icon and mark on the rail row and the header; "not reported" cost.
- [ ] Add-ons → Extensions (`src/app/extensions/`): agents listed with the kind `agent`, installed through the harness.
- [ ] Sign-in: open the system's terminal for an agent that signs in there.
- [ ] Bump `@getorrery/chat` and `@getorrery/bind` once the harness publishes them.
- [ ] End to end in the dev build: a session with the harness's fixture ACP agent.
- [ ] No ADE commit until the packages are released and the user has tested the ADE.

## Risks

- Agent mode shows sessions whose tools Orrery does not police; the mark has to be clear.
- A session on another machine needs the agent installed on that machine.
- The ADE's own CLI adapters stay until IDE mode's future is settled.
