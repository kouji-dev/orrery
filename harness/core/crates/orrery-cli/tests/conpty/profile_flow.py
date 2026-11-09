"""`/profile` in bare `orrery`, in a real terminal (ConPTY), at 80 and 40
columns (decision 0060 §4): the profiles are listed, `default` first and
marked in use, with the flow's choices; Esc closes it and the TUI stays up.
`/profile use work` writes `[profiles] default` (decision 0061), and
`orrery profile list` then marks `work` in use.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped
    python harness/core/crates/orrery-cli/tests/conpty/profile_flow.py --bin <orrery.exe>

Fixture provider only. The binary is copied first; the TUI is stopped by its
own handle, never by image name. Exit code = number of failures.
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile

from bare_orrery import STREAMS, Tui


def scenario(out, exe, cols, fails):
    d = os.path.join(out, f"c{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    with open(os.path.join(home, ".orrery", "config.toml"), "w") as f:
        f.write('[profile.work]\nmodel = "fixture"\nenv = { GH = "$GH" }\n')
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    staged = os.path.join(os.path.dirname(BIN), "extensions")
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    os.makedirs(os.path.join(home, ".orrery"), exist_ok=True)
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{staged}']\n")
    for ext in sorted(os.listdir(staged)):
        subprocess.run([exe, "install", os.path.join(staged, ext), "--yes"], env=env, capture_output=True, check=False)
    args = [exe, "--workspace", ws, "--state-dir", os.path.join(d, "state"),
            "--provider", "fixture:" + os.path.join(STREAMS, "text-turn.jsonl")]
    tui = Tui(args, env, cols, 30)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {cols} cols  {label}")
        if not ok:
            fails.append(f"{cols}: {label}")
            if detail:
                print(detail)

    try:
        check("the TUI opens", tui.wait_for("Ask anything", 30), tui.text())
        tui.pump(1)
        tui.proc.write("/profile")
        tui.pump(0.5)
        tui.proc.write("\r")
        check("the profiles are listed, default in use", tui.wait_for("default (in use), work", 15), tui.text())
        check("the flow offers new / edit / use", tui.wait_for("new profile", 5) and "use a profile" in "".join(tui.screen.display), tui.text())
        tui.proc.write("\x1b")
        tui.pump(1.5)
        check("Esc closes it and the TUI stays", tui.wait_for("Ask anything", 10), tui.text())
        # Decision 0061: `/profile use` writes `[profiles] default`.
        tui.proc.write("/profile use work")
        tui.pump(0.5)
        tui.proc.write("\r")
        check("`/profile use work` says new sessions run it", tui.wait_for("New sessions run", 15), tui.text())
        with open(os.path.join(home, ".orrery", "config.toml"), encoding="utf-8") as f:
            saved = f.read()
        check("it wrote [profiles] default", "[profiles]" in saved and 'default = "work"' in saved, saved)
        listed = subprocess.run([exe, "--workspace", ws, "--json", "profile", "list"], env=env, capture_output=True, text=True)
        check("`orrery profile list` marks work in use", '"inUse":true' in listed.stdout.replace(" ", "") and
              any('"work"' in l and '"inUse":true' in l.replace(" ", "") for l in listed.stdout.splitlines()), listed.stdout + listed.stderr)
        with open(os.path.join(d, "screen.txt"), "w", encoding="utf-8") as f:
            f.write(tui.text())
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
    out = a.out or tempfile.mkdtemp(prefix="orrery-profile-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-profile.exe")
    shutil.copy2(a.bin, exe)
    fails = []
    for cols in (80, 40):
        scenario(out, exe, cols, fails)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
