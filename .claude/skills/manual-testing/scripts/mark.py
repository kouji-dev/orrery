"""The mark in Ink, through ConPTY (plan 38 task 6b, decision 0043).

Ink draws the banner's logo and the status line's two cells from the host's
`orrery.ui.anim` definition, through `@getorrery/anim`. ConPTY answers no image
protocol, so by default this drives the pixel path; the image paths are driven
by forcing the protocol (`ORRERY_GRAPHICS=sixel|kitty`), which checks the bytes
Ink writes (the picture itself needs a real terminal: see `clients-ink.md` §E).

  pixel    100 cols: `▀` half blocks in the banner, braille in the status, and
           the box animates; nothing image-like is written
  narrow   40 cols: the banner box drops, the status mark stays
  glyphs   mono: no half blocks; one glyph in the box's middle
  sixel    ORRERY_GRAPHICS=sixel: DCS Sixel in the bytes, inside ?2026, at the
           banner box; the box itself is blank cells on the grid
  kitty    ORRERY_GRAPHICS=kitty: APC graphics with a placement id, deleted on exit
  none     ORRERY_GRAPHICS=none: no query written to the terminal at all

Fixture provider only - no key, no paid call.

    pip install pywinpty pyte
    python .claude/skills/manual-testing/scripts/mark.py --bin <orrery.exe>

Options: `--bin`, `--out <dir>`, `--only <scenario>`. Needs the Ink package
(`pnpm -C harness/clients/ink run package`). The binary is copied first and the
process is only ever stopped by its own handle. The exit code is the number of
failures.
"""
import argparse
import os
import re
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sub_agents import Tui, default_bin, said_pass, setup  # noqa: E402

HALF = re.compile("[▀▄]")
BRAILLE = re.compile("[⠁-⣿]")
QUERY = "\x1b_Gi=31"


def scenarios():
    # name, cols, extra env, check(tui, check, raw)
    return [
        ("pixel", 100, {"ORRERY_THEME": "graphite"}, pixel),
        ("narrow", 40, {"ORRERY_THEME": "graphite"}, narrow),
        ("glyphs", 100, {"ORRERY_THEME": "mono"}, glyphs),
        ("sixel", 100, {"ORRERY_THEME": "graphite", "ORRERY_GRAPHICS": "sixel"}, sixel),
        ("kitty", 100, {"ORRERY_THEME": "graphite", "ORRERY_GRAPHICS": "kitty"}, kitty),
        ("none", 100, {"ORRERY_THEME": "graphite", "ORRERY_GRAPHICS": "none"}, none),
    ]


def banner_rows(tui, n=12):
    return tui.lines()[:n]


def footer_row(tui):
    rows = [l for l in tui.lines() if l.strip()]
    return rows[-1] if rows else ""


def status_mark(tui):
    """The braille cells below the banner, with their colours: what the status mark looks like now."""
    out = []
    for y in range(10, tui.screen.lines):
        for x in range(tui.screen.columns):
            c = tui.screen.buffer[y][x]
            if BRAILLE.match(c.data):
                out.append((x, y, c.data, c.fg))
    return tuple(out)


def pixel(tui, check, raw):
    box = lambda: "\n".join(banner_rows(tui))
    check("the banner's mark is half blocks", len(HALF.findall(box())) > 20)
    # A turn that takes a while: the mark moves with the state (thinking), and
    # the status line shows its two-cell mark.
    tui.type("hi")
    seen = set()
    braille = False
    for _ in range(10):
        tui.pump(0.4)
        seen.add(status_mark(tui))
        braille = braille or bool(BRAILLE.search("\n".join(tui.lines()[10:])))
    check("the status mark animates while the agent works (its cells change between frames)", len(seen) > 1)
    check("the status line has its braille mark during the turn", braille)
    check("nothing image-like was written", "\x1bP0;" not in raw() and "a=T" not in raw())


def narrow(tui, check, raw):
    check("no banner box at 40 columns", not HALF.search("\n".join(banner_rows(tui))))
    check("the status line keeps its mark", bool(BRAILLE.search("\n".join(tui.lines()))))


def glyphs(tui, check, raw):
    text = "\n".join(banner_rows(tui))
    check("mono draws no half blocks", not HALF.search(text))
    check("mono draws the state's glyph in the box", any(g in text for g in "✻✢✳∗✽·"))
    check("mono draws no image", "\x1bP0;" not in raw() and "a=T" not in raw())


def sixel(tui, check, raw):
    tui.pump(1.5)
    out = raw()
    check("a Sixel image is written", "\x1bP0;1;0q" in out)
    at = out.find("\x1bP0;1;0q")
    before = out[max(0, at - 40):at]
    check("each image is placed inside a synchronized update, cursor saved", "\x1b[?2026h" in out and bool(re.search(r"\x1b7\x1b\[\d+;\d+H$", before)))
    check("the grid under it is blank cells, not pixels", not HALF.search("\n".join(banner_rows(tui))))
    check("it re-draws on its clock (several images)", out.count("\x1bP0;1;0q") > 3)


def kitty(tui, check, raw):
    tui.pump(1.5)
    out = raw()
    check("a Kitty image with a placement id is written", "a=T,f=100,i=1,p=1" in out)
    check("the grid under it is blank cells", not HALF.search("\n".join(banner_rows(tui))))
    tui.type("/quit")
    tui.pump(2)
    out = raw()
    check("its placement is deleted on the way out", "a=d,d=" in out[out.rfind("a=T") :])


def none(tui, check, raw):
    check("ORRERY_GRAPHICS=none asks the terminal nothing", QUERY not in raw())
    check("and draws the pixel mark", len(HALF.findall("\n".join(banner_rows(tui)))) > 20)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default=default_bin())
    ap.add_argument("--out", default=None)
    ap.add_argument("--only", default=None)
    a = ap.parse_args()
    out = a.out or tempfile.mkdtemp(prefix="orrery-mark-")
    print("screens in", out)
    failures = 0
    for name, cols, extra, fn in scenarios():
        if a.only and a.only != name:
            continue
        os.makedirs(out, exist_ok=True)
        args, env = setup(out, a.bin, {"said": said_pass(5000)})
        env = dict(env, COLUMNS=str(cols), **extra)
        log = open(os.path.join(out, f"{name}-screens.txt"), "w", encoding="utf-8")
        tui = Tui(args + ["--ui", "ink"], env, cols, 32, log)

        def check(label, ok, name=name):
            global_fail.append(0 if ok else 1)
            print(f"{'PASS' if ok else 'FAIL'}  {name}  {label}")

        def raw(tui=tui):
            return "".join(tui.raw)

        global_fail = []
        try:
            tui.pump(6)
            tui.dump("opened")
            fn(tui, check, raw)
            tui.dump("end")
        finally:
            tui.close()
            log.close()
        failures += sum(global_fail)
    print("failures:", failures)
    sys.exit(failures)


if __name__ == "__main__":
    main()
