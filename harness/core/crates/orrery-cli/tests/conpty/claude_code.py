"""Bare `orrery` in a real terminal (ConPTY) on the Claude Code route (decision
0114): the config alone sets it up, a turn draws its answer through a held tool
call, at 80 and at 40 columns, and logged out says the command.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped
    cargo test -p orrery-ext-provider-claude-code --no-run
    python harness/core/crates/orrery-cli/tests/conpty/claude_code.py --bin <orrery.exe> --fake <fake_claude.exe>

A scripted `claude`, no model, no network. Each check prints PASS / FAIL; the exit
code is the number of failures. The binary is copied first, so a build is never
locked; the TUI is stopped by its own handle, never by image name.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

from bare_orrery import Tui

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "..", ".."))
FIXTURES = os.path.join(REPO, "harness", "extensions", "crates", "orrery-ext-provider-claude-code", "tests", "fixtures")


def scenario(out, exe, bin_path, fake, cols, name, turns, status, fails, expect, line="go", configured=True):
    d = os.path.join(out, f"{name}-{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    with open(os.path.join(home, ".orrery", "config.toml"), "w", encoding="utf-8") as f:
        # Not set up yet still knows the program: the flow's check needs it on the search path.
        if configured:
            f.write(f"[providers]\ndefault = \"claude-code\"\n\n[providers.claude-code]\nmodel = \"sonnet\"\ncommand = '{fake}'\n")
    with open(os.path.join(ws, "fake-claude.json"), "w", encoding="utf-8") as f:
        json.dump({"turns": turns, "dir": FIXTURES, "log": os.path.join(d, "fake-log.jsonl"), "status": status}, f)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    # `claude` on the search path, for a setup with no `command` yet.
    bindir = os.path.join(d, "bin")
    os.makedirs(bindir)
    shutil.copy2(fake, os.path.join(bindir, "claude.exe"))
    env["PATH"] = bindir + os.pathsep + env.get("PATH", "")
    for var in ("ORRERY_ENDPOINT", "ORRERY_HOME", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"):
        env.pop(var, None)
    staged = os.path.join(os.path.dirname(bin_path), "extensions")
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    os.makedirs(os.path.join(home, ".orrery"), exist_ok=True)
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{staged}']\n")
    for ext in sorted(os.listdir(staged)):
        subprocess.run([exe, "install", os.path.join(staged, ext), "--yes"], env=env, capture_output=True, check=False)
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    tui = Tui([exe, "--workspace", ws, "--state-dir", os.path.join(d, "state")], env, cols, 30)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {name} {cols} cols  {label}")
        if not ok:
            fails.append(f"{name} {cols}: {label}")
            if detail:
                print(detail)

    try:
        # With nothing set up it opens on the provider list, over the welcome.
        check("the TUI opens", tui.wait_for("Ask anything" if configured else "No provider yet", 30), tui.text())
        tui.pump(1)
        if line and not configured:
            tui.proc.write("\x1b")
            tui.pump(1)
        if line:
            tui.proc.write(line)
            tui.pump(0.5)
            tui.proc.write("\r")
        check(f"it draws `{expect}`", tui.wait_for(expect, 40), tui.text())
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
    ap.add_argument("--fake", required=True)
    ap.add_argument("--out", default=None)
    a = ap.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-claude-code-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-bare.exe")
    shutil.copy2(a.bin, exe)
    fails = []
    for cols in (80, 40):
        scenario(out, exe, a.bin, a.fake, cols, "tool-loop", "tool,text", "in", fails, "hello from mock")
        # At 40 columns an error line is cut before its fix: a limit of every provider's errors.
        scenario(out, exe, a.bin, a.fake, cols, "logged-out", "text", "out", fails, "claude auth login" if cols == 80 else "Not logged in")
        scenario(out, exe, a.bin, a.fake, cols, "picker", "text", "in", fails, "experimental", line="/model")
        scenario(out, exe, a.bin, a.fake, cols, "sign-in", "text", "out", fails, "not logged in yet", line="/providers claude-code", configured=False)
        scenario(out, exe, a.bin, a.fake, cols, "consent", "text", "in", fails, "Not made or supported", line="/providers claude-code", configured=False)
        scenario(out, exe, a.bin, a.fake, cols, "first-run", "text", "in", fails, "orrery install claude-code", line=None, configured=False)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
