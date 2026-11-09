"""Plan 42 W3.4 and plan 50 step 8: A2UI surfaces in a real terminal (ConPTY),
at 80 and 40 columns, through the binary.

- The declared mod `ci-watch-toml` (no process) fills the right pane from its
  file feed of `.ci/status.json`; rewriting the file redraws it.
- F6 focuses the pane (the first job's `Rerun`), ↓ moves to the next job's,
  Enter sends its `prompt.send` (`Rerun the CI job test …` in the thread), Tab
  Tab moves to the `Explain` button and Enter sends it, Esc dismisses the pane.
- At 40 columns the pane folds into the band row `▸ CI`.
- Moved to the band by config, the component shows its first 3 rows, then
  `+N more` (W0.2).
- With NO_COLOR, nothing on the screen is coloured.
- The code-mode `ci-watch` (Python, raw JSON-RPC) fills the same pane by
  `ui/a2ui` `updateDataModel`; a chosen job reaches it as an A2UI `action` and
  its data marks the job `rerunning`.

    pip install pywinpty pyte psutil
    cargo xtask dev-extensions --shipped --no-install
    python harness/core/crates/orrery-cli/tests/conpty/components.py --bin <orrery.exe>

Needs `python` on PATH for the code-mode scenario. Fixture provider only, a
sandboxed HOME per scenario, never the developer's `~/.orrery`. The binary is
copied first, so a build is never locked; every TUI is stopped by its own
handle, never by image name. Exit code = number of failures.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

# The answer wraps beside the pane, so the checks look for its start, not its whole tail.
from bare_orrery import REPO, STREAMS, Tui

EXAMPLES = os.path.join(REPO, "harness", "extensions", "examples")
TEXT_TURN = os.path.join(STREAMS, "text-turn.jsonl")
F6, DOWN, TAB, ENTER, ESC = "\x1b[17~", "\x1b[B", "\t", "\r", "\x1b"

JOBS = [{"name": "lint", "status": "passed"}, {"name": "test", "status": "failed"}, {"name": "build", "status": "passed"}]
STATUS = {"workflow": "build", "status": "failed", "failed": 1, "total": 3, "jobs": JOBS}
GREEN = {"workflow": "build", "status": "passing", "failed": 0, "total": 3,
         "jobs": [dict(j, status="passed") for j in JOBS]}


def quit_cleanly(tui):
    """^D until it exits: a forced stop leaves the session held."""
    for _ in range(4):
        if not tui.proc.isalive():
            return
        tui.proc.write("\x04")
        for _ in range(25):
            tui.pump(0.2)
            if not tui.proc.isalive():
                return
    tui.proc.terminate(force=True)


def flat(tui):
    return "".join(l.strip() for l in tui.screen.display).replace(" ", "")


def gone(tui, needle, seconds):
    """`needle` leaves the screen within `seconds`."""
    for _ in range(int(seconds / 0.2)):
        tui.pump(0.2)
        if needle.replace(" ", "") not in flat(tui):
            return True
    return False


def coloured_cells(tui):
    """Cells drawn with a colour other than the terminal's own."""
    return sum(1 for row in tui.screen.buffer.values() for ch in row.values()
               if ch.fg != "default" or ch.bg != "default")


