"""Sub-agent scenarios in the real TUI, through ConPTY (plan 35 part C).

The interactive half of `orrery-cli/tests/sub_agent_scenarios.rs`: spawn
three sub-agents in one call, talk to main while they work, ↓ to the task
indicator, open one's view, steer it, go back to main, stop another from
`/tasks`, and watch every report reach main. Then (decision 0033) reopen
finished sub-1 from `/tasks`: it is back in the switcher, green (`sub-1 ✓`
in mono), its header too, and leaving drops it. A second scenario spawns one
agent whose pass fails: red (`✗`), gone once left. Last, the raw bytes up to
quitting: nothing drawn while the terminal's cursor is visible, and the
cursor shown only on an input-box row. Fixture provider only — no key, no
paid call.

    pip install pywinpty pyte            # or PYTHONPATH=<dir holding both>
    python .claude/skills/manual-testing/scripts/sub_agents.py            # ratatui and Ink
    python .claude/skills/manual-testing/scripts/sub_agents.py --ui ink --cols 40 --mono

Options: `--bin <orrery.exe>` (default: `$CARGO_TARGET_DIR\\debug\\orrery.exe`,
else the repo's shared target folder, never `<worktree>\\target`), `--ui rat|ink|both`, `--cols N`, `--mono`
(`ORRERY_THEME=mono`), `--red-only` (only the failed-agent scenario),
`--out <dir>` (default: a temp dir, printed).

The binary is copied into `--out` first, so a rebuild is never blocked by the
run, and the process is only ever stopped by its own handle. Each step's
screen goes to `<out>/<ui>-<cols>[-mono][-red]-screens.txt` and the main
scenario's raw output to `…-raw.txt`; each check prints `PASS` / `FAIL`,
and the exit code is the number of failures. Ink needs its package
(`pnpm -C harness/clients/ink run package`) and Node ≥ 20.19.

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
# The one target folder every worktree of this repo builds into (CLAUDE.md).
SHARED_TARGET = r"C:\Users\narut\AppData\Roaming\com.kouji.orrery\worktrees\.cache\cargo\orrery-838ed4c6\target"
PASS_MS = 15000
FAIL_MS = 8000
SAID = "Noted, carrying on."
PROMPT = "Run three sub-agents: a random colour, the time, Fibonacci in JS"
TASKS = ["a random colour", "the time now", "Fibonacci in JS"]
RUNNING = re.compile(r"\b(\d+) ?(?:agents?|a)\b")
KEYS = {"enter": "\r", "esc": "\x1b", "up": "\x1b[A", "down": "\x1b[B", "left": "\x1b[D", "right": "\x1b[C"}


def default_bin():
    target = os.environ.get("CARGO_TARGET_DIR") or SHARED_TARGET
    return os.path.join(target, "debug", "orrery.exe")


def passes_main():
    """spawn_agents with three tasks, then the same slow answer for every pass."""
    return {
        "spawn": spawn_pass(TASKS),
        "said": said_pass(PASS_MS),
    }


def passes_red():
    """One agent whose own pass fails: main's answer and the brief take the
    two `said` passes (asked for at once), the agent the third, which fails
    after FAIL_MS (time to open its view); main, woken by the report, gets
    the same failure."""
    return {
        "spawn": spawn_pass(["a random colour"]),
        "said1": said_pass(3000),
        "said2": said_pass(3000),
        "fails": [{"delay_ms": FAIL_MS, "error": {"code": "bad_request", "message": "fixture: the agent's pass fails"}}],
    }


def spawn_pass(tasks):
    call = "0192f3a0-0000-7000-8000-0000000035c9"
    return [
        {"t": "started", "id": "msg_spawn"},
        {"t": "tool-use-start", "call": call, "name": "spawn_agents"},
        {"t": "tool-use-delta", "call": call, "json_fragment": json.dumps({"tasks": tasks})},
        {"t": "tool-use-end", "call": call},
        {"t": "done", "stop": "tool-use"},
    ]


def said_pass(delay):
    return [
        {"t": "started", "id": "msg_said", "delay_ms": delay},
        {"t": "text-delta", "text": SAID},
        {"t": "done", "stop": "end-turn"},
    ]


def setup(out, binary, passes):
    exe = os.path.join(out, "orrery-sub-agents.exe")
    # The previous scenario's copy may still be closing: wait for it to let go.
    for attempt in range(40):
        try:
            shutil.copy2(binary, exe)
            break
        except PermissionError:
            if attempt == 39:
                raise
            time.sleep(0.5)
    home, ws = os.path.join(out, "home"), os.path.join(out, "ws")
    for d in (home, ws):
        shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.join(home, ".orrery"))
    os.makedirs(os.path.join(home, "ProgramData"))
    os.makedirs(ws)
    shutil.copytree(os.path.join(os.path.dirname(binary), "extensions"), os.path.join(home, ".orrery", "extensions"))  # ours live in the home's .orrery/extensions (decision 0069)
    with open(os.path.join(ws, "notes.txt"), "w") as f:
        f.write("hello\n")
    # Both clients are packages (plan 36 task 6): ratatui is the shipped one,
    # Ink is installed from `pnpm -C harness/clients/ink run package`'s `pkg/`.
    # No `[ui.ink]` table.
    open(os.path.join(home, ".orrery", "config.toml"), "w").close()
    env0 = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"))
    for source in ([os.path.join(INK, "pkg")],):
        r = subprocess.run([exe, "install", *source], env=env0, capture_output=True, text=True, check=False)
        if r.returncode != 0:
            sys.exit(f"orrery install {source[0]} failed: {r.stderr or r.stdout}")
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
        self.raw = []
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
                # Answer ConPTY's device-attributes query as a real terminal
                # does; unanswered, ConPTY holds all output for ~3 s.
                if "\x1b[c" in (data if isinstance(data, str) else data.decode("utf-8", "replace")):
                    self.proc.write("\x1b[?61;1c")
                self.raw.append(data)
                self.chunks.put(data)

    def pump(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            try:
                data = self.chunks.get(timeout=0.05)
            except queue.Empty:
                continue
            self.feed.feed(data.encode("utf-8", "replace") if isinstance(data, str) else data)

    def switcher(self):
        """The `views …` line, as (row, text), or (None, "")."""
        for y, l in enumerate(self.lines()):
            if l.startswith("views "):
                return y, l
        return None, ""

    def colour_of(self, y, word):
        """The foreground of `word` on row `y`: green, red, dim, plain."""
        line = self.lines()[y]
        x = line.find(word)
        if x < 0:
            return None
        cell = self.screen.buffer[y][x]
        # The open view is drawn selected: its state colour may be the
        # background (inverse, or colours swapped by hand).
        for c in (cell.fg, cell.bg):
            if classify(c) in ("green", "red"):
                return classify(c), cell
        return classify(cell.fg), cell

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
        # What the terminal gets after this is the exit summary, not a frame.
        self.pump(0.3)
        self.frames_end = len(self.raw)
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


def classify(fg):
    """pyte's colour name or hex → green / red / other."""
    if fg in ("green", "brightgreen"):
        return "green"
    if fg in ("red", "brightred"):
        return "red"
    if isinstance(fg, str) and re.fullmatch(r"[0-9a-fA-F]{6}", fg):
        r, g, b = (int(fg[i:i + 2], 16) for i in (0, 2, 4))
        if g > r + 40 and g > b:
            return "green"
        if r > g + 40 and r > b:
            return "red"
    return fg


