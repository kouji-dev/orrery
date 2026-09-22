"""Generate `src/widgets/banner_icon.rs` from the ADE's app icon.

Not pixels: **geometry**. The orbit in `ade/src-tauri/app-icon.svg` is one
closed polyline (an epicycle) around a glowing core, on a gradient tile. This
extracts the polyline and the core's radius, and the TUI rasterizes them itself
(`widgets/orbit.rs`) at whatever size it needs and at any rotation — which is
what lets the banner draw the glyph crisply, without the tile behind it, and
spin it when a session opens.

    python harness/clients/ratatui/tools/banner_icon.py

Standard library only. Writes the Rust file in place; commit the result.
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
SOURCE = ROOT / "ade" / "src-tauri" / "app-icon.svg"
TARGET = Path(__file__).resolve().parents[1] / "src" / "widgets" / "banner_icon.rs"


def main() -> None:
    svg = SOURCE.read_text(encoding="utf-8")
    d = re.search(r'<path\s+d="([^"]+)"', svg).group(1)
    points = [(float(x), float(y)) for x, y in re.findall(r"[ML]\s*([\d.]+)\s+([\d.]+)", d)]
    if points and points[0] == points[-1]:
        points.pop()
    scale = float(re.search(r"scale\(([\d.]+)\)", svg).group(1))
    stroke = float(re.search(r'stroke-width="([\d.]+)"', svg).group(1))
    core = float(re.search(r'<circle[^>]*r="([\d.]+)"', svg).group(1))
    stops = re.findall(
        r'<stop offset="([\d.]+)" stop-color="#([0-9a-fA-F]{6})"', svg.split('id="rose"')[1].split("</linearGradient>")[0]
    )

    body = ",\n".join(f"    ({x:.2f}, {y:.2f})" for x, y in points)
    grad = ", ".join(f"({float(o):.2f}, 0x{c.lower()})" for o, c in stops)
    TARGET.write_text(
        "//! The orbit from the ADE's app icon, as geometry. **Generated** by\n"
        "//! `harness/clients/ratatui/tools/banner_icon.py` from\n"
        "//! `ade/src-tauri/app-icon.svg`; do not edit by hand.\n"
        "//!\n"
        "//! Coordinates are the SVG's own `0..100` box, before its `scale` about the\n"
        "//! centre. [`super::orbit`] rasterizes them.\n\n"
        f"/// The epicycle, as a closed polyline.\npub const PATH: &[(f32, f32)] = &[\n{body},\n];\n\n"
        f"/// The `scale` the SVG applies about `(50, 50)`.\npub const SCALE: f32 = {scale};\n\n"
        f"/// The stroke width, in SVG units.\npub const STROKE: f32 = {stroke};\n\n"
        f"/// The core's radius, in SVG units.\npub const CORE: f32 = {core};\n\n"
        "/// The stroke's diagonal gradient: `(offset, 0xRRGGBB)`.\n"
        f"pub const GRADIENT: &[(f32, u32)] = &[{grad}];\n",
        encoding="utf-8",
        newline="\n",
    )
    print(f"wrote {TARGET} ({len(points)} points)")


if __name__ == "__main__":
    main()
