# 0076 · Every message says who produced it

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0006](0006-session-event-thread.md) §2 (stored messages carry an origin);
[decision 0053](0053-the-persons-message-is-on-the-stream.md) (the person's message event
carries its origin); [decision 0072](0072-stock-ag-ui-clients-work.md) (`SUBAGENT_*` is emitted
for an extension's calls)

## Context

- **The inbox already knows.** It records who sent input: `inbox.sent` carries
  `source: person | agent:<id> | ext:<id>`, the spelling decision 0020 uses for callers.
- **Stored messages do not.** A stored user or assistant message carries no origin.
- **AG-UI has a slot nobody fills.** Decision 0072 left AG-UI 1.0's sub-agent attribution
  (`SUBAGENT_*`, `subagentRunId`) unused.

Extensions are about to send input (decision 0078) and call models and agents (decision 0075).
None of that may pose as the person or as the main loop, and a person must be able to see which
extension asked what.

## Decision

1. **Every stored message carries `by`**, its origin:

   | Origin | Who |
   |---|---|
   | `person` | a person |
   | `main` | the main loop: the root, and the default |
   | `agent:<id>` | a sub-agent |
   | `ext:<id>` with `via: input · model · agent` | an extension: input it sent (0078), a model it called (0075), an agent it ran |

   A message stored before this has none: it reads as `person` or `main`, and replay is unchanged.
2. **An extension's model call or agent is its own segment**: the prompt, the answer, the usage,
   and the origin `ext:<id>.model` or `ext:<id>.agent`, parented to the tool call or turn that
   caused it.
3. **On the AG-UI stream the segment is AG-UI's own attribution.** `SUBAGENT_STARTED
   {subagentRunId, name: "<id>.model", parentToolCallId}` opens it, its events carry that
   `subagentRunId`, and `SUBAGENT_FINISHED` closes it. A stock client groups it too.
4. **The person's message stays the person's.**
   - The person's message event (decision 0053) carries its origin.
   - Input an extension sends is drawn as its `shown` says (decision 0078), never as the
     person's.
5. **A client draws a segment as a nested block** under the call that caused it, the way it draws
   a sub-agent: the prompt and the answer, labelled with the extension's `id` from its
   `orrery.toml` and `model` or `agent` (`git · model`), and with the package's description where
   there is room.

## Consequences

- `orrery-proto`: `Origin` and `Via`, the spelling `InputSource` uses, plus `main`.
- `orrery-session`: `by` on `TurnKind::User` and `TurnKind::Assistant`; an entry for an
  extension's model call.
- `orrery-agui`: `SUBAGENT_STARTED` and `SUBAGENT_FINISHED`; `subagentRunId` on a segment's
  events.
- **Every client** — ratatui, Ink, the ADE, cloud web, `@orrery/chat` — draws the nested block,
  with a conformance fixture, and the prototype mockups change in the same change.
- **Cost:** a field per message; two events per extension call.

## Open questions

None.
