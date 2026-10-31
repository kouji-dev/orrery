# CI watch: a resident extension that draws CI status in the TUI (plan 41 W4.2).
#
# Raw JSON-RPC 2.0 over stdio with Content-Length framing, the wire the Rust and
# Node SDKs speak (`orrery-jsonrpc` framing::content_length). Stdlib only.
# Method names and shapes: `harness/protocol/context-api.json` and
# `orrery-ext-api` wire.rs.

import json
import sys

REFRESH_MS = 30_000  # how often the timer redraws
TAG = "refresh"  # the timer's tag, and the tool's name
DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
METHOD_NOT_FOUND = -32601
INTERNAL = -32603


def fetch_ci(tick):
    """Fake CI results for refresh `tick`, deterministic, no network.

    Real polling goes here: GET the workflow runs for the branch and map them to
    this shape. It runs on the timer and in the refresh tool, never on a draw.
    shortcut: fake data. Upgrade: a CI API client here, with a timeout.
    """
    return {
        "flaky": [3, 2, 4, 1, 2, 0, 1],
        "passed": 12,
        "deploy_done": (tick * 3) % 11,
        "deploy_total": 10,
    }


def show_messages(tick):
    """The `ui/show` and `ui/status` calls that draw everything, as (method, params)."""
    ci = fetch_ci(tick)
    chart = {
        "kind": {
            "t": "chart",
            "kind": "bars",
            "title": "Flaky tests, last 7 days",
            "series": [{"label": "flaky", "values": ci["flaky"]}],
            "labels": DAYS,
        }
    }
    # What a client without `chart` draws instead (decision 0086).
    table = {
        "kind": {
            "t": "table",
            "columns": ["day", "flaky"],
            "rows": [[{"text": d}, {"text": str(n)}] for d, n in zip(DAYS, ci["flaky"])],
        }
    }
    deploy = {
        "kind": {
            "t": "progress",
            "label": "deploy web %d/%d" % (ci["deploy_done"], ci["deploy_total"]),
            "done": ci["deploy_done"],
            "total": ci["deploy_total"],
        }
    }
    return [
        ("ui/show", {"id": "ci", "placement": "pane.right", "surface": chart, "fallback": table, "title": "CI"}),
        ("ui/show", {"id": "deploy", "placement": "band", "surface": deploy, "title": "Deploy"}),
        ("ui/status", {"key": "ci", "text": "ci ✓ %d" % ci["passed"]}),
    ]


def load_reply():
    """What `ext/load` answers: the tool, and its command (`/ci refresh`)."""
    return {
        "tools": [
            {
                "name": TAG,
                "description": "Re-read the CI status and redraw the CI pane.",
                "input_schema": {"type": "object", "properties": {}},
                "command": "ci refresh",
            }
        ],
        "problems": [],
    }


def call_reply(tool, tick):
    """What `tool/call` answers: an Outcome (`ok` or `failed`)."""
    if tool != TAG:
        return {"outcome": {"t": "failed", "code": "no-such-tool", "message": "no tool `%s`" % tool}}
    ci = fetch_ci(tick)
    text = "CI: %d passing, %d flaky tests" % (ci["passed"], sum(ci["flaky"]))
    return {"outcome": {"t": "ok", "surface": {"kind": {"t": "text", "value": text}}}}


def frame(message):
    body = json.dumps(message).encode("utf-8")
    return b"Content-Length: %d\r\n\r\n" % len(body) + body


def read_message(stream):
    """One framed message from `stream`, or None at a clean end of stream."""
    length = None
    while True:
        line = stream.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        name, _, value = line.partition(b":")
        if name.strip().lower() == b"content-length":
            length = int(value.strip())
    if length is None:
        raise ValueError("a message arrived with no Content-Length header")
    return json.loads(stream.read(length).decode("utf-8"))


class Extension:
    def __init__(self, out):
        self.out = out
        self.tick = 0
        self.next_id = 1
        self.pending = {}  # our request id -> method, to name a refusal

    def send(self, message):
        self.out.write(frame(message))
        self.out.flush()

    def reply(self, ident, result):
        self.send({"jsonrpc": "2.0", "id": ident, "result": result})

    def reply_error(self, ident, code, message):
        self.send({"jsonrpc": "2.0", "id": ident, "error": {"code": code, "message": message}})

    def request(self, method, params):
        ident = self.next_id
        self.next_id += 1
        self.pending[ident] = method
        self.send({"jsonrpc": "2.0", "id": ident, "method": method, "params": params})

    def show(self):
        for method, params in show_messages(self.tick):
            self.request(method, params)

    def arm_timer(self):
        self.request("timer/set", {"after_ms": REFRESH_MS, "tag": TAG})

    def dispatch(self, msg):
        method = msg.get("method")
        ident = msg.get("id")
        if method is None:
            # The answer to one of our requests. A refusal is named on stderr, never silent.
            asked = self.pending.pop(ident, None)
            if asked is not None and "error" in msg:
                sys.stderr.write("ci-watch: the host refused %s: %s\n" % (asked, json.dumps(msg["error"])))
            return
        params = msg.get("params") or {}
        if ident is None:
            # A notification from the host.
            if method == "timer/fired" and params.get("tag") == TAG:
                self.tick += 1
                self.show()
                self.arm_timer()
            return
        if method == "ext/load":
            self.reply(ident, load_reply())
            self.show()
            self.arm_timer()
        elif method == "tool/call":
            if params.get("tool") == TAG:
                self.tick += 1
                self.show()
            self.reply(ident, call_reply(params.get("tool"), self.tick))
        elif method == "ext/shutdown":
            self.reply(ident, {})
            raise SystemExit(0)
        else:
            self.reply_error(ident, METHOD_NOT_FOUND, "ci-watch does not handle %s" % method)


def main():
    ext = Extension(sys.stdout.buffer)
    while True:
        msg = read_message(sys.stdin.buffer)
        if msg is None:  # the host closed the pipe
            return
        try:
            ext.dispatch(msg)
        except Exception as e:  # answer the call that failed; the process lives on
            if msg.get("id") is not None and "method" in msg:
                ext.reply_error(msg["id"], INTERNAL, str(e))
            sys.stderr.write("ci-watch: %s failed: %s\n" % (msg.get("method"), e))


if __name__ == "__main__":
    main()
