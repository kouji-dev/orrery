"""Bare `orrery` in a real terminal (ConPTY) on an ACP agent (decision 0126,
plan 51): the scripted fixture agent installed from a local registry with
`orrery install acp:fixture-agent`, then a turn draws its answer and its own
steps marked `external`, and its permission request is the host's question,
at 80 and at 40 columns.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped
    cargo build -p orrery-ext-acp --example fixture_agent
    python harness/core/crates/orrery-cli/tests/conpty/acp_agent.py --bin <orrery.exe> --agent <fixture_agent.exe>

No model, no network. Each check prints PASS / FAIL; the exit code is the number
of failures. The binary is copied first, so a build is never locked; the TUI is
stopped by its own handle, never by image name.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

from bare_orrery import Tui


def scenario(out, exe, bin_path, agent, cols, name, line, expect, fails, answer=None, after=None):
    d = os.path.join(out, f"{name}-{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    with open(os.path.join(ws, "README.md"), "w", encoding="utf-8") as f:
        f.write("# Fixture\n")
    with open(os.path.join(home, ".orrery", "config.toml"), "w", encoding="utf-8") as f:
        f.write("[providers]\ndefault = \"fixture-agent\"\n\n[providers.fixture-agent]\nmodel = \"default\"\n")
    registry = os.path.join(d, "registry.json")
    with open(registry, "w", encoding="utf-8") as f:
        json.dump({"version": "1.0.0", "agents": [{
            "id": "fixture-agent", "name": "Fixture agent", "version": "0.1.0",
            "description": "A scripted ACP agent for tests and demos, with no model.",
            "distribution": {"local": {"cmd": agent, "args": []}},
        }]}, f)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    for var in ("ORRERY_ENDPOINT", "ORRERY_HOME", "ORRERY_SHIPPED_DIR"):
        env.pop(var, None)
    staged = os.path.join(os.path.dirname(bin_path), "extensions")
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    os.makedirs(os.path.join(home, ".orrery"), exist_ok=True)
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{staged}']\n")
    for ext in sorted(os.listdir(staged)):
        subprocess.run([exe, "install", os.path.join(staged, ext), "--yes"], env=env, capture_output=True, check=False)
    installed = subprocess.run([exe, "install", "acp:fixture-agent", "--index", registry, "--yes"], env=env, capture_output=True, text=True, check=False)
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {name} {cols} cols  {label}")
        if not ok:
            fails.append(f"{name} {cols}: {label}")
            if detail:
                print(detail)

    check("install acp:fixture-agent", installed.returncode == 0, installed.stdout + installed.stderr)
    tui = Tui([exe, "--workspace", ws, "--state-dir", os.path.join(d, "state")], env, cols, 30)
    try:
        check("the TUI opens", tui.wait_for("Ask anything", 30), tui.text())
        tui.pump(1)
        tui.proc.write(line)
        tui.pump(0.5)
        tui.proc.write("\r")
        check(f"it draws `{expect}`", tui.wait_for(expect, 60), tui.text())
        if answer is not None:
            tui.proc.write(answer)
            tui.pump(0.5)
            check(f"then `{after}`", tui.wait_for(after, 30), tui.text())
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
    ap.add_argument("--agent", required=True)
    ap.add_argument("--out", default=None)
    a = ap.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-acp-agent-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-bare.exe")
    shutil.copy2(a.bin, exe)
    fails = []
    # `orrery acp` at a terminal refuses, naming what starts it.
    d = os.path.join(out, "acp-at-a-terminal")
    os.makedirs(d, exist_ok=True)
    env = dict(os.environ, HOME=d, USERPROFILE=d, ProgramData=d, COLUMNS="80")
    tui = Tui([exe, "acp"], env, 80, 30)
    try:
        ok = tui.wait_for("started by an editor", 20)
        print(f"{'PASS' if ok else 'FAIL'}  orrery acp at a terminal refuses")
        if not ok:
            fails.append("orrery acp at a terminal")
            print(tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
    for cols in (80, 40):
        scenario(out, exe, a.bin, a.agent, cols, "answer", "hello there", "fixture agent heard", fails)
        scenario(out, exe, a.bin, a.agent, cols, "own-steps", "use a tool", "external", fails)
        # Its permission request is the host's question; Enter takes the first choice.
        scenario(out, exe, a.bin, a.agent, cols, "permission", "ask permission", "Allow once", fails,
                 answer="\r", after="permission: yes")
        # `/model` lists the agent's own models under its id.
        scenario(out, exe, a.bin, a.agent, cols, "models", "/model", "fixture-large", fails)
        # Its own command, known after its first turn, runs as typed.
        scenario(out, exe, a.bin, a.agent, cols, "commands", "hello there", "fixture agent heard", fails,
                 answer="/review the diff\r", after="review ran on the diff")
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
