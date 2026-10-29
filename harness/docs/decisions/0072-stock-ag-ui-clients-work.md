# 0072 · A stock AG-UI client works: `/run` is one run, patches are RFC 6902, extras ride in `metadata`

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [plan 08](../plans/08-protocol-transport.md) (`PatchOp::Append`, the `Frame` shape,
`POST /run`); [decision 0038](0038-the-client-role-on-the-wire.md) §2 (where a frame's `seq` sits,
not that it travels with the frame)

> **Amended by decision [0076](0076-every-message-says-who-produced-it.md):** an extension's model call or agent is a `SUBAGENT_*` segment on the stream.

## Context

`docs-site/automate/sdk.md` promised that existing AG-UI clients work unmodified. Nothing tested
it: the `/run` test used a stub hub, and our TypeScript `run()` bypassed the stock `HttpAgent`.
On 2026-10-25 the stock `@ag-ui/client` 1.0 was run against a real `orrery serve` (fixture
provider). It failed on the first frame and saw no events:

1. `POST /run` streamed the whole session: `orrery.user.message` and a `/ui` delta came
   **before** `RUN_STARTED` (`First event must be 'RUN_STARTED'`), a status delta came after
   `RUN_FINISHED` (`The run has already finished`), and the stream never closed.
2. A failed turn sent `RUN_ERROR` **and then** `RUN_FINISHED`; AG-UI ends a run with one of them.
3. `STATE_DELTA` left RFC 6902: surfaces were created with `replace` (the target must exist),
   under a `/surfaces` the state never had, and streamed text used our own `append` op. A stock
   client drops each such delta.
4. `seq`, `merged_from` and `TOOL_CALL_RESULT.outcome` sat beside AG-UI's fields; AG-UI 1.0 strips
   unknown fields, with a warning on every event.
5. A cancelled turn ended in a plain `RUN_FINISHED`, which reads as success.

A proposal to move every `orrery.*` event off AG-UI onto a second channel was weighed and turned
down: AG-UI 1.0 defines `CUSTOM` as "the protocol's extension point for an application's own
events", stock clients pass it through, and the breaks above were about *where* events sat, not
what they were. Decisions 0002, 0038, 0043 and 0053 stand.

## Decision

1. **`POST /run` is one AG-UI run.** Its stream starts with that run's `RUN_STARTED`, then a
   `STATE_SNAPSHOT` (`{ ui, surfaces: {} }`), then only that run's frames, and it closes after
   the run's `RUN_FINISHED` or `RUN_ERROR`. A `/run` sent while a run is in flight is refused
   with `409` (steer through the control route). The session's own stream (`GET /events`, the
   WebSocket, the pipe) is unchanged: it still carries everything, in session order.
2. **A run ends once.** A turn that failed ends in `RUN_ERROR` alone, never followed by
   `RUN_FINISHED`. A cancelled turn ends in `RUN_FINISHED` with `outcome: { type: "cancelled" }`
   (`orrery.turn.cancelled` stays for our clients). `RUN_FINISHED` also carries AG-UI's
   `usage: [TokenUsage]`; `result` keeps our `Usage`.
3. **`STATE_DELTA` is RFC 6902 and nothing else.** A surface is created or swapped with `add`
   (an upsert on an object member). Streamed text — `SurfacePatch::Append` on a surface that is
   neither an open message nor an open call — becomes `add …/kind/chunks` (the first chunk, as a
   one-element array) and `add …/kind/chunks/-` (each next one). The surface's text is
   `kind.value` followed by its chunks; our stores fold the chunks into `value` as they arrive.
   `PatchOp::Append` is gone. `SurfacePatch::Append` in the kernel protocol is unchanged.
4. **Orrery's extras ride in `metadata.orrery`,** AG-UI 1.0's open-by-key field on every event:
   `seq`, `merged_from`, and a tool result's `outcome`. Readers accept the old top-level places
   too, so a recorded stream still replays.
5. **The promise is tested.** A conformance test runs the stock `HttpAgent`, unmodified, against
   the real kernel over `POST /run`, and fails on any verifier error, any rejected patch and any
   stripped field.

## Consequences

- `orrery-agui` (encoder, `Frame`), `orrery-transport` (`/run`), `orrery-client` and
  `@orrery/client` (stores, frame ingress) change; every other client reads frames through those.
- `--json` output changes shape: `seq` is at `metadata.orrery.seq`. Documented in
  `docs-site/automate/wire.md`.
- Not done, and not needed for the promise: `ACTIVITY_*` for tasks, `SUBAGENT_*` for sub-agents,
  the user's message as a `role: "user"` text message, consent as an AG-UI interrupt (an
  interrupt ends the run; our consent waits inside it).

## Open questions

- Tool- and extension-scoped errors (`ErrorScope::Tool`, `Ext`) would still be `RUN_ERROR`; none
  is emitted today. They should become something that does not end the run when the first one is.
