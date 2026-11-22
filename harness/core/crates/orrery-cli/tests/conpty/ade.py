"""The ADE end to end (plan 53, E2): the real `orrery` and `orrery-app` binaries, a sandboxed home, no model.

Non-interactive: `orrery node --stdio` carries a connection to the node; a terminal opens, streams a command's
output and exits; a linked extension's `view.exec` of a declared program runs, and an undeclared one is refused
with its fix.

Interactive: `orrery --ade` in a real terminal (ConPTY) at 120 and 80 columns: the first run asks which agent and
which folder, a launcher extension's agent starts in a tab and its output shows, and the linked Changes view
beside it lists the workspace's changed file. At 120: layout mode moves Changes left and writes `[layout]`; the
Machines screen lists this computer, and adding a machine SSH cannot reach shows the error and the check to make
(no real SSH host needed; without `ssh` installed the same check is shown).

    pip install pywinpty pyte
    cargo build -p orrery-cli -p orrery-app
    python harness/core/crates/orrery-cli/tests/conpty/ade.py --bin <target>/debug/orrery.exe

Each check prints PASS / FAIL; the exit code is the number of failures. The binaries are copied first, so a build
is never locked; every process is stopped by its own handle or by `orrery node down` in the sandbox, never by
image name.
"""
import argparse
import base64
import json
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time

from bare_orrery import Tui

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "..", ".."))
CHANGES = os.path.join(REPO, "harness", "extensions", "examples", "changes")
MARK = "e2e-hello-from-the-agent"

LAUNCHER = f"""api = "orrery-ext/2"
runtime = "none"

[extension]
id = "echo-agent"
version = "0.1.0"

[listing]
title = "Echo agent"
description = "A test agent that prints one line and waits, for the ADE's end-to-end check."

[[provides.launchers]]
id = "echo"
title = "Echo agent"
command = "cmd"
args = ["/c", "echo {MARK}& ping -n 120 127.0.0.1 >nul"]
detect = ["cmd", "/c", "ver"]
install = "https://getorrery.dev/docs/extend/launchers/"

[requires]
spawn = ["cmd"]
"""


