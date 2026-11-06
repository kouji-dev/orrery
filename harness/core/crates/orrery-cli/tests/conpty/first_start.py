"""Bare `orrery` on a new install in a real terminal (ConPTY): the defaults
install on one line that changes in place (board 2.41), at 80 and at 40 columns.
Done, slow, Ctrl+C, offline and one failed.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped
    python harness/core/crates/orrery-cli/tests/conpty/first_start.py --bin <orrery.exe>

No model and no real GitHub: the releases are a local server that never answers,
or a closed port. Each check prints PASS / FAIL; the exit code is the number of
failures. The binary is copied first, so a build is never locked; each process is
stopped by its own handle, never by image name.
"""
import argparse
import ctypes
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from ctypes import wintypes

from bare_orrery import Tui

KEYS = ("ORRERY_ENDPOINT", "ORRERY_HOME", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "OPENAI_API_KEY")


def silent_server():
    """Accepts and never answers: a download that is slow until it times out."""
    srv = socket.socket()
    srv.bind(("127.0.0.1", 0))
    srv.listen(16)
    held = []

    def serve():
        while True:
            held.append(srv.accept())

    threading.Thread(target=serve, daemon=True).start()
    return srv.getsockname()[1]


class Run:
    def __init__(self, out, exe, name, cols, fails, api=None, sources=None):
        self.name, self.cols, self.fails = name, cols, fails
        d = os.path.join(out, f"{name}-{cols}")
        shutil.rmtree(d, ignore_errors=True)
        self.home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
        for p in (os.path.join(self.home, ".orrery"), os.path.join(self.home, "ProgramData"), ws):
            os.makedirs(p)
        if sources:
            with open(os.path.join(self.home, ".orrery", "config.toml"), "w", encoding="utf-8") as f:
                f.write(f"[registry]\nextensionSources = ['{sources}']\n")
        env = dict(os.environ, HOME=self.home, USERPROFILE=self.home, ProgramData=os.path.join(self.home, "ProgramData"), COLUMNS=str(cols), GITHUB_TOKEN="fixture")
        for var in KEYS:
            env.pop(var, None)
        if api:
            env["ORRERY_GITHUB_API"] = api
        subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
        self.tui = Tui([exe, "--workspace", ws, "--state-dir", os.path.join(d, "state")], env, cols, 30)

    def check(self, label, ok):
        print(f"{'PASS' if ok else 'FAIL'}  {self.name} {self.cols} cols  {label}")
        if not ok:
            self.fails.append(f"{self.name} {self.cols}: {label}")
            print(self.tui.text())

    def sees(self, needle, seconds=15):
        self.check(f"it draws `{needle}`", self.tui.wait_for(needle, seconds))

    def exits(self, code):
        end = time.time() + 15
        while self.tui.proc.isalive() and time.time() < end:
            self.tui.pump(0.2)
        self.tui.pump(0.3)
        self.check(f"it exits {code}", not self.tui.proc.isalive() and self.tui.proc.exitstatus == code)
        self.check("the cursor is back", not self.tui.screen.cursor.hidden)

    def installed(self, ext):
        return os.path.isfile(os.path.join(self.home, ".orrery", "extensions", ext, "orrery.toml"))

    def close(self):
        try:
            self.tui.proc.terminate(force=True)
        except Exception:
            pass


def done(out, exe, cols, fails, staged):
    r = Run(out, exe, "done", cols, fails, sources=staged)
    try:
        r.sees("Installed ratatui, openai-compat, builtin" if cols >= 60 else "Installed 3 defaults")
        r.sees("No provider yet", 40)
        r.check("all three are installed", all(r.installed(e) for e in ("ratatui", "openai-compat", "builtin")))
    finally:
        r.close()


def slow(out, exe, cols, fails, port):
    r = Run(out, exe, "slow", cols, fails, api=f"http://127.0.0.1:{port}")
    try:
        r.sees("Installing defaults · ratatui 1 of 3 · downloading" if cols >= 60 else "Installing ratatui 1/3")
        r.sees("· 3s")
        rows = [l for l in r.tui.text().splitlines() if "ratatui" in l]
        r.check("the line changes in place", len(rows) == 1)
        r.check("the cursor is hidden while it draws", r.tui.screen.cursor.hidden)
        r.sees("slow connection" if cols >= 60 else "· slow")
    finally:
        r.close()


