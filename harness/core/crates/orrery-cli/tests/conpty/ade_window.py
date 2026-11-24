"""`orrery --ade --window` opened for real, on a desktop of its own (plan 53 F4, decision 0152), Windows only.

The window is started on a separate, invisible Windows desktop (CreateDesktop), so it never takes the focus or
shows on the person's screen while they work. The check: the app starts, makes a top-level window with the ADE's
title and a usable size, stays up, and quits on WM_CLOSE (the agents' node keeps running; it is stopped with
`orrery node down` in the sandbox). What it draws is read twice: by UI Automation (the shell's text and
buttons) and from its pixels (PrintWindow): light text, one line per cell row. No process is killed by
name; a process that does not quit is reported, then stopped by its own handle.

    python harness/core/crates/orrery-cli/tests/conpty/ade_window.py --bin <target>/debug/orrery.exe [--png out.png] [--popup] [--keys]

`--popup` also links Performance and checks its line and popup in the window (decision 0160).
`--keys` also checks the leader key in the window (decision 0146 §3), set to alt+o in the sandbox.

Each check prints PASS / FAIL; the exit code is the number of failures.
"""
import argparse
import base64
import ctypes
import ctypes.wintypes as wt
import os
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ade  # noqa: E402  (the node client and the test launcher)

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)

GENERIC_ALL = 0x10000000
WM_CLOSE = 0x0010
PW_RENDERFULLCONTENT = 0x00000002


class STARTUPINFOW(ctypes.Structure):
    _fields_ = [("cb", wt.DWORD), ("lpReserved", wt.LPWSTR), ("lpDesktop", wt.LPWSTR), ("lpTitle", wt.LPWSTR),
                ("dwX", wt.DWORD), ("dwY", wt.DWORD), ("dwXSize", wt.DWORD), ("dwYSize", wt.DWORD),
                ("dwXCountChars", wt.DWORD), ("dwYCountChars", wt.DWORD), ("dwFillAttribute", wt.DWORD),
                ("dwFlags", wt.DWORD), ("wShowWindow", wt.WORD), ("cbReserved2", wt.WORD),
                ("lpReserved2", ctypes.c_void_p), ("hStdInput", wt.HANDLE), ("hStdOutput", wt.HANDLE),
                ("hStdError", wt.HANDLE)]


class PROCESS_INFORMATION(ctypes.Structure):
    _fields_ = [("hProcess", wt.HANDLE), ("hThread", wt.HANDLE), ("dwProcessId", wt.DWORD), ("dwThreadId", wt.DWORD)]


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [("biSize", wt.DWORD), ("biWidth", wt.LONG), ("biHeight", wt.LONG), ("biPlanes", wt.WORD),
                ("biBitCount", wt.WORD), ("biCompression", wt.DWORD), ("biSizeImage", wt.DWORD),
                ("biXPelsPerMeter", wt.LONG), ("biYPelsPerMeter", wt.LONG), ("biClrUsed", wt.DWORD),
                ("biClrImportant", wt.DWORD)]


user32.CreateDesktopW.restype = wt.HANDLE
user32.CreateDesktopW.argtypes = [wt.LPCWSTR, wt.LPCWSTR, ctypes.c_void_p, wt.DWORD, wt.DWORD, ctypes.c_void_p]
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
user32.EnumDesktopWindows.argtypes = [wt.HANDLE, EnumProc, wt.LPARAM]


def windows_of(desktop, pid):
    found = []

    def each(hwnd, _):
        owner = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            n = user32.GetWindowTextLengthW(hwnd)
            buf = ctypes.create_unicode_buffer(n + 1)
            user32.GetWindowTextW(hwnd, buf, n + 1)
            found.append((hwnd, buf.value))
        return True

    user32.EnumDesktopWindows(desktop, EnumProc(each), 0)
    return found