def sandbox(root):
    home, ws = os.path.join(root, "home"), os.path.join(root, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"))
    for var in ("ORRERY_ENDPOINT", "ORRERY_HOME", "ORRERY_SHIPPED_DIR", "ORRERY_NODE", "ORRERY_WORKSPACE", "NO_COLOR"):
        env.pop(var, None)
    git = lambda *a: subprocess.run(["git", *a], cwd=ws, env=env, capture_output=True, check=True)
    git("init", "-q")
    git("-c", "user.email=e2e@example.invalid", "-c", "user.name=e2e", "commit", "-q", "--allow-empty", "-m", "start")
    with open(os.path.join(ws, "changed-by-agent.txt"), "w", encoding="utf-8") as f:
        f.write("new\n")
    launcher = os.path.join(root, "echo-agent")
    os.makedirs(launcher)
    with open(os.path.join(launcher, "orrery.toml"), "w", encoding="utf-8") as f:
        f.write(LAUNCHER)
    return home, ws, env, launcher


class Stdio:
    """One `orrery node --stdio` connection: JSON lines in and out."""

    def __init__(self, exe, env):
        self.proc = subprocess.Popen([exe, "node", "--stdio"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=subprocess.PIPE)
        self.lines = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()
        self.send({"format": "json", "protocol": "1.0", "client": "ade-e2e"})
        self.ack = self.next(lambda m: "protocol" in m or "refused" in m, 15)

    def _read(self):
        for line in self.proc.stdout:
            try:
                self.lines.put(json.loads(line))
            except ValueError:
                pass

    def send(self, msg):
        self.proc.stdin.write((json.dumps(msg) + "\n").encode())
        self.proc.stdin.flush()

    def next(self, match, seconds):
        end = time.time() + seconds
        while time.time() < end:
            try:
                m = self.lines.get(timeout=0.2)
            except queue.Empty:
                continue
            if match(m):
                return m
        return None

    def ask(self, msg, seconds=20):
        self.send(msg)
        return self.next(lambda m: m.get("t") == "reply" and m.get("reqId") == msg["id"], seconds)

    def close(self):
        try:
            self.proc.stdin.close()
            self.proc.wait(timeout=10)
        except Exception:
            self.proc.kill()


def non_interactive(exe, root, check):
    home, ws, env, _ = sandbox(root)
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    linked = run("ext", "dev", CHANGES, "--yes")
    check("ext dev links the Changes example", linked.returncode == 0, linked.stderr[-400:])
    up = run("node", "up")
    check("a node starts in the sandbox", up.returncode == 0, up.stderr[-400:])
    try:
        c = Stdio(exe, env)
        check("node --stdio answers the hello", c.ack is not None and "refused" not in (c.ack or {}), str(c.ack))
        if c.ack is None:
            print("      stderr: " + c.proc.stderr.read().decode(errors="replace")[-600:] if c.proc.poll() is not None else "")
            return
        opened = c.ask({"t": "terminal.open", "id": "o1", "command": "cmd", "args": ["/c", f"echo {MARK}"],
                        "cwd": ws, "cols": 80, "rows": 24, "name": "echo"})
        tid = ((opened or {}).get("value") or {}).get("terminal")
        check("terminal.open answers an id", bool(tid), str(opened))
        c.send({"t": "terminal.attach", "id": "a1", "terminal": tid})
        seen, end, exited = b"", time.time() + 20, None
        while time.time() < end and exited is None:
            m = c.next(lambda m: m.get("terminal") == tid and m.get("t") in ("terminal.output", "terminal.exit"), 1)
            if m and m["t"] == "terminal.output":
                seen += base64.b64decode(m["data"])
            elif m:
                exited = m
        check("the terminal streams the command's output", MARK.encode() in seen, seen[-200:])
        check("the terminal reports its exit", exited is not None and exited.get("code") == 0, str(exited))
        listed = c.ask({"t": "terminal.list", "id": "l1"})
        check("terminal.list names it", tid in json.dumps(listed or {}), str(listed)[:300])
        ran = c.ask({"t": "view.exec", "id": "x1", "ext": "changes", "surface": "panel", "cmd": "git",
                     "args": ["status", "--porcelain=v1"], "cwd": ws})
        out = ((ran or {}).get("value") or {}).get("stdout", "")
        check("view.exec runs a declared program", ran is not None and ran.get("ok") and "changed-by-agent.txt" in out,
              str(ran)[:400])
        refused = c.ask({"t": "view.exec", "id": "x2", "ext": "changes", "surface": "panel", "cmd": "gh",
                         "args": ["--version"], "cwd": ws})
        r = (refused or {}).get("refused") or {}
        check("view.exec of an undeclared program is refused with its fix",
              refused is not None and not refused.get("ok") and r.get("why") and r.get("fix"), str(refused)[:400])
        c.close()
    finally:
        run("node", "down")


# ctrl+space as a win32-input-mode key down and up (VK_SPACE, LEFT_CTRL): ConPTY turns a bare NUL into
# another key, so the leader is sent the way Windows Terminal sends it.
LEADER = "\x1b[32;57;32;1;8;1_\x1b[32;57;32;0;8;1_"
# A lone ESC waits in ConPTY for the rest of a sequence: Esc is sent as a key too.
ESC = "\x1b[27;1;27;1;0;1_\x1b[27;1;27;0;0;1_"


def layout_mode(tui, home, cols, check):
    """`ctrl+space l`, move Changes left, Done: `[layout]` lands in the person's config-ade.toml."""
    tui.proc.write(LEADER + "l")
    check(f"{cols}: layout mode says where the block is", tui.wait_for("Changes: right, 39 columns", 15), tui.text())
    tui.proc.write("\x1b[B")
    check(f"{cols}: down moves it below", tui.wait_for("Changes: below, 10 rows", 10), tui.text())
    tui.proc.write(ESC)
    tui.pump(1)
    check(f"{cols}: esc undoes", "Changes: below" not in tui.text() and tui.wait_for("m machines", 10), tui.text())
    tui.proc.write(LEADER + "l")
    tui.wait_for("Changes: right, 39 columns", 10)
    tui.proc.write("\x1b[D")
    check(f"{cols}: left moves it", tui.wait_for("Changes: left, 32 columns", 10), tui.text())
    tui.proc.write("\r")
    check(f"{cols}: Done says where it saved", tui.wait_for("Layout saved", 10), tui.text())
    path = os.path.join(home, ".orrery", "config-ade.toml")
    text = open(path, encoding="utf-8").read() if os.path.exists(path) else ""
    check(f"{cols}: config-ade.toml holds the layout", 'left = ["changes:panel"]' in text, text or f"no {path}")


def machines_screen(tui, cols, check):
    """`ctrl+space m`, Add a machine at an address SSH cannot reach: SSH's error and the check to make."""
    tui.proc.write(LEADER + "m")
    check(f"{cols}: the Machines screen lists this computer",
          tui.wait_for("every computer Orrery runs agents on", 15) and tui.wait_for("local", 5), tui.text())
    tui.proc.write("a")
    check(f"{cols}: Add a machine asks a name and an address", tui.wait_for("Uses your ssh config and keys", 10),
          tui.text())
    tui.proc.write("e2ebox")
    tui.pump(0.5)
    tui.proc.write("\t")
    tui.pump(0.5)
    tui.proc.write("x@e2e.invalid\r")
    check(f"{cols}: an unreachable address says it could not connect", tui.wait_for("Could not connect", 60),
          tui.text())
    check(f"{cols}: with the check to make", tui.wait_for("Check that `ssh x@e2e.invalid` works in a shell", 5),
          tui.text())
    tui.proc.write(ESC)


def interactive(exe, root, cols, check):
    home, ws, env, launcher = sandbox(root)
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    check(f"{cols}: ext dev links the launcher", run("ext", "dev", launcher, "--yes").returncode == 0)
    check(f"{cols}: ext dev links the Changes example", run("ext", "dev", CHANGES, "--yes").returncode == 0)
    tui = Tui([exe, "--ade"], dict(env, COLUMNS=str(cols)), cols, 30, cwd=ws)
    try:
        check(f"{cols}: the first run asks which agent", tui.wait_for("Start an agent", 60), tui.text())
        check(f"{cols}: the launcher is listed as found", tui.wait_for("Echo agent", 20), tui.text())
        check(f"{cols}: Other command is offered", tui.wait_for("Other command", 5), tui.text())
        tui.proc.write("\r")
        check(f"{cols}: the agent's output shows in its tab", tui.wait_for(MARK, 30), tui.text())
        if cols >= 100:
            check(f"{cols}: the Changes view lists the workspace's change", tui.wait_for("changed-by-agent.txt", 30),
                  tui.text())
            layout_mode(tui, home, cols, check)
            machines_screen(tui, cols, check)
        else:
            check(f"{cols}: the Changes view is an inner tab", tui.wait_for("Changes", 30), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def orrery_tab(exe, root, check):
    """Orrery's own agent from its launcher opens a native tab drawn from a session, not a terminal (plan 53
    F2/F3): its banner shows, and the node holds no terminal for it."""
    home, ws, env, _ = sandbox(root)
    env = dict(env, PATH=os.path.dirname(exe) + os.pathsep + env.get("PATH", ""))
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    launcher = os.path.join(REPO, "harness", "extensions", "launchers", "orrery")
    check("orrery tab: ext dev links the Orrery launcher", run("ext", "dev", launcher, "--yes").returncode == 0)
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120"), 120, 30, cwd=ws)
    try:
        check("orrery tab: New agent lists Orrery as found", tui.wait_for("Orrery", 60) and tui.wait_for("found", 5), tui.text())
        tui.proc.write("\r")
        check("orrery tab: the session's banner draws natively", tui.wait_for("/model to pick one", 40), tui.text())
        c = Stdio(exe, env)
        listed = c.ask({"t": "terminal.list", "id": "l1"}) or {}
        terminals = (listed.get("value") or {}).get("terminals", None)
        check("orrery tab: no terminal was opened for it", terminals == [], str(listed)[:300])
        c.close()
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True, help="the built orrery.exe; orrery-app.exe must sit beside it")
    args = ap.parse_args()
    out = tempfile.mkdtemp(prefix="orrery-ade-e2e-")
    bindir = os.path.join(out, "bin")
    os.makedirs(bindir)
    src = os.path.dirname(os.path.abspath(args.bin))
    for name in ("orrery.exe", "orrery-app.exe"):
        shutil.copy2(os.path.join(src, name), bindir)
    staged = os.path.join(src, "extensions")
    if os.path.isdir(staged):
        shutil.copytree(staged, os.path.join(bindir, "extensions"))
    exe = os.path.join(bindir, "orrery.exe")
    fails = []

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {label}")
        if not ok:
            fails.append(label)
            if detail:
                print("      " + str(detail).replace("\n", "\n      ")[:3000])

    non_interactive(exe, os.path.join(out, "stdio"), check)
    for cols in (120, 80):
        interactive(exe, os.path.join(out, f"ade-{cols}"), cols, check)
    orrery_tab(exe, os.path.join(out, "orrery-tab"), check)
    print(f"\n{len(fails)} failed")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
