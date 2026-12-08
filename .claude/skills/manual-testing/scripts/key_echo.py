"""A stand-in agent for checklists/desktop-terminal.md: it sets the terminal modes an agent sets and prints every
byte it receives, one read per line, as hex and as text, on its screen and in a log.

    python key_echo.py [--claude] [--codex] [--mouse | --mouse-all] [--log PATH]

--claude     bracketed paste, focus reports; the key `c` (or a paste holding OSC52) makes it copy "key_echo copy" with OSC 52, as Claude Code does
--codex      alternate screen, bracketed paste, and the kitty keyboard query (`CSI ? u`), as Codex does
--mouse      SGR mouse reports of presses (`?1000h ?1006h`); --mouse-all every move too (`?1003h`)
--log        where reads are appended (default: key_echo.log in the temp folder)

`q` quits and puts every mode back. Ctrl+C is read as a byte (0x03), never a signal.
Limits: Windows reads through the console in virtual-terminal input mode; elsewhere through a raw tty. It answers
nothing (no cursor report, no kitty flags): an agent that waits for an answer behaves as with a plain terminal.
"""
import argparse
import os
import sys
import tempfile

ap = argparse.ArgumentParser()
ap.add_argument("--claude", action="store_true")
ap.add_argument("--codex", action="store_true")
ap.add_argument("--mouse", action="store_true")
ap.add_argument("--mouse-all", action="store_true")
ap.add_argument("--log", default=os.path.join(tempfile.gettempdir(), "key_echo.log"))
a = ap.parse_args()

on, off = [], []
if a.claude or a.codex:
    on.append("\x1b[?2004h"); off.append("\x1b[?2004l")
if a.claude:
    on.append("\x1b[?1004h"); off.append("\x1b[?1004l")
if a.codex:
    on += ["\x1b[?1049h", "\x1b[?u"]; off.append("\x1b[?1049l")
if a.mouse or a.mouse_all:
    on += ["\x1b[?1003h" if a.mouse_all else "\x1b[?1000h", "\x1b[?1006h"]
    off += ["\x1b[?1006l", "\x1b[?1003l" if a.mouse_all else "\x1b[?1000l"]


def raw():
    """Puts stdin in raw mode; returns how to put it back."""
    if os.name == "nt":
        import ctypes
        k = ctypes.windll.kernel32
        h = k.GetStdHandle(-10)
        mode = ctypes.c_uint32()
        k.GetConsoleMode(h, ctypes.byref(mode))
        k.SetConsoleCP(65001)
        # Virtual-terminal input; no line input, echo or Ctrl+C processing.
        k.SetConsoleMode(h, 0x0200)
        out = k.GetStdHandle(-11)
        omode = ctypes.c_uint32()
        k.GetConsoleMode(out, ctypes.byref(omode))
        k.SetConsoleMode(out, omode.value | 0x0004)
        return lambda: k.SetConsoleMode(h, mode.value)
    import termios
    import tty
    old = termios.tcgetattr(0)
    tty.setraw(0)
    return lambda: termios.tcsetattr(0, termios.TCSADRAIN, old)


def say(s):
    sys.stdout.write(s)
    sys.stdout.flush()


restore = raw()
say("".join(on))
say(f"key_echo: {' '.join(k for k in ('claude', 'codex', 'mouse', 'mouse_all') if getattr(a, k)) or 'plain'}; q quits\r\n")
log = open(a.log, "a", encoding="utf-8")
log.write("--- start " + " ".join(sys.argv[1:]) + "\n")
try:
    while True:
        b = os.read(0, 4096)
        if not b:
            break
        line = f"{b.hex(' ')}  {b.decode('utf-8', 'replace')!r}"
        log.write(line + "\n")
        log.flush()
        say(line + "\r\n")
        if b == b"q":
            break
        if a.claude and (b == b"c" or b"OSC52" in b):
            import base64
            say("\x1b]52;c;" + base64.b64encode(b"key_echo copy").decode() + "\x07")
finally:
    say("".join(off))
    restore()
    log.write("--- end\n")