TOKEN = re.compile(
    r"\x1b\[[0-9;?<=>]*[ -/]*[@-~]"          # CSI
    r"|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)"   # OSC
    r"|\x1b[()*+][0-9A-Za-z]|\x1b[^\[\]]"    # charset, two-byte escapes
    r"|[\x00-\x1f\x7f]"                      # controls
    r"|[^\x00-\x1f\x7f\x1b]+"                # text
)


def cursor_report(raw, cols, rows):
    """Decision 0033 §3 read off the raw bytes: text written while the
    cursor is visible (a flash), and where the cursor is each time it is
    shown (only where typing goes: a row of the input box, `│` or `┃`)."""
    screen = pyte.Screen(cols, rows)
    stream = pyte.Stream(screen)
    visible = True
    flashes, written, shows, bad_shows, syncs, samples = 0, 0, 0, [], 0, []
    for tok in TOKEN.findall("".join(raw)):
        stream.feed(tok)
        if tok == "\x1b[?25l":
            visible = False
        elif tok == "\x1b[?25h":
            visible = True
            shows += 1
            row = screen.display[screen.cursor.y]
            if "│" not in row and "┃" not in row:  # mono draws it heavy
                bad_shows.append(row.rstrip())
        elif tok == "\x1b[?2026h":
            syncs += 1
        elif not tok.startswith("\x1b") and tok[0] >= " " and tok[0] != "\x7f":
            written += len(tok)
            if visible:
                flashes += len(tok)
                if len(samples) < 8:
                    samples.append((screen.cursor.y, tok[:40]))
    return {"written": written, "while_visible": flashes, "shows": shows,
            "shows_off_input": bad_shows, "sync_frames": syncs, "samples": samples}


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

        # Decision 0033 §1–2: a finished agent is in the switcher only while
        # its view is open, drawn green (`✓` without colour); leaving drops it.
        open_finished(tui, "sub-1")
        tui.dump("sub-1's view, finished")
        check_state(tui, check, "sub-1", "green", "✓", mono)
        leave_to_main(tui)
        tui.dump("left sub-1's view")
        check("left a finished view: it is gone from the switcher", "sub-1" not in tui.switcher()[1])
    finally:
        tui.close()
        log.close()
        with open(os.path.join(out, name + "-raw.txt"), "w", encoding="utf-8") as f:
            f.write("".join(tui.raw))
    check_cursor(tui, check, cols, rows)
    return fails


