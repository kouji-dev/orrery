---
title: The wire protocol
section: Automate
order: 3
---

# The wire protocol

A client talks to a kernel (`orrery serve` or a node) in two directions:

- **Frames out:** the kernel pushes [AG-UI](https://docs.ag-ui.com) events. Every frame carries a `seq`.
- **Requests in:** the client sends intents, never state. The kernel validates each one.

A client renders what it receives; it never writes the kernel's state directly.

## Transports

One HTTP listener serves every route:

| Route | What |
|---|---|
| `POST /run` | AG-UI's own: a `RunAgentInput` in, `text/event-stream` out. An off-the-shelf AG-UI client works. |
| `GET /events` | The same stream without starting a run: watch a session someone else drives. `?session=<id\|new>`. |
| `POST /control` | One request in, its reply as JSON out. |
| `GET /ws` | A WebSocket: the pipe's protocol, one JSON frame per message. |

A pipe (`pipe:<name>`) speaks the same protocol as `/ws`, one JSON object per line.

**Auth.** A request from loopback needs no token. Any other needs `Authorization: Bearer <token>` (or `?token=`, or `token` in the `Hello` over a WebSocket), from `orrery node token`.

## Requests

Each request has a `t` and an `id`:

| `t` | Does |
|---|---|
| `session.attach` | Attach to a session, replaying from `since`. |
| `turn.submit` | Submit a prompt. |
| `run.send` | Send input to a run: `target` is `steer` (next step), `queue` (after the current task) or `inject` (context, no wake). |
| `turn.cancel` | Cancel a turn. |
| `intent` | Answer a surface: a form submitted, a choice picked. |
| `ui.intent` | Act on a UI node: a list item chosen, a button pressed. |
| `consent.answer` | Answer a consent prompt. |
| `command` | Run a command by name. |
| `state.watch` · `state.unwatch` | Watch one extension's public state key. |
| `query` | Ask about state. |
| `sessions.list` · `sessions.new` · `sessions.end` | A node's sessions. |

```bash
curl -s -X POST http://127.0.0.1:<port>/control -H "content-type: application/json" \
  -d '{"t":"run.send","id":"r1","session":"<id>","input":{"text":"use vitest"},"target":"steer"}'
```

On a pipe or WebSocket, every request gets a reply:

```json
{"t":"reply","reqId":"r1","ok":true,"value":{}}
{"t":"reply","reqId":"r2","ok":false,"error":"what to do"}
```

A frame always has `seq` and never `t`; a reply has `t` and never `seq`. A reader that does not know replies can skip them. Over HTTP, the body is the reply's `value`, and a non-2xx status is `ok: false`.

## Resuming

`seq` is the whole resumption story. A client that sees a gap, or reconnects, attaches again with `since` set to the last `seq` it has, and the kernel replays from there.

## Orrery's own events

Beyond AG-UI's standard events, Orrery sends `CUSTOM` events named `orrery.*`, such as `orrery.user.message` (every prompt or steer, before its run), `orrery.state.changed` (a watched key changed) and `orrery.consent.resolved` (a prompt was answered elsewhere).

## Declaring what a client draws

A client that connects over HTTP has no manifest. It declares itself: `GET /events?client=<name>&draws=<id>,<id>,...`. A client missing a required element is refused, naming it. One that declares nothing can watch but cannot answer consent. See [Clients](../extend/clients.md).

## The schema

The full types are generated from the Rust definitions into `harness/protocol` (`protocol.schema.json`, `protocol.d.ts`). They are not hand-edited.
