"""An extension installed from a second shell reaches a running bare `orrery`
(decision 0060 §5), in a real terminal (ConPTY), at 80 and 40 columns: the
next message calls its tool, `/hi` runs it as a command, and after
`orrery remove` from that shell `/hi` is no command any more. No restart.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped
    python harness/core/crates/orrery-cli/tests/conpty/install_reload.py --bin <orrery.exe>

Needs `node`. Fixture provider only. The binary is copied first; the TUI is
stopped by its own handle, never by image name. Exit code = number of failures.
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile

from bare_orrery import STREAMS, Tui

CALL = "0192f3a0-0000-7000-8000-0000000000e1"


def scenario(out, exe, cols, fails):
    d = os.path.join(out, f"c{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws, pkg = os.path.join(d, "home"), os.path.join(d, "ws"), os.path.join(d, "greet")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws, pkg):
        os.makedirs(p)
    with open(os.path.join(pkg, "orrery.toml"), "w") as f:
        f.write('api = "orrery-ext/1"\nruntime = "node"\n\n[extension]\nid = "greet"\nversion = "0.1.0"\n\n'
                '[provides]\ntools = ["hi"]\n')
    with open(os.path.join(pkg, "index.mjs"), "w") as f:
        f.write('import { defineExtension } from "@getorrery/ext";\n'
                'export default defineExtension({ tools: { hi: { description: "Say hi.", command: "hi", '
                'input: { type: "object", properties: {} }, '
                'async run(_i, ctx) { return ctx.ui.text("hi from greet"); } } } });\n')
    call = os.path.join(d, "call.jsonl")
    with open(call, "w") as f:
        f.write('{"t":"started","id":"m1"}\n'
                f'{{"t":"tool-use-start","call":"{CALL}","name":"greet.hi"}}\n'
                f'{{"t":"tool-use-delta","call":"{CALL}","json_fragment":"{{}}"}}\n'
                f'{{"t":"tool-use-end","call":"{CALL}"}}\n'
                '{"t":"done","stop":"tool-use"}\n')
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    staged = os.path.join(os.path.dirname(BIN), "extensions")
    # Orrery's own install only from a folder in `[registry] extensionSources` (decision 0106).
    os.makedirs(os.path.join(home, ".orrery"), exist_ok=True)
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write(f"\n[registry]\nextensionSources = ['{staged}']\n")
    for ext in sorted(os.listdir(staged)):
        subprocess.run([exe, "install", os.path.join(staged, ext), "--yes"], env=env, capture_output=True, check=False)
    args = [exe, "--workspace", ws, "--state-dir", os.path.join(d, "state"),
            "--provider", "fixture:" + call,
            "--provider", "fixture:" + os.path.join(STREAMS, "text-turn.jsonl")]
    tui = Tui(args, env, cols, 30)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {cols} cols  {label}")
        if not ok:
            fails.append(f"{cols}: {label}")
            if detail:
                print(detail)

    def second_shell(*verb):
        r = subprocess.run([exe, *verb], cwd=d, env=env, capture_output=True, text=True)
        check(f"`orrery {' '.join(verb)}` from a second shell", r.returncode == 0, r.stdout + r.stderr)

    def send(line):
        tui.proc.write(line)
        tui.pump(0.5)
        tui.proc.write("\r")

    try:
        check("the TUI opens", tui.wait_for("Ask anything", 30), tui.text())
        tui.pump(1)
        second_shell("install", "./greet", "--to", "user", "--yes")
        send("greet me")
        # The tool row is collapsed: its name, and no refusal under it.
        check("the next message calls the new tool", tui.wait_for("greet.hi", 20) and tui.wait_for("1 tool", 20), tui.text())
        check("and it was found", "no tool called" not in tui.text() and "no-such-tool" not in tui.text(), tui.text())
        flat = lambda: "".join(l.strip() for l in tui.screen.display).replace(" ", "")
        before = flat().count("hifromgreet")
        send("/hi")
        tui.pump(4)
        check("`/hi` runs it as a command", flat().count("hifromgreet") > before, tui.text())
        tui.pump(1)
        second_shell("remove", "greet")
        tui.pump(3)
        send("/hi")
        check("after remove, `/hi` is no command", tui.wait_for("is not a command", 15), tui.text())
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
    if shutil.which("node") is None:
        print("skipped: no `node` on PATH")
        sys.exit(0)
    out = a.out or tempfile.mkdtemp(prefix="orrery-install-reload-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-install-reload.exe")
    shutil.copy2(a.bin, exe)
    fails = []
    for cols in (80, 40):
        scenario(out, exe, cols, fails)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
