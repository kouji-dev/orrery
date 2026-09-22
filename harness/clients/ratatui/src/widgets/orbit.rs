//! The orrery glyph, drawn in half-block pixels: the ADE icon's orbit, and a
//! tiny pixel-art orrery for "something is running".
//!
//! # Two different animations, on purpose
//!
//! - **The banner** rasterizes the icon's own epicycle ([`super::banner_icon`])
//!   at banner size, without the tile behind it, and spins it once when a
//!   session opens.
//! - **The loader** is hand-drawn pixel art, six pixels by four: a core that
//!   pulses and a planet that orbits it, trailing. It sits at the start of the
//!   status line. The icon at that size would be a smudge; an orrery is legible
//!   at any size.
//!
//! # Pixels in a terminal
//!
//! One cell is two pixels stacked: `▀` in the top pixel's colour on the bottom
//! pixel's. A transparent pixel is the terminal's own background, so the glyph
//! floats on whatever theme the terminal has.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::banner_icon::{CORE, GRADIENT, PATH, SCALE, STROKE};

/// A square or rectangular grid of pixels, row-major; `None` is transparent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    /// Width, in pixels.
    pub width: usize,
    /// Height, in pixels. Even, so it fills whole cells.
    pub height: usize,
    /// `0xRRGGBB`, or `None`.
    pub px: Vec<Option<u32>>,
}

impl Pixels {
    fn at(&self, x: usize, y: usize) -> Option<u32> {
        self.px.get(y * self.width + x).copied().flatten()
    }

    /// Cells it takes: `(columns, rows)`.
    #[must_use]
    pub fn cells(&self) -> (u16, u16) {
        (
            u16::try_from(self.width).unwrap_or(u16::MAX),
            u16::try_from(self.height / 2).unwrap_or(u16::MAX),
        )
    }
}

fn rgb(pixel: u32) -> Color {
    Color::Rgb(
        ((pixel >> 16) & 0xff) as u8,
        ((pixel >> 8) & 0xff) as u8,
        (pixel & 0xff) as u8,
    )
}

/// Draw pixels at the top left of `area`, clipped to it.
pub fn paint(pixels: &Pixels, area: Rect, buf: &mut Buffer) {
    let (cols, rows) = pixels.cells();
    for row in 0..rows.min(area.height) {
        for col in 0..cols.min(area.width) {
            let (x, y) = (usize::from(col), usize::from(row) * 2);
            let (symbol, style) = match (pixels.at(x, y), pixels.at(x, y + 1)) {
                (Some(t), Some(b)) => ("▀", Style::default().fg(rgb(t)).bg(rgb(b))),
                (Some(t), None) => ("▀", Style::default().fg(rgb(t))),
                (None, Some(b)) => ("▄", Style::default().fg(rgb(b))),
                (None, None) => continue,
            };
            if let Some(cell) = buf.cell_mut((area.x + col, area.y + row)) {
                cell.set_symbol(symbol).set_style(style);
            }
        }
    }
}

fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let (x, y) = (((a >> shift) & 0xff) as f32, ((b >> shift) & 0xff) as f32);
        ((x + (y - x) * t.clamp(0.0, 1.0)).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// The stroke's colour at `t` along the icon's diagonal gradient.
fn gradient(t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    for pair in GRADIENT.windows(2) {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        if t <= b {
            return lerp(ca, cb, (t - a) / (b - a).max(f32::EPSILON));
        }
    }
    GRADIENT.last().map_or(0xa855f7, |(_, c)| *c)
}

/// How far a point is from the segment `a`–`b`.
fn to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (cx, cy) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
    (cx * cx + cy * cy).sqrt()
}

/// The icon's orbit and core, `size` pixels square, turned by `degrees`.
///
/// Rasterized from the SVG's geometry with 4×4 supersampling. The stroke is
/// never thinner than about a pixel, so the glyph survives small sizes.
#[must_use]
pub fn glyph(size: usize, degrees: f32) -> Pixels {
    static CACHE: OnceLock<Mutex<HashMap<(usize, i32), Pixels>>> = OnceLock::new();
    let key = (size, (degrees.rem_euclid(360.0) * 4.0).round() as i32);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&key)
    {
        return hit.clone();
    }
    let pixels = rasterize(size, degrees);
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, pixels.clone());
    pixels
}

