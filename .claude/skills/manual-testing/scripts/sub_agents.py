"""Sub-agent scenarios in the real TUI, through ConPTY (plan 35 part C).

The interactive half of `orrery-cli/tests/sub_agent_scenarios.rs`: spawn
three sub-agents in one call, talk to main while they work, ↓ to the task
indicator, open one's view, steer it, go back to main, stop another from
`/tasks`, and watch every report reach main. Fixture provider only — no key,
no paid call.

    pip install pywinpty pyte            # or PYTHONPATH=<dir holding both>
    python .claude/skills/manual-testing/scripts/sub_agents.py            # ratatui and Ink
    python .claude/skills/manual-testing/scripts/sub_agents.py --ui ink --cols 40 --mono

Options: `--bin <orrery.exe>` (default: `$CARGO_TARGET_DIR\\debug\\orrery.exe`,
else `target\\debug\\orrery.exe`), `--ui rat|ink|both`, `--cols N`, `--mono`
(`ORRERY_THEME=mono`), `--out <dir>` (default: a temp dir, printed).

The binary is copied into `--out` first, so a rebuild is never blocked by the
run, and the process is only ever stopped by its own handle. Each step's
screen goes to `<out>/<ui>-screens.txt`; each check prints `PASS` / `FAIL`,
and the exit code is the number of failures. Ink needs its bundle
(`pnpm -C harness/clients/ink run build`) and Node ≥ 20.19.

Every model pass after the spawn is the same slow answer (the fixture is one
queue that main, the briefs and the agents race for, so no order of the race
changes what the screen shows): main answers after PASS_MS, each brief takes
PASS_MS, and each agent's pass PASS_MS more — the window in which to click
about while all three work.
"""
import argparse
import json
import os
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

import pyte
from winpty import PtyProcess

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
INK = os.path.join(REPO, "harness", "clients", "ink")
PASS_MS = 15000
SAID = "Noted, carrying on."
PROMPT = "Run three sub-agents: a random colour, the time, Fibonacci in JS"
TASKS = ["a random colour", "the time now", "Fibonacci in JS"]
RUNNING = re.compile(r"\b(\d+) ?(?:agents?|a)\b")
KEYS = {"enter": "\r", "esc": "\x1b", "up": "\x1b[A", "down": "\x1b[B", "left": "\x1b[D", "right": "\x1b[C"}


def default_bin():
    target = os.environ.get("CARGO_TARGET_DIR") or os.path.join(REPO, "target")
    return os.path.join(target, "debug", "orrery.exe")


def setup(out, binary):
    exe = os.path.join(out, "orrery-sub-agents.exe")
    shutil.copy2(binary, exe)
    home, ws = os.path.join(out, "home"), os.path.join(out, "ws")
    for d in (home, ws):
        shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.join(home, ".orrery"))
    os.makedirs(os.path.join(home, "ProgramData"))
    os.makedirs(ws)
    with open(os.path.join(ws, "notes.txt"), "w") as f:
        f.write("hello\n")
    ink = INK.replace("\\", "/")
    with open(os.path.join(home, ".orrery", "config.toml"), "w") as f:
        f.write(
            '[ui.ink]\nlabel = "Ink"\ncommand = "node"\nargs = ["dist/index.js"]\n'
            f'cwd = "{ink}"\nprobe = ["node", "--version"]\n'
        )
    call = "0192f3a0-0000-7000-8000-0000000035c9"
    passes = {
        "spawn": [
            {"t": "started", "id": "msg_spawn"},
            {"t": "tool-use-start", "call": call, "name": "spawn_agents"},
            {"t": "tool-use-delta", "call": call, "json_fragment": json.dumps({"tasks": TASKS})},
            {"t": "tool-use-end", "call": call},
            {"t": "done", "stop": "tool-use"},
        ],
        "said": [
            {"t": "started", "id": "msg_said", "delay_ms": PASS_MS},
            {"t": "text-delta", "text": SAID},
            {"t": "done", "stop": "end-turn"},
        ],
    }
    args = [exe, "--workspace", ws, "--state-dir", os.path.join(ws, ".orrery")]
    for name, lines in passes.items():
        path = os.path.join(ws, name + ".jsonl")
        with open(path, "w", encoding="utf-8") as f:
            f.write("".join(json.dumps(l) + "\n" for l in lines))
        args += ["--provider", "fixture:" + path]
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"))
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    return args, env


