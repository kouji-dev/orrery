# 0038 · The client role on the wire: JSON-RPC framing, AG-UI payload, the terminal kept

**Status.** accepted — settled with the user on 2026-09-30
**Date.** 2026-09-30
**Amends.** decision [0016](0016-one-context-api-every-runtime.md) §"Client control wire" (same calls, new carrier); `plans/08-protocol-transport.md` (client transport)

> **Amended by [decision 0072](0072-stock-ag-ui-clients-work.md):** a frame's `seq` (and `merged_from`) sit in `metadata.orrery`, AG-UI 1.0's open field, not beside the event's own fields.

## Context

A client is now an extension (0037), but its traffic is not a tool call: a
long-lived, ordered, high-rate stream of frames out, and small intents back,
with replay by sequence number (`Control::reattach`). And a terminal client
needs the tty, which an extension's stdio (its JSON-RPC pipe) cannot give.

## Decision

1. **One framing, two method sets.** The client role uses the extension
   host's JSON-RPC 2.0 framing and transport (`orrery-jsonrpc`), with the
   method set `orrery-client/1`. Not gRPC; nothing new to frame.
2. **The payload stays AG-UI.** Frames go out as notifications
   `client/frames` (a batch of AG-UI events with their `seq`, so `next_batch`
   coalescing survives); the ADE and any web client keep speaking AG-UI.
3. **`Control` is the request set, one method per call:** `control/submit`,
   `cancel`, `consent`, `intent`, `ui_intent`, `command`, `reattach`, plus
   `state/watch` and `state/unwatch` (decision 0016, unchanged).
   `client/attach` (request: carries `orrery-client/1`, the session, the
   client's declared capabilities and size) and `client/detach` open and close
   it. A method the client's grant does not cover is refused with the grant
   named (denial is a value).
4. **The terminal is not the pipe.** A client granted `tty` is spawned with
   stdin, stdout and stderr inherited from the host's terminal; the JSON-RPC
   channel is a separate pipe or socket, its address in `ORRERY_ENDPOINT`
   (`ORRERY_SESSION` names the session), as Ink's launch does today. Every
   other role keeps stdio as its channel.
5. **Linked clients go through the same calls.** A `native` client in the
   host process is handed the two ends of an in-process channel that carries
   the same messages; `Frames` and `Control` remain the Rust trait view of
   them, so ratatui does not change how it draws.
6. **Backpressure is the client's.** A client that stops reading loses its
   own frames and re-attaches from its last `seq` (invariant 9); it never
   slows the run.

## Consequences

- `orrery-ext-api` gains the `orrery-client/1` types (typegen for the Node
  and Python SDKs); `@orrery/client` speaks it.
- `orrery-client-host`'s `Frames` / `Control` become adapters over it.
- A Node SDK `defineClient` sits next to `defineExtension`.

## Open questions

- Whether `orrery-client/1` is versioned as its own major (invariant 10) or
  with `orrery-ext`. Default: its own.
