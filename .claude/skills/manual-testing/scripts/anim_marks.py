"""The animated mark in the real ratatui TUI, through ConPTY (plan 38 task 5).

ConPTY is not a terminal that shows images, so this checks what the client
*does*, not what a window shows:

  none    ORRERY_GRAPHICS=none   the pixel mark (half-blocks) at 100 columns,
                                 the 2-cell braille mark at 40; no image escape
  auto    (no override)          the startup probe: what ConPTY answers, how long
                                 the probe took, and that the TUI came up
  kitty   ORRERY_GRAPHICS=kitty  the Kitty escape at the banner box (c=16,r=8),
                                 the box left blank, frames while the agent thinks,
                                 the image deleted on exit
  sixel   ORRERY_GRAPHICS=sixel  the Sixel escape, never DECSDM (?80): it draws at the top left
  glyph   ORRERY_THEME=ansi-16   the definition's glyph instead of any sprite

Fixture provider only - no key, no paid call.

    pip install pywinpty pyte
    python .claude/skills/manual-testing/scripts/anim_marks.py --bin <orrery.exe>
    python .claude/skills/manual-testing/scripts/anim_marks.py --only none --cols 40

Options: `--bin`, `--cols N` (default: 100 and 40), `--only none|auto|kitty|sixel|glyph`,
`--out <dir>`. Each check prints PASS / FAIL (INFO is a fact, not a check); the
exit code is the number of failures. The binary is copied first and the process
is only ever stopped by its own handle.
"""
import argparse
import os
import re
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sub_agents import Tui, default_bin, said_pass, setup  # noqa: E402

KITTY = "\x1b_Ga=T,f=32"
SIXEL = "\x1bP0;1;0q"
DECSDM = "\x1b[?80h"
KITTY_DELETE = "\x1b_Ga=d,d=A"
BLOCKS = "▀▄"
BRAILLE = re.compile("[⠁-⣿]")


IMG = re.compile(r"[_P].*?\\", re.S)


class ImgTui(Tui):
    """pyte prints APC (Kitty) and DCS (Sixel) payloads as text; a terminal
    that shows images swallows them. Strip them from what the screen model
    sees (`raw` keeps them for the checks)."""

    def pump(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            try:
                data = self.chunks.get(timeout=0.05)
            except Exception:
                continue
            data = data if isinstance(data, str) else data.decode("utf-8", "replace")
            self.feed.feed(IMG.sub("", data).encode("utf-8", "replace"))


def run(mode, cols, binary, out):
    env_extra = {}
    if mode == "none":
        env_extra["ORRERY_GRAPHICS"] = "none"
    elif mode in ("kitty", "sixel"):
        env_extra["ORRERY_GRAPHICS"] = mode
    elif mode == "glyph":
        env_extra.update(ORRERY_GRAPHICS="none", ORRERY_THEME="ansi-16")
    name = f"{mode}-{cols}"
    d = os.path.join(out, name)
    os.makedirs(d, exist_ok=True)
    args, env = setup(d, binary, {"said": said_pass(4000)})
    env = dict(env, COLUMNS=str(cols), **env_extra)
    env.pop("ORRERY_GRAPHICS", None) if mode == "auto" else None
    log = open(os.path.join(d, "screens.txt"), "w", encoding="utf-8")
    fails = []

    def check(label, ok):
        print(f"{'PASS' if ok else 'FAIL'}  {name}  {label}")
        if not ok:
            fails.append(label)

    t0 = time.time()
    tui = ImgTui(args, env, cols, 32, log)
    try:
        up = tui.wait_for("orrery", 15)
        first = time.time() - t0
        tui.pump(2)
        tui.dump("opened")
        raw = "".join(tui.raw)
        lines = tui.lines()
        top = "\n".join(lines[:9])
        check("the TUI came up", up)
        if mode == "auto":
            kind = "kitty" if KITTY in raw else "sixel" if "\x1bP0;1;0q" in raw else "none (pixel)"
            print(f"INFO  {name}  probe settled on: {kind}; first banner after {first:.2f}s")
        if mode in ("none", "auto") and cols >= 64:
            check("pixel mark: half-blocks in the banner box", any(c in top for c in BLOCKS))
            check("no image escape written", KITTY not in raw and "\x1bP0;1;0q" not in raw) if mode == "none" else None
        if cols < 64 and mode in ("none", "auto"):
            check("40 columns: the 2-cell braille mark in the title", bool(BRAILLE.search(lines[0])))
        if mode == "glyph":
            check("glyph mode: no half-blocks, no braille", not any(c in top for c in BLOCKS) and not BRAILLE.search(top))
        if mode == "kitty":
            if cols >= 64:
                check("kitty: image escape at the 16 x 8 box", KITTY in raw and ",c=16,r=8," in raw)
                check("kitty: the box itself is blank text", not any(c in top[:300] for c in BLOCKS))
            else:
                check("kitty: image escape for the 2 x 1 mark", KITTY in raw and ",c=2,r=1," in raw)
        if mode == "sixel":
            check("sixel: the escape, at its box and not in display mode", SIXEL in raw and DECSDM not in raw)
        tui.type("hello")
        # A fresh home starts its extensions first (seconds, more under a virus scan):
        # the agent only thinks, and the mark only plays, after that.
        for _ in range(60):
            if not any("starting extensions" in line for line in tui.lines()):
                break
            tui.pump(0.5)
        before = "".join(tui.raw).count(KITTY)
        tui.pump(3)
        tui.dump("thinking")
        if mode == "kitty":
            after = "".join(tui.raw).count(KITTY)
            check("kitty: the mark keeps playing while the agent thinks (new frames)", after > before + 5)
        tui.wait_for("Noted", 15)
        tui.close()
        if mode == "kitty":
            check("kitty: images deleted on exit", KITTY_DELETE in "".join(tui.raw))
    finally:
        log.close()
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass
    return fails


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default=default_bin())
    ap.add_argument("--cols", type=int, action="append")
    ap.add_argument("--only")
    ap.add_argument("--out")
    a = ap.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="anim-marks-")
    print("output:", out)
    modes = [a.only] if a.only else ["none", "auto", "kitty", "sixel", "glyph"]
    fails = []
    for mode in modes:
        for cols in a.cols or [100, 40]:
            fails += run(mode, cols, a.bin, out)
    print(f"{len(fails)} failed")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
