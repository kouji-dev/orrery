"""The ADE end to end (plan 53, E2): the real `orrery` and `orrery-app` binaries, a sandboxed home, no model.

Non-interactive: `orrery node --stdio` carries a connection to the node; a terminal opens, streams a command's
output and exits; a linked extension's `view.exec` of a declared program runs, and an undeclared one is refused
with its fix.

Interactive: `orrery --ade` in a real terminal (ConPTY) at 120 and 80 columns: the first run asks which agent and
which folder, a launcher extension's agent starts in a tab and its output shows, and the linked Changes view
beside it lists the workspace's changed file. At 120: layout mode moves Changes left and writes `[layout]`; the
Machines screen lists this computer, and adding a machine SSH cannot reach shows the error and the check to make
(no real SSH host needed; without `ssh` installed the same check is shown).

    pip install pywinpty pyte
    cargo build -p orrery-cli -p orrery-app
    python harness/core/crates/orrery-cli/tests/conpty/ade.py --bin <target>/debug/orrery.exe

Each check prints PASS / FAIL; the exit code is the number of failures. The binaries are copied first, so a build
is never locked; every process is stopped by its own handle or by `orrery node down` in the sandbox, never by
image name.
"""
import argparse
import base64
import json
import os
import queue
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

from bare_orrery import Tui

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "..", ".."))
CHANGES = os.path.join(REPO, "harness", "extensions", "examples", "changes")
CHANGES_RS = os.path.join(REPO, "harness", "extensions", "examples", "changes-rs")
MARK = "e2e-hello-from-the-agent"

LAUNCHER = f"""api = "orrery-ext/2"
runtime = "none"

[extension]
id = "echo-agent"
version = "0.1.0"

[listing]
title = "Echo agent"
description = "A test agent that prints one line and waits, for the ADE's end-to-end check."

[[provides.launchers]]
id = "echo"
title = "Echo agent"
command = "cmd"
args = ["/q", "/k", "echo {MARK}"]
detect = ["cmd", "/c", "ver"]
install = "https://getorrery.dev/docs/extend/launchers/"
resume = ["&", "echo", "resumed-{{session}}"]
glyph = "◆"
color = "#ff8800"

[requires]
spawn = ["cmd"]
"""


def tidy(out, fails):
    """A run leaves hundreds of megabytes (the copied binaries, a built view): gone when it passed, kept to look
    at when it did not. Links inside are removed as links, never followed; git's read-only objects are made
    writable first."""
    if fails:
        print(f"kept to look at: {out}")
        return

    def writable(remove, path, _error):
        try:
            os.chmod(path, 0o700)
            remove(path)
        except OSError:
            pass  # held by another process: a few kilobytes stay

    shutil.rmtree(out, onexc=writable)


def sandbox(root):
    home, ws = os.path.join(root, "home"), os.path.join(root, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    # APPDATA too: the old ADE's database is looked for there (decision 0159), and a test never reads a person's.
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"),
               APPDATA=os.path.join(home, "AppData", "Roaming"))
    os.makedirs(env["APPDATA"])
    # The person's Rust toolchain and crate cache, not the sandbox's: with a home of its own, rustup installed a
    # whole toolchain there on every run that builds a Rust view (1 to 2 GB each, never deleted).
    real = os.path.expanduser("~")
    env.setdefault("RUSTUP_HOME", os.path.join(real, ".rustup"))
    env.setdefault("CARGO_HOME", os.path.join(real, ".cargo"))
    for var in ("ORRERY_ENDPOINT", "ORRERY_HOME", "ORRERY_SHIPPED_DIR", "ORRERY_NODE", "ORRERY_WORKSPACE", "NO_COLOR"):
        env.pop(var, None)
    git = lambda *a: subprocess.run(["git", *a], cwd=ws, env=env, capture_output=True, check=True)
    git("init", "-q")
    git("-c", "user.email=e2e@example.invalid", "-c", "user.name=e2e", "commit", "-q", "--allow-empty", "-m", "start")
    with open(os.path.join(ws, "changed-by-agent.txt"), "w", encoding="utf-8") as f:
        f.write("new\n")
    launcher = os.path.join(root, "echo-agent")
    os.makedirs(launcher)
    with open(os.path.join(launcher, "orrery.toml"), "w", encoding="utf-8") as f:
        f.write(LAUNCHER)
    return home, ws, env, launcher


