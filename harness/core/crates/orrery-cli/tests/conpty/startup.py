"""Bare `orrery` opens before its extensions are up (decision 0071), in a real
terminal (ConPTY), at 80 and 40 columns.

An extension that takes 4 s to answer its load (and whose offers are not
cached, so it must start) holds the session. Meanwhile the banner is drawn,
the input says `starting extensions…`, a message typed then waits and is sent
once the session exists, and ^D while starting quits at once.

    pip install pywinpty pyte
    python harness/core/crates/orrery-cli/tests/conpty/startup.py --bin <orrery.exe> [--ui rat|ink|both]

Needs `node`, the shipped set staged beside the binary
(`cargo xtask dev-extensions --shipped --no-install`), and for Ink its bundle
(`pnpm -C harness/clients/ink run build`). Fixture provider only.
The binary is copied first; the TUI is stopped by its own handle, never by
image name. Exit code = number of failures.
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time

from bare_orrery import STREAMS, TAIL, Tui

SLOW_MS = 4000
INK = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "..", "clients", "ink"))


class Term(Tui):
    """Answers ConPTY's device-attributes query as a terminal does: left
    unanswered, ConPTY holds all output for ~3 s, which is the very delay
    under test."""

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
                if "[c" in data:
                    self.proc.write("[?61;1c")
                self.chunks.put(data)


def scenario(out, exe, staged, ui, cols, fails):
    d = os.path.join(out, f"{ui}{cols}")
    shutil.rmtree(d, ignore_errors=True)
    home, ws, pkg = os.path.join(d, "home"), os.path.join(d, "ws"), os.path.join(d, "slow")
    for p in (os.path.join(home, "ProgramData"), ws, pkg):
        os.makedirs(p)
    shutil.copytree(staged, os.path.join(home, ".orrery", "extensions"))
    with open(os.path.join(pkg, "orrery.toml"), "w") as f:
        f.write('api = "orrery-ext/1"\nruntime = "node"\n\n[extension]\nid = "slow"\nversion = "0.1.0"\n\n'
                '[provides]\ntools = ["nap"]\n')
    with open(os.path.join(pkg, "index.mjs"), "w") as f:
        f.write('import { defineExtension } from "@getorrery/ext";\n'
                f'await new Promise((r) => setTimeout(r, {SLOW_MS}));\n'
                'export default defineExtension({ tools: { nap: { description: "Nap.", '
                'input: { type: "object", properties: {} }, '
                'async run() { return "rested"; } } } });\n')
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COLUMNS=str(cols))
    env.pop("ORRERY_ENDPOINT", None)
    subprocess.run([exe, "install", "./slow", "--to", "user", "--yes"], cwd=d, env=env, capture_output=True, check=False)
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    args = [exe, "--workspace", ws, "--state-dir", os.path.join(d, "state"),
            "--provider", "fixture:" + os.path.join(STREAMS, "text-turn.jsonl")]
    if ui == "ink":
        ink = os.path.join(d, "ink-pkg")
        os.makedirs(os.path.join(ink, "dist"))
        shutil.copy2(os.path.join(INK, "orrery.toml"), ink)
        shutil.copy2(os.path.join(INK, "dist", "index.js"), os.path.join(ink, "dist"))
        subprocess.run([exe, "install", ink], env=env, capture_output=True, check=False)
        args += ["--ui", "ink"]

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {ui} {cols} cols  {label}")
        if not ok:
            fails.append(f"{ui} {cols}: {label}")
            if detail:
                print(detail)

    config = os.path.join(home, ".orrery", "config.toml")
    kept = open(config).read() if os.path.exists(config) else ""

    def miss_the_cache(why):
        # Its configuration is part of what its cached offers are keyed by:
        # a new value means it has to start to say what it offers.
        with open(config, "w") as f:
            f.write(f'{kept}\n[extensions.slow]\nwhy = "{why}"\n')

    # 0 · Every executable started once, so an antivirus's first look at the
    # copies is not what is measured.
    tui = Term(args, env, cols, 30)
    try:
        check("a first start opens", tui.wait_for("Ask anything", 60), tui.text())
        tui.wait_for("enter send", 60)
    finally:
        tui.proc.terminate(force=True)

    # 1 · Opens at once, takes a message, sends it once the session exists.
    miss_the_cache("first")
    tui = Term(args, env, cols, 30)
    t0 = time.time()
    try:
        shown = tui.wait_for("starting extensions", SLOW_MS / 1000 - 0.5)
        check("the screen is drawn while extensions start", shown and "orrery" in tui.text(), tui.text())
        tui.proc.write("what is in here?")
        tui.pump(0.3)
        tui.proc.write("\r")
        check("a message sent then waits for them", tui.wait_for("1 waiting", 3), tui.text())
        check("and is answered once the session exists", tui.wait_for(TAIL, 40), tui.text())
        check("after the slow extension answered", time.time() - t0 >= SLOW_MS / 1000)
        check("the starting hint is gone", "starting extensions" not in tui.text(), tui.text())
        with open(os.path.join(d, "screen.txt"), "w", encoding="utf-8") as f:
            f.write(tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass

    # 2 · ^D while starting quits at once.
    miss_the_cache("second")
    tui = Term(args, env, cols, 30)
    try:
        check("starting again", tui.wait_for("starting extensions", SLOW_MS / 1000 - 0.5), tui.text())
        tui.proc.write("\x04")
        t1 = time.time()
        while tui.proc.isalive() and time.time() - t1 < 5:
            tui.pump(0.1)
        check("^D while starting quits at once", not tui.proc.isalive() and time.time() - t1 < 2,
              f"{time.time() - t1:.2f}s")
        check("with exit code 0", tui.proc.exitstatus == 0, str(tui.proc.exitstatus))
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
    ap.add_argument("--ui", choices=["rat", "ink", "both"], default="both")
    a = ap.parse_args()
    if shutil.which("node") is None:
        print("skipped: no `node` on PATH")
        sys.exit(0)
    staged = os.path.join(os.path.dirname(a.bin), "extensions")
    if not os.path.isdir(staged):
        print(f"no staged extensions at {staged}: run `cargo xtask dev-extensions --shipped --no-install`")
        sys.exit(1)
    out = a.out or tempfile.mkdtemp(prefix="orrery-startup-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-startup.exe")
    shutil.copy2(a.bin, exe)
    fails = []
    for ui in ["rat", "ink"] if a.ui == "both" else [a.ui]:
        if ui == "ink" and not os.path.exists(os.path.join(INK, "dist", "index.js")):
            print("no Ink bundle: run `pnpm -C harness/clients/ink run build`")
            sys.exit(1)
        for cols in (80, 40):
            scenario(out, exe, staged, ui, cols, fails)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