fn rasterize(size: usize, degrees: f32) -> Pixels {
    const SUB: usize = 4;
    let centre = (50.0_f32, 50.0_f32);
    // The glyph's reach from the centre, in the SVG's unscaled units, plus the
    // stroke: the disc every rotation of it fits in.
    let reach = PATH
        .iter()
        .map(|(x, y)| ((x - centre.0).powi(2) + (y - centre.1).powi(2)).sqrt())
        .fold(0.0_f32, f32::max)
        + STROKE;
    let unit = 2.0 * reach / size as f32; // one pixel, in SVG units
    let half = (STROKE / 2.0 * SCALE).max(unit * 0.55) / SCALE;
    let core = CORE * 0.6;
    let (sin, cos) = (-degrees.to_radians()).sin_cos();

    let mut px = vec![None; size * size];
    for y in 0..size {
        for x in 0..size {
            let (mut stroke_hits, mut core_hits) = (0, 0);
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let u = (x as f32 + (sx as f32 + 0.5) / SUB as f32) * unit - reach;
                    let v = (y as f32 + (sy as f32 + 0.5) / SUB as f32) * unit - reach;
                    // Undo the turn, then land in the path's own coordinates.
                    let p = (centre.0 + u * cos - v * sin, centre.1 + u * sin + v * cos);
                    if ((p.0 - centre.0).powi(2) + (p.1 - centre.1).powi(2)).sqrt() <= core {
                        core_hits += 1;
                        continue;
                    }
                    let near = PATH
                        .iter()
                        .zip(PATH.iter().cycle().skip(1))
                        .any(|(a, b)| to_segment(p, *a, *b) <= half);
                    if near {
                        stroke_hits += 1;
                    }
                }
            }
            let covered = (stroke_hits + core_hits) as f32 / (SUB * SUB) as f32;
            if covered < 0.3 {
                continue;
            }
            px[y * size + x] = Some(if core_hits >= stroke_hits {
                // The core glows: white at the heart, violet at the rim.
                let d = ((x as f32 + 0.5 - size as f32 / 2.0).powi(2)
                    + (y as f32 + 0.5 - size as f32 / 2.0).powi(2))
                .sqrt()
                    / (core / unit).max(1.0);
                lerp(0xffffff, 0xa855f7, d)
            } else {
                gradient((x + y) as f32 / (2 * size) as f32)
            });
        }
    }
    Pixels {
        width: size,
        height: size,
        px,
    }
}

/// The loader: six by four pixels, a pulsing core and a planet orbiting it.
///
/// `frame` counts up forever; one orbit is [`LOADER_FRAMES`] frames.
#[must_use]
pub fn loader(frame: u64) -> Pixels {
    const W: usize = 6;
    const H: usize = 4;
    // The orbit, clockwise, corners cut so it reads round.
    const ORBIT: [(usize, usize); 12] = [
        (1, 0),
        (2, 0),
        (3, 0),
        (4, 0),
        (5, 1),
        (5, 2),
        (4, 3),
        (3, 3),
        (2, 3),
        (1, 3),
        (0, 2),
        (0, 1),
    ];
    let mut px = vec![None; W * H];
    let at = usize::try_from(frame % ORBIT.len() as u64).unwrap_or(0);
    // The core: two by two, its heart flickering white on violet.
    let pulse = frame % 6 < 3;
    for (x, y) in [(2, 1), (3, 1), (2, 2), (3, 2)] {
        let heart = (x + y + usize::from(pulse)) % 2 == 0;
        px[y * W + x] = Some(if heart { 0xf4ecff } else { 0xa855f7 });
    }
    // The planet, and a trail that fades from violet to rose behind it.
    let trail = [0x22d3ee, 0xa855f7, 0x7a2f63];
    for (back, colour) in trail.iter().enumerate() {
        let (x, y) = ORBIT[(at + ORBIT.len() - back) % ORBIT.len()];
        px[y * W + x] = Some(*colour);
    }
    Pixels {
        width: W,
        height: H,
        px,
    }
}

/// Frames in one orbit of the loader.
pub const LOADER_FRAMES: u64 = 12;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glyph_has_a_core_an_orbit_and_no_background() {
        let g = glyph(20, 0.0);
        let lit = g.px.iter().filter(|p| p.is_some()).count();
        assert!(
            lit > 40 && lit < 300,
            "an outline, not a filled tile: {lit}"
        );
        assert!(
            g.px[0].is_none(),
            "the corner is the terminal's own background"
        );
        assert!(g.at(10, 10).is_some(), "the core is lit");
    }

    #[test]
    fn a_turn_moves_the_orbit_and_keeps_the_core() {
        let still = glyph(20, 0.0);
        let turned = glyph(20, 45.0);
        assert_ne!(still, turned);
        assert_eq!(still.at(10, 10).is_some(), turned.at(10, 10).is_some());
    }

    #[test]
    fn the_loader_orbits() {
        let frames: Vec<Pixels> = (0..LOADER_FRAMES).map(loader).collect();
        assert_eq!(frames[0].cells(), (6, 2), "six columns, two rows");
        assert_ne!(frames[0], frames[1], "it moves");
        assert_eq!(frames[0], loader(LOADER_FRAMES), "and comes round again");
    }
}
