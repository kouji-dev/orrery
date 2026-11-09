"""`orrery -i "<prompt>"` in a real terminal (ConPTY): the TUI opens and the
prompt is sent as the first message without typing, at 80 and at 40 columns.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped
    python harness/core/crates/orrery-cli/tests/conpty/initial_prompt.py --bin <orrery.exe>

Fixture provider only. PASS / FAIL per check; the exit code is the number of
failures. The binary is copied first; the TUI is stopped by its own handle,
never by image name.
"""
import argparse
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time

import pyte
from winpty import PtyProcess

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "..", ".."))
STREAMS = os.path.join(REPO, "harness", "clients", "conformance", "streams")
TAIL = "three crates: proto, provider and kernel."


class Tui:
    def __init__(self, args, env, cols, rows):
        self.screen = pyte.Screen(cols, rows)
        self.feed = pyte.ByteStream(self.screen)
        self.proc = PtyProcess.spawn(args, dimensions=(rows, cols), env=env)
        self.chunks = queue.Queue()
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

    def text(self):
        return "\n".join(l.rstrip() for l in self.screen.display)

    def wait_for(self, needle, seconds):
        end = time.time() + seconds
        while time.time() < end:
            self.pump(0.2)
            # A narrow terminal wraps the line anywhere: look across the
            # breaks, ignoring the spaces a wrap may have eaten.
            flat = "".join(l.strip() for l in self.screen.display).replace(" ", "")
            if needle.replace(" ", "") in flat:
                return True
        return False


def scenario(out, exe, cols, fails):
    d = os.path.join(out, f"c{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    env.pop("ORRERY_ENDPOINT", None)
    staged = os.path.join(os.path.dirname(BIN), "extensions")
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    os.makedirs(os.path.join(home, ".orrery"), exist_ok=True)
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{staged}']\n")
    for ext in sorted(os.listdir(staged)):
        subprocess.run([exe, "install", os.path.join(staged, ext), "--yes"], env=env, capture_output=True, check=False)
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    args = [exe, "--workspace", ws, "--state-dir", os.path.join(d, "state"),
            "--provider", "fixture:" + os.path.join(STREAMS, "text-turn.jsonl"),
            "--reasoning", "high", "-i", "what is in here?"]
    tui = Tui(args, env, cols, 30)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {cols} cols  {label}")
        if not ok:
            fails.append(f"{cols}: {label}")
            if detail:
                print(detail)

    try:
        # Nothing is typed: the answer is there because `-i` sent the prompt.
        check("the prompt is sent and answered", tui.wait_for(TAIL, 30), tui.text())
        check("the prompt shows as the person's message", tui.wait_for("what is in here?", 5), tui.text())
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
    out = a.out or tempfile.mkdtemp(prefix="orrery-initial-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-initial.exe")
    shutil.copy2(a.bin, exe)
    fails = []
    for cols in (80, 40):
        scenario(out, exe, cols, fails)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
