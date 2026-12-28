---
title: Without an SDK
section: Extend
order: 3.5
---

# Without an SDK

An extension is a program that reads JSON-RPC from stdin and writes it to stdout. The SDKs (Rust and TypeScript) only wrap that. This page is the protocol by hand, taken from a worked example in Python with the standard library only: `python-hello-raw`, [whole at the end of this page](#the-whole-example). Its one tool, `greet {name}`, answers `hello, <name>`.

## The manifest

```toml
api     = "orrery-ext/2"
runtime = "python"

[extension]
id      = "python-hello-raw"
version = "0.1.0"

[provides]
tools = ["greet"]
```

`runtime = "python"` starts `python main.py` in the extension's folder. Any other language uses `runtime = "process"` and names its program in a [`[process]`](manifest.md#process) table. Both talk over the child's stdin and stdout.

## Framing

Every message, both ways, is a header, a blank line, then that many bytes of UTF-8 JSON:

```text
Content-Length: 61\r\n
\r\n
{"jsonrpc": "2.0", "id": 4, "method": "$/ping", "params": {}}
```

The length counts bytes, not characters. A body over 64 MiB is refused. stdout is the protocol: log to stderr.

## The handshake

The host's first request is `ext/load`, with the extension's `[extensions.<id>]` table as `config`:

```json
{"jsonrpc": "2.0", "id": 1, "method": "ext/load", "params": {"config": {}, "declared": true}}
```

`data_dir` is added when the host made the extension a folder of its own. Nothing comes before it on stdio: no version exchange, no token.

## Registering a tool

The answer to `ext/load` lists the tools the extension really has. `input_schema` is JSON Schema; the host checks every input against it before a call reaches you.

```json
{"jsonrpc": "2.0", "id": 1, "result": {"tools": [{"name": "greet",
  "description": "Say hello to someone by name.",
  "input_schema": {"type": "object", "properties": {"name": {"type": "string",
    "description": "Who to greet."}}, "required": ["name"]}}], "problems": []}}
```

The model sees it as `python-hello-raw.greet`. A string in `problems` (something it could not bring up, in words a person can act on) degrades the extension instead of failing it.

## Answering a call

```json
{"jsonrpc": "2.0", "id": 2, "method": "tool/call", "params": {"call": "c1", "tool": "greet",
  "input": {"name": "Ada"}, "budget": {"wall_clock_ms": 10000, "output_bytes": 65536,
             "result_bytes": 80000},
  "caller": "person"}}
```

`tool` is the bare name. `budget` is the ceiling the call runs under, and its `result_bytes` how large the answer may be, as JSON, before the model gets only part of it; `caller` and `at` say who called and where. The answer is always an outcome, `ok` or `failed`:

```json
{"jsonrpc": "2.0", "id": 2, "result": {"outcome": {"t": "ok", "value": "hello, Ada"}}}
{"jsonrpc": "2.0", "id": 3, "result": {"outcome": {"t": "failed", "code": "no-such-tool", "message": "no tool `wave`"}}}
```

## Ping, notifications and exit

| The host sends | Answer |
|---|---|
| `$/ping` (a request, `{}`) | `{}`. Unanswered pings in a row count as a hang. |
| A request you do not handle | `{"code": -32601, "message": "no such method: …"}` as `error` |
| A notification (no `id`: `$/cancel`, `config/changed`) | Nothing |
| `ext/shutdown` | `null` as `result`, then exit 0 |
| End of stdin | Exit 0 |

## Test it

```bash
orrery ext test ./python-hello-raw
```

It starts the program and loads it against the mock broker, with no model and no network. The example's own `test/test_protocol.py` drives `main.py` as a child process through every step above.

## Limits

- **Nothing an SDK gives:** no typed `ctx` (`ctx.fs`, `ctx.net`, `ctx.ui`), no hooks, no `register` after load, no cancellation, no retries. Each is a JSON-RPC request or notification you write; the shapes live in `orrery-ext-api`'s `wire.rs`, not in a package for your language.
- **Requests to the host are yours to match:** a reply arrives on the same stdin as the host's requests, by `id`. A program that waits for one reply and drops other messages loses calls.
- **One call at a time unless you thread it:** a tool that blocks also blocks pings.
- **Not a sandbox:** the host withholds handles, but nothing at the operating-system level stops the program opening files, starting processes or connecting out. Only what goes through the host is checked. See [Grants and the supply chain](../work-safely/supply-chain.md).
- **`python` on PATH:** the `python` runtime starts `python`, not `python3`. Where only `python3` exists, use `runtime = "process"` and a `[process]` table.
- **A provider gets whole requests** unless it says it can take them in parts: `"request_delta": true` in its entry of the `providers` list it answers `ext/load` with. Then a request carries `conversation` and `messages_base`, and `messages` holds only what comes after that many; a request with no `messages_base` is whole and starts the conversation again. A provider that does not hold the base answers with error `-32012` and is sent the whole request once. The Rust SDK does this for you; the TypeScript SDK does not yet. A long turn costs a provider that takes whole requests more with every pass.
- **No SDK is promised** for another language. A new one is a new package, not a host change.

## The whole example

`main.py`, as the tests run it:

```python file=harness/extensions/examples/python-hello-raw/main.py
```

Its manifest:

```toml file=harness/extensions/examples/python-hello-raw/orrery.toml
```
