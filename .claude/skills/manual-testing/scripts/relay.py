"""The relay path in real terminals, through ConPTY (platform plans 02 and 04).

A mock Orrery Cloud (this file, a thread), the real `orrery-relay`, a node
joined to it, and `orrery attach <machine>/<session>` in two ConPTYs:

  attach    both terminals draw the session's banner, through the relay
  turn      a turn typed in A is drawn in A and in B
  offline   the node killed (its own handle): the machine goes offline
  back      the node started again: online, a third terminal attaches and
            runs a turn

Fixture provider only - no key, no paid call.

    pip install pywinpty pyte
    python .claude/skills/manual-testing/scripts/relay.py --bin <orrery.exe> --relay <orrery-relay.exe>

Each check prints PASS / FAIL, the exit code is the number of failures. The
binaries are copied into `--out` first; every process this starts is stopped
by its own handle.
"""
import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sub_agents import Tui  # noqa: E402

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
STREAMS = os.path.join(REPO, "harness", "clients", "conformance", "streams")
RELAY_TOKEN = "relay-secret"
NODE_TOKEN = "ocn_box"
CLIENT_TOKEN = "occ_me"
MACHINE = "m-box"
TAIL = "three crates: proto, provider and kernel."


class Cloud:
    def __init__(self):
        self.public_key = None
        self.online = False
        self.beats = []