def open_finished(tui, agent):
    """`/tasks`, the agent's row, enter: its view."""
    tui.type("/tasks")
    for _ in range(6):
        if "❯" in list_row(tui, agent):
            break
        tui.key("down", 0.4)
    tui.key("enter", 1.5)


def leave_to_main(tui):
    """↓ ↓ to the switcher, ← to main, enter."""
    tui.key("down")
    tui.key("down")
    tui.key("left", 0.4)
    tui.key("enter", 1.5)


def check_state(tui, check, agent, colour, mark, mono):
    y, line = tui.switcher()
    if mono:
        check(f"{agent} in the switcher as `{agent} {mark}` (no colour)", f"{agent} {mark}" in line or f"{agent}{mark}" in line)
        check(f"{agent}'s view header says `{mark}`", tui.lines()[0].startswith(agent) and mark in tui.lines()[0])
        return
    got = tui.colour_of(y, agent) if y is not None else None
    ok = got is not None and got[0] == colour
    seen = f"fg {got[1].fg} bg {got[1].bg} reverse {got[1].reverse}" if got else "no switcher"
    check(f"{agent} in the switcher, {colour} ({seen})", ok)
    # The view's header (its first row) draws the same state, same colour.
    # `sub-1 · done · 1m · 2 turns`: the state word carries the colour.
    parts = tui.lines()[0].split(" · ")
    head = tui.colour_of(0, parts[1]) if len(parts) > 1 and parts[0] == agent else None
    seen = f"`{parts[1]}` fg {head[1].fg} bg {head[1].bg}" if head else "no header"
    check(f"{agent}'s view header, {colour} ({seen})", head is not None and head[0] == colour)


def check_cursor(tui, check, cols, rows):
    rep = cursor_report(tui.raw[:tui.frames_end], cols, rows)
    print(f"      cursor: {rep['written']} chars written, {rep['while_visible']} with the cursor visible, "
          f"{rep['shows']} shows, {len(rep['shows_off_input'])} off the input, {rep['sync_frames']} synchronized frames")
    for row in sorted(set(rep["shows_off_input"]))[:5]:
        print(f"      shown on: {row[:70]!r}")
    for y, text in rep["samples"]:
        print(f"      drawn with the cursor visible, row {y}: {text!r}")
    check("no flashing cursor: nothing drawn while it is visible", rep["while_visible"] == 0)
    check("the cursor is shown only in the input box", not rep["shows_off_input"])


def run_red(ui, args, env, cols, mono, out):
    """One agent whose pass fails: red (`✗`) in the switcher while its view
    is open, gone once left."""
    rows = 32
    env = dict(env, COLUMNS=str(cols))
    if mono:
        env["ORRERY_THEME"] = "mono"
    argv = args + (["--ui", "ink"] if ui == "ink" else [])
    name = f"{ui}-{cols}{'-mono' if mono else ''}-red"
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
        tui.type("Run one sub-agent: a random colour")
        check("spawn: one agent", tui.wait_until(lambda: tui.agents() == 1, 10))
        check("sub-1 fails", tui.wait_for("sub-1 finished", 3 + 3 + FAIL_MS / 1000 + 15))
        tui.pump(3)
        tui.dump("sub-1 failed")
        open_finished(tui, "sub-1")
        tui.dump("sub-1's view, failed")
        check_state(tui, check, "sub-1", "red", "✗", mono)
        leave_to_main(tui)
        tui.dump("left sub-1's view")
        check("left a failed view: it is gone from the switcher", "sub-1" not in tui.switcher()[1])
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
    p.add_argument("--red-only", action="store_true", help="only the failed-agent scenario")
    a = p.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-sub-agents-")
    os.makedirs(out, exist_ok=True)
    print(f"screens in {out}")
    fails = 0
    for ui in (["rat", "ink"] if a.ui == "both" else [a.ui]):
        if not a.red_only:
            args, env = setup(out, a.bin, passes_main())
            fails += len(run(ui, args, env, a.cols, a.mono, out))
        args, env = setup(out, a.bin, passes_red())
        fails += len(run_red(ui, args, env, a.cols, a.mono, out))
    sys.exit(fails)


if __name__ == "__main__":
    main()
