"""Plan 50 step 8: the PR-board mod example live in a real terminal (ConPTY),
in ratatui and in Ink, against the real GitHub API. Its feed lists the open pull
requests of `--repo` in the right pane; `bash` runs once, and the exit-code
line is attached under its row; `Review` sends a prompt as the mod's,
`Mark reviewed` counts in `/state`. Then the same mod through `run -p --json`.

    pip install pywinpty pyte psutil
    cargo xtask dev-extensions --shipped --no-install
    pnpm -C harness/clients/ink run build          # for --ui ink
    python harness/core/crates/orrery-cli/tests/conpty/pr_board.py --bin <orrery.exe> [--ui rat|ink|both]

Needs the network: GitHub allows 60 unauthenticated requests an hour, and each
scenario makes about two. Fixture provider only. Every process is stopped by
its own handle, never by image name. Exit code = number of failures.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

from bare_orrery import REPO, Tui

F6 = "\x1b[17~"
TAB = "\t"
PR_BOARD = os.path.join(REPO, "harness", "extensions", "examples", "pr-board")
INK = os.path.join(REPO, "harness", "clients", "ink")
CALL = "0192f3a0-0000-7000-8000-0000000000b1"


def streams(d):
    def w(name, evs):
        p = os.path.join(d, name)
        with open(p, "w") as f:
            f.writelines(json.dumps(e) + "\n" for e in evs)
        return p
    return [
        w("bash.jsonl", [{"t": "started", "id": "m1"},
                         {"t": "tool-use-start", "call": CALL, "name": "bash"},
                         {"t": "tool-use-delta", "call": CALL, "json_fragment": json.dumps({"command": "echo hi"})},
                         {"t": "tool-use-end", "call": CALL},
                         {"t": "done", "stop": "tool-use"}]),
        w("ran.jsonl", [{"t": "started", "id": "m2"}, {"t": "text-delta", "text": "Ran it."}, {"t": "done", "stop": "end-turn"}]),
        w("review.jsonl", [{"t": "started", "id": "m3"}, {"t": "text-delta", "text": "Looking at that pull request."},
                           {"t": "done", "stop": "end-turn"}]),
    ]


def home_for(d, exe, shipped, repo, ui):
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS="120")
    env.pop("ORRERY_ENDPOINT", None)
    installed = {}
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{shipped}']\n")
    for pkg in (os.path.join(shipped, "ratatui"), os.path.join(shipped, "fixture"), os.path.join(shipped, "builtin"), PR_BOARD):
        r = subprocess.run([exe, "install", pkg, "--yes"], env=env, capture_output=True, text=True, check=False)
        installed[os.path.basename(pkg)] = r
    if ui == "ink":
        ink = os.path.join(d, "ink-pkg")
        os.makedirs(os.path.join(ink, "dist"))
        shutil.copy2(os.path.join(INK, "orrery.toml"), ink)
        shutil.copy2(os.path.join(INK, "dist", "index.js"), os.path.join(ink, "dist"))
        subprocess.run([exe, "install", ink, "--yes"], env=env, capture_output=True, check=False)
    # The install wrote `[extensions.pr-board] source/version`: the setting goes in that table.
    cfg = os.path.join(home, ".orrery", "config.toml")
    text = open(cfg).read() if os.path.exists(cfg) else ""
    if "[extensions.pr-board]" in text:
        text = text.replace("[extensions.pr-board]", f'[extensions.pr-board]\nrepo = "{repo}"\nme = "joshka"', 1)
    else:
        text += f'\n[extensions.pr-board]\nrepo = "{repo}"\nme = "joshka"\n'
    with open(cfg, "w") as f:
        f.write(text)
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    # Standup's notes, as the mockup shows them.
    notes = os.path.join(ws, "notes", "standup")
    os.makedirs(notes)
    with open(os.path.join(notes, "2026-11-07.md"), "w", encoding="utf-8") as f:
        f.write("# Done\n- Plan 49 checks in ConPTY\n\n# Next\n- Monogram rollout\n")
    with open(os.path.join(notes, "2026-11-08.md"), "w", encoding="utf-8") as f:
        f.write("# Done\n- Decisions 0122-0126 written\n- genui mockups drawn\n\n# Next\n- Pane tabs in ratatui\n\n# Blocked\n- Plan 50 waits for review\n")
    return home, ws, env, installed


def quit_cleanly(tui):
    for _ in range(4):
        if not tui.proc.isalive():
            return
        tui.proc.write("\x04")
        for _ in range(25):
            tui.pump(0.2)
            if not tui.proc.isalive():
                return
    tui.proc.terminate(force=True)


def scenario(out, exe, shipped, repo, ui, fails):
    d = os.path.join(out, ui)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    home, ws, env, installed = home_for(d, exe, shipped, repo, ui)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {ui}  {label}")
        if not ok:
            fails.append(f"{ui}: {label}")
            if detail:
                print(detail)

    pr = installed["pr-board"]
    check("install prints the reach card", "api.github.com" in (pr.stdout + pr.stderr), pr.stdout + pr.stderr)
    base = [exe, "--workspace", ws, "--state-dir", os.path.join(d, "state")]
    args = base + [f"--provider=fixture:{p}" for p in streams(d)] + (["--ui", "ink"] if ui == "ink" else [])
    tui = Tui(args, env, 120, 40)
    try:
        check("the TUI opens", tui.wait_for("Ask anything", 40), tui.text())
        check("the right pane holds two tabs: PR board and Standup", tui.wait_for("PR board", 30) and tui.wait_for("Standup", 5), tui.text())
        check("the board's stats, as the mockup", tui.wait_for("need review", 10) and "CI failing" in tui.text(), tui.text())
        # Empty while it loads: wait for the first fetch to land.
        got = None
        for _ in range(200):
            tui.pump(0.2)
            got = re.search(r"#\d+ \S", tui.text())
            if got:
                break
        check("its feed fetched GitHub's open pull requests: a row per pull request", got is not None, tui.text())
        check("each row says its state, and the filter is there",
              re.search(r"(needs review|open|draft)", tui.text()) is not None and "Needs review" in tui.text(), tui.text())

        tui.proc.write("run echo")
        tui.pump(0.5)
        tui.proc.write("\r")
        if tui.wait_for("Allow", 8):
            tui.proc.write("y")
        check("the agent's bash call runs and the turn ends", tui.wait_for("Ran it.", 40), tui.text())
        check("the exit-code line hangs under the bash row", tui.wait_for("ok · exit 0", 10) and "Exit code" in tui.text(), tui.text())

        # Into the pane: past the three filter chips, the first row's Review.
        tui.proc.write(F6)
        tui.pump(0.5)
        for _ in range(3):
            tui.proc.write(TAB)
            tui.pump(0.3)
        tui.proc.write("\r")
        check("Review sends the prompt as the mod's, and the agent answers it",
              tui.wait_for("Review PR #", 15) and tui.wait_for("Looking at that pull request.", 40), tui.text())
        kept = ""
        for _ in range(50):
            tui.pump(0.2)
            kept = " ".join(open(os.path.join(dp, f), encoding="utf-8").read()
                            for dp, _, fs in os.walk(d) for f in fs if f.endswith(".json") and "board" in f)
            if '"reviewed":1' in kept:
                break
        check("Review counts in the mod's kept state (reviewed today)", '"reviewed":1' in kept, kept[:400])
        # Back to the input, then the second tab: F6 walks the pane's mods.
        for _ in range(4):
            if "Today · 2026-11-08.md" in tui.text():
                break
            # ratatui: F6 walks the pane's mods; Ink focuses the pane, and → is its next tab.
            if ui == "ink" and "F6 next" in tui.text():
                tui.proc.write("\x1b[C")
            else:
                tui.proc.write(F6)
            tui.pump(0.6)
        check("Standup shows today's note: Done, Next, Blocked",
              tui.wait_for("Today · 2026-11-08.md", 10) and tui.wait_for("Plan 50 waits for", 5), tui.text())
        check("and the last days", tui.wait_for("2026-11-07  next: Monogram", 5), tui.text())
        # Give the keys back to the input (F6 past the last), then ctrl+p.
        for _ in range(3):
            if "F6 next" not in tui.text():
                break
            tui.proc.write(F6)
            tui.pump(0.4)
        tui.proc.write("\x10")
        check("ctrl+p lists the pane and its mods", tui.wait_for("pane.right  PR board · Standup", 10), tui.text())
        tui.proc.write(" ")
        tui.pump(0.5)
        tui.proc.write("\x1b")
        tui.pump(1)
        check("space hides the whole right pane", "Today · 2026" not in tui.text() and "need review" not in tui.text(), tui.text())
        tui.proc.write("\x10")
        tui.pump(0.5)
        tui.proc.write(" ")
        tui.pump(0.5)
        tui.proc.write("\x1b")
        check("and brings it back", tui.wait_for("PR board", 10) and tui.wait_for("Standup", 3), tui.text())
        with open(os.path.join(d, "screen.txt"), "w", encoding="utf-8") as f:
            f.write(tui.text())
    finally:
        quit_cleanly(tui)

    # The count is kept for the workspace: a new session reads it back.
    again = Tui(base + [f"--provider=fixture:{streams(d)[1]}"] + (["--ui", "ink"] if ui == "ink" else []), env, 120, 40)
    try:
        check("a new session in the workspace draws the board again", again.wait_for("need review", 40), again.text())
    finally:
        quit_cleanly(again)

    if ui == "rat":
        # Non-interactive: the same mod's data reaches `--json` as `/data` deltas.
        r = subprocess.run(base + ["run", "-p", "run echo", "--json", f"--provider=fixture:{streams(d)[0]}", f"--provider=fixture:{streams(d)[1]}"],
                           env=env, capture_output=True, text=True, timeout=120, check=False)
        # It ends with the turn, before the feed's first fetch: the surface and the kept state travel.
        board = '"/data/ext:pr-board/board"' in r.stdout and '"reviewed":1' in r.stdout
        check("run -p --json carries the board, its data and its kept state", board, r.stdout[-2000:] + r.stderr[-2000:])
        placed = '"placement":"after.tool"' in r.stdout and '"match":"bash"' in r.stdout
        check("and the exit-code surface, placed after.tool for bash", placed, r.stdout[-1500:])


def consent(out, exe, fails):
    """Audit #7: `orrery install` at a terminal, without --yes, asks once the
    package is verified, showing what it asks for and its reach card; a no
    places nothing, a yes installs."""
    d = os.path.join(out, "consent")
    shutil.rmtree(d, ignore_errors=True)
    home = os.path.join(d, "home")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData")):
        os.makedirs(p)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"))
    env.pop("ORRERY_ENDPOINT", None)
    placed = os.path.join(home, ".orrery", "extensions", "pr-board")

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  install  {label}")
        if not ok:
            fails.append(f"install: {label}")
            if detail:
                print(detail)

    for answer in ("n", "y"):
        t = Tui([exe, "install", PR_BOARD], env, 100, 30)
        try:
            asked = t.wait_for("Install it? [y/N]", 30)
            check(f"asks before installing ({answer})", asked, t.text())
            check("the question shows the reach card", t.wait_for("fetches from api.github.com", 1) and t.wait_for("sends prompts to the agent", 1), t.text())
            t.proc.write(answer + "\r")
            if answer == "n":
                check("a no says nothing was placed", t.wait_for("consent was declined", 15), t.text())
                check("and places nothing", not os.path.exists(placed))
            else:
                check("a yes installs it", t.wait_for("installed pr-board", 30) and os.path.isfile(os.path.join(placed, "orrery.toml")), t.text())
        finally:
            for _ in range(50):
                if not t.proc.isalive():
                    break
                t.pump(0.1)
            if t.proc.isalive():
                t.proc.terminate(force=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--repo", default="ratatui/ratatui")
    ap.add_argument("--ui", default="both", choices=["rat", "ink", "both"])
    a = ap.parse_args()
    out = tempfile.mkdtemp(prefix="orrery-pr-board-")
    exe = os.path.join(out, "orrery.exe")
    shutil.copy(a.bin, exe)
    shipped = os.path.join(os.path.dirname(a.bin), "extensions")
    fails = []
    consent(out, exe, fails)
    for ui in (["rat", "ink"] if a.ui == "both" else [a.ui]):
        scenario(out, exe, shipped, a.repo, ui, fails)
    print(f"\n{len(fails)} failure(s) · screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