def picture(hwnd):
    """PrintWindow into a 32-bit DIB: (width, height, distinct colours sampled)."""
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    w, h = r.right - r.left, r.bottom - r.top
    if w <= 0 or h <= 0:
        return w, h, 0, b""
    screen = user32.GetDC(None)
    dc = gdi32.CreateCompatibleDC(screen)
    bmp = gdi32.CreateCompatibleBitmap(screen, w, h)
    gdi32.SelectObject(dc, bmp)
    user32.PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT)
    info = BITMAPINFOHEADER(ctypes.sizeof(BITMAPINFOHEADER), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
    buf = ctypes.create_string_buffer(w * h * 4)
    gdi32.GetDIBits(dc, bmp, 0, h, buf, ctypes.byref(info), 0)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(dc)
    user32.ReleaseDC(None, screen)
    raw = buf.raw
    colours = {raw[i:i + 3] for i in range(0, len(raw), 4 * 97)}
    return w, h, len(colours), raw


def save_png(path, w, h, raw):
    import struct
    import zlib
    rows = b"".join(b"\x00" + bytes(x for i in range(y * w * 4, (y + 1) * w * 4, 4) for x in (raw[i + 2], raw[i + 1], raw[i]))
                    for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b""))


def client_box(hwnd):
    """The client area inside the window's picture: (left, top, width, height) in pixels."""
    r, c, p = wt.RECT(), wt.RECT(), wt.POINT(0, 0)
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    user32.GetClientRect(hwnd, ctypes.byref(c))
    user32.ClientToScreen(hwnd, ctypes.byref(p))
    return p.x - r.left, p.y - r.top, c.right, c.bottom


