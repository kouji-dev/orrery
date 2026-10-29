"""The consent flow in the real TUI, through ConPTY (plan 37).

A rule `ask = ["write(./docs/**)"]` stops a `builtin.write` into `docs/` until
the person answers. Each scenario is its own session (the remembered answers
are per rule, per session):

  once      y  -> the file is written
  always    a  -> written, and the next write asks nothing
  deny      n  -> not written, the run carries on
  never     d  -> not written, and the next write is refused without asking
  queued    two writes in one turn: one bar at a time, y then n
  expiry    no key: at the deadline the bar goes and says `denied - no answer
            in 60 s` (slow: 60 s; `--expiry` to include it)

Fixture provider only - no key, no paid call.

    pip install pywinpty pyte
    python .claude/skills/manual-testing/scripts/consent.py --bin <orrery.exe>
    python .claude/skills/manual-testing/scripts/consent.py --ui ink --cols 40 --mono

Options: `--ui rat|ink|both`, `--cols N`, `--mono`, `--expiry`, `--out <dir>`.
The binary is copied into `--out` first; the process is only ever stopped by
its own handle. Each check prints PASS / FAIL, the exit code is the number of
failures. Ink needs its bundle (`pnpm -C harness/clients/ink run build`).
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sub_agents import INK, Tui, default_bin  # noqa: E402

WROTE = "Wrote it."
RULES = (
    '\n[permissions]\nallow = ["tool(*)", "read(./**)", "write(./**)"]\n'
    'ask = ["write(./docs/**)"]\n'
)


def write_pass(paths, n):
    """One model pass that writes each of `paths`, in one turn."""
    lines = [{"t": "started", "id": f"msg_w{n}"}]
    for i, path in enumerate(paths):
        call = f"0192f3a0-0000-7000-8000-0000000037{n}{i}"
        lines += [
            {"t": "tool-use-start", "call": call, "name": "builtin.write"},
            {"t": "tool-use-delta", "call": call, "json_fragment": json.dumps({"path": path, "content": "hello"})},
            {"t": "tool-use-end", "call": call},
        ]
    lines.append({"t": "done", "stop": "tool-use"})
    return lines


def text_pass():
    return [
        {"t": "started", "id": "msg_t"},
        {"t": "text-delta", "text": WROTE},
        {"t": "done", "stop": "end-turn"},
    ]


def setup(d, binary, passes):
    """A sandbox home and workspace, the fixture passes, both clients installed.

    Plan 36 made clients packages: ratatui is installed by name, Ink from a
    staged copy of its bundle and manifest (a plain install copies, and needs no
    symlink privilege).
    """
    exe = os.path.join(d, "orrery-consent.exe")
    shutil.copy2(binary, exe)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    os.makedirs(os.path.join(home, ".orrery"))
    os.makedirs(os.path.join(home, "ProgramData"))
    os.makedirs(os.path.join(ws, "docs"))
    shutil.copytree(os.path.join(os.path.dirname(binary), "extensions"), os.path.join(home, ".orrery", "extensions"))  # ours live in the home's .orrery/extensions (decision 0069)
    with open(os.path.join(home, ".orrery", "config.toml"), "w") as f:
        f.write(RULES)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"))
    pkg = os.path.join(d, "ink-pkg")
    os.makedirs(os.path.join(pkg, "dist"))
    shutil.copy2(os.path.join(INK, "orrery.toml"), pkg)
    shutil.copy2(os.path.join(INK, "dist", "index.js"), os.path.join(pkg, "dist"))
    for source in ([pkg],):
        done = subprocess.run([exe, "install", *source], env=env, capture_output=True, text=True, check=False)
        if done.returncode != 0:
            print("install", source[0], "->", (done.stderr or done.stdout).strip()[:300])
    args = [exe, "--workspace", ws, "--state-dir", os.path.join(ws, ".orrery")]
    for name, lines in passes.items():
        path = os.path.join(ws, name + ".jsonl")
        with open(path, "w", encoding="utf-8") as f:
            f.write("".join(json.dumps(l) + chr(10) for l in lines))
        args += ["--provider", "fixture:" + path]
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    return args, env


def session(out, name, binary, turns):
    """`turns`: a list of write-path lists; each is a turn (a write pass, then text)."""
    d = os.path.join(out, name)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    passes = {}
    for n, paths in enumerate(turns):
        passes[f"w{n}"] = write_pass(paths, n)
        passes[f"t{n}"] = text_pass()
    args, env = setup(d, binary, passes)
    return args, env, args[args.index("--workspace") + 1]


def exists(ws, name):
    return os.path.exists(os.path.join(ws, "docs", name))


def scenario(ui, cols, mono, out, binary, key, turns, steps, timeout=15):
    rows = 32
    args, env, ws = session(out, key, binary, turns)
    env = dict(env, COLUMNS=str(cols))
    if mono:
        env["ORRERY_THEME"] = "mono"
    argv = args + (["--ui", "ink"] if ui == "ink" else [])
    name = f"{ui}-{cols}{'-mono' if mono else ''}-{key}"
    log = open(os.path.join(out, name + "-screens.txt"), "w", encoding="utf-8")
    tui = Tui(argv, env, cols, rows, log)
    fails = []

    def check(label, ok):
        print(f"{'PASS' if ok else 'FAIL'}  {name}  {label}")
        if not ok:
            fails.append(label)
        return ok

    try:
        # Wait for the prompt, not a fixed time: a freshly copied binary and its
        # extensions are scanned by the antivirus on their first start.
        tui.wait_for("Ask anything", 60)
        tui.dump("opened")
        steps(tui, check, ws, timeout)
    finally:
        tui.dump("end")
        tui.close()
        log.close()
    return fails


def press(tui, ch, settle=0.6):
    tui.proc.write(ch)
    tui.pump(settle)


def asked(tui, timeout):
    return tui.wait_for("Allow", timeout)


def ask_once(tui, check, ws, timeout):
    tui.type("write it")
    check("the bar comes up", asked(tui, timeout))
    tui.dump("asking")
    text = tui.text()
    check("it names the rule", "write(./docs/**)" in text)
    check("it counts down", " s left" in text or "s left" in text)
    check("the file waits", not exists(ws, "a.md"))
    check("nothing is written while it waits", not exists(ws, "a.md"))
    press(tui, "y", 1.5)
    check("y writes the file", tui.wait_until(lambda: exists(ws, "a.md"), 10))
    check("the run finishes", tui.wait_for(WROTE, 15))
    tui.dump("after y")
    check("the bar is gone", "Allow" not in tui.text().split(WROTE)[-1])


def ask_always(tui, check, ws, timeout):
    tui.type("write one")
    check("the first write asks", asked(tui, timeout))
    press(tui, "a", 1.5)
    check("a writes it", tui.wait_until(lambda: exists(ws, "a.md"), 10))
    check("the run finishes", tui.wait_for(WROTE, 15))
    tui.type("write two")
    ok = tui.wait_until(lambda: exists(ws, "b.md"), 15)
    tui.dump("second write")
    check("the second write asks nothing", ok and "Allow" not in tui.text())


def ask_deny(tui, check, ws, timeout):
    tui.type("write it")
    check("the bar comes up", asked(tui, timeout))
    press(tui, "n", 1.5)
    check("n: the run carries on", tui.wait_for(WROTE, 15))
    tui.dump("after n")
    check("n: nothing written", not exists(ws, "a.md"))


def ask_never(tui, check, ws, timeout):
    tui.type("write one")
    check("the first write asks", asked(tui, timeout))
    press(tui, "d", 1.5)
    check("d: the run carries on", tui.wait_for(WROTE, 15))
    check("d: nothing written", not exists(ws, "a.md"))
    tui.type("write two")
    tui.wait_for(WROTE + "\n", 15)
    tui.pump(2)
    tui.dump("second write after d")
    check("the second write is refused without asking", "Allow" not in tui.text() and not exists(ws, "b.md"))


def ask_queued(tui, check, ws, timeout):
    tui.type("write both")
    check("the first bar comes up", asked(tui, timeout))
    tui.dump("two asked")
    check("one bar at a time", tui.text().count("Allow") == 1)
    # One agent's tool calls run in turn, so the second ask follows the first;
    # `+N queued` shows only with several agents asking at once (plan 37).
    press(tui, "y", 1.5)
    check("the second bar follows", asked(tui, 10))
    press(tui, "n", 1.5)
    check("the run finishes", tui.wait_for(WROTE, 15))
    tui.dump("after y then n")
    check("one written, one not", exists(ws, "a.md") != exists(ws, "b.md"))


def ask_expiry(tui, check, ws, timeout):
    tui.type("write it")
    check("the bar comes up", asked(tui, timeout))
    check("it says how long", "60 s left" in tui.text() or "59 s left" in tui.text() or " s left" in tui.text())
    seen = tui.wait_for("no answer in 60 s", 80)
    tui.dump("after the deadline")
    check("expiry says denied, and how long", seen)
    check("nothing written", not exists(ws, "a.md"))
    check("the run carries on", tui.wait_for(WROTE, 15))


SCENARIOS = {
    "once": ([["docs/a.md"]], ask_once),
    "always": ([["docs/a.md"], ["docs/b.md"]], ask_always),
    "deny": ([["docs/a.md"]], ask_deny),
    "never": ([["docs/a.md"], ["docs/b.md"]], ask_never),
    "queued": ([["docs/a.md", "docs/b.md"]], ask_queued),
    "expiry": ([["docs/a.md"]], ask_expiry),
}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--bin", default=default_bin())
    p.add_argument("--ui", choices=["rat", "ink", "both"], default="both")
    p.add_argument("--cols", type=int, default=100)
    p.add_argument("--mono", action="store_true")
    p.add_argument("--expiry", action="store_true", help="include the 60 s expiry scenario")
    p.add_argument("--only", default=None, help="one scenario by name")
    p.add_argument("--out", default=None)
    a = p.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-consent-")
    os.makedirs(out, exist_ok=True)
    print(f"screens in {out}")
    fails = 0
    for ui in ["rat", "ink"] if a.ui == "both" else [a.ui]:
        for key, (turns, steps) in SCENARIOS.items():
            if a.only and key != a.only:
                continue
            if key == "expiry" and not (a.expiry or a.only == "expiry"):
                continue
            fails += len(scenario(ui, a.cols, a.mono, out, a.bin, key, turns, steps))
    sys.exit(fails)


if __name__ == "__main__":
    main()
