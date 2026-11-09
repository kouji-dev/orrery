"""`orrery attach <machine>/<session>` while the machine is offline (platform
decision 0013 §7, plan 12 step 2), in a real terminal (ConPTY) at 80 and 40
columns, and with `--json`: the session is read from Orrery Cloud, the
screen says "Node offline since … · n not synced · read-only", the
transcript is there, typing sends nothing, and Ctrl+D leaves (as from any
attach).

The control plane is a stdlib mock on loopback (the machine offline, one kept
session); the sign-in is a `~/.orrery/cloud.json` in a temporary home.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped
    python harness/core/crates/orrery-cli/tests/conpty/kept_attach.py --bin <orrery.exe>

No provider is called. The binary is copied first; the TUI is stopped by its
own handle, never by image name. Exit code = number of failures.
"""
import argparse
import http.server
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import uuid

from bare_orrery import Tui

BRANCH, T1, T2 = str(uuid.uuid4()), str(uuid.uuid4()), str(uuid.uuid4())
LOG = [
    {"epoch": 1, "seq": 1, "kind": "branch", "key": "branch:" + BRANCH, "hash": "h", "at": 1,
     "body": {"id": BRANCH, "parent_branch": None, "forked_at_turn": None, "label": None}},
    {"epoch": 1, "seq": 2, "kind": "turn", "key": "turn:" + T1, "hash": "h", "at": 2,
     "body": {"id": T1, "branch": BRANCH, "seq": 1, "kind": "user", "created_at": 1,
              "payload": {"t": "user", "input": {"text": "why is the nightly red?"}}}},
    {"epoch": 1, "seq": 3, "kind": "turn", "key": "turn:" + T2, "hash": "h", "at": 3,
     "body": {"id": T2, "branch": BRANCH, "seq": 2, "kind": "assistant", "created_at": 2,
              "payload": {"t": "assistant", "content": [{"t": "text", "text": "A flaky snapshot test."}],
                          "usage": {"input_tokens": 1, "output_tokens": 1, "cache_hits": 0}}}},
]


class Cloud(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        path = self.path.split("?")[0]
        if self.headers.get("authorization") != "Bearer occ_me":
            return self.reply(401, {"error": "unauthorized", "message": "no"})
        if path == "/api/v1/machines":
            return self.reply(200, {"machines": [{"id": "m-box", "name": "box", "presence": "offline", "last_seen_at": 1792281600}]})
        if path == "/api/v1/sessions/kept":
            return self.reply(200, {"sessions": [{"id": "s1", "machine_id": "m-box", "machine_name": "box", "presence": "offline",
                                                  "epoch": 1, "lease": "expired", "entries": 3, "offline_since": 1792281600,
                                                  "unsynced": 2, "forks": []}]})
        if path == "/api/v1/sessions/s1/log":
            return self.reply(200, {"session_id": "s1", "machine_id": "m-box", "epoch": 1, "lease": "expired", "fork": None,
                                    "entries": LOG, "next": None})
        self.reply(404, {"error": "not_found", "message": path})

    def reply(self, status, body):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def scenario(out, exe, cols, cloud, fails):
    d = os.path.join(out, f"c{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    with open(os.path.join(home, ".orrery", "cloud.json"), "w") as f:
        json.dump({"cloud_url": cloud, "relay_url": "ws://127.0.0.1:9", "token": "occ_me", "account_id": "a1"}, f)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    for k in ("ORRERY_ENDPOINT", "ORRERY_TOKEN", "ORRERY_NODE_TOKEN"):
        env.pop(k, None)
    staged = os.path.join(os.path.dirname(BIN), "extensions")
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    os.makedirs(os.path.join(home, ".orrery"), exist_ok=True)
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{staged}']\n")
    for ext in sorted(os.listdir(staged)):
        subprocess.run([exe, "install", os.path.join(staged, ext), "--yes"], env=env, capture_output=True, check=False)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {cols} cols  {label}")
        if not ok:
            fails.append(f"{cols}: {label}")
            if detail:
                print(detail)

    # Non-interactive: the frames, the first saying what Cloud said.
    ran = subprocess.run([exe, "--workspace", ws, "attach", "box/s1", "--json"], env=env, capture_output=True, text=True, encoding="utf-8")
    check("--json reads it from Cloud and exits 0", ran.returncode == 0 and "orrery.kept" in ran.stdout and "A flaky snapshot test." in ran.stdout,
          ran.stdout[-2000:] + ran.stderr)
    check("--json says the node is offline on stderr", "Node offline since 2026-10-18 00:00 UTC" in ran.stderr, ran.stderr)

    tui = Tui([exe, "--workspace", ws, "attach", "box/s1"], env, cols, 30)
    try:
        check("the notice: offline since, not synced, read-only", tui.wait_for("Node offline since 2026-10-18 00:00 UTC", 30)
              and tui.wait_for("2 not synced", 5) and tui.wait_for("read-only", 5), tui.text())
        check("the transcript is drawn", tui.wait_for("why is the nightly red?", 10) and tui.wait_for("A flaky snapshot test.", 10), tui.text())
        tui.proc.write("hello")
        tui.pump(0.5)
        tui.proc.write("\r")
        tui.pump(1.5)
        check("typing sends nothing and the TUI stays", tui.proc.isalive() and tui.wait_for("A flaky snapshot test.", 3), tui.text())
        with open(os.path.join(d, "screen.txt"), "w", encoding="utf-8") as f:
            f.write(tui.text())
        tui.proc.write("\x04")
        tui.pump(3)
        check("Ctrl+D leaves", not tui.proc.isalive(), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--out", default=None)
    a = ap.parse_args()
    global BIN
    BIN = a.bin
    out = a.out or tempfile.mkdtemp(prefix="orrery-kept-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-kept.exe")
    shutil.copy2(a.bin, exe)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Cloud)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    cloud = f"http://127.0.0.1:{server.server_address[1]}"
    fails = []
    for cols in (80, 40):
        scenario(out, exe, cols, cloud, fails)
    server.shutdown()
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
