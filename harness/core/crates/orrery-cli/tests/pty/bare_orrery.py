#!/usr/bin/env python3
"""Bare `orrery` in a real terminal on Unix (Linux, macOS): the first run installs
the defaults, then the client draws and answers a fixture turn. The hang this
guards: `orrery-ratatui` stopped by the kernel (state T) with nothing drawn.

    cargo xtask dev-extensions --shipped --no-install
    python3 harness/core/crates/orrery-cli/tests/pty/bare_orrery.py --bin <target>/debug/orrery

Standard library only, fixture provider only, a throwaway home. Each check prints
PASS / FAIL; the exit code is the number of failures. The ConPTY scripts beside
this folder are the Windows half.
"""
import argparse
import fcntl
import os
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), *[".."] * 6))
STREAM = os.path.join(REPO, "harness", "clients", "conformance", "streams", "text-turn.jsonl")
TAIL = "three crates: proto, provider and kernel."
ANSI = re.compile(rb"\x1b\[[0-9;?<>=]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[=>78()][0-9A-B]?")

failures = 0


def check(name, ok, detail=""):
    global failures
    failures += 0 if ok else 1
    print(f"{'PASS' if ok else 'FAIL'}: {name}{'' if ok else f' ({detail})'}", flush=True)


class Tui:
    def __init__(self, args, env, cwd):
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(cwd)
            os.execve(args[0], args, env)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", 32, 110, 0, 0))
        self.out = b""

    def pump(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select([self.fd], [], [], 0.05)
            if ready:
                try:
                    self.out += os.read(self.fd, 65536)
                except OSError:
                    return

    def flat(self):
        # The cells are written in runs: compare without styles or spaces.
        return ANSI.sub(b"", self.out).decode("utf-8", "replace").replace(" ", "")

    def wait_for(self, needle, seconds):
        want = needle.replace(" ", "")
        end = time.time() + seconds
        while time.time() < end:
            self.pump(0.2)
            if want in self.flat():
                return True
        return False

    def stopped_children(self):
        rows = subprocess.run(
            ["ps", "-o", "pid=,stat=,comm=", "-A"], capture_output=True, text=True
        ).stdout.splitlines()
        return [r.strip() for r in rows if "orrery" in r and r.split()[1].startswith("T")]

    def kill(self):
        # By the pid this script started, and the session it leads.
        for target in (-self.pid, self.pid):
            try:
                os.kill(target, signal.SIGKILL)
            except OSError:
                pass


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", required=True)
    args = parser.parse_args()
    binary = os.path.abspath(args.bin)
    sources = os.path.join(os.path.dirname(binary), "extensions")
    if not os.path.isdir(sources):
        sys.exit(f"{sources} is missing: run `cargo xtask dev-extensions --shipped --no-install`")

    with tempfile.TemporaryDirectory() as tmp:
        home = os.path.join(tmp, "home")
        work = os.path.join(tmp, "work")
        os.makedirs(home)
        os.makedirs(work)
        with open(os.path.join(home, "config.toml"), "w") as f:
            f.write(f'[registry]\nextensionSources = ["{sources}"]\n')
        env = {k: v for k, v in os.environ.items() if not k.endswith("_API_KEY")}
        env.update(ORRERY_HOME=home, HOME=tmp, TERM="xterm-256color")

        tui = Tui([binary, "--provider", f"fixture:{STREAM}"], env, work)
        try:
            tui.pump(8)
            check("the first run installed ratatui", os.path.isdir(os.path.join(home, "extensions", "ratatui")))
            stopped = tui.stopped_children()
            check("no orrery process is stopped by the kernel", not stopped, str(stopped))
            drawn = len(ANSI.sub(b"", tui.out).strip())
            check("the client drew", drawn > 200, f"{drawn} bytes of text")
            os.write(tui.fd, b"say something\r")
            check("a fixture turn answers", tui.wait_for(TAIL, 20), tui.flat()[-300:])
        finally:
            tui.kill()

        # The same machine down a pipe: no terminal, so no client, and no hang.
        run = subprocess.run(
            [binary, "run", "-p", "hi", "--provider", f"fixture:{STREAM}"],
            env=env, cwd=work, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=60,
        )
        check("`orrery run -p` answers", TAIL in run.stdout, run.stderr[-300:])

    print(f"{failures} failure(s)")
    sys.exit(failures)


if __name__ == "__main__":
    main()