def mock_cloud(state):
    class H(BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def body(self):
            n = int(self.headers.get("Content-Length") or 0)
            return json.loads(self.rfile.read(n) or b"{}")

        def send(self, code, value, ctype="application/json"):
            data = value if isinstance(value, bytes) else json.dumps(value).encode()
            self.send_response(code)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def bearer(self):
            return (self.headers.get("Authorization") or "").removeprefix("Bearer ")

        def do_GET(self):
            p = self.path.removeprefix("/api/v1")
            if p == "/node/config":
                return self.send(200, b"", "application/toml")
            if p == "/machines":
                return self.send(200, {"machines": [{
                    "id": MACHINE, "name": "box", "kind": "computer", "os": "windows",
                    "presence": "online" if state.online else "offline", "active_sessions": 0}]})
            if p == "/sessions":
                last = state.beats[-1] if state.beats else {"sessions": []}
                return self.send(200, {"sessions": [dict(s, machine_id=MACHINE) for s in last["sessions"]]})
            if p == "/health":
                return self.send(200, {"ok": True})
            self.send(404, {"error": "not_found", "message": p})

        def do_POST(self):
            p = self.path.removeprefix("/api/v1")
            b = self.body()
            if p == "/pair/start":
                if b.get("kind") == "node":
                    state.public_key = b.get("public_key")
                return self.send(201, {"device_code": "dev-" + b.get("kind", ""), "user_code": "ABCD-EFGH",
                                       "verification_uri": "http://cloud.test/pair", "expires_in": 600, "interval": 1})
            if p == "/pair/poll":
                if b.get("device_code") == "dev-node":
                    return self.send(200, {"token_type": "bearer", "access_token": NODE_TOKEN, "scope": "node",
                                           "account_id": "a-1", "machine_id": MACHINE})
                return self.send(200, {"token_type": "bearer", "access_token": CLIENT_TOKEN, "scope": "client",
                                       "account_id": "a-1"})
            if p == "/relay/verify":
                if self.bearer() != RELAY_TOKEN:
                    return self.send(401, {"error": "unauthorized", "message": "relay token"})
                if b.get("token") == NODE_TOKEN:
                    return self.send(200, {"account_id": "a-1", "scope": "node", "machine_id": MACHINE,
                                           "public_key": state.public_key})
                if b.get("token") == CLIENT_TOKEN:
                    return self.send(200, {"account_id": "a-1", "scope": "client", "machine_id": None})
                return self.send(401, {"error": "unauthorized", "message": "token"})
            if p == "/relay/presence":
                state.online = bool(b.get("online"))
                return self.send(200, {"presence": "online" if state.online else "offline"})
            if p == "/node/heartbeat":
                state.beats.append(b)
                return self.send(200, {"presence": "online", "next_heartbeat_in": 30})
            if p == "/node/register":
                return self.send(200, {"ok": True})
            self.send(404, {"error": "not_found", "message": p})

    srv = ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv, f"http://127.0.0.1:{srv.server_address[1]}"


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--relay", required=True)
    ap.add_argument("--cols", type=int, default=100)
    ap.add_argument("--out", default=None)
    a = ap.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-relay-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-relaycheck.exe")
    relay_exe = os.path.join(out, "orrery-relay-check.exe")
    shutil.copy2(a.bin, exe)
    shutil.copy2(a.relay, relay_exe)
    home, ws = os.path.join(out, "home"), os.path.join(out, "ws")
    for d in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(d, exist_ok=True)
    shutil.copytree(os.path.join(os.path.dirname(a.bin), "extensions"), os.path.join(home, ".orrery", "extensions"), dirs_exist_ok=True)  # ours live in the home's .orrery/extensions (decision 0069)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"),
               COMPUTERNAME="relay-check", COLUMNS=str(a.cols))
    for k in ("ORRERY_ENDPOINT", "ORRERY_NODE_TOKEN"):
        env.pop(k, None)
    run = lambda *args: subprocess.run([exe, "--workspace", ws, *args], env=env, capture_output=True, text=True, check=False)  # noqa: E731
    run("trust", "grant", ws)

    fails = []

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"  ({detail})" if not ok and detail else ""))
        if not ok:
            fails.append(label)
        return ok

    state = Cloud()
    srv, cloud = mock_cloud(state)
    port = free_port()
    relay_url = f"http://127.0.0.1:{port}"
    relay = subprocess.Popen([relay_exe, "--listen", f"127.0.0.1:{port}", "--cloud", cloud,
                              "--relay-token", RELAY_TOKEN], env=env,
                             stdout=open(os.path.join(out, "relay.log"), "w"),
                             stderr=subprocess.STDOUT)
    procs = [relay]
    tuis = []
    node = None
    log = open(os.path.join(out, "screens.txt"), "w", encoding="utf-8")
    try:
        time.sleep(1)
        joined = run("node", "join", relay_url, "--cloud", cloud)
        check("node join (device code)", joined.returncode == 0, joined.stderr[-300:])
        login = run("login", relay_url, "--cloud", cloud)
        check("login", login.returncode == 0, login.stderr[-300:])

        def start_node():
            args = [exe, "--workspace", ws, "--state-dir", os.path.join(ws, ".orrery")]
            for _ in range(6):
                args += ["--provider", "fixture:" + os.path.join(STREAMS, "text-turn.jsonl")]
            p = subprocess.Popen(args + ["node", "run"], env=env, stdin=subprocess.DEVNULL,
                                 stdout=subprocess.PIPE, stderr=open(os.path.join(out, "node.log"), "a"))
            p.stdout.readline()
            p.stdout.readline()
            return p

        node = start_node()
        procs.append(node)
        deadline = time.time() + 30
        while not state.online and time.time() < deadline:
            time.sleep(0.2)
        check("the node is online through the relay", state.online)
        status = json.loads(run("node", "status", "--json").stdout or "{}")
        sid = status["sessions"][0]["id"]
        machines = json.loads(run("machines", "--json").stdout or "{}")
        check("orrery machines: online", machines["machines"][0]["presence"] == "online", machines)

        target = f"box/{sid}"
        A = Tui([exe, "--workspace", ws, "attach", target], env, a.cols, 30, log)
        B = Tui([exe, "--workspace", ws, "attach", target], env, a.cols, 30, log)
        tuis += [A, B]
        for name, t in (("A", A), ("B", B)):
            check(f"terminal {name} attached through the relay (banner)",
                  t.wait_until(lambda t=t: "orrery" in t.text().lower() and len(t.text().strip()) > 40, 20),
                  t.text()[-400:])
        A.proc.write("what is in here?")
        A.pump(0.5)
        A.proc.write("\r")
        check("turn drawn in A", A.wait_for(TAIL, 30), A.text()[-600:])
        check("turn drawn in B (two terminals, one relayed session)", B.wait_for(TAIL, 15), B.text()[-600:])

        # Offline: the node stopped by its own handle.
        node.kill()
        node.wait()
        deadline = time.time() + 30
        while state.online and time.time() < deadline:
            time.sleep(0.2)
        check("killed node: the relay reports it offline", not state.online)
        machines = json.loads(run("machines", "--json").stdout or "{}")
        check("orrery machines: offline", machines["machines"][0]["presence"] == "offline", machines)
        A.pump(3)
        print("--- A after the node went away:\n" + "\n".join(A.lines()[-6:]))
        # Reconnect: the node again; a new terminal reaches it.
        node = start_node()
        procs.append(node)
        deadline = time.time() + 30
        while not state.online and time.time() < deadline:
            time.sleep(0.2)
        check("restarted node: online again", state.online)
        C = Tui([exe, "--workspace", ws, "attach", "box/"], env, a.cols, 30, log)
        tuis.append(C)
        check("terminal C attached after the restart",
              C.wait_until(lambda: len(C.text().strip()) > 40, 20), C.text()[-400:])
        C.proc.write("and now?")
        C.pump(0.5)
        C.proc.write("\r")
        check("turn drawn in C after the reconnect", C.wait_for(TAIL, 30), C.text()[-600:])
        A.pump(3)
        print("--- A after the restart:\n" + "\n".join(A.lines()[-6:]))
    finally:
        for t in tuis:
            try:
                t.proc.terminate(force=True)
            except Exception:
                pass
        for p in procs:
            if p.poll() is None:
                p.kill()
                p.wait()
        srv.shutdown()
        log.close()
    print(f"{len(fails)} failure(s); screens and logs in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
