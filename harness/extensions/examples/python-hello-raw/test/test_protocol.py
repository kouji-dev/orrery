# Self-check for python-hello-raw: starts main.py as the host does (a child
# process, framed JSON-RPC on stdio) and walks the protocol. Stdlib only.
# Run from the python-hello-raw folder:
#   python -m unittest discover -s test

import io
import os
import subprocess
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

import main  # noqa: E402


def run(*messages):
    """Send `messages` to a fresh main.py, close stdin, return (replies, exit code)."""
    proc = subprocess.run(
        [sys.executable, os.path.join(ROOT, "main.py")],
        input=b"".join(main.frame(m) for m in messages),
        capture_output=True,
        timeout=10,
    )
    out, replies = io.BytesIO(proc.stdout), []
    while True:
        msg = main.read_message(out)
        if msg is None:
            return replies, proc.returncode
        replies.append(msg)


def req(ident, method, params=None):
    return {"jsonrpc": "2.0", "id": ident, "method": method, "params": params or {}}


# What the host sends (orrery-ext-api wire.rs LoadParams / CallParams).
LOAD = req(1, "ext/load", {"config": {}, "declared": True})
CALL = req(2, "tool/call", {"call": "c1", "tool": "greet", "input": {"name": "Ada"},
                            "budget": {"wall_clock_ms": 10000, "output_bytes": 65536}, "caller": "person"})


class Protocol(unittest.TestCase):
    def test_a_frame_reads_back(self):
        msg = req(7, "tool/call", {"input": {"name": "Zoë"}})
        self.assertEqual(main.read_message(io.BytesIO(main.frame(msg))), msg)

    def test_load_registers_greet(self):
        replies, _ = run(LOAD)
        tools = replies[0]["result"]["tools"]
        self.assertEqual([t["name"] for t in tools], ["greet"])
        self.assertEqual(tools[0]["input_schema"]["required"], ["name"])

    def test_a_call_greets(self):
        replies, _ = run(LOAD, CALL)
        self.assertEqual(replies[1], {"jsonrpc": "2.0", "id": 2,
                                      "result": {"outcome": {"t": "ok", "value": "hello, Ada"}}})

    def test_an_unknown_tool_fails_as_an_outcome(self):
        replies, _ = run(req(3, "tool/call", {"call": "c2", "tool": "wave", "input": {}}))
        self.assertEqual(replies[0]["result"]["outcome"]["code"], "no-such-tool")

    def test_ping_and_unknown_methods(self):
        replies, _ = run(req(4, "$/ping"), req(5, "grader/grade"))
        self.assertEqual(replies[0]["result"], {})
        self.assertEqual(replies[1]["error"]["code"], -32601)

    def test_notifications_get_no_answer(self):
        replies, _ = run({"jsonrpc": "2.0", "method": "$/cancel", "params": {"call": "c1"}}, req(6, "$/ping"))
        self.assertEqual([r["id"] for r in replies], [6])

    def test_shutdown_answers_then_exits(self):
        replies, code = run(req(8, "ext/shutdown"), req(9, "$/ping"))
        self.assertEqual(replies, [{"jsonrpc": "2.0", "id": 8, "result": None}])
        self.assertEqual(code, 0)

    def test_eof_exits_cleanly(self):
        replies, code = run()
        self.assertEqual((replies, code), ([], 0))


if __name__ == "__main__":
    unittest.main()
