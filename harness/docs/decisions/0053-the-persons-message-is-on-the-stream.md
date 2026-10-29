# 0053 · The person's message is on the session's stream

**Status.** accepted
**Date.** 2026-10-16
**Amends.** nothing (fills a gap in decisions [0045](0045-relay-and-the-ws-wire.md) and [0050](0050-attachments-are-agui-content-parts.md); platform decision 0001, one session many clients)

> **Amended by decision [0076](0076-every-message-says-who-produced-it.md):** the person's message event carries its origin; input an extension sends is never drawn as the person's.

## Context

What a person typed reached other clients only as the screen document's
`/turns/<turn>/echo`, which exists only where a screen is declared, and a
replayed history (a late joiner past the ring, a resumed host session) did
not carry it at all (`replay.rs`: "the user's own text is not re-emitted").
Cloud web beside the ADE, a joiner, and every resumed session showed the
agent's answers and none of the questions.

## Decision

1. **Every prompt or steer a client sends is an event on the session's
   stream**: AG-UI `CUSTOM` `orrery.user.message`, value
   `{ id, role: "user", content, run_id, attachments, steer }`. It is sent
   before the run it opens (`run_id` is that run's), or, for input that
   joins a run in flight, with `steer: true` and that run's id.
2. **A `Custom`, not `TEXT_MESSAGE_*` with role `user`**: every client today
   draws a text message as the assistant's, so a role it ignores would draw
   the question as the answer. A client that does not know the name skips it.
3. **History carries it**: a node's replay of stored turns (late joiner,
   resume) puts each `User` row's message before its run, once. The files a
   prompt carried are named on it, no longer replayed as answer text.
   `orrery replay` (the CLI) is unchanged.
4. **Attachments are named, not sent**: `{ type, filename? }`. The bytes are
   the model's, in the store; the ring is not a file store.
5. **The sender draws it once**: it matches the message to its own pending
   echo by text and takes the run from `run_id`; `id` is `<run>:user` for
   the message that opened a run.
6. **`run -p` is unchanged**: it sends nothing through a client, so its
   output has no such event. A client-driven session's json output
   (`orrery --json` reading prompts, `attach --ui json`) does carry it — the
   json renderer draws everything.

## Consequences

- `Publisher::user_message` (orrery-cli), `orrery_agui::USER_MESSAGE` /
  `user_message_event`, `@orrery/client` `USER_MESSAGE`; the chat
  (`chat-angular`) draws it.
- Tests: `node_sessions.rs`
  `every_client_sees_the_persons_messages_live_in_history_and_after_a_restart`;
  `chat-angular/test/user-messages.spec.ts`.

## Open questions

- The terminal clients still draw the question from the screen document's
  echo; a session without a declared screen shows it only in clients that
  read this event.
