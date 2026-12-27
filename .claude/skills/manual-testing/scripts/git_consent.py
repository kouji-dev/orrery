"""`git.commit` asks in the real TUI, through ConPTY (harness decision 0046 §3).

With no rule naming `git.commit`, the built-in floor asks. The consent bar
shows the exact command and the key that would allow it; `y` lets the commit
happen; a second session answering `n` leaves the repository as it was.

    pip install pywinpty pyte
    python .claude/skills/manual-testing/scripts/git_consent.py --bin <orrery.exe>

Fixture provider only. Each check prints PASS / FAIL; the exit code is the
number of failures. The binary is copied first; the TUI is stopped by its own
handle.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sub_agents import Tui  # noqa: E402

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
STREAMS = os.path.join(REPO, "harness", "clients", "conformance", "streams")
TAIL = "three crates: proto, provider and kernel."
RULES = '[permissions]\nallow = ["tool(*)", "read(./**)", "write(./**)", "spawn(*)"]\n'


def git(ws, *args):
    return subprocess.run(["git", *args], cwd=ws, capture_output=True, text=True, check=True).stdout.strip()


def scenario(out, exe, key, cols, fails):
    d = os.path.join(out, key)
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    shutil.copytree(os.path.join(out, "extensions"), os.path.join(home, ".orrery", "extensions"))  # ours live in the home's .orrery/extensions (decision 0069)
    with open(os.path.join(home, ".orrery", "config.toml"), "w") as f:
        f.write(RULES)
    git(ws, "init", "-q", "-b", "main")
    git(ws, "config", "user.email", "t@example.test")
    git(ws, "config", "user.name", "T")
    with open(os.path.join(ws, "base.txt"), "w") as f:
        f.write("base\n")
    git(ws, "add", ".")
    git(ws, "commit", "-q", "-m", "base")
    with open(os.path.join(ws, "feature.txt"), "w") as f:
        f.write("feature\n")
    call = "0192f3a0-0000-7000-8000-0000000000c1"
    lines = [
        {"t": "started", "id": "msg_git"},
        {"t": "tool-use-start", "call": call, "name": "git.commit"},
        {"t": "tool-use-delta", "call": call, "json_fragment": json.dumps({"message": "add feature", "paths": ["feature.txt"]})},
        {"t": "tool-use-end", "call": call},
        {"t": "done", "stop": "tool-use"},
    ]
    stream = os.path.join(d, "commit.jsonl")
    with open(stream, "w") as f:
        f.write("".join(json.dumps(l) + "\n" for l in lines))
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    args = [exe, "--workspace", ws, "--state-dir", os.path.join(d, "state"),
            "--provider", "fixture:" + stream,
            "--provider", "fixture:" + os.path.join(STREAMS, "text-turn.jsonl")]
    log = open(os.path.join(d, "screens.txt"), "w", encoding="utf-8")
    tui = Tui(args, env, cols, 32, log)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {key}  {label}")
        if not ok:
            fails.append(f"{key}: {label}")
            if detail:
                print(detail)

    try:
        tui.pump(5)
        tui.proc.write("commit it")
        tui.pump(0.5)
        tui.proc.write("\r")
        asked = tui.wait_for("git commit", 20)
        check("the consent bar shows the exact command", asked, tui.text()[-1200:])
        check("...and the key that allows it", "tool(git.commit)" in tui.text(), tui.text()[-1200:])
        tui.pump(1)  # the bar takes the keys half a second after it appears (decision 0199)
        tui.proc.write("y" if key == "allow" else "n")
        tui.wait_for(TAIL, 20)
        subject = git(ws, "log", "-1", "--format=%s")
        if key == "allow":
            check("y: the commit is made", subject == "add feature", subject)
        else:
            check("n: nothing is committed", subject == "base", subject)
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        log.close()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--cols", type=int, default=100)
    ap.add_argument("--out", default=None)
    a = ap.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-git-consent-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-gitconsent.exe")
    shutil.copy2(a.bin, exe)
    shutil.copytree(os.path.join(os.path.dirname(a.bin), "extensions"), os.path.join(out, "extensions"), dirs_exist_ok=True)  # staged once; each scenario copies them into its home
    fails = []
    for key in ("allow", "deny"):
        scenario(out, exe, key, a.cols, fails)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