class Tui:
    def __init__(self, args, env, cols, rows, log):
        self.screen = pyte.Screen(cols, rows)
        self.feed = pyte.ByteStream(self.screen)
        self.proc = PtyProcess.spawn(args, dimensions=(rows, cols), env=env)
        self.chunks = queue.Queue()
        self.log = log
        self.t0 = time.time()
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        while True:
            try:
                data = self.proc.read(65536)
            except EOFError:
                return
            except Exception:
                time.sleep(0.05)
                continue
            if data:
                self.chunks.put(data)

    def pump(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            try:
                data = self.chunks.get(timeout=0.05)
            except queue.Empty:
                continue
            self.feed.feed(data.encode("utf-8", "replace") if isinstance(data, str) else data)

    def lines(self):
        return [l.rstrip() for l in self.screen.display]

    def text(self):
        return "\n".join(self.lines())

    def agents(self):
        """How many agents the footer's indicator counts, or 0."""
        footer = [l for l in self.lines() if l.strip()][-1:]
        found = [int(m.group(1)) for l in footer for m in RUNNING.finditer(l)]
        return max(found, default=0)

    def wait_until(self, pred, seconds):
        end = time.time() + seconds
        while time.time() < end:
            self.pump(0.2)
            if pred():
                return True
        return False

    def wait_for(self, what, seconds):
        end = time.time() + seconds
        while time.time() < end:
            self.pump(0.2)
            if what in self.text():
                return True
        return False

    def key(self, name, settle=0.6):
        self.proc.write(KEYS[name])
        self.pump(settle)

    def type(self, s, enter=True):
        for ch in s:
            self.proc.write(ch)
            time.sleep(0.02)
        self.pump(0.3)
        if enter:
            self.key("enter", 0.8)

    def dump(self, label):
        self.log.write(f"===== {label} (t={time.time() - self.t0:.1f}s)\n{self.text()}\n")
        self.log.flush()

    def close(self):
        try:
            self.proc.write("\x04")
            self.pump(1)
            if self.proc.isalive():
                self.proc.write("\x04")
                self.pump(1)
            if self.proc.isalive():
                # The process this script started, by its own handle.
                self.proc.terminate(force=True)
        except Exception:
            pass


def list_row(tui, agent):
    """The tasks list's row for `agent`, or ""."""
    return next((l for l in tui.lines() if agent in l and "agent " in l), "")


def run(ui, args, env, cols, mono, out):
    rows = 32
    env = dict(env, COLUMNS=str(cols))
    if mono:
        env["ORRERY_THEME"] = "mono"
    argv = args + (["--ui", "ink"] if ui == "ink" else [])
    name = f"{ui}-{cols}{'-mono' if mono else ''}"
    log = open(os.path.join(out, name + "-screens.txt"), "w", encoding="utf-8")
    tui = Tui(argv, env, cols, rows, log)
    fails = []

    def check(label, ok):
        print(f"{'PASS' if ok else 'FAIL'}  {name}  {label}")
        if not ok:
            fails.append(label)
        return ok

    try:
        tui.pump(5)
        tui.dump("opened")
        tui.type(PROMPT)
        check("spawn: three agents in the footer", tui.wait_until(lambda: tui.agents() == 3, 10))
        tui.dump("spawned")
        check("spawn: main answers while they work", tui.wait_for(SAID, PASS_MS / 1000 + 10))
        tui.dump("main answered, the three still working")

        tui.type("hello")
        tui.dump("talked to main while they work")
        check("hello is a turn of main's, the agents still counted", "hello" in tui.text() and tui.agents() == 3)

        tui.key("down")
        tui.dump("down: the indicator")
        check("down from the input focuses the indicator", "enter tasks" in tui.text())
        tui.key("enter", 1.2)
        tui.dump("enter: the tasks list")
        check("the list lists sub-1, selected", "❯" in list_row(tui, "sub-1"))
        tui.key("enter", 1.5)
        tui.dump("enter on the first row: its view")
        check("a view: the input steers the agent", "to sub-" in tui.text())

        tui.type("only the hex code")
        tui.dump("steered")
        check("the steer shows in the view", "only the hex code" in tui.text())

        tui.key("down")
        tui.key("down")
        tui.dump("down down: the switcher")
        check("down down from the view focuses the switcher", "enter switch" in tui.text())
        # The switcher is `main · sub-1 · sub-2 · sub-3`, sub-1 open: one
        # step left is main.
        tui.key("left", 0.4)
        tui.key("enter", 1.5)
        tui.dump("left, enter: back to main")
        check("back on main: the prompt is on screen", "hello" in tui.text() and "to sub-" not in tui.text())

        tui.type("/tasks")
        tui.dump("/tasks")
        for _ in range(4):
            row = list_row(tui, "sub-3")
            if "❯" in row:
                break
            tui.key("down", 0.4)
        tui.dump("sub-3 selected")
        check("sub-3 selected in the list", "❯" in list_row(tui, "sub-3"))
        tui.proc.write("x")
        tui.pump(1.5)
        tui.dump("x: sub-3 stopped")
        row = list_row(tui, "sub-3")
        check("sub-3 stopped from the list", "stopped" in row or "■" in row)
        tui.key("esc")

        check("main hears sub-3 was stopped", tui.wait_for("sub-3 finished · cancelled", 15))
        tui.dump("sub-3's report")
        check("sub-2 reports", tui.wait_for("sub-2 finished", 3 * PASS_MS / 1000 + 10))
        check("sub-1 reports (after its steer)", tui.wait_for("sub-1 finished", 3 * PASS_MS / 1000 + 10))
        tui.pump(PASS_MS / 1000 + 2)
        tui.dump("every report in, main answered")
        check("nothing left running", tui.agents() == 0)
    finally:
        tui.close()
        log.close()
    return fails


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--bin", default=default_bin())
    p.add_argument("--ui", choices=["rat", "ink", "both"], default="both")
    p.add_argument("--cols", type=int, default=100)
    p.add_argument("--mono", action="store_true")
    p.add_argument("--out", default=None)
    a = p.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-sub-agents-")
    os.makedirs(out, exist_ok=True)
    print(f"screens in {out}")
    fails = 0
    for ui in (["rat", "ink"] if a.ui == "both" else [a.ui]):
        args, env = setup(out, a.bin)
        fails += len(run(ui, args, env, a.cols, a.mono, out))
    sys.exit(fails)


if __name__ == "__main__":
    main()
