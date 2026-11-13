# `python-hello-raw`

An Orrery extension in Python with no SDK: one file, standard library only, that speaks the
extension protocol itself. One tool, `greet {name}`, answers `hello, <name>`.

It is the smallest correct subset of [`ci-watch`](../ci-watch/main.py), which also speaks the raw
protocol: the same framing and dispatch, without its UI, timer and requests to the host. Any
language that can read stdin and write stdout can do what `main.py` does; the walk-through is
[Without an SDK](../../../../docs-site/extend/without-an-sdk.md).

## What it shows

| Step | In `main.py` |
|---|---|
| Framing | `frame` and `read_message`: `Content-Length: N\r\n\r\n` then N bytes of JSON |
| Handshake | `ext/load` answered with `{"tools": [greet], "problems": []}` |
| A call | `tool/call` answered with `{"outcome": {"t": "ok", "value": "hello, Ada"}}` |
| Heartbeat | `$/ping` answered with `{}` |
| Exit | `ext/shutdown` answered with `null`, then exit 0; end of stdin, exit 0 |

## Run it

From the repository root:

```bash
orrery ext test harness/extensions/examples/python-hello-raw
orrery install ./harness/extensions/examples/python-hello-raw --link
orrery --provider fixture:harness/extensions/examples/python-hello-raw/test/greet-call.jsonl \
       --provider fixture:harness/extensions/examples/python-hello-raw/test/greet-done.jsonl \
       run -p "Greet Ada"
```

`ext test` starts `python main.py` and loads it with the mock broker: no model, no network. It
reports `greet`. The `run` uses two recorded model passes: the first calls
`python-hello-raw.greet {"name": "Ada"}`, the second ends the turn. The call's result is
`hello, Ada`. To remove it: `orrery remove python-hello-raw`.

## Check

From this folder:

```bash
python -m unittest discover -s test
```

Starts `main.py` as a child process, the way the host does, and checks the load, a call, an
unknown tool, ping, an unknown method, a notification, shutdown and end of input.

## Limits

- **No SDK, so none of what an SDK gives:** no typed `ctx` (`ctx.fs`, `ctx.net`, `ctx.ui`), no
  hooks (interceptors, policy, lifecycle), no `register` after load, no cancellation, no
  retries or timeouts on requests to the host. Each is a JSON-RPC request you write yourself;
  the method names and shapes are in `orrery-ext-api`'s `wire.rs`, not in a Python package.
- **One call at a time:** it reads, answers, reads again. A slow tool blocks pings, and the host
  counts unanswered pings as a hang. A real tool that takes time needs a thread per call.
- **Not sandboxed:** the host withholds handles but does not stop this process opening files,
  starting programs or connecting out on its own. Only what goes through the host is checked.
- **Python on PATH:** the runtime starts `python main.py` and probes `python --version`. A system
  with only `python3` on PATH does not start it. Python 3.8 or newer.
- **stdout is the protocol:** a stray `print` corrupts the framing and the host drops the guest.
  Log to stderr.
- **A malformed frame ends it:** a message with no `Content-Length` raises and the process exits;
  the host shows it as stopped.
