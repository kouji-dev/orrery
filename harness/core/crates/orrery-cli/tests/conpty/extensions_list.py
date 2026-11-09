"""`/extensions` in a real terminal (ConPTY), decision 0100 §1 (plan 43 W1.4):
one list of what is installed and what a local list offers, with the ● ○ ↑
marks, the Installed filter (Tab), search (/) and Esc backing out, at 80 and
40 columns. The list is a local file named by `[registry] index`: no network.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped     (stages the ratatui client beside the binary)
    python harness/core/crates/orrery-cli/tests/conpty/extensions_list.py --bin <orrery.exe>

Fixture provider only. Each check prints PASS / FAIL; the exit code is the
number of failures. The binary is copied first, so a build is never locked;
the TUI is stopped by its own handle, never by image name.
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


LIST = """{ "schema": 1, "extensions": [
  { "id": "jira", "name": "Jira", "description": "Jira issues as tools.", "author": "example",
    "source": "npm:orrery-ext-jira", "repository": "https://github.com/example/jira", "version": "0.4.2", "kinds": ["tools"] },
  { "id": "buildgraph", "name": "buildgraph", "description": "Which modules a change touches.", "author": "example",
    "source": "npm:orrery-ext-buildgraph", "repository": "https://github.com/example/buildgraph", "version": "1.3.0", "kinds": ["tools"] }
] }"""


def scenario(out, exe, cols, fails):
    d = os.path.join(out, f"c{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    lst = os.path.join(home, "extensions.json")
    with open(lst, "w") as f:
        f.write(LIST)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    env.pop("ORRERY_ENDPOINT", None)
    # Every extension staged by `cargo xtask dev-extensions --shipped`, by folder: a
    # bare name would resolve through the list (decision 0097), which has none of them yet.
    staged = os.path.join(os.path.dirname(BIN), "extensions")
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    os.makedirs(os.path.join(home, ".orrery"), exist_ok=True)
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{staged}']\n")
    for ext in sorted(os.listdir(staged)):
        subprocess.run([exe, "install", os.path.join(staged, ext), "--yes"], env=env, capture_output=True, check=False)
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    # After installing the client: with the index set, a bare name resolves through this list.
    with open(os.path.join(home, ".orrery", "config.toml"), "w") as f:
        f.write(f"[registry]\nindex = '{lst}'\n")
    args = [exe, "--workspace", ws, "--state-dir", os.path.join(d, "state"),
            "--provider", "fixture:" + os.path.join(STREAMS, "text-turn.jsonl")]
    tui = Tui(args, env, cols, 36)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {cols} cols  {label}")
        if not ok:
            fails.append(f"{cols}: {label}")
            if detail:
                print(detail)

    try:
        check("the TUI opens", tui.wait_for("Ask anything", 30), tui.text())
        tui.pump(1)
        for ch in "/extensions":
            tui.proc.write(ch)
            tui.pump(0.03)
        tui.pump(0.5)
        tui.proc.write("\r")
        check("the overlay opens", tui.wait_for("Extensions", 15), tui.text())
        check("an installed one shows as installed", tui.wait_for("● agents", 15), tui.text())
        # Head, totals and keys stay on screen however many rows there are.
        check("the totals line is on screen", tui.wait_for("21 listed", 10), tui.text())
        check("the keys are on screen", "esc close" in tui.text(), tui.text())
        tui.proc.write("	")
        tui.pump(1)
        check("Tab: Installed hides what is not installed", "○" not in tui.text(), tui.text())
        tui.proc.write("		")
        tui.pump(1)
        tui.proc.write("/")
        tui.pump(0.3)
        tui.proc.write("modules")
        tui.pump(1)
        screen = tui.text()
        check("/ search: the listed match shows as available", "○ buildgraph" in screen and "jira" not in screen, screen)
        with open(os.path.join(d, "screen.txt"), "w", encoding="utf-8") as f:
            f.write(screen)
        tui.proc.write("")
        tui.pump(0.8)
        check("Esc clears the search", tui.wait_for("● agents", 5) and "modules" not in tui.text(), tui.text())
        tui.proc.write("")
        tui.pump(0.8)
        check("Esc again closes the overlay", "21 listed" not in tui.text() and "● agents" not in tui.text(), tui.text())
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
    out = a.out or tempfile.mkdtemp(prefix="orrery-extlist-")
    os.makedirs(out, exist_ok=True)
    global BIN
    BIN = a.bin
    exe = os.path.join(out, "orrery-extlist.exe")
    shutil.copy2(a.bin, exe)
    fails = []
    for cols in (80, 40):
        scenario(out, exe, cols, fails)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