class Run:
    """One scenario: a sandboxed home and workspace, the extensions
    installed, and checks that print PASS / FAIL."""

    def __init__(self, out, exe, shipped, name, cols, fails, ext, mono=False):
        self.d = os.path.join(out, name)
        shutil.rmtree(self.d, ignore_errors=True)
        self.home, self.ws = os.path.join(self.d, "home"), os.path.join(self.d, "ws")
        for p in (os.path.join(self.home, ".orrery"), os.path.join(self.home, "ProgramData"), os.path.join(self.ws, ".ci")):
            os.makedirs(p)
        self.env = dict(os.environ, HOME=self.home, USERPROFILE=self.home,
                        ProgramData=os.path.join(self.home, "ProgramData"), COLUMNS=str(cols))
        self.env.pop("ORRERY_ENDPOINT", None)
        self.env.pop("NO_COLOR", None)
        if mono:
            self.env["NO_COLOR"] = "1"
        self.status(STATUS)
        # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
        with open(os.path.join(self.home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
            f.write(f"\n[registry]\nextensionSources = ['{shipped}']\n")
        for pkg in (os.path.join(shipped, "ratatui"), os.path.join(shipped, "fixture"), os.path.join(EXAMPLES, ext)):
            done = subprocess.run([exe, "install", pkg, "--yes"], env=self.env, capture_output=True, text=True, check=False)
            if done.returncode != 0:
                print(f"install {pkg}: {done.stderr}")
        subprocess.run([exe, "trust", "grant", self.ws], env=self.env, capture_output=True, check=False)
        self.args = [exe, "--workspace", self.ws, "--state-dir", os.path.join(self.d, "state"),
                     f"--provider=fixture:{TEXT_TURN}", f"--provider=fixture:{TEXT_TURN}", f"--provider=fixture:{TEXT_TURN}"]
        self.cols, self.label, self.fails = cols, name, fails

    def status(self, data):
        with open(os.path.join(self.ws, ".ci", "status.json"), "w", encoding="utf-8") as f:
            json.dump(data, f)

    def config(self, text):
        with open(os.path.join(self.home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
            f.write(text)

    def tui(self):
        return Tui(self.args, self.env, self.cols, 30)

    def check(self, tui, label, ok, detail=None):
        print(f"{'PASS' if ok else 'FAIL'}  {self.label}  {label}")
        if not ok:
            self.fails.append(f"{self.label}: {label}")
            print(detail if detail is not None else tui.text())
        return ok

    def keys(self, tui, *keys):
        for k in keys:
            tui.proc.write(k)
            tui.pump(0.4)


def declared(out, exe, shipped, cols, fails):
    r = Run(out, exe, shipped, f"declared-c{cols}", cols, fails, "ci-watch-toml")
    tui = r.tui()
    try:
        r.check(tui, "the TUI opens", tui.wait_for("Ask anything", 30))
        if cols >= 80:
            r.check(tui, "the pane is drawn from the file",
                    tui.wait_for("build · failed", 30) and tui.wait_for("1 failed of 3", 5))
            r.check(tui, "its jobs and its button", tui.wait_for("test", 5) and tui.wait_for("Explain", 5))
            r.check(tui, "it is labelled with its owner", tui.wait_for("ci-watch-toml", 5))

            r.status(GREEN)
            r.check(tui, "a rewritten file redraws it", tui.wait_for("0 failed of 3", 10))

            r.keys(tui, F6, DOWN, ENTER)
            r.check(tui, "F6, ↓, Enter on a job's Rerun sends its prompt with the job's name",
                    tui.wait_for("Rerun the CI job test", 20))
            r.check(tui, "the agent answers it", tui.wait_for("three crates", 30))

            r.keys(tui, TAB, TAB, ENTER)
            r.check(tui, "Tab to `Explain`, Enter sends it", tui.wait_for("Explain why CI failed", 20))
            tui.wait_for("three crates", 10)

            r.keys(tui, ESC)
            r.check(tui, "Esc dismisses the focused pane", gone(tui, "0 failed of 3", 5))
        else:
            r.check(tui, "at 40 columns the pane folds into a band row", tui.wait_for("▸ CI", 30))
        with open(os.path.join(r.d, "screen.txt"), "w", encoding="utf-8") as f:
            f.write(tui.text())
    finally:
        quit_cleanly(tui)

    # Moved to the band by config (what `/ui move ci band` writes): 3 rows, then `+N more`.
    r.status(GREEN)
    r.config('\n[ui.placements.ci]\nplacement = "band"\n')
    band = r.tui()
    try:
        r.check(band, "the TUI opens with the component in the band", band.wait_for("Ask anything", 30))
        band.wait_for("0 failed of 3", 30)
        text = flat(band)
        r.check(band, "the band shows its first 3 rows",
                all(n.replace(" ", "") in text for n in ("build · passing", "0 failed of 3", "lint")))
        r.check(band, "then `+N more`", re.search(r"\+\d+more", text) is not None)
    finally:
        quit_cleanly(band)


def no_colour(out, exe, shipped, fails):
    r = Run(out, exe, shipped, "declared-nocolour-c80", 80, fails, "ci-watch-toml", mono=True)
    tui = r.tui()
    try:
        r.check(tui, "the TUI opens", tui.wait_for("Ask anything", 30))
        r.check(tui, "the pane is drawn", tui.wait_for("1 failed of 3", 30))
        r.keys(tui, F6)
        n = coloured_cells(tui)
        r.check(tui, "NO_COLOR: no cell is coloured, focus included", n == 0, f"{n} coloured cells\n{tui.text()}")
    finally:
        quit_cleanly(tui)


def code_mode(out, exe, shipped, fails):
    r = Run(out, exe, shipped, "code-c80", 80, fails, "ci-watch")
    tui = r.tui()
    try:
        r.check(tui, "the TUI opens", tui.wait_for("Ask anything", 30))
        r.check(tui, "ci-watch fills the pane by `updateDataModel`",
                tui.wait_for("build · failed", 30) and tui.wait_for("1 failed of 3", 5))
        r.check(tui, "its band row and status segment", tui.wait_for("Deploy", 10) and tui.wait_for("ci ✓", 10))
        # F6 cycles the placed surfaces (the pane and the Deploy band row): try each.
        reached = False
        for _ in range(3):
            r.keys(tui, F6, DOWN, ENTER)
            if tui.wait_for("rerunning", 5):
                reached = True
                break
        r.check(tui, "Enter on a job reaches the extension as an `action`; its data marks it", reached)
        r.check(tui, "the counts follow", tui.wait_for("0 failed of 3", 5))
    finally:
        quit_cleanly(tui)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--out", default=None)
    a = ap.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-components-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-components.exe")
    shutil.copy2(a.bin, exe)
    shipped = os.path.join(os.path.dirname(a.bin), "extensions")
    fails = []
    for cols in (80, 40):
        declared(out, exe, shipped, cols, fails)
    no_colour(out, exe, shipped, fails)
    if shutil.which("python"):
        code_mode(out, exe, shipped, fails)
    else:
        print("SKIP  code-c80  no `python` on PATH")
    print(f"\n{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
