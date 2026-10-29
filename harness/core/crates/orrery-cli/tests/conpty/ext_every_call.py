"""Plan 40 W4.5, the TUI half of `tests/ext_every_call.rs`: in bare `orrery`
in a real terminal (ConPTY), at 80 and 40 columns, each example extension
asks the person to confirm, the confirm is drawn and answered with Enter
(Yes), and its toast and status segment show.

- Node, `harness/extensions/examples/node-every-call`: `every-call.ship`
  asks "Ship v1?", then sets status `shipping` and toasts `shipping v1`.
- Rust, `orrery-ext-sdk/examples/showcase.rs` (`ext_showcase`): `showcase.demo`
  asks "Summarise?", calls the model, sets status `summarised` and toasts
  `showcase: timer N set`.

    pip install pywinpty pyte
    cargo build -p orrery-cli --example ext_showcase
    cargo xtask dev-extensions --shipped --no-install
    python harness/core/crates/orrery-cli/tests/conpty/ext_every_call.py --bin <orrery.exe>

`--showcase` defaults to `examples/ext_showcase.exe` beside `--bin`. Needs
`node` for the Node half. Fixture provider only, every home its own. The
binary is copied first; the TUI is stopped by its own handle, never by image
name. Exit code = number of failures.
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile

from bare_orrery import Tui

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "..", "fixtures", "ext-every-call")
REPO = os.path.abspath(os.path.join(HERE, "..", "..", "..", "..", "..", ".."))
NODE_EXAMPLE = os.path.join(REPO, "harness", "extensions", "examples", "node-every-call")
SHOWCASE_MANIFEST = os.path.join(REPO, "harness", "core", "crates", "orrery-ext-sdk", "examples", "showcase.orrery.toml")

CASES = {
    "node": {
        "streams": ["node/04-ship.jsonl", "node/07-done.jsonl"],
        "asks": "Ship v1?",
        "status": "shipping",
        "toast": "shipping v1",
        "done": "EVERY-CALL-DONE",
    },
    "rust": {
        "streams": ["rust/01-demo.jsonl", "rust/02-summary.jsonl", "rust/04-done.jsonl"],
        "asks": "Summarise?",
        "status": "summarised",
        "toast": "set",  # `showcase: timer N set`
        "done": "SHOWCASE-DONE",
    },
}


def package(kind, d, showcase):
    if kind == "node":
        pkg = os.path.join(d, "node-every-call")
        shutil.copytree(NODE_EXAMPLE, pkg)
        return "./node-every-call"
    pkg = os.path.join(d, "showcase")
    os.makedirs(pkg)
    shutil.copy2(SHOWCASE_MANIFEST, os.path.join(pkg, "orrery.toml"))
    shutil.copy2(showcase, os.path.join(pkg, "showcase.exe"))
    return "./showcase"


def scenario(out, exe, staged, showcase, kind, cols, fails):
    case = CASES[kind]
    d = os.path.join(out, f"{kind}-c{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    env = dict(os.environ, ORRERY_SHIPPED_DIR=staged, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    for key in ("ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"):
        env.pop(key, None)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {kind} {cols} cols  {label}")
        if not ok:
            fails.append(f"{kind} {cols}: {label}")
            if detail:
                print(detail)

    pkg = package(kind, d, showcase)
    r = subprocess.run([exe, "install", pkg, "--to", "user", "--yes"], cwd=d, env=env, capture_output=True, text=True)
    check("the example installs", r.returncode == 0, r.stdout + r.stderr)
    # Declared (decision 0010), or its state, hooks and sections never load.
    with open(os.path.join(home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write("\n[extensions.%s]\n" % ("every-call" if kind == "node" else "showcase"))
    r = subprocess.run([exe, "--workspace", ws, "trust", "grant"], env=env, capture_output=True, text=True)
    check("the workspace is trusted", r.returncode == 0, r.stdout + r.stderr)

    args = [exe, "--workspace", ws, "--state-dir", os.path.join(d, "state")]
    for s in case["streams"]:
        args += ["--provider", "fixture:" + os.path.join(FIXTURES, s)]
    tui = Tui(args, env, cols, 30)
    try:
        check("the TUI opens", tui.wait_for("Ask anything", 30), tui.text())
        tui.pump(1)
        tui.proc.write("use every call")
        tui.pump(0.5)
        tui.proc.write("\r")
        check("the confirm is drawn", tui.wait_for(case["asks"], 30), tui.text())
        check("with its choices", tui.wait_for("Yes", 5) and tui.wait_for("No", 5), tui.text())
        tui.proc.write("\r")  # Yes is first
        check("the status segment shows", tui.wait_for(case["status"], 20), tui.text())
        check("the toast shows", tui.wait_for(case["toast"], 20), tui.text())
        check("the run finishes", tui.wait_for(case["done"], 30), tui.text())
        check("nothing was refused", "non-interactive" not in tui.text() and "not asked" not in tui.text(), tui.text())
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
    ap.add_argument("--showcase", default=None)
    ap.add_argument("--out", default=None)
    a = ap.parse_args()
    showcase = a.showcase or os.path.join(os.path.dirname(a.bin), "examples", "ext_showcase.exe")
    kinds = []
    if shutil.which("node") is None:
        print("skipped node: no `node` on PATH")
    else:
        kinds.append("node")
    if os.path.exists(showcase):
        kinds.append("rust")
    else:
        print(f"FAIL  rust: no showcase at {showcase} (cargo build -p orrery-cli --example ext_showcase)")
    staged = os.path.join(os.path.dirname(a.bin), "extensions")
    if not os.path.isdir(staged):
        print(f"no staged extensions at {staged}: run `cargo xtask dev-extensions --shipped --no-install`")
        sys.exit(1)
    out = a.out or tempfile.mkdtemp(prefix="orrery-ext-every-call-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-ext-every-call.exe")
    shutil.copy2(a.bin, exe)
    fails = [] if "rust" in kinds else ["rust: no showcase"]
    for kind in kinds:
        for cols in (80, 40):
            scenario(out, exe, staged, showcase, kind, cols, fails)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
