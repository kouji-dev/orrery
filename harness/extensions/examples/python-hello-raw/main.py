# python-hello-raw: one tool, `greet {name}` -> "hello, <name>", in Python with
# no SDK. The smallest correct subset of ../ci-watch/main.py: the same framing
# and dispatch, without its UI, timer and requests to the host.
#
# Wire: JSON-RPC 2.0 over stdin/stdout, Content-Length framing
# (`orrery-jsonrpc` framing::content_length). Method names and shapes:
# `orrery-ext-api` wire.rs. Stdlib only. stdout carries the protocol; log to stderr.

import json
import sys

METHOD_NOT_FOUND = -32601

GREET = {
    "name": "greet",
    "description": "Say hello to someone by name.",
    "input_schema": {
        "type": "object",
        "properties": {"name": {"type": "string", "description": "Who to greet."}},
        "required": ["name"],
    },
}


def frame(message):
    """Framing: `Content-Length: <bytes>\\r\\n\\r\\n` then the UTF-8 JSON body."""
    body = json.dumps(message).encode("utf-8")
    return b"Content-Length: %d\r\n\r\n" % len(body) + body


def read_message(stream):
    """One framed message from `stream`, or None at a clean end of stream."""
    length = None
    while True:
        line = stream.readline()
        if not line:
            return None  # EOF: the host closed the pipe
        line = line.strip()
        if not line:
            break  # blank line: the headers are over
        name, _, value = line.partition(b":")
        if name.strip().lower() == b"content-length":
            length = int(value.strip())
    if length is None:
        raise ValueError("a message arrived with no Content-Length header")
    return json.loads(stream.read(length).decode("utf-8"))


def answer(method, params):
    """The result for one host request, or None for a method we do not handle."""
    if method == "ext/load":
        # Handshake: the host's first request. Reply with the tools we really have.
        return {"tools": [GREET], "problems": []}
    if method == "tool/call":
        # A call: `tool` is the bare name, `input` already checked against the schema.
        if params.get("tool") != "greet":
            return {"outcome": {"t": "failed", "code": "no-such-tool", "message": "no tool `%s`" % params.get("tool")}}
        return {"outcome": {"t": "ok", "value": "hello, %s" % params["input"]["name"]}}
    if method == "$/ping":
        return {}  # heartbeat: an empty answer says we are alive
    return None


def main(stdin=sys.stdin.buffer, stdout=sys.stdout.buffer):
    def send(message):
        stdout.write(frame(message))
        stdout.flush()

    while True:
        msg = read_message(stdin)
        if msg is None:
            return  # EOF: exit cleanly
        method, ident = msg.get("method"), msg.get("id")
        if method is None or ident is None:
            continue  # a reply or a notification (`$/cancel`, `config/changed`): nothing to answer
        if method == "ext/shutdown":
            send({"jsonrpc": "2.0", "id": ident, "result": None})  # answer first, then leave
            return
        result = answer(method, msg.get("params") or {})
        if result is None:
            send({"jsonrpc": "2.0", "id": ident, "error": {"code": METHOD_NOT_FOUND, "message": "no such method: %s" % method}})
        else:
            send({"jsonrpc": "2.0", "id": ident, "result": result})


if __name__ == "__main__":
    main()
