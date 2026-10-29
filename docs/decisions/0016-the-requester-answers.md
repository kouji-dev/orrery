# 0016 · A flow's question is answered by whoever asked; consent by a client with the grant

**Status.** accepted, settled with the user on 2026-10-17
**Date.** 2026-10-17
**Amends.** [0001](0001-one-runtime-many-machines.md) §4 ("input and consent answers from any of
them reach the session"), restated below; `vision.md` §4 invariant 3 is restated below. The mechanism
is harness decision 0058.

## Context

Several screens can attach to one session. When one of them runs `/model`, the picker is broadcast
and the first answer from any screen wins, so a phone can answer a picker someone opened in the ADE.
`consent.answer` is not checked against the client that sent it either (`orrery-cli/src/control.rs`),
which breaks harness decision 0041 §2 as of 2026-10-17. The relay strips the token and the node
admits a relayed client "on the relay's word", so the session doesn't know who is speaking.

## Decision

1. **A question belongs to the client that asked it.** Pickers and forms from a slash command are
   answered only by that client. Every other client sees the question read-only ("ADE is choosing
   a model…"). A question whose asker detaches is cancelled.
2. **Consent is answered by a client that draws it and holds the grant** (harness 0041 §2, now
   enforced). The first valid answer wins, and every client sees it settled.
3. **Prompts still come from any attached client** of the account. The second-prompt question stays
   open (`vision.md` §6.3).
4. **Every request names who sent it.** The relay stamps the account and the user on `open`. The node
   passes that identity, plus the connection id, down to the session, including through a container's
   bridge.

Invariant 3 now reads: *Consent is answered by a person, once. A prompt reaches every client attached
to the session. The first valid answer from a client holding the grant wins, and every client sees it
settled (harness decisions 0041, 0058).*

## Consequences

- Harness decision 0058 and plan 12's first step implement it.
- Mockups: a read-only "choosing…" state in the chat (`@orrery/chat`), the ADE and the TUI.

## Open questions

- Teams: whose consent counts on a shared machine (`vision.md` §6.5).
