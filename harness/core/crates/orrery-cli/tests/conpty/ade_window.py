"""`orrery --ade --window` opened for real, on a desktop of its own (plan 53 F4, decision 0152), Windows only.

The window is started on a separate, invisible Windows desktop (CreateDesktop), so it never takes the focus or
shows on the person's screen while they work. The check: the app starts, makes a top-level window with the ADE's
title and a usable size, stays up, and quits on WM_CLOSE (the agents' node keeps running; it is stopped with
`orrery node down` in the sandbox). Not checked: what the window draws inside. nsh presents through
DirectComposition, which Windows composes only on the visible desktop, so this script cannot see it; that needs
a person to open `orrery --ade --window`. No process is killed by
name; a process that does not quit is reported, then stopped by its own handle.

    python harness/core/crates/orrery-cli/tests/conpty/ade_window.py --bin <target>/debug/orrery.exe [--png out.png]

Each check prints PASS / FAIL; the exit code is the number of failures.
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import os
import shutil
import subprocess
import sys
import tempfile
import time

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
param([long]$Hwnd, [string]$Out)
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
    $all = $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    "descendants: $($all.Count)" | Out-File $log -Append
    foreach ($e in $all) { try { $n = $e.Current.Name; $t = $e.Current.ControlType.ProgrammaticName; if ($n) { $names.Add($n) } elseif ($names.Count -lt 1) { "unnamed $t" | Out-File $log -Append } } catch {} }
    if ($names.Count -gt 3) { break }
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


def read_names(desktop_name, hwnd, out, env):
    """The names UI Automation reads in window `hwnd`, by a reader started on desktop `desktop_name`."""
    script = os.path.join(out, "uia_reader.ps1")
    result = os.path.join(out, "uia_names.txt")
    with open(script, "w", encoding="utf-8") as f:
        f.write(UIA_READER)
    si = STARTUPINFOW()
    si.cb = ctypes.sizeof(si)
    si.lpDesktop = f"WinSta0\\{desktop_name}"
    pi = PROCESS_INFORMATION()
    cmd = ctypes.create_unicode_buffer(
        f'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{script}" -Hwnd {int(hwnd or 0)} -Out "{result}"')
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


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True, help="the built orrery.exe; orrery-app.exe must sit beside it")
    ap.add_argument("--png", help="also save what the window drew")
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
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"))
    for var in ("ORRERY_ENDPOINT", "ORRERY_HOME", "ORRERY_NODE", "ORRERY_WORKSPACE"):
        env.pop(var, None)
    exe = os.path.join(bindir, "orrery.exe")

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
            # What it draws inside is not checked here: nsh presents through DirectComposition, which Windows
            # composes only on the desktop the person sees, so a picture taken on this invisible desktop shows the
            # frame and an empty client area whatever the app drew. Seeing the content needs a visible window.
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
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