def ink_rows(w, raw, box, light=0.75):
    """Rows of the client area's upper half (the title bar and the first run's panel) holding text in the
    board's ink (luminance > `light`: the default text, not the muted grey), as runs of consecutive rows:
    [(first, last)], and the count of such pixels. Near-black default text gives none; rows drawn over each
    other give a run taller than one line. A row counts from 6 such pixels: the panel's 1-pixel border, light
    too, crosses every row with 2."""
    left, top, cw, ch = box
    runs, count, start = [], 0, None
    for y in range(top, top + ch // 2):
        n = 0
        for x in range(left, left + cw):
            i = (y * w + x) * 4
            b, g, r = raw[i], raw[i + 1], raw[i + 2]
            if (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255 > light:
                n += 1
        count += n
        if n >= 6 and start is None:
            start = y
        elif n < 6 and start is not None:
            runs.append((start, y - 1))
            start = None
    if start is not None:
        runs.append((start, top + ch // 2 - 1))
    return runs, count


ChildProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)


def children(hwnd):
    """Every child window: (class, text). The views nsh mounts as native children show here."""
    found = []

    def each(child, _):
        cls = ctypes.create_unicode_buffer(256)
        user32.GetClassNameW(child, cls, 256)
        n = user32.GetWindowTextLengthW(child)
        txt = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(child, txt, n + 1)
        found.append((cls.value, txt.value))
        return True

    user32.EnumChildWindows(hwnd, ChildProc(each), 0)
    return found


UIA_READER = r"""
param([long]$Hwnd, [string]$Out, [string]$Want = "")
$log = "$Out.log"
try {
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$names = New-Object System.Collections.Generic.List[string]
"reader on hwnd $Hwnd" | Out-File $log
$deadline = (Get-Date).AddSeconds(30)
while ((Get-Date) -lt $deadline) {
  $win = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$Hwnd)
  if ($win) {
    if (-not $seen) { "window found: $($win.Current.Name) class=$($win.Current.ClassName)" | Out-File $log -Append; $seen = $true }
    if ($Want) { $names.Clear() }
    $all = $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    "descendants: $($all.Count)" | Out-File $log -Append
    foreach ($e in $all) { try { $n = $e.Current.Name; $t = $e.Current.ControlType.ProgrammaticName; if ($n) { $names.Add($n) } elseif ($names.Count -lt 1) { "unnamed $t" | Out-File $log -Append } } catch {} }
    if ($Want) { if (@($names | Where-Object { $_.Contains($Want) }).Count -gt 0) { break } }
    elseif ($names.Count -gt 3) { break }
  }
  Start-Sleep -Milliseconds 500
}
"names: $($names.Count)" | Out-File $log -Append
[System.IO.File]::WriteAllLines($Out, $names)
} catch { "error: $_" | Out-File $log -Append }
"""


def pid_of(hwnd):
    pid = wt.DWORD()
    user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    return pid.value


def read_names(desktop_name, hwnd, out, env, want=""):
    """The names UI Automation reads in window `hwnd`, by a reader started on desktop `desktop_name`; with `want`,
    read again until one holds it (30 s at most), else a single read."""
    script = os.path.join(out, "uia_reader.ps1")
    result = os.path.join(out, "uia_names.txt")
    with open(script, "w", encoding="utf-8") as f:
        f.write(UIA_READER)
    for old in (result, result + ".log"):
        if os.path.exists(old):
            os.remove(old)
    si = STARTUPINFOW()
    si.cb = ctypes.sizeof(si)
    si.lpDesktop = f"WinSta0\\{desktop_name}"
    pi = PROCESS_INFORMATION()
    cmd = ctypes.create_unicode_buffer(
        f'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{script}" -Hwnd {int(hwnd or 0)} -Out "{result}"'
        + (f' -Want "{want}"' if want else ""))
    if not kernel32.CreateProcessW(None, cmd, None, None, False, 0x08000000, None, out, ctypes.byref(si), ctypes.byref(pi)):
        return []
    try:
        if kernel32.WaitForSingleObject(pi.hProcess, 60000) == 0x102:
            kernel32.TerminateProcess(pi.hProcess, 1)  # this reader only, by its own handle
    finally:
        kernel32.CloseHandle(pi.hProcess)
        kernel32.CloseHandle(pi.hThread)
    if os.path.exists(result + ".log"):
        with open(result + ".log", encoding="utf-16", errors="replace") as f:
            print("      reader: " + " | ".join(l.strip() for l in f if l.strip()))
    if not os.path.exists(result):
        return []
    with open(result, encoding="utf-8-sig", errors="replace") as f:
        return [l.strip() for l in f if l.strip()]


def ours(bindir, name=""):
    """PIDs of the processes running an executable from `bindir` (and named `name`, when given): no PowerShell."""
    psapi = ctypes.WinDLL("psapi")
    arr = (wt.DWORD * 4096)()
    got = wt.DWORD()
    psapi.EnumProcesses(ctypes.byref(arr), ctypes.sizeof(arr), ctypes.byref(got))
    found = []
    for pid in arr[: got.value // ctypes.sizeof(wt.DWORD)]:
        h = kernel32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            continue
        buf = ctypes.create_unicode_buffer(1024)
        size = wt.DWORD(1024)
        if kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)):
            path = buf.value
            if path.lower().startswith(bindir.lower()) and (not name or path.lower().endswith(name.lower())):
                found.append((pid, path))
        kernel32.CloseHandle(h)
    return found


def stop(pid):
    """Stop this one PID (PROCESS_TERMINATE), after `ours` checked its path."""
    h = kernel32.OpenProcess(0x0001, False, pid)
    if h:
        kernel32.TerminateProcess(h, 1)
        kernel32.CloseHandle(h)


TYPED = "typed-in-the-window"


def typing(hwnd, exe, env, check, text=None, label="typing in the window reaches the agent"):
    """Enter starts the linked echo agent; then what is typed into the window reaches its terminal (read back
    from the node): the window's own nsh Terminal takes the keys, unlike the terminal client."""
    WM_KEYDOWN, WM_KEYUP, WM_CHAR, VK_RETURN = 0x0100, 0x0101, 0x0102, 0x0D

    def enter():
        user32.PostMessageW(hwnd, WM_KEYDOWN, VK_RETURN, 0x001C0001)
        user32.PostMessageW(hwnd, WM_CHAR, 0x0D, 0x001C0001)
        user32.PostMessageW(hwnd, WM_KEYUP, VK_RETURN, 0xC01C0001)

    # `text`: a second pass, after the screens: the agent is running and must have the keys back.
    first = text is None
    text = text or TYPED
    if first:
        enter()
    c = ade.Stdio(exe, env)
    try:
        tid, end = None, time.time() + 30
        while time.time() < end and not tid:
            time.sleep(0.5)
            listed = c.ask({"t": "terminal.list", "id": f"l{int(time.time() * 10)}"}) or {}
            ts = (listed.get("value") or {}).get("terminals") or []
            tid = ts[0]["terminal"] if ts else None
        if first:
            check("Enter in the window starts the agent", bool(tid), "no terminal on the node within 30 s")
        if not tid:
            return
        time.sleep(3 if first else 1)
        for ch in f"echo {text}":
            user32.PostMessageW(hwnd, WM_CHAR, ord(ch), 1)
            time.sleep(0.03)
        enter()
        time.sleep(2)
        c.send({"t": "terminal.attach", "id": "a1", "terminal": tid})
        seen, end = b"", time.time() + 10
        while time.time() < end and seen.count(text.encode()) < 2:
            m = c.next(lambda m: m.get("terminal") == tid and m.get("t") == "terminal.output", 1)
            if m:
                seen += base64.b64decode(m["data"])
        # The shell echoes the line, then runs it: the text twice.
        check(label, seen.count(text.encode()) >= 2, seen[-300:])
    finally:
        c.close()


def link_performance(exe, env, ws, out, check):
    """Performance linked from a copy, as `ade.places` does it: no build output lands in the repository."""
    perf = os.path.join(out, "performance")
    shutil.copytree(os.path.join(ade.REPO, "harness", "extensions", "views", "performance"), perf,
                    ignore=shutil.ignore_patterns("target", "*.wasm"))
    shutil.copy2(os.path.join(ade.REPO, "rust-toolchain.toml"), perf)
    view_crate = os.path.join(ade.REPO, "harness", "core", "crates", "orrery-view").replace("\\", "/")
    toml = os.path.join(perf, "Cargo.toml")
    with open(toml, encoding="utf-8") as f:
        text = f.read().replace('path = "../../../core/crates/orrery-view"', f'path = "{view_crate}"')
    with open(toml, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    linked = subprocess.run([exe, "ext", "dev", perf, "--yes"], env=env, cwd=ws, capture_output=True, text=True)
    check("ext dev links Performance", linked.returncode == 0, linked.stdout[-500:] + linked.stderr[-1500:])


user32.GetParent.restype = wt.HWND
user32.ChildWindowFromPointEx.restype = wt.HWND
user32.ChildWindowFromPointEx.argtypes = [wt.HWND, wt.POINT, wt.UINT]
user32.MapWindowPoints.argtypes = [wt.HWND, wt.HWND, ctypes.POINTER(wt.POINT), wt.UINT]


def press(hwnd, x, y):
    """A left press and release at (x, y) of `hwnd`'s client area, posted to the child window under it, as the
    mouse would reach it."""
    WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP, CWP_SKIPINVISIBLE = 0x0200, 0x0201, 0x0202, 0x0001
    target = user32.ChildWindowFromPointEx(hwnd, wt.POINT(x, y), CWP_SKIPINVISIBLE) or hwnd
    p = wt.POINT(x, y)
    user32.MapWindowPoints(hwnd, target, ctypes.byref(p), 1)
    at = (p.y & 0xFFFF) << 16 | (p.x & 0xFFFF)
    user32.PostMessageW(target, WM_MOUSEMOVE, 0, at)
    user32.PostMessageW(target, WM_LBUTTONDOWN, 1, at)
    time.sleep(0.1)
    user32.PostMessageW(target, WM_LBUTTONUP, 0, at)


def footer_line(hwnd):
    """Performance's line: the visible direct child one cell row tall and wider than half the window, as its
    middle point in the main window's client pixels; None before it shows."""
    line = round(16 * (user32.GetDpiForWindow(hwnd) or 96) / 96)
    c = wt.RECT()
    user32.GetClientRect(hwnd, ctypes.byref(c))
    found = []

    def each(child, _):
        r = wt.RECT()
        if user32.GetParent(child) == hwnd and user32.IsWindowVisible(child) and user32.GetWindowRect(child, ctypes.byref(r)):
            pts = (wt.POINT * 2)(wt.POINT(r.left, r.top), wt.POINT(r.right, r.bottom))
            user32.MapWindowPoints(None, hwnd, pts, 2)
            w, h = pts[1].x - pts[0].x, pts[1].y - pts[0].y
            if abs(h - line) <= 1 and w > c.right // 2:
                found.append(((pts[0].x + pts[1].x) // 2, (pts[0].y + pts[1].y) // 2))
        return True

    user32.EnumChildWindows(hwnd, ChildProc(each), 0)
    return max(found, key=lambda p: p[1]) if found else None


def popup(hwnd, desktop_name, out, env, png, check):
    """The footer and the popup in the window (decision 0160): Performance's line is drawn; a press on it opens
    the popup; `esc` closes it; opened again, a press outside closes it."""
    WM_KEYDOWN, WM_KEYUP, VK_ESCAPE = 0x0100, 0x0101, 0x1B
    at, end = None, time.time() + 60
    while time.time() < end and not at:
        at = footer_line(hwnd)
        time.sleep(0.5)
    check("popup: Performance's line is a row of its own", bool(at), "no one-row child window within 60 s")
    if not at:
        return
    # Changes, a JSX view: a child window of its own, taller than a row.
    tall = []

    def each(child, _):
        r = wt.RECT()
        if user32.GetParent(child) == hwnd and user32.IsWindowVisible(child) and user32.GetWindowRect(child, ctypes.byref(r)):
            tall.append(r.bottom - r.top)
        return True

    user32.EnumChildWindows(hwnd, ChildProc(each), 0)
    check("popup: a pane's view is a child window too", any(h > 64 for h in tall), str(tall))
    names = read_names(desktop_name, hwnd, out, env, "Performance")
    check("popup: the line shows Performance (UI Automation)", any("Performance" in n for n in names), names[:40])

    def opened():
        press(hwnd, *at)
        return any("Orrery uses" in n for n in read_names(desktop_name, hwnd, out, env, "Orrery uses"))

    def closed():
        time.sleep(1.5)
        return not any("Orrery uses" in n for n in read_names(desktop_name, hwnd, out, env))

    check("popup: a press on the line opens it", opened())
    if png:
        w, h, _, raw = picture(hwnd)
        if raw:
            shot = os.path.splitext(png)[0] + "-popup.png"
            save_png(shot, w, h, raw)
            print(f"      saved {shot}")
    user32.PostMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE, 0x00010001)
    user32.PostMessageW(hwnd, WM_KEYUP, VK_ESCAPE, 0xC0010001)
    check("popup: esc closes it", closed())
    check("popup: a press on the line opens it again", opened())
    # The window's top-left corner: the popup is centred, never there.
    cell = round(16 * (user32.GetDpiForWindow(hwnd) or 96) / 96)
    press(hwnd, cell, cell * 3)
    check("popup: a press outside closes it", closed())


def keys(hwnd, desktop_name, out, env, exe, check):
    """The leader in the window (decision 0146 §3): leader e opens Extensions, esc closes it, leader t opens New
    agent. The sandbox's leader is alt+o: a posted key carries alt in its message, while ctrl lives only in the
    thread's key state, which a posted key never sets."""
    WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, ALT = 0x0100, 0x0101, 0x0104, 0x0105, 1 << 29

    def key(vk, down=WM_KEYDOWN, up=WM_KEYUP, bits=0):
        lp = 1 | (user32.MapVirtualKeyW(vk, 0) << 16) | bits
        user32.PostMessageW(hwnd, down, vk, lp)
        user32.PostMessageW(hwnd, up, vk, lp | 0xC0000000)
        time.sleep(0.2)

    def leader(ch):
        key(ord("O"), WM_SYSKEYDOWN, WM_SYSKEYUP, ALT)
        key(ord(ch.upper()))

    def shows(text):
        return any(text in n for n in read_names(desktop_name, hwnd, out, env, text))

    left = []

    def gone(text):
        time.sleep(1.5)
        left[:] = [n for n in read_names(desktop_name, hwnd, out, env) if text in n]
        return not left

    leader("e")
    # Its tabs: only the Extensions screen names "Orrery agent".
    check("keys: leader e opens Extensions", shows("Orrery agent"))
    key(0x1B)
    check("keys: esc closes Extensions", gone("Orrery agent"), left)
    leader("t")
    # Only the agent panel offers "Other command…"; the title bar's "+ New agent" is always there.
    check("keys: leader t opens New agent", shows("Other command"))
    key(0x1B)
    check("keys: esc closes New agent", gone("Other command"), left)

    def esc_closes(ch):
        """A screen with no field of its own: what the window reads changes when `esc` closes it."""
        leader(ch)
        time.sleep(1.5)
        before = set(read_names(desktop_name, hwnd, out, env))
        key(0x1B)
        time.sleep(1.5)
        return before != set(read_names(desktop_name, hwnd, out, env))

    check("keys: esc closes Machines", esc_closes("m"))
    check("keys: esc closes Quit", esc_closes("q"))
    typing(hwnd, exe, env, check, "back-with-the-agent", "keys: after the screens the agent has the keys again")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True, help="the built orrery.exe; orrery-app.exe must sit beside it")
    ap.add_argument("--png", help="also save what the window drew (and, with --popup, <png>-popup.png)")
    ap.add_argument("--popup", action="store_true",
                    help="also check Performance's line and its popup (builds Performance: a few minutes)")
    ap.add_argument("--keys", action="store_true", help="also check the leader key (set to alt+o in the sandbox)")
    args = ap.parse_args()
    fails = []

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  window: {label}")
        if not ok:
            fails.append(label)
            if detail:
                print(f"      {detail}")

    out = tempfile.mkdtemp(prefix="orrery-ade-window-")
    bindir = os.path.join(out, "bin")
    os.makedirs(bindir)
    src = os.path.dirname(os.path.abspath(args.bin))
    for name in ("orrery.exe", "orrery-app.exe"):
        shutil.copy2(os.path.join(src, name), bindir)
    home, ws = os.path.join(out, "home"), os.path.join(out, "ws")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws):
        os.makedirs(p)
    # APPDATA too: the old ADE's database is looked for there (decision 0159), and a test never reads a person's.
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"),
               APPDATA=os.path.join(home, "AppData", "Roaming"))
    os.makedirs(env["APPDATA"])
    if args.keys:
        with open(os.path.join(home, ".orrery", "config-ade.toml"), "w", encoding="utf-8") as f:
            f.write('[keys]\nleader = "alt+o"\n')
    for var in ("ORRERY_ENDPOINT", "ORRERY_HOME", "ORRERY_NODE", "ORRERY_WORKSPACE"):
        env.pop(var, None)
    exe = os.path.join(bindir, "orrery.exe")
    # An interactive test agent to type into (ade.py's echo launcher), linked before the window opens.
    launcher = os.path.join(out, "echo-agent")
    os.makedirs(launcher)
    with open(os.path.join(launcher, "orrery.toml"), "w", encoding="utf-8") as f:
        f.write(ade.LAUNCHER)
    linked = subprocess.run([exe, "ext", "dev", launcher, "--yes"], env=env, cwd=ws, capture_output=True, text=True)
    check("ext dev links the test agent", linked.returncode == 0, linked.stderr[-400:])
    if args.popup:
        # The person's toolchain and crate cache: a sandbox home of its own made rustup install a whole one.
        real = os.path.expanduser("~")
        env.setdefault("RUSTUP_HOME", os.path.join(real, ".rustup"))
        env.setdefault("CARGO_HOME", os.path.join(real, ".cargo"))
        link_performance(exe, env, ws, out, check)
        # A JSX view in the right pane: under the popup it is cut away where the frame is.
        linked = subprocess.run([exe, "ext", "dev", ade.CHANGES, "--yes"], env=env, cwd=ws, capture_output=True, text=True)
        check("ext dev links Changes", linked.returncode == 0, linked.stderr[-400:])

    name = f"orrery-ade-test-{os.getpid()}"
    desktop = user32.CreateDesktopW(name, None, None, 0, GENERIC_ALL, None)
    check("a desktop of its own is made", bool(desktop), ctypes.get_last_error())
    if not desktop:
        sys.exit(len(fails))
    block = "".join(f"{k}={v}\0" for k, v in env.items()) + "\0"
    si = STARTUPINFOW()
    si.cb = ctypes.sizeof(si)
    si.lpDesktop = f"WinSta0\\{name}"
    pi = PROCESS_INFORMATION()
    cmd = ctypes.create_unicode_buffer(f'"{exe}" --ade --window')
    CREATE_UNICODE_ENVIRONMENT, CREATE_NO_WINDOW = 0x400, 0x08000000
    ok = kernel32.CreateProcessW(None, cmd, None, None, False, CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                                 ctypes.create_unicode_buffer(block), ws, ctypes.byref(si), ctypes.byref(pi))
    check("orrery --ade --window starts", bool(ok), ctypes.get_last_error())
    if not ok:
        sys.exit(len(fails))
    try:
        # `orrery --ade` starts the node and then `orrery-app`, a child: find the window by any process.
        # The main window is the titled one; the tray keeps small untitled helpers of its own.
        deadline, wins = time.time() + 60, []
        while time.time() < deadline and not wins:
            time.sleep(0.5)
            for pid, _ in ours(bindir):
                wins += [w for w in windows_of(desktop, pid) if w[1]]
        check("a top-level window appears", bool(wins), "no visible window on the test desktop within 60 s")
        if wins:
            hwnd, title = wins[0]
            check("its title names Orrery", "orrery" in title.lower(), repr(title))
            time.sleep(4)
            kids = children(hwnd)
            print(f"      child windows: {len(kids)}; classes: {sorted({c for c, _ in kids})[:8]}; texts: {[t for _, t in kids if t][:8]}")
            w, h, colours, raw = picture(hwnd)
            check(f"it has a usable size ({w}x{h})", w > 300 and h > 200)
            # What it draws: readable text, one line per 16-point cell row (the shell's layout).
            if raw:
                line = 16 * (user32.GetDpiForWindow(hwnd) or 96) / 96
                runs, count = ink_rows(w, raw, client_box(hwnd))
                check("its text is light on the dark background", count > 400 and len(runs) >= 5,
                      f"{count} light pixels in {len(runs)} rows")
                tall = [(a, b) for a, b in runs if b - a + 1 > line * 1.2]
                check("no two text rows draw over each other", not tall,
                      f"rows taller than one {line:.0f}-pixel line: {tall[:6]}")
            # What it shows, read as a screen reader reads it: UI Automation, from a reader on the same desktop
            # (UIA does not cross desktops), so the shell's text and buttons are checked without any pixels.
            names = read_names(name, hwnd, out, env)
            check("the window shows the first run's question (UI Automation)", any("Start an agent" in n for n in names),
                  names[:40])
            for want in ("New agent", "Extensions", "Machines"):
                check(f"its title bar has {want}", any(want in n for n in names), names[:40])
            if args.png and raw:
                save_png(args.png, w, h, raw)
                print(f"      saved {args.png}")
            typing(hwnd, exe, env, check)
            if args.keys:
                keys(hwnd, name, out, env, exe, check)
            if args.popup:
                popup(hwnd, name, out, env, args.png, check)
            alive = kernel32.WaitForSingleObject(pi.hProcess, 0) == 0x102
            check("it stays up", alive)
            user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
            gone, quit_ok = time.time() + 20, False
            while time.time() < gone:
                if not ours(bindir, "orrery-app.exe"):
                    quit_ok = True
                    break
                time.sleep(0.5)
            check("WM_CLOSE closes it", quit_ok)
    finally:
        if kernel32.WaitForSingleObject(pi.hProcess, 3000) == 0x102:
            print("      the launcher did not end: stopping it by its own handle")
            kernel32.TerminateProcess(pi.hProcess, 1)
        kernel32.CloseHandle(pi.hProcess)
        kernel32.CloseHandle(pi.hThread)
        subprocess.run([exe, "node", "down"], env=env, capture_output=True)
        # Anything of ours still running from the copied bin folder, by PID, after checking its path.
        for pid, path in ours(bindir):
            print(f"      stopping leftover {path} (pid {pid})")
            stop(pid)
        user32.CloseDesktop(desktop)
    print(f"\n{len(fails)} failed")
    ade.tidy(out, fails)
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