def console_text(k32):
    """What the console this process is attached to shows."""
    k32.CreateFileW.restype = wintypes.HANDLE
    generic_read_write, share_read_write, open_existing = 0xC0000000, 3, 3
    handle = k32.CreateFileW("CONOUT$", generic_read_write, share_read_write, None, open_existing, 0, None)
    wide = ctypes.create_unicode_buffer(120 * 30)
    read = wintypes.DWORD(0)
    k32.ReadConsoleOutputCharacterW(wintypes.HANDLE(handle), wide, 120 * 30, wintypes.DWORD(0), ctypes.byref(read))
    k32.CloseHandle(wintypes.HANDLE(handle))
    return wide.value


def ctrl_c(out, exe, fails, port):
    """A real Ctrl+C event. `\\x03` written into a ConPTY reaches no process here,
    so `orrery` gets its own hidden console and this script attaches to send it."""
    d = os.path.join(out, "ctrl-c")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), GITHUB_TOKEN="fixture", ORRERY_GITHUB_API=f"http://127.0.0.1:{port}")
    for var in KEYS:
        env.pop(var, None)
    subprocess.run([exe, "trust", "grant", ws], env=env, capture_output=True, check=False)
    k32 = ctypes.windll.kernel32
    k32.SetConsoleCtrlHandler(None, False)
    info = subprocess.STARTUPINFO(dwFlags=subprocess.STARTF_USESHOWWINDOW, wShowWindow=0)
    proc = subprocess.Popen([exe, "--workspace", ws, "--state-dir", os.path.join(d, "state")], env=env, creationflags=subprocess.CREATE_NEW_CONSOLE, startupinfo=info)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  ctrl-c  {label}")
        if not ok:
            fails.append(f"ctrl-c: {label}")
            if detail:
                print(detail)

    try:
        time.sleep(3)
        k32.FreeConsole()
        attached = k32.AttachConsole(proc.pid)
        check("attached to its console", bool(attached))
        before = console_text(k32)
        check("the line is drawing", "ratatui 1 of 3" in before, before)
        k32.SetConsoleCtrlHandler(None, True)  # The event is for orrery, not this script.
        k32.GenerateConsoleCtrlEvent(0, 0)
        time.sleep(1)
        after = console_text(k32)
        check("it says it stopped", "Stopped. Run orrery to install the defaults." in after, after)
        code = proc.wait(timeout=10)
        check(f"it exits 130 (got {code})", code == 130)
        check("nothing is half placed", not os.path.exists(os.path.join(home, ".orrery", "extensions", "ratatui")))
    finally:
        k32.FreeConsole()
        k32.SetConsoleCtrlHandler(None, False)
        if proc.poll() is None:
            proc.kill()


def offline(out, exe, cols, fails):
    r = Run(out, exe, "offline", cols, fails, api="http://127.0.0.1:9")
    try:
        r.sees("Could not install the defaults: no network")
        r.sees("orrery install builtin")
        r.sees("Could not reach 127.0.0.1:9")
        r.exits(6)
    finally:
        r.close()


def one_failed(out, exe, cols, fails, staged):
    # A folder without openai-compat: the other two stay.
    partial = os.path.join(out, f"partial-{cols}")
    shutil.rmtree(partial, ignore_errors=True)
    for ext in ("ratatui", "builtin"):
        shutil.copytree(os.path.join(staged, ext), os.path.join(partial, ext))
    r = Run(out, exe, "one-failed", cols, fails, sources=partial.replace("\\", "/"))
    try:
        r.sees("Installed ratatui and builtin. Could not install openai-compat.")
        r.sees("orrery install openai-compat")
        r.exits(6)
        r.check("the other two stay", r.installed("ratatui") and r.installed("builtin"))
    finally:
        r.close()


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--out", default=None)
    a = ap.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-first-start-")
    os.makedirs(out, exist_ok=True)
    exe = os.path.join(out, "orrery-first-start.exe")
    shutil.copy2(a.bin, exe)
    staged = os.path.join(os.path.dirname(a.bin), "extensions").replace("\\", "/")
    port = silent_server()
    fails = []
    for cols in (80, 40):
        done(out, exe, cols, fails, staged)
        slow(out, exe, cols, fails, port)
        offline(out, exe, cols, fails)
        one_failed(out, exe, cols, fails, staged)
    ctrl_c(out, exe, fails, port)
    print(f"{len(fails)} failure(s); screens in {out}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
