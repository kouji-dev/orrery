"""Plan 41 W4.3: placements in a real terminal (ConPTY), at 120, 80 and 40
columns. `ci-watch` (Python, raw JSON-RPC) fills its right pane and band row;
the agent finds `ui.show` through `tools.search` and opens a chart pane; `/ui
move` writes config; a crash of `ci-watch` marks its surfaces `stopped` and
`/ext restart ci-watch` brings them back; a resumed session draws the agent's
pane again.

    pip install pywinpty pyte psutil
    cargo xtask dev-extensions --shipped --no-install
    python harness/core/crates/orrery-cli/tests/conpty/placements.py --bin <orrery.exe>

Needs `python` on PATH (ci-watch's runtime). Fixture provider only. Every
process is stopped by its own PID, never by image name. Exit code = number of
failures.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

import psutil

from bare_orrery import REPO, Tui

F6 = "\x1b[17~"

CI_WATCH = os.path.join(REPO, "harness", "extensions", "examples", "ci-watch")
S1, S2 = "0192f3a0-0000-7000-8000-0000000000a1", "0192f3a0-0000-7000-8000-0000000000a2"
SHOW = {"id": "flaky", "placement": "pane.right", "title": "Flaky tests",
        "surface": {"kind": {"t": "chart", "kind": "bars", "title": "Flaky by area",
                             "labels": ["webhooks", "checkout", "auth"],
                             "series": [{"label": "flaked", "values": [7, 4, 2]}]}}}


def streams(d):
    def w(name, evs):
        p = os.path.join(d, name)
        with open(p, "w") as f:
            f.writelines(json.dumps(e) + "\n" for e in evs)
        return p
    tool = lambda call, name, args: [{"t": "tool-use-start", "call": call, "name": name},
                                     {"t": "tool-use-delta", "call": call, "json_fragment": json.dumps(args)},
                                     {"t": "tool-use-end", "call": call}]
    return [
        w("search.jsonl", [{"t": "started", "id": "m1"}, *tool(S1, "tools.search", {"query": "show surface pane"}),
                           {"t": "done", "stop": "tool-use"}]),
        w("show.jsonl", [{"t": "started", "id": "m2"}, *tool(S2, "ui.show", SHOW), {"t": "done", "stop": "tool-use"}]),
        w("done.jsonl", [{"t": "started", "id": "m3"}, {"t": "text-delta", "text": "Chart placed."},
                         {"t": "done", "stop": "end-turn"}]),
    ]


def quit_cleanly(tui):
    """^D until it exits: a forced stop leaves the session held, and
    `--continue` would then start a new one."""
    for _ in range(4):
        if not tui.proc.isalive():
            return
        tui.proc.write("")  # clear the line, then ^D
        for _ in range(25):
            tui.pump(0.2)
            if not tui.proc.isalive():
                return
    tui.proc.terminate(force=True)


def scenario(out, exe, shipped, cols, fails):
    d = os.path.join(out, f"c{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    env.pop("ORRERY_ENDPOINT", None)
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{shipped}']\n")
    for pkg in (os.path.join(shipped, "ratatui"), os.path.join(shipped, "fixture"), CI_WATCH):
        subprocess.run([exe, "install", pkg, "--yes"], env=env, capture_output=True, check=False)
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    state = os.path.join(d, "state")
    base = [exe, "--workspace", ws, "--state-dir", state]
    tui = Tui(base + [f"--provider=fixture:{p}" for p in streams(d)], env, cols, 30)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {cols} cols  {label}")
        if not ok:
            fails.append(f"{cols}: {label}")
            if detail:
                print(detail)

    def send(line):
        tui.proc.write(line)
        tui.pump(0.5)
        tui.proc.write("\r")

    def ci_watch_pids():
        """ci-watch's processes under this TUI: on Windows `python.exe` may be a
        launcher with the interpreter as its child, so there can be two."""
        try:
            kids = psutil.Process(tui.proc.pid).children(recursive=True)
        except psutil.Error:
            return []
        found = []
        for k in kids:
            try:
                line = " ".join(k.cmdline())
            except psutil.Error:
                continue
            if "main.py" in line and "ci-watch" in line:
                found.append(k.pid)
        return found

    try:
        check("the TUI opens", tui.wait_for("Ask anything", 30), tui.text())
        if cols >= 80:
            check("ci-watch fills its right pane (its component)", tui.wait_for("1 failed of 3", 30), tui.text())
            check("its pane is labelled with its owner", "ci-watch" in tui.text(), tui.text())
        else:
            check("at 40 columns the pane folds into a band row", tui.wait_for("▸ CI", 30), tui.text())
        check("its band row and status segment", tui.wait_for("Deploy", 10) and tui.wait_for("ci ✓", 10), tui.text())

        send("show me the flaky tests")
        check("the agent opens a chart pane", tui.wait_for("Chart placed", 30), tui.text())
        if cols >= 80:
            # Two surfaces in one pane are tabs (decision 0124 §4): ci-watch's
            # first; F6 into the pane, F6 again to the agent's, F6 back out.
            check("the agent's surface is a second tab", "Flaky by area" not in tui.text() and tui.wait_for("1 failed of 3", 5), tui.text())
            tui.proc.write(F6)
            tui.pump(0.5)
            tui.proc.write(F6)
            check("F6 again shows the agent's tab", tui.wait_for("Flaky by area", 10), tui.text())
            # On past ci-watch's band row, back to the input.
            for _ in range(6):
                if "x close" not in tui.text():
                    break
                tui.proc.write(F6)
                tui.pump(0.5)
            check("F6 past the last stop gives the input the keys", "x close" not in tui.text(), tui.text())

        send("/ui move flaky band")
        tui.pump(2)
        cfg = os.path.join(home, ".orrery", "config.toml")
        text = open(cfg).read() if os.path.exists(cfg) else ""
        check("`/ui move` writes config", "placements" in text and "band" in text, text)

        pids = ci_watch_pids()
        check("ci-watch's process is found by PID", bool(pids))
        if pids:
            for pid in pids:
                try:
                    psutil.Process(pid).kill()
                except psutil.Error:
                    pass
            # The supervisor may restart it at once (backoff), and then the
            # `stopped` mark is drawn only for that moment: either is right.
            seen = tui.wait_for("stopped", 40)
            back = ci_watch_pids()
            check("a crash marks its surfaces stopped, or it is back at once",
                  seen or (bool(back) and not set(back) & set(pids)), tui.text())
            send("/ext restart ci-watch")
            tui.pump(6)
            check("`/ext restart` brings them back", "stopped" not in tui.text(), tui.text())
    finally:
        quit_cleanly(tui)

    # Resume: the agent's placement is session content.
    again = Tui(base + ["--continue", f"--provider=fixture:{streams(d)[2]}"], env, cols, 30)
    try:
        needle = "agent     Flaky tests"  # in the band, where `/ui move` saved it
        check("a resumed session draws the agent's placement again", again.wait_for(needle, 30), again.text())
    finally:
        quit_cleanly(again)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    a = ap.parse_args()
    out = tempfile.mkdtemp(prefix="orrery-placements-")
    exe = os.path.join(out, "orrery.exe")
    shutil.copy(a.bin, exe)
    shipped = os.path.join(os.path.dirname(a.bin), "extensions")
    fails = []
    for cols in (120, 80, 40):
        scenario(out, exe, shipped, cols, fails)
    print(f"\n{len(fails)} failure(s)")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