class Stdio:
    """One `orrery node --stdio` connection: JSON lines in and out."""

    def __init__(self, exe, env):
        self.proc = subprocess.Popen([exe, "node", "--stdio"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=subprocess.PIPE)
        self.lines = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()
        self.send({"format": "json", "protocol": "1.0", "client": "ade-e2e"})
        self.ack = self.next(lambda m: "protocol" in m or "refused" in m, 15)

    def _read(self):
        for line in self.proc.stdout:
            try:
                self.lines.put(json.loads(line))
            except ValueError:
                pass

    def send(self, msg):
        self.proc.stdin.write((json.dumps(msg) + "\n").encode())
        self.proc.stdin.flush()

    def next(self, match, seconds):
        end = time.time() + seconds
        while time.time() < end:
            try:
                m = self.lines.get(timeout=0.2)
            except queue.Empty:
                continue
            if match(m):
                return m
        return None

    def ask(self, msg, seconds=20):
        self.send(msg)
        return self.next(lambda m: m.get("t") == "reply" and m.get("reqId") == msg["id"], seconds)

    def close(self):
        try:
            self.proc.stdin.close()
            self.proc.wait(timeout=10)
        except Exception:
            self.proc.kill()


def non_interactive(exe, root, check):
    home, ws, env, _ = sandbox(root)
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    linked = run("ext", "dev", CHANGES, "--yes")
    check("ext dev links the Changes example", linked.returncode == 0, linked.stderr[-400:])
    up = run("node", "up")
    check("a node starts in the sandbox", up.returncode == 0, up.stderr[-400:])
    try:
        c = Stdio(exe, env)
        check("node --stdio answers the hello", c.ack is not None and "refused" not in (c.ack or {}), str(c.ack))
        if c.ack is None:
            print("      stderr: " + c.proc.stderr.read().decode(errors="replace")[-600:] if c.proc.poll() is not None else "")
            return
        opened = c.ask({"t": "terminal.open", "id": "o1", "command": "cmd", "args": ["/c", f"echo {MARK}"],
                        "cwd": ws, "cols": 80, "rows": 24, "name": "echo"})
        tid = ((opened or {}).get("value") or {}).get("terminal")
        check("terminal.open answers an id", bool(tid), str(opened))
        c.send({"t": "terminal.attach", "id": "a1", "terminal": tid})
        seen, end, exited = b"", time.time() + 20, None
        while time.time() < end and exited is None:
            m = c.next(lambda m: m.get("terminal") == tid and m.get("t") in ("terminal.output", "terminal.exit"), 1)
            if m and m["t"] == "terminal.output":
                seen += base64.b64decode(m["data"])
            elif m:
                exited = m
        check("the terminal streams the command's output", MARK.encode() in seen, seen[-200:])
        check("the terminal reports its exit", exited is not None and exited.get("code") == 0, str(exited))
        listed = c.ask({"t": "terminal.list", "id": "l1"})
        check("terminal.list names it", tid in json.dumps(listed or {}), str(listed)[:300])
        ran = c.ask({"t": "view.exec", "id": "x1", "ext": "changes", "surface": "panel", "cmd": "git",
                     "args": ["status", "--porcelain=v1"], "cwd": ws})
        out = ((ran or {}).get("value") or {}).get("stdout", "")
        check("view.exec runs a declared program", ran is not None and ran.get("ok") and "changed-by-agent.txt" in out,
              str(ran)[:400])
        refused = c.ask({"t": "view.exec", "id": "x2", "ext": "changes", "surface": "panel", "cmd": "gh",
                         "args": ["--version"], "cwd": ws})
        r = (refused or {}).get("refused") or {}
        check("view.exec of an undeclared program is refused with its fix",
              refused is not None and not refused.get("ok") and r.get("why") and r.get("fix"), str(refused)[:400])
        c.close()
    finally:
        run("node", "down")


# ctrl+space as a win32-input-mode key down and up (VK_SPACE, LEFT_CTRL): ConPTY turns a bare NUL into
# another key, so the leader is sent the way Windows Terminal sends it.
LEADER = "\x1b[32;57;32;1;8;1_\x1b[32;57;32;0;8;1_"
# A lone ESC waits in ConPTY for the rest of a sequence: Esc is sent as a key too.
ESC = "\x1b[27;1;27;1;0;1_\x1b[27;1;27;0;0;1_"


def choose(tui, title, seconds=60, home=None):
    """New agent: move the pick onto `title` and start it. Orrery's shipped launchers (Claude Code, pi...) are
    listed too, so the test's own one is not always first."""
    if not tui.wait_for(title, min(seconds, 20)):
        # Seen once in the Rust view's scenario: the linked launcher absent from the first list, neither found
        # nor "not installed", so the scan never saw its folder (plan 53, Open). A person presses Look again;
        # so does the test, and prints what the scan had to read.
        print(f"      note: {title} was not in New agent's first list; pressed r (Look again)")
        folder = os.path.join(home or "", ".orrery", "extensions")
        for name in sorted(os.listdir(folder)) if home and os.path.isdir(folder) else []:
            p = os.path.join(folder, name)
            print(f"        {name}: link={os.path.islink(p) or os.path.isjunction(p)} "
                  f"manifest={os.path.isfile(os.path.join(p, 'orrery.toml'))} -> {os.path.realpath(p)}")
        tui.proc.write("r")
        if not tui.wait_for(title, seconds):
            return False
    if not tui.wait_for("found on this computer", 10):
        return False
    for _ in range(12):
        if any("◉" in line and title in line for line in tui.text().split("\n")):
            tui.proc.write("\r")
            return True
        tui.proc.write("\x1b[B")
        tui.pump(0.4)
    return False


def layout_mode(tui, home, cols, check):
    """`ctrl+space l`, move Changes left, Done: `[layout]` lands in the person's config-ade.toml."""

    def pick_changes():
        """Layout mode starts on the first block (Projects, on the left): tab to Changes."""
        for _ in range(4):
            if tui.wait_for("Changes: right, 39 columns", 3):
                return True
            tui.proc.write("\t")
        return False

    tui.proc.write(LEADER + "l")
    check(f"{cols}: layout mode says where the block is", pick_changes(), tui.text())
    tui.proc.write("\x1b[B")
    check(f"{cols}: down moves it below", tui.wait_for("Changes: below, 10 rows", 10), tui.text())
    tui.proc.write(ESC)
    tui.pump(1)
    check(f"{cols}: esc undoes", "Changes: below" not in tui.text() and tui.wait_for("m machines", 10), tui.text())
    tui.proc.write(LEADER + "l")
    pick_changes()
    tui.proc.write("\x1b[D")
    check(f"{cols}: left moves it", tui.wait_for("Changes: left, 32 columns", 10), tui.text())
    tui.proc.write("\r")
    check(f"{cols}: Done says where it saved", tui.wait_for("Layout saved", 10), tui.text())
    path = os.path.join(home, ".orrery", "config-ade.toml")
    text = open(path, encoding="utf-8").read() if os.path.exists(path) else ""
    # Projects is on the left too: Changes is one of the views of `left`.
    left = next((line for line in text.split("\n") if line.strip().startswith("left = [")), "")
    check(f"{cols}: config-ade.toml holds the layout", '"changes:panel"' in left, text or f"no {path}")


def machines_screen(tui, cols, check):
    """`ctrl+space m`, Add a machine at an address SSH cannot reach: SSH's error and the check to make."""
    tui.proc.write(LEADER + "m")
    check(f"{cols}: the Machines screen lists this computer",
          tui.wait_for("every computer Orrery runs agents on", 15) and tui.wait_for("local", 5), tui.text())
    tui.proc.write("a")
    check(f"{cols}: Add a machine asks a name and an address", tui.wait_for("Uses your ssh config and keys", 10),
          tui.text())
    tui.proc.write("e2ebox")
    tui.pump(0.5)
    tui.proc.write("\t")
    tui.pump(0.5)
    tui.proc.write("x@e2e.invalid\r")
    check(f"{cols}: an unreachable address says it could not connect", tui.wait_for("Could not connect", 60),
          tui.text())
    check(f"{cols}: with the check to make", tui.wait_for("Check that `ssh x@e2e.invalid` works in a shell", 5),
          tui.text())
    tui.proc.write(ESC)


def interactive(exe, root, cols, check):
    home, ws, env, launcher = sandbox(root)
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    check(f"{cols}: ext dev links the launcher", run("ext", "dev", launcher, "--yes").returncode == 0)
    check(f"{cols}: ext dev links the Changes example", run("ext", "dev", CHANGES, "--yes").returncode == 0)
    tui = Tui([exe, "--ade"], dict(env, COLUMNS=str(cols)), cols, 30, cwd=ws)
    try:
        check(f"{cols}: the first run asks which agent", tui.wait_for("Start an agent", 60), tui.text())
        check(f"{cols}: the launcher is listed as found", tui.wait_for("Echo agent", 20), tui.text())
        check(f"{cols}: Other command is offered", tui.wait_for("Other command", 5), tui.text())
        check(f"{cols}: the launcher can be picked", choose(tui, "Echo agent"), tui.text())
        check(f"{cols}: the agent's output shows in its tab", tui.wait_for(MARK, 30), tui.text())
        if cols >= 100:
            check(f"{cols}: the Changes view lists the workspace's change", tui.wait_for("changed-by-agent.txt", 30),
                  tui.text())
            # With a view beside it, what the person types reaches the agent (the terminal client sends the keys).
            tui.pump(2)
            for ch in "echo typed-into-the-agent":
                tui.proc.write(ch)
                tui.pump(0.03)
            tui.proc.write("\r")
            # The shell runs the line typed: its output is a line without the `echo` (views share the rows, on both sides).
            ran = lambda: any("typed-into-the-agent" in l and "echo typed" not in l for l in tui.text().split("\n"))
            end = time.time() + 15
            while not ran() and time.time() < end:
                tui.pump(0.3)
            check(f"{cols}: typing reaches the agent", ran(), tui.text())
            # A burst (a fast typist, a key held down, keys typed during a slow frame) arrives in the order
            # typed: sent each in a task of its own, `echo` once reached the agent as `ceo h`.
            for word in ("0123456789abcdefghijklmnopqrstuvwxyz", "zyxwvutsrqponmlkjihgfedcba9876543210", "burst-of-keys-in-their-order-0123456789"):
                tui.proc.write(f"echo {word}\r")
                # Its output: a line that holds the word and no `echo` (views share the rows, on both sides).
                came = lambda: any(word in l and "echo" not in l for l in tui.text().split("\n"))
                end = time.time() + 10
                while not came() and time.time() < end:
                    tui.pump(0.2)
                check(f"{cols}: a burst of keys arrives in order ({word[:6]}…)", came(), tui.text())
            layout_mode(tui, home, cols, check)
            machines_screen(tui, cols, check)
        else:
            check(f"{cols}: the Changes view is an inner tab", tui.wait_for("Changes", 30), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def rust_view(exe, root, check):
    """A view written in Rust (decision 0157): `orrery ext dev` builds `changes-rs` to a WebAssembly component and
    links it; the ADE draws it beside the agent and it lists the workspace's change, as the JSX Changes does."""
    home, ws, env, launcher = sandbox(root)
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    check("rust view: ext dev links the launcher", run("ext", "dev", launcher, "--yes").returncode == 0)
    # A copy, so editing its source below never touches the repository: its `orrery-view` path made absolute.
    crate = os.path.join(root, "changes-rs")
    shutil.copytree(CHANGES_RS, crate, ignore=shutil.ignore_patterns("target", "*.wasm"))
    # Outside the repository rustup would pick the default toolchain; pin the repository's, which has the target.
    shutil.copy2(os.path.join(REPO, "rust-toolchain.toml"), crate)
    view_crate = os.path.join(REPO, "harness", "core", "crates", "orrery-view").replace("\\", "/")
    toml = os.path.join(crate, "Cargo.toml")
    with open(toml, encoding="utf-8") as f:
        text = f.read().replace('path = "../../../core/crates/orrery-view"', f'path = "{view_crate}"')
    with open(toml, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    built = run("ext", "dev", crate, "--yes")
    check("rust view: ext dev builds and links changes-rs", built.returncode == 0, built.stdout[-500:] + built.stderr[-1500:])
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120"), 120, 30, cwd=ws)
    try:
        check("rust view: the first run asks which agent", tui.wait_for("Start an agent", 60), tui.text())
        check("rust view: the launcher can be picked", choose(tui, "Echo agent", home=home), tui.text())
        check("rust view: the agent's output shows in its tab", tui.wait_for(MARK, 30), tui.text())
        check("rust view: the Rust view lists the workspace's change", tui.wait_for("changed-by-agent.txt", 60), tui.text())
        # Rebuild on save (decision 0157 §5): edit the Rust source; the ADE rebuilds the view and reloads it.
        lib = os.path.join(crate, "src", "lib.rs")
        with open(lib, encoding="utf-8") as f:
            src = f.read()
        with open(lib, "w", encoding="utf-8", newline="\n") as f:
            f.write(src.replace('"s stage · ↑↓ move · r refresh"', '"rebuilt on save · s stage"'))
        check("rust view: saving its source rebuilds and reloads it", tui.wait_for("rebuilt on save", 240), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def old_ade_db(env, ws, gone):
    """The old ADE's database as it kept it, in the sandbox's own data folder: one project, an agent in `ws`
    with a session, and one whose folder is gone."""
    folder = os.path.join(env["APPDATA"], "com.kouji.orrery")
    os.makedirs(folder)
    db = sqlite3.connect(os.path.join(folder, "orrery.db"))
    db.executescript("""
        create table projects (id text primary key, name text, path text, icon text, color text);
        create table agents (id text primary key, project_id text, tool text, model text, effort text, name text,
            task text, status text, branch text, worktree text, base text, started integer, session_id text,
            ticket_id text, last_run_at integer);
    """)
    db.execute("insert into projects values ('p1', 'shop', ?, null, null)", (ws,))
    db.execute("insert into agents values ('a1', 'p1', 'echo', '', '', 'checkout-fix', '', 'idle', 'feat/checkout', "
               "?, 'main', 0, 'sess-123', null, 0)", (ws,))
    db.execute("insert into agents values ('a2', 'p1', 'echo', '', '', 'long-gone', '', 'idle', 'feat/gone', "
               "?, 'main', 0, null, null, 0)", (gone,))
    db.commit()
    db.close()


def migration(exe, root, check):
    """Coming from the old ADE (decision 0159): `orrery ade import` from a shell, then the first run's question in
    the ADE, asked once, and the Projects panel listing what came over."""
    said = lambda r: (r.stdout[-600:] + r.stderr[-600:])
    read = lambda r: json.loads(r.stdout) if r.returncode == 0 and r.stdout.strip().startswith("{") else {}

    # From a shell: count, bring over, and again.
    home, ws, env, _ = sandbox(os.path.join(root, "shell"))
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    old_ade_db(env, ws, os.path.join(root, "gone"))
    seen = run("ade", "import", "--check", "--json")
    j = read(seen)
    check("migration: --check counts the old ADE's projects and agents and changes nothing",
          j.get("found") is True and j.get("projects") == 1 and j.get("agents") == 2 and j.get("migration") is None
          and not os.path.exists(os.path.join(home, ".orrery", "config-ade.toml")), said(seen))
    done = run("ade", "import", "--json")
    j = read(done)
    check("migration: import brings over the agent whose folder is there and names the other",
          j.get("imported") == {"projects": 1, "agents": 1} and [s.get("name") for s in j.get("skipped", [])] == ["long-gone"]
          and j.get("migration") == "imported", said(done))
    cfg_file = os.path.join(home, ".orrery", "config-ade.toml")
    cfg = open(cfg_file, encoding="utf-8").read() if os.path.exists(cfg_file) else ""
    check("migration: they are keys of config-ade.toml",
          'name = "checkout-fix"' in cfg and 'launcher = "echo"' in cfg and "sess-123" in cfg
          and 'old-ade = "imported"' in cfg, cfg[-900:])
    again = read(run("ade", "import", "--json"))
    check("migration: a second import adds nothing", again.get("imported") == {"projects": 0, "agents": 0}, str(again))

    # In the ADE: the first run asks before anything else, once.
    home, ws, env, launcher = sandbox(os.path.join(root, "ade"))
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    old_ade_db(env, ws, os.path.join(root, "gone2"))
    run("ext", "dev", launcher, "--yes")
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120"), 120, 30, cwd=ws)
    try:
        check("migration: the first run asks to bring them over", tui.wait_for("Bring over your projects and agents?", 60)
              and tui.wait_for("1 project", 10), tui.text())
        tui.proc.write("\r")
        check("migration: yes says what came", tui.wait_for("brought over", 30), tui.text())
        # Views sit beside a tab: with an agent open, the Projects panel is there, on the left.
        check("migration: an agent starts after the answer", choose(tui, "Echo agent") and tui.wait_for(MARK, 30),
              tui.text())
        check("migration: the Projects panel lists the agent", tui.wait_for("checkout-fix", 30), tui.text())
        # The panel's filter is an input: a click gives it the keys, its placeholder is muted, esc clears it,
        # and a name typed then enter opens that agent in New agent, which then has the keys (its esc closes it).
        tui.pump(1.0)
        spot = lambda word: next(((l.index(word), y) for y, l in enumerate(tui.screen.display) if word in l[:40]), None)
        fg = lambda at: tui.screen.buffer[at[1]][at[0]].fg if at else None
        box, name = spot("filter"), spot("checkout-fix")
        check("migration: the filter's placeholder is muted", bool(box and name) and fg(box) != fg(name),
              f"{fg(box)} and {fg(name)}\n" + tui.text())
        if box:
            for end in "Mm":
                tui.proc.write(f"\x1b[<0;{box[0] + 1};{box[1] + 1}{end}")
                tui.pump(0.3)
            tui.proc.write("zzz")
            check("migration: a click on the filter and typing filters", tui.wait_for('Nothing matches "zzz"', 10), tui.text())
            tui.proc.write(ESC)
            tui.pump(1.0)
            check("migration: esc clears the filter", spot("checkout-fix") is not None and spot("filter") is not None, tui.text())
            tui.proc.write("che\r")
            # Enter resumes it at once, in a tab of its own (decision 0162): the launcher's `resume`, its session put in.
            check("migration: a name typed, then enter, resumes that agent in a second tab",
                  tui.wait_for("resumed-sess-123", 30) and " 2 " in tui.screen.display[1], tui.text())
            read_cfg = lambda: open(os.path.join(home, ".orrery", "config-ade.toml"), encoding="utf-8").read()

            def click(at):
                for end in "Mm":
                    tui.proc.write(f"\x1b[<0;{at[0] + 1};{at[1] + 1}{end}")
                    tui.pump(0.3)

            def until(what, seconds=15):
                end = time.time() + seconds
                while time.time() < end:
                    if what():
                        return True
                    tui.pump(0.3)
                return False

            # The keys are the new tab's: a click in the panel takes them back, and esc then clears the filter.
            name = spot("checkout-fix")
            if name:
                click(name)
            tui.proc.write(ESC)
            tui.pump(1.0)
            # The row: its CLI's icon in the launcher's colour, then its name; selected, its actions under it.
            name = spot("checkout-fix")
            icon = (name[0] - 2, name[1]) if name else None
            check("migration: the agent's row starts with its launcher's icon, in its colour",
                  bool(icon) and tui.screen.display[icon[1]][icon[0]] == "◆" and fg(icon) == "ff8800", f"{fg(icon)}\n" + tui.text())
            if name:
                click(name)
            # Where the row is now: selecting it folds away the row of actions another row had, above it.
            under = lambda: (lambda at: tui.screen.display[at[1] + 1] if at else "")(spot("checkout-fix"))
            check("migration: the selected agent shows Resume, Run and Remove under it, and its keys on the last row",
                  until(lambda: all(w in under() for w in ("Resume", "Run", "Remove")) and "↵ resume · n run · x remove" in tui.text()),
                  tui.text())
            # n: a new session in the same folder, in a third tab; nothing is resumed there.
            tui.proc.write("n")
            check("migration: n runs it with a new session, in a third tab",
                  until(lambda: " 3 " in tui.screen.display[1], 30) and tui.wait_for(MARK, 20) and "resumed-" not in tui.text(), tui.text())
            # x asks, n keeps, x then y removes: out of config-ade.toml, the project stays.
            name = spot("checkout-fix")
            if name:
                click(name)
            tui.pump(0.8)
            tui.proc.write("x")
            check("migration: x asks before removing", until(lambda: "Remove it?" in under() and "y remove · n keep" in tui.text()), tui.text())
            tui.proc.write("n")
            check("migration: n keeps it", until(lambda: "Remove it?" not in tui.text()) and 'name = "checkout-fix"' in read_cfg(), tui.text())
            tui.proc.write("x")
            until(lambda: "Remove it?" in under())
            tui.proc.write("y")
            check("migration: y removes the agent from the list and from config-ade.toml, and says what was kept",
                  tui.wait_for("checkout-fix removed", 10) and until(lambda: 'name = "checkout-fix"' not in read_cfg())
                  and until(lambda: not any("◆ checkout-fix" in l for l in tui.screen.display)) and 'name = "shop"' in read_cfg(),
                  tui.text() + read_cfg()[-500:])
            # A project: Remove only.
            shop = spot("shop")
            if shop:
                click(shop)
            check("migration: a project shows Remove alone",
                  until(lambda: shop is not None and "Remove" in tui.screen.display[shop[1] + 1] and "Run" not in tui.screen.display[shop[1] + 1])
                  and "↵ fold · x remove" in tui.text(), tui.text())
            tui.proc.write("x")
            until(lambda: "Remove it?" in tui.text())
            tui.proc.write("y")
            check("migration: y removes the project", until(lambda: "[[projects]]" not in read_cfg()) and tui.wait_for("shop removed", 10),
                  tui.text() + read_cfg()[-500:])
        cfg = open(os.path.join(home, ".orrery", "config-ade.toml"), encoding="utf-8").read()
        check("migration: the answer is kept", 'old-ade = "imported"' in cfg, cfg[-600:])
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120"), 120, 30, cwd=ws)
    try:
        check("migration: the next run does not ask again", tui.wait_for("Start an agent", 60)
              and "Bring over" not in tui.text(), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def orrery_tab(exe, root, check):
    """Orrery's own agent from its launcher opens a native tab drawn from a session, not a terminal (plan 53
    F2/F3): its banner shows, and the node holds no terminal for it."""
    home, ws, env, _ = sandbox(root)
    env = dict(env, PATH=os.path.dirname(exe) + os.pathsep + env.get("PATH", ""))
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    launcher = os.path.join(REPO, "harness", "extensions", "launchers", "orrery")
    check("orrery tab: ext dev links the Orrery launcher", run("ext", "dev", launcher, "--yes").returncode == 0)
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120"), 120, 30, cwd=ws)
    try:
        check("orrery tab: New agent lists Orrery as found", choose(tui, "Orrery  "), tui.text())
        check("orrery tab: the session's banner draws natively", tui.wait_for("/model to pick one", 40), tui.text())
        c = Stdio(exe, env)
        listed = c.ask({"t": "terminal.list", "id": "l1"}) or {}
        terminals = (listed.get("value") or {}).get("terminals", None)
        check("orrery tab: no terminal was opened for it", terminals == [], str(listed)[:300])
        c.close()
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


# An agent that reads the mouse as Claude Code does (`?1000`, `?1002`, `?1003`, in SGR), prints faint text
# (SGR 2, a placeholder's style) and says what it got: `got down b=0 x=11 y=5`, `last-move 35;11;5`.
MOUSE_AGENT = r'''
import ctypes, os, re
k = ctypes.windll.kernel32
k.SetConsoleMode(k.GetStdHandle(-10), 0x0200)
m = ctypes.c_uint(); out = k.GetStdHandle(-11); k.GetConsoleMode(out, ctypes.byref(m)); k.SetConsoleMode(out, m.value | 0x0004)
w = lambda s: os.write(1, s.encode("utf-8"))
w("\x1b[?1049h\x1b[2J\x1b[H\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h")
w("AGENT-READY\r\n\x1b[2mfaint-default\x1b[22m plain \x1b[37m\x1b[2mfaint-white\x1b[22m\x1b[39m after\x1b[5;10H[X]")
buf = ""
while True:
    d = os.read(0, 4096)
    if not d: break
    buf += d.decode("utf-8", "replace")
    while True:
        r = re.search(r"\x1b\[<(\d+);(\d+);(\d+)([Mm])", buf)
        if not r: break
        buf = buf[r.end():]
        b, x, y = int(r.group(1)), r.group(2), r.group(3)
        if b & 32: w(f"\x1b[12;1H\x1b[Klast-move {b};{x};{y}")
        else: w(f"\x1b[{8 if r.group(4) == 'M' else 9};1H\x1b[Kgot {'down' if r.group(4) == 'M' else 'up'} b={b} x={x} y={y}")
    buf = buf[-64:]
'''


def agent_mouse(exe, root, check):
    """The agent's terminal is the agent's: a click reaches its program at the cell clicked (row for row with
    what is drawn), a move too when it asked for moves, and its faint text is drawn in the muted grey."""
    if os.name != "nt":
        return  # the stand-in agent sets Windows console modes
    home, ws, env, launcher = sandbox(root)
    script = os.path.join(root, "mouse_agent.py")
    with open(script, "w", encoding="utf-8") as f:
        f.write(MOUSE_AGENT)
    py, script = sys.executable.replace("\\", "/"), script.replace("\\", "/")
    toml = os.path.join(launcher, "orrery.toml")
    with open(toml, encoding="utf-8") as f:
        text = f.read()
    text = text.replace('command = "cmd"', f'command = "{py}"').replace(f'args = ["/q", "/k", "echo {MARK}"]', f'args = ["{script}"]')
    with open(toml, "w", encoding="utf-8") as f:
        f.write(text.replace('spawn = ["cmd"]', f'spawn = ["cmd", "{py}"]'))
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    check("agent mouse: ext dev links the launcher", run("ext", "dev", launcher, "--yes").returncode == 0)
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120", COLORTERM="truecolor"), 120, 30, cwd=ws)

    def find(needle):
        for y, line in enumerate(tui.screen.display):
            if needle in line:
                return line.index(needle), y
        return None

    def fg(needle):
        at = find(needle)
        return tui.screen.buffer[at[1]][at[0]].fg if at else None

    try:
        check("agent mouse: the launcher can be picked", choose(tui, "Echo agent", home=home), tui.text())
        check("agent mouse: the agent draws", tui.wait_for("AGENT-READY", 30) and tui.wait_for("[X]", 10), tui.text())
        tui.pump(1.5)
        top, x = find("AGENT-READY"), find("[X]")
        # The program's first row is the first row under the tab's header: its box holds a whole terminal.
        check("agent mouse: the program's rows fill the box from its top", bool(top and x) and x[1] - top[1] == 4, tui.text())
        check("agent mouse: faint text is the muted grey", fg("faint-default") == "8a8b8c" and fg("faint-white") == "8a8b8c",
              f"{fg('faint-default')} {fg('faint-white')}")
        check("agent mouse: the text around it keeps the ink", fg("plain") == "dee0e2" and fg("after") == "dee0e2", f"{fg('plain')} {fg('after')}")
        if top and x:
            cell = f"{x[0] + 2};{x[1] + 1}"  # the X itself, 1-based, as the terminal sends it
            tui.proc.write(f"\x1b[<35;{cell}M")
            check("agent mouse: a move reaches the program", tui.wait_for("last-move 35;11;5", 10), tui.text())
            tui.proc.write(f"\x1b[<0;{cell}M")
            tui.pump(0.3)
            tui.proc.write(f"\x1b[<0;{cell}m")
            check("agent mouse: a press lands on the cell clicked", tui.wait_for("got down b=0 x=11 y=5", 10), tui.text())
            check("agent mouse: its release too", tui.wait_for("got up b=0 x=11 y=5", 10), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def changes_and_file(exe, root, check):
    """Changes beside the agent draws the boards' colours (the mark, +n green, -n red, the toggle in the accent,
    labels muted); a second click on a changed file opens it in Files' tab, named after it, on its changes:
    counted, removed rows red with −, added rows green with +, f7 from one to the next. f8 shows the file, which
    takes the keys: text typed there shows `modified`, ctrl+s writes it, ctrl+f finds and ctrl+g goes to a line."""
    home, ws, env, launcher = sandbox(root)
    git = lambda *a: subprocess.run(["git", "-c", "user.email=e2e@example.invalid", "-c", "user.name=e2e", *a], cwd=ws, env=env,
                                    capture_output=True, check=True)
    notes = os.path.join(ws, "notes.md")
    # Two changes, far enough apart to be two: lines 2 and 3 at the top, the last line.
    middle = "".join(f"line {i}\n" for i in range(1, 13))
    with open(notes, "w", encoding="utf-8", newline="\n") as f:
        f.write("a\nb\n" + middle + "z\n")
    # A generated page whose very long lines change: this repo's own mockup (its lines cut to 40,000 characters),
    # the file the bug was found with. Lines made up here, or long lines left unchanged, did not bring it back.
    wide = os.path.join(ws, "wide.html")
    with open(os.path.join(REPO, "design", "ade-terminal", "ade-terminal.dc.html"), encoding="utf-8") as f:
        cells = "\n".join(line[:40000] for line in f.read().split("\n"))
    with open(wide, "w", encoding="utf-8", newline="\n") as f:
        f.write(cells)
    git("add", "notes.md", "wide.html")
    git("commit", "-q", "-m", "notes")
    with open(notes, "w", encoding="utf-8", newline="\n") as f:
        f.write("a\nB\nc\n" + middle + "Z\n")
    with open(wide, "w", encoding="utf-8", newline="\n") as f:
        f.write(cells.replace('class="tui-page"', 'class="tui-page2"'))
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    files = os.path.join(REPO, "harness", "extensions", "views", "files")
    for what, path in (("the launcher", launcher), ("Changes", CHANGES), ("Files", files)):
        check(f"changes and file: ext dev links {what}", run("ext", "dev", path, "--yes").returncode == 0)
    cols = 140
    # On Windows with nothing said about colours, as a console opened from a shortcut: the ADE still draws its
    # own theme (it once fell back to the terminal's ANSI colours there). Elsewhere a terminal says so.
    env = dict(env, COLUMNS=str(cols))
    for var in ("COLORTERM", "WT_SESSION", "TERM", "NSH_TUI_COLORS"):
        env.pop(var, None)
    if os.name != "nt":
        env["COLORTERM"] = "truecolor"
    tui = Tui([exe, "--ade"], env, cols, 32, cwd=ws)

    def at(needle, after=""):
        """The cell where `needle` starts, on the first row that also holds `after`."""
        for y, line in enumerate(tui.screen.display):
            if after in line and needle in line:
                return line.index(needle, line.index(after)), y
        return None

    def fg(needle, after=""):
        cell = at(needle, after)
        return tui.screen.buffer[cell[1]][cell[0]].fg if cell else None

    def click(cell):
        for end in "Mm":
            tui.proc.write(f"\x1b[<0;{cell[0] + 1};{cell[1] + 1}{end}")
            tui.pump(0.3)

    try:
        check("changes and file: the launcher can be picked", choose(tui, "Echo agent", home=home), tui.text())
        check("changes and file: Changes lists the change", tui.wait_for("M notes.md", 60) and tui.wait_for("+3 -2", 20), tui.text())
        tui.pump(1.0)
        row = "M notes.md"
        seen = {"M": fg("M", row), "+3": fg("+3", row), "-2": fg("-2", row), "Tree": fg("Tree"), "Unstaged": fg("Unstaged")}
        want = {"M": "d9a441", "+3": "57c98a", "-2": "e06c7a", "Tree": "c39afc", "Unstaged": "8a8b8c"}
        check("changes and file: the mark, the counts, the toggle and the label are the boards' colours", seen == want, str(seen))
        cell = at("notes.md", row)
        if cell:
            click(cell)
            check("changes and file: one click picks the file, it opens nothing", not tui.wait_for("f8 edit the file", 2), tui.text())
            click(cell)

        def until(what, seconds=10):
            end = time.time() + seconds
            while time.time() < end:
                if what():
                    return True
                tui.pump(0.3)
            return False

        def held():
            with open(notes, encoding="utf-8", newline="") as f:
                return f.read()

        head = lambda: next((l for l in tui.screen.display if l.startswith("notes.md")), "")
        F3, F7, F8 = "\x1bOR", "\x1b[18~", "\x1b[19~"
        # A file with changes opens on them.
        check("changes and file: a second click opens it in the File tab, on its changes", tui.wait_for("f8 edit the file", 20), tui.text())
        check("changes and file: the tab is named after the file", "notes.md ✕" in tui.screen.display[1], tui.screen.display[1])
        check("changes and file: the header names the file inside the folder, its two forms and its changes",
              until(lambda: "Changes  File" in head() and "2 changes · +3 -2 · change 1 of 2" in head(), 20), head())

        def tint(sign, text):
            """The background under `text` on the diff's row that holds `sign` before it, as (r, g, b)."""
            for y, line in enumerate(tui.screen.display):
                if sign in line and line.rstrip().endswith(text):
                    bg = tui.screen.buffer[y][line.rstrip().rindex(text)].bg
                    return tuple(int(bg[i:i + 2], 16) for i in (0, 2, 4)) if len(bg) == 6 else None
            return None

        gone, came = tint("−", "b"), tint("+", "B")
        check("changes and file: a removed row is red with −, an added row green with +",
              bool(gone and came) and gone[0] > gone[1] + 10 and came[1] > came[0] + 10, f"{gone} {came}\n{tui.text()}")
        check("changes and file: the unchanged lines between two changes fold into one row",
              any("⋯" in l for l in tui.screen.display) and "line 6" not in tui.text(), tui.text())
        tui.proc.write(F7)
        check("changes and file: f7 goes to the next change", until(lambda: "change 2 of 2" in head()), head())
        tui.proc.write(F7)
        check("changes and file: after the last, f7 goes around to the first", until(lambda: "change 1 of 2" in head()), head())
        tui.proc.write("X")
        tui.pump(0.8)
        check("changes and file: the changes are read only", "modified" not in head() and held().startswith("a\n"), head())
        # f8: the file, to edit.
        tui.proc.write(F8)
        check("changes and file: f8 shows the file to edit, its keys on the last row",
              tui.wait_for("ctrl+s save · ctrl+r reload · ctrl+f find · ctrl+g line · f7 next change · f8 changes", 10), tui.text())
        tui.pump(0.8)
        tui.proc.write("X")
        check("changes and file: typing edits it", until(lambda: "modified" in head()), tui.text())
        tui.proc.write("\x13")
        check("changes and file: ctrl+s saves it", until(lambda: held().startswith("Xa\nB\nc\n"), 10), repr(held()[:12]))
        # ctrl+f: the find row.
        tui.proc.write("\x06")
        check("changes and file: ctrl+f opens the find row", tui.wait_for("enter next · shift+enter previous · esc close", 10), tui.text())
        tui.pump(0.8)
        tui.proc.write("line 1")
        check("changes and file: typing counts the matches", tui.wait_for("4 matches", 10), tui.text())  # line 1, 10, 11, 12
        tui.proc.write("\r")
        check("changes and file: enter goes to a match", until(lambda: " of 4" in tui.text()), tui.text())
        # Every match is tinted; the one the caret is on is on the accent's tint.
        marks = sorted({tui.screen.buffer[y][l.index("line 1")].bg for y, l in enumerate(tui.screen.display) if l[4:].lstrip().startswith("line 1")})
        check("changes and file: the matches are tinted, the one the caret is on in another tint", len(marks) == 2 and "0d0e10" not in marks, str(marks))
        tui.proc.write(F3)
        check("changes and file: f3 goes to the next", until(lambda: "2 of 4" in tui.text() or "3 of 4" in tui.text()), tui.text())
        tui.proc.write("\x1bw")
        check("changes and file: alt+w keeps whole words", until(lambda: "1 match" in tui.text() or "1 of 1" in tui.text()), tui.text())
        # The field keeps the keys after enter, f3 and a switch: what is typed next goes on in it.
        tui.proc.write("zz")
        check("changes and file: no match says so", tui.wait_for("no results", 10), tui.text())
        tui.proc.write(ESC)
        check("changes and file: esc closes the row", until(lambda: "enter next" not in tui.text()), tui.text())
        # ctrl+g: go to a line.
        tui.proc.write("\x07")
        check("changes and file: ctrl+g opens the line row, with the file's length", tui.wait_for("enter go · esc close", 10) and "of 17" in tui.text(), tui.text())
        tui.pump(0.8)
        tui.proc.write("99\r")
        check("changes and file: a line past the end says how long the file is", tui.wait_for("the file has 17 lines", 10), tui.text())
        tui.proc.write(ESC)
        until(lambda: "enter go" not in tui.text())
        tui.proc.write("\x07")
        tui.wait_for("enter go · esc close", 10)
        tui.pump(0.8)
        tui.proc.write("3\r")
        check("changes and file: a line of the file closes the row", until(lambda: "enter go" not in tui.text()), tui.text())
        tui.pump(0.5)
        tui.proc.write("Y\x13")
        check("changes and file: the caret is on that line (what is typed next lands there)",
              until(lambda: held().startswith("Xa\nB\nYc\n"), 10), repr(held()[:14]))
        # f7 in the file: the next changed line (the last one: `Z`), by the file as it is saved.
        # The changed lines are read again after the save: wait for that read before asking for the next one.
        tui.pump(2.5)
        tui.proc.write(F7)
        tui.pump(1.0)
        tui.proc.write("W\x13")
        check("changes and file: f7 in the file goes to the next changed line", until(lambda: held().endswith("WZ\n"), 10), repr(held()[-8:]))
        tui.proc.write(F8)
        check("changes and file: f8 goes back to the changes", tui.wait_for("f8 edit the file", 10) and until(lambda: "2 changes" in head()), head())
        # A file with a very long line (generated, minified) is shown without syntax colours: nsh's highlighter did
        # not come back from such a line, and every file opened after it drew no row at all.
        def reopen(name):
            click(at("echo"))
            tui.wait_for(f"M {name}", 10)
            tui.pump(0.5)
            cell = at(name, f"M {name}")
            if cell:
                click(cell)
                click(cell)

        reopen("wide.html")
        whead = lambda: next((l for l in tui.screen.display if l.startswith("wide.html")), "")
        check("changes and file: a file with a very long line opens on its changes",
              until(lambda: "change 1 of" in whead(), 20) and until(lambda: any('+  <div class="tui-page2"' in l for l in tui.screen.display)),
              tui.text())
        tui.pump(3.0)
        reopen("notes.md")
        check("changes and file: the file opened after it draws its rows, on its first change",
              until(lambda: "change 1 of 2" in head(), 20) and until(lambda: tint("+", "B") is not None), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def places(exe, root, check):
    """Pane tabs, the footer and the popup (decision 0160): two views of the right pane are tabs switched with
    `ctrl+space ]` and `[`; Performance's line sits over the key bar and follows the processes by itself; pressed,
    its popup opens centred over the dimmed workspace, lists the agent, and `esc` closes it."""
    home, ws, env, launcher = sandbox(root)
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    # A second view for the right pane: the Changes example under another id and title.
    second = os.path.join(root, "second")
    shutil.copytree(CHANGES, second, ignore=shutil.ignore_patterns("node_modules", "test"))
    toml = os.path.join(second, "orrery.toml")
    with open(toml, encoding="utf-8") as f:
        text = f.read().replace('id = "changes"', 'id = "second"').replace('"Changes"', '"Second"')
    with open(toml, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    # Performance from a copy, as rust_view builds changes-rs: no build output lands in the repository.
    perf = os.path.join(root, "performance")
    shutil.copytree(os.path.join(REPO, "harness", "extensions", "views", "performance"), perf,
                    ignore=shutil.ignore_patterns("target", "*.wasm"))
    shutil.copy2(os.path.join(REPO, "rust-toolchain.toml"), perf)
    view_crate = os.path.join(REPO, "harness", "core", "crates", "orrery-view").replace("\\", "/")
    toml = os.path.join(perf, "Cargo.toml")
    with open(toml, encoding="utf-8") as f:
        text = f.read().replace('path = "../../../core/crates/orrery-view"', f'path = "{view_crate}"')
    with open(toml, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    for what, path in (("the launcher", launcher), ("Changes", CHANGES), ("a second view", second), ("Performance", perf)):
        linked = run("ext", "dev", path, "--yes")
        check(f"places: ext dev links {what}", linked.returncode == 0, linked.stdout[-500:] + linked.stderr[-1500:])
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120", COLORTERM="truecolor"), 120, 30, cwd=ws)

    def find(needle):
        for y, line in enumerate(tui.screen.display):
            if needle in line:
                return line.index(needle), y
        return None

    def cell(needle):
        at = find(needle)
        return tui.screen.buffer[at[1]][at[0]] if at else None

    def bold(needle):
        c = cell(needle)
        return bool(c and c.bold)

    def until(what, seconds):
        end = time.time() + seconds
        while time.time() < end:
            if what():
                return True
            tui.pump(0.3)
        return False

    def count():
        """The process count on Performance's line, or None before its first read."""
        for line in tui.screen.display:
            if "◔ Performance" in line and " process" in line:
                return int(line.split(" process")[0].split()[-1])
        return None

    try:
        check("places: the launcher can be picked", choose(tui, "Echo agent", home=home), tui.text())
        check("places: the agent's output shows", tui.wait_for(MARK, 30), tui.text())
        # 1. Two views in one pane are tabs.
        check("places: the right pane's header names both views", until(lambda: find("Changes  Second"), 60), tui.text())
        check("places: the first view is the one shown", bold("Changes  Second") and not bold("Second"), tui.text())
        tui.proc.write(LEADER + "]")
        check("places: ctrl+space ] shows the next view", until(lambda: bold("Second") and not bold("Changes  Second"), 10), tui.text())
        check("places: one view is drawn, not two stacked", sum("changed-by-agent.txt" in l for l in tui.screen.display) == 1, tui.text())
        tui.proc.write(LEADER + "[")
        check("places: ctrl+space [ goes back", until(lambda: bold("Changes  Second") and not bold("Second"), 10), tui.text())
        # 2. The footer: one row over the key bar, read again by itself.
        check("places: Performance's line shows what Orrery uses", until(lambda: count() is not None, 60), tui.text())
        line = find("◔ Performance")
        check("places: it is the row over the key bar, with cpu, memory and details",
              bool(line) and line[1] == 28 and all(w in tui.screen.display[28] for w in ("cpu", "memory", "a frame", "details ›")),
              "\n".join(tui.screen.display[-3:]))
        before = count() or 0
        tui.proc.write("ping -n 40 127.0.0.1 >nul\r")  # the agent starts a process: nothing is pressed on the line
        check("places: the line counts the agent's new process by itself", until(lambda: (count() or 0) > before, 15),
              f"{before} then {count()}\n" + tui.text())
        # 3. The popup: centred, over the dimmed workspace, closed with esc.
        lit = cell(MARK).fg if cell(MARK) else None
        at = find("details ›")
        for end in "Mm":
            tui.proc.write(f"\x1b[<0;{at[0] + 1};{at[1] + 1}{end}")
            tui.pump(0.3)
        check("places: a press on the line opens the popup", tui.wait_for("Orrery uses", 20), tui.text())
        title = find(" Processes")
        check("places: the popup is centred (90 columns of 120)", bool(title) and title[0] == 15, f"{title}\n" + tui.text())
        check("places: it lists the app, its views and the agent with its child",
              until(lambda: all(find(w) for w in ("orrery --ade", "extension", "agent", "its child")), 10), tui.text())
        inside = [l[15:105] for l in tui.screen.display[title[1]:title[1] + 18]] if title else ["│"]
        check("places: nothing of the workspace shows through the popup", not any("│" in l for l in inside), tui.text())
        check("places: the line keeps its details button while the popup is open", find("details ›") is not None, tui.text())
        dim = cell(MARK).fg if cell(MARK) else lit  # the agent's line is behind the popup or beside it
        check("places: the workspace behind is dimmed", find(MARK) is None or dim != lit, f"{lit} then {dim}")
        tui.proc.write(ESC)
        check("places: esc closes it", until(lambda: find("Orrery uses") is None, 10), tui.text())
        check("places: the workspace is lit again", until(lambda: cell(MARK) is not None and cell(MARK).fg == lit, 10), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def keys(exe, root, check):
    """The keys of decision 0146 §3 that only a real terminal proves: a leader set in config-ade.toml is the one
    the key bar prints and the one that works; pressed twice the key bar leaves "pending"; Extensions' filters
    move with `tab`; on Quit, `s` stops every agent and quits."""
    home, ws, env, launcher = sandbox(root)
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    with open(os.path.join(home, ".orrery", "config-ade.toml"), "w", encoding="utf-8", newline="\n") as f:
        f.write('[keys]\nleader = "ctrl+b"\n')
    linked = run("ext", "dev", launcher, "--yes")
    check("keys: ext dev links the launcher", linked.returncode == 0, linked.stdout[-500:] + linked.stderr[-1500:])
    # ctrl+b as the console sends it (win32 input mode), down then up; LEADER is ctrl+space the same way.
    lead = "\x1b[66;48;2;1;8;1_\x1b[66;48;2;0;8;1_"
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120", COLORTERM="truecolor"), 120, 30, cwd=ws)
    bar = lambda: tui.screen.display[-1]

    def bold(needle):
        for y, line in enumerate(tui.screen.display):
            if needle in line:
                # The cell after the needle's leading space: the name itself.
                return tui.screen.buffer[y][line.index(needle) + 1].bold
        return False

    def until(what, seconds):
        end = time.time() + seconds
        while time.time() < end:
            if what():
                return True
            tui.pump(0.3)
        return False

    try:
        check("keys: the launcher can be picked", choose(tui, "Echo agent", home=home), tui.text())
        check("keys: the agent's output shows", tui.wait_for(MARK, 30), tui.text())
        # The brand: the wordmark (the mark as its O), a beta badge, and this Orrery's version.
        version = (run("--version").stdout.split() or ["", "?"])[1]
        edge, top = tui.screen.display[0], tui.screen.display[1]
        check("keys: the title bar is the wordmark, a beta badge and the version",
              "◉rrery" in top and "beta" in top and f"v{version}" in top and "◉ orrery" not in top, f"{version}: {top}")
        # The shown tab is a box one row tall: `▁` over it on the row above, `▕` after its ✕, both in the accent,
        # and its name on the accent's tint.
        x, right = top.find("1 ●"), top.find("▕")
        cell = lambda y, x: tui.screen.buffer[y][x]
        check("keys: every tab has a top edge on the row above and a right edge after it",
              x > 0 and right > x and set(edge[x:right + 1]) == {"▁"} and not edge[:x].strip() and not edge[right + 1:].strip(), f"{edge}\n{top}")
        check("keys: the shown tab's edges are in the accent, its name on the accent's tint",
              x > 0 and right > x and cell(0, x).fg == "c39afc" and cell(1, right).fg == "c39afc"
              and cell(1, top.find("echo")).fg == "c39afc" and cell(1, top.find("echo")).bg not in ("1c1d1f", "1d1e20", "0d0e10", "default"),
              f"{cell(0, x).fg} {cell(1, right).fg} {cell(1, top.find('echo')).fg} on {cell(1, top.find('echo')).bg}")
        check("keys: the key bar prints the configured leader",
              until(lambda: "ctrl+b" in bar(), 10) and "ctrl+space" not in tui.text(), tui.text())
        tui.proc.write(LEADER + "e")
        tui.pump(1.5)
        check("keys: the default leader does nothing when another is set", "tab filter" not in bar(), tui.text())
        tui.proc.write(lead)
        check("keys: the leader alone shows what comes next", until(lambda: "ctrl+b …" in bar(), 10), tui.text())
        tui.proc.write(lead)
        check("keys: pressed twice, the key bar leaves pending",
              until(lambda: "ctrl+b …" not in bar() and "new agent" in bar(), 10), tui.text())
        tui.proc.write(lead + "e")
        check("keys: the leader then e opens Extensions", until(lambda: "tab filter" in bar(), 15), tui.text())
        check("keys: Extensions opens on All", until(lambda: bold(" All "), 10), tui.text())
        tui.proc.write("\t")
        check("keys: tab moves to the next filter", until(lambda: bold(" Workspace ") and not bold(" All "), 10), tui.text())
        tui.proc.write("\x1b[Z")
        check("keys: shift+tab moves back", until(lambda: bold(" All ") and not bold(" Workspace "), 10), tui.text())
        tui.proc.write(ESC)
        check("keys: esc closes Extensions", until(lambda: "tab filter" not in bar() and "new agent" in bar(), 10), tui.text())
        tui.proc.write(lead + "q")
        check("keys: Quit's key bar names s", until(lambda: "stop all and quit" in bar(), 15), tui.text())
        tui.proc.write("s")
        check("keys: s quits the ADE", until(lambda: not tui.proc.isalive(), 20), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def burst(exe, root, check):
    """A long burst of agent output (a build's log, a model's answer): every line arrives in order, and the
    ADE's own process stays small. It held a gigabyte more each second of a burst, up to 10 GB, when every
    chunk was written to the terminal on its own (each write redraws the rows; nsh frees what a redraw
    replaced only when idle). Needs `psutil` to read the process; without it the memory check says so."""
    home, ws, env, launcher = sandbox(root)
    run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)
    linked = run("ext", "dev", launcher, "--yes")
    check("burst: ext dev links the launcher", linked.returncode == 0, linked.stdout[-500:] + linked.stderr[-1500:])
    tui = Tui([exe, "--ade"], dict(env, COLUMNS="120", COLORTERM="truecolor"), 120, 30, cwd=ws)
    try:
        check("burst: the launcher can be picked", choose(tui, "Echo agent", home=home), tui.text())
        check("burst: the agent's output shows", tui.wait_for(MARK, 30), tui.text())
        tui.pump(3)
        lines = 20000
        started = time.time()
        tui.proc.write(f"for /L %i in (1,1,{lines}) do @echo line-%i " + "a" * 60 + "\r")
        check("burst: the last line arrives", tui.wait_for(f"line-{lines} ", 300), tui.text())
        took = time.time() - started
        tui.pump(2)
        # Wherever the terminal's block is on the row (a panel may sit left of it).
        import re
        found = [re.search("line-([0-9]+) a", l) for l in tui.screen.display]
        shown = [int(m.group(1)) for m in found if m]
        want = list(range(lines - len(shown) + 1, lines + 1))
        check("burst: the lines shown are the last ones, in order", len(shown) > 5 and shown == want, tui.text())
        check("burst: 20,000 lines take under a minute", took < 60, f"{took:.0f} s")
        try:
            import psutil
        except ImportError:
            psutil = None
        if psutil is None:
            check("burst: the ADE's memory is read", False, "psutil is missing: python -m pip install psutil")
        else:
            apps = [p for p in psutil.Process(tui.proc.pid).children(recursive=True) if p.name().startswith("orrery-app")]
            peak = max((getattr(p.memory_info(), "peak_wset", p.memory_info().rss) for p in apps), default=0) / 2**20
            check("burst: the ADE's process is found", bool(apps), "no orrery-app under the terminal's process")
            check("burst: its memory never passed 400 MB", bool(apps) and peak < 400, f"peak {peak:.0f} MB")
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
        run("node", "down")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True, help="the built orrery.exe; orrery-app.exe must sit beside it")
    ap.add_argument("--only", help="these scenarios only, comma-separated: stdio, 120, 80, orrery-tab, rust-view, agent-mouse, changes-file, migration, places, keys, burst")
    args = ap.parse_args()
    out = tempfile.mkdtemp(prefix="orrery-ade-e2e-")
    bindir = os.path.join(out, "bin")
    os.makedirs(bindir)
    src = os.path.dirname(os.path.abspath(args.bin))
    for name in ("orrery.exe", "orrery-app.exe"):
        shutil.copy2(os.path.join(src, name), bindir)
    staged = os.path.join(src, "extensions")
    if os.path.isdir(staged):
        shutil.copytree(staged, os.path.join(bindir, "extensions"))
    exe = os.path.join(bindir, "orrery.exe")
    fails = []

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {label}")
        if not ok:
            fails.append(label)
            if detail:
                print("      " + str(detail).replace("\n", "\n      ")[:3000])

    want = lambda name: not args.only or name in args.only.split(",")
    if want("stdio"):
        non_interactive(exe, os.path.join(out, "stdio"), check)
    for cols in (120, 80):
        if want(str(cols)):
            interactive(exe, os.path.join(out, f"ade-{cols}"), cols, check)
    for name, scenario in (("orrery-tab", orrery_tab), ("rust-view", rust_view), ("agent-mouse", agent_mouse), ("changes-file", changes_and_file), ("migration", migration), ("places", places), ("keys", keys), ("burst", burst)):
        if want(name):
            scenario(exe, os.path.join(out, name), check)
    print(f"\n{len(fails)} failed")
    tidy(out, fails)
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
