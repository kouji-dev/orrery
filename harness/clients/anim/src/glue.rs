//! A definition (`orrery_proto::AnimDef`) turned into what to draw. Nothing
//! here knows what the animation shows: slots, states and fallbacks are all
//! read from the definition (decision 0043).

use std::sync::Arc;

use orrery_proto::{AnimDef, AnimPixelState, AnimState};

use crate::detect::{Caps, Protocol};
use crate::encode;
use crate::mode::Mode;
use crate::player::{FrameCache, FrameKey};
use crate::raster::{RgbaImage, rasterize};

/// The theme a definition has, or its first: a theme the definition lacks
/// still draws.
fn theme_of<'a>(def: &'a AnimDef, theme: &str) -> Option<&'a orrery_proto::AnimTheme> {
    def.themes.get(theme).or_else(|| def.themes.values().next())
}

/// Which frame of a state plays `elapsed_ms` in. A loop wraps to `loop_from`
/// (an intro plays once); a one-shot holds its last frame.
#[must_use]
pub fn frame_at(spec: &AnimState, elapsed_ms: u64) -> usize {
    let n = u64::from(spec.frames);
    if n == 0 || spec.fps <= 0.0 {
        return 0;
    }
    let at = (elapsed_ms as f64 * spec.fps / 1000.0) as u64;
    if at < n {
        return at as usize;
    }
    if !spec.looping {
        return (n - 1) as usize;
    }
    let from = u64::from(spec.loop_from.unwrap_or(0)).min(n - 1);
    (from + (at - from) % (n - from)) as usize
}

/// The SVG of one frame: the template with every `{{slot}}` filled from the
/// frame's values, the theme's statics and the statics for a box this big.
/// `box_px` is the drawn size; the view box scales to it, so it only picks the
/// size-dependent values (thicker strokes when small).
#[must_use]
pub fn svg_for(
    def: &AnimDef,
    theme: &str,
    state: &str,
    frame: usize,
    box_px: (u32, u32),
) -> String {
    let Some(th) = theme_of(def, theme) else {
        return String::new();
    };
    let row = th
        .frames
        .get(state)
        .and_then(|f| f.get(frame % f.len().max(1)));
    let drawn = f64::from(box_px.0.min(box_px.1));
    let size = def.sizes.iter().find(|s| s.below.is_none_or(|b| drawn < b));
    let lookup = |name: &str| -> &str {
        if let Some(i) = def.slots.iter().position(|s| s == name)
            && let Some(v) = row.and_then(|r| r.get(i))
        {
            return v;
        }
        th.statics
            .get(name)
            .or_else(|| size.and_then(|s| s.statics.get(name)))
            .map_or("", String::as_str)
    };
    let mut out = String::with_capacity(def.template.len());
    let mut rest = def.template.as_str();
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let Some(len) = rest[open..].find("}}") else {
            out.push_str(&rest[open..]);
            return out;
        };
        out.push_str(lookup(&rest[open + 2..open + len]));
        rest = &rest[open + len + 2..];
    }
    out.push_str(rest);
    out
}

/// A pixel sprite: `w * h` colours (`0xRRGGBB`), `None` where transparent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Option<u32>>,
}

impl Sprite {
    /// The colour at (`x`, `y`); `None` outside or transparent.
    #[must_use]
    pub fn at(&self, x: usize, y: usize) -> Option<u32> {
        if x < self.w && y < self.h {
            self.px[y * self.w + x]
        } else {
            None
        }
    }
}

fn pixel_state<'a>(def: &'a AnimDef, theme: &str, state: &str) -> Option<&'a AnimPixelState> {
    let p = def.pixel.as_ref()?;
    p.themes
        .get(theme)
        .or_else(|| p.themes.values().next())?
        .get(state)
}

/// The frames a large box's picture draws: `pixelFine` when it has the state,
/// else `pixel`.
fn picture_state<'a>(def: &'a AnimDef, theme: &str, state: &str) -> Option<&'a AnimPixelState> {
    def.pixel_fine
        .as_ref()
        .and_then(|p| {
            p.themes
                .get(theme)
                .or_else(|| p.themes.values().next())?
                .get(state)
        })
        .or_else(|| pixel_state(def, theme, state))
}

/// Which pixel frame of a state plays `elapsed_ms` in: they repeat at their own
/// fps, and a state whose `loop` is off holds its last. `None` without frames.
#[must_use]
pub fn pixel_frame_at(def: &AnimDef, theme: &str, state: &str, elapsed_ms: u64) -> Option<usize> {
    frame_in(def, pixel_state(def, theme, state)?, state, elapsed_ms)
}

/// As [`pixel_frame_at`], of the frames a large box's picture draws.
#[must_use]
pub fn picture_frame_at(def: &AnimDef, theme: &str, state: &str, elapsed_ms: u64) -> Option<usize> {
    frame_in(def, picture_state(def, theme, state)?, state, elapsed_ms)
}

/// The sprite a large box's picture draws `elapsed_ms` into a state.
#[must_use]
pub fn picture_for(def: &AnimDef, theme: &str, state: &str, elapsed_ms: u64) -> Option<Sprite> {
    let frame = picture_frame_at(def, theme, state, elapsed_ms)?;
    sprite_of(picture_state(def, theme, state)?, frame)
}

fn frame_in(def: &AnimDef, st: &AnimPixelState, state: &str, elapsed_ms: u64) -> Option<usize> {
    let n = st.frames.len() as u64;
    if n == 0 {
        return None;
    }
    if st.fps <= 0.0 {
        return Some(0);
    }
    let at = (elapsed_ms as f64 * st.fps / 1000.0) as u64;
    let holds = def.states.get(state).is_some_and(|s| !s.looping);
    Some((if holds { at.min(n - 1) } else { at % n }) as usize)
}

/// The pixel sprite of a state's frame, from the definition's fallback.
#[must_use]
pub fn pixel_for(def: &AnimDef, theme: &str, state: &str, elapsed_ms: u64) -> Option<Sprite> {
    let frame = pixel_frame_at(def, theme, state, elapsed_ms)?;
    sprite_of(pixel_state(def, theme, state)?, frame)
}

/// A sprite as a picture: scaled nearest-neighbour by a whole number to the largest
/// square in `w` x `h`, centred, so every pixel is the same size. A box smaller than
/// the sprite scales down, unevenly: nothing else fits.
#[must_use]
pub fn sprite_image(sprite: &Sprite, w: u32, h: u32) -> RgbaImage {
    let mut data = vec![0; (w * h * 4) as usize];
    let fit = w.min(h) as usize;
    let side = if sprite.w > 0 && fit >= sprite.w {
        fit / sprite.w * sprite.w
    } else {
        fit
    };
    let (ox, oy) = ((w as usize - side) / 2, (h as usize - side) / 2);
    for y in 0..side {
        for x in 0..side {
            if let Some(c) = sprite.at(x * sprite.w / side, y * sprite.h / side) {
                let at = ((y + oy) * w as usize + x + ox) * 4;
                let [_, r, g, b] = c.to_be_bytes();
                data[at..at + 4].copy_from_slice(&[r, g, b, 0xff]);
            }
        }
    }
    RgbaImage { w, h, data }
}

/// Frame `index` of a pixel state as a sprite.
#[must_use]
pub fn sprite_of(st: &AnimPixelState, index: usize) -> Option<Sprite> {
    let rows = st.frames.get(index)?;
    // A key is the character `a` plus the palette index, in code points: a
    // palette past 26 colours runs on into the characters after `z`.
    let colour = |key: char| -> Option<u32> {
        let hex = st
            .palette
            .get(usize::try_from(u32::from(key).checked_sub(u32::from('a'))?).ok()?)?;
        u32::from_str_radix(hex.trim_start_matches('#'), 16).ok()
    };
    let h = rows.len();
    let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    let mut px = vec![None; w * h];
    for (y, r) in rows.iter().enumerate() {
        for (x, k) in r.chars().enumerate() {
            if k != '.' {
                px[y * w + x] = colour(k);
            }
        }
    }
    Some(Sprite { w, h, px })
}

/// The glyph a state shows `elapsed_ms` in, for a terminal without colour.
#[must_use]
pub fn glyph_for<'a>(def: &'a AnimDef, state: &str, elapsed_ms: u64) -> Option<&'a str> {
    let g = def.glyphs.get(state)?;
    if g.frames.is_empty() {
        return None;
    }
    let i = (elapsed_ms / u64::from(g.ms.max(1))) % g.frames.len() as u64;
    Some(g.frames[i as usize].as_str())
}

/// How many times over [`Player::image_hd`] rasterises where the terminal scales.
pub const HD_SCALE: u32 = 4;

/// What to draw this instant.
#[derive(Debug, PartialEq, Eq)]
pub enum Draw<'a> {
    /// The escape sequence for the image, to write at the box.
    Image(&'a [u8]),
    Pixel(Sprite),
    Glyph(String),
    /// Nothing to show (a state the definition lacks).
    None,
}

/// Plays one definition: given a state, the time in it, the box in cells, what
/// the terminal can show and the theme, yields what to draw. Image frames are
/// rasterised and encoded once per (state, frame, size, theme).
pub struct Player {
    def: Arc<AnimDef>,
    cache: FrameCache,
    /// The Kitty image id this player's frames replace one another under.
    pub kitty_id: u32,
}

impl Player {
    #[must_use]
    pub fn new(def: Arc<AnimDef>, kitty_id: u32) -> Self {
        Self {
            def,
            cache: FrameCache::default(),
            kitty_id,
        }
    }

    #[must_use]
    pub fn def(&self) -> &Arc<AnimDef> {
        &self.def
    }

    /// The frame index of `state` at `elapsed_ms`, or `None` for an unknown state.
    #[must_use]
    pub fn frame(&self, state: &str, elapsed_ms: u64) -> Option<usize> {
        self.def.states.get(state).map(|s| frame_at(s, elapsed_ms))
    }

    /// Pixel size of a box of `cells` at the terminal's cell size.
    #[must_use]
    pub fn box_px(cells: (u16, u16), caps: &Caps) -> (u32, u32) {
        (
            u32::from(cells.0) * u32::from(caps.cell_px.0),
            u32::from(cells.1) * u32::from(caps.cell_px.1),
        )
    }

    /// The escape sequence of frame `frame` of `state` for `protocol`, in a box
    /// of `cells`: rasterised and encoded on the first call, cached after.
    pub fn image(
        &mut self,
        state: &str,
        frame: usize,
        cells: (u16, u16),
        caps: &Caps,
        protocol: Protocol,
        theme: &str,
    ) -> &[u8] {
        self.vector(state, frame, cells, caps, protocol, theme, 1)
    }

    /// As [`Player::image`], for a box too small to rasterise at its own size:
    /// [`HD_SCALE`] times over where the terminal scales a picture down to its
    /// cells (Kitty, iTerm2). Sixel cannot: native pixels.
    pub fn image_hd(
        &mut self,
        state: &str,
        frame: usize,
        cells: (u16, u16),
        caps: &Caps,
        protocol: Protocol,
        theme: &str,
    ) -> &[u8] {
        let scale = if protocol == Protocol::Sixel {
            1
        } else {
            HD_SCALE
        };
        self.vector(state, frame, cells, caps, protocol, theme, scale)
    }

    #[allow(clippy::too_many_arguments)]
    fn vector(
        &mut self,
        state: &str,
        frame: usize,
        cells: (u16, u16),
        caps: &Caps,
        protocol: Protocol,
        theme: &str,
        scale: u32,
    ) -> &[u8] {
        let (def, theme_owned, state_owned) =
            (self.def.clone(), theme.to_owned(), state.to_owned());
        // The size entry goes by what is displayed, not by what is rasterised.
        let shown = Self::box_px(cells, caps);
        self.encoded(state, frame, cells, caps, protocol, theme, scale, |w, h| {
            rasterize(
                &svg_for(&def, &theme_owned, &state_owned, frame, shown),
                w,
                h,
            )
        })
    }

    /// As [`Player::image`], drawn from pixel frames instead of the vector: frame
    /// `frame` of what [`picture_frame_at`] counts, `pixelFine` when it has the
    /// state, else `pixel`. `None` when the definition has neither.
    pub fn sprite_image(
        &mut self,
        state: &str,
        frame: usize,
        cells: (u16, u16),
        caps: &Caps,
        protocol: Protocol,
        theme: &str,
    ) -> Option<&[u8]> {
        let sprite = sprite_of(picture_state(&self.def, theme, state)?, frame)?;
        Some(
            self.encoded(state, frame, cells, caps, protocol, theme, 1, |w, h| {
                sprite_image(&sprite, w, h)
            }),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn encoded(
        &mut self,
        state: &str,
        frame: usize,
        cells: (u16, u16),
        caps: &Caps,
        protocol: Protocol,
        theme: &str,
        scale: u32,
        draw: impl FnOnce(u32, u32) -> RgbaImage,
    ) -> &[u8] {
        let (w, h) = Self::box_px(cells, caps);
        // The scale is in the key's size: a sharper raster is another entry.
        let (w, h) = (w * scale, h * scale);
        let key = FrameKey {
            state: state.to_owned(),
            frame,
            w,
            h,
            theme: theme.to_owned(),
        };
        // A resize or a theme change makes new keys: drop the stale ones.
        if self.cache.len() > 512 {
            self.cache.retain_size(w, h, theme);
        }
        let id = self.kitty_id;
        self.cache.get_or_insert_with(key, || {
            let img = draw(w, h);
            match protocol {
                Protocol::Kitty => encode::kitty(&img, id, cells.0, cells.1),
                Protocol::Iterm2 => encode::iterm2(&img, cells.0, cells.1),
                Protocol::Sixel => {
                    encode::sixel(&encode::flatten(&img, encode::background_of(theme)))
                }
            }
        })
    }

    /// What to draw for `state` `elapsed_ms` into it, in a box of `cells`.
    pub fn draw(
        &mut self,
        state: &str,
        elapsed_ms: u64,
        cells: (u16, u16),
        caps: &Caps,
        mode: Mode,
        theme: &str,
    ) -> Draw<'_> {
        match mode {
            Mode::Image(protocol) => match self.frame(state, elapsed_ms) {
                Some(frame) => Draw::Image(self.image(state, frame, cells, caps, protocol, theme)),
                None => Draw::None,
            },
            Mode::Pixel => match pixel_for(&self.def, theme, state, elapsed_ms) {
                Some(s) => Draw::Pixel(s),
                None => glyph_for(&self.def, state, elapsed_ms)
                    .map_or(Draw::None, |g| Draw::Glyph(g.to_owned())),
            },
            Mode::Glyphs => glyph_for(&self.def, state, elapsed_ms)
                .map_or(Draw::None, |g| Draw::Glyph(g.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small definition of the shape the host sends: two slots, statics.
    fn def() -> AnimDef {
        serde_json::from_value(serde_json::json!({
            "id": "t",
            "viewBox": [0, 0, 10, 10],
            "template": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"{{r}}\" fill=\"{{fill}}\" stroke-width=\"{{sw}}\" stroke=\"{{ink}}\"/></svg>",
            "slots": ["r", "fill"],
            "sizes": [{"below": 24, "statics": {"sw": "6"}}, {"statics": {"sw": "2"}}],
            "themes": {
                "graphite": {"statics": {"ink": "#ffffff"}, "frames": {"a": [["2", "#ff0000"], ["4", "#00ff00"]], "b": [["3", "#0000ff"]]}},
                "paper": {"statics": {"ink": "#000000"}, "frames": {"a": [["2", "#aa0000"], ["4", "#00aa00"]], "b": [["3", "#0000aa"]]}}
            },
            "states": {
                "a": {"fps": 10.0, "frames": 2, "loop": true},
                "b": {"fps": 10.0, "frames": 1, "loop": false}
            },
            "pixel": {"size": 2, "themes": {"graphite": {"a": {"fps": 10.0, "palette": ["#ff0000"], "frames": [["a.", ".a"], [".a", "a."], ["", ".."]]}}}},
            "glyphs": {"a": {"ms": 100, "frames": ["x", "y"]}}
        }))
        .unwrap()
    }

    #[test]
    fn the_template_has_no_unfilled_slot() {
        let d = def();
        for theme in ["graphite", "paper"] {
            for (state, spec) in &d.states {
                for f in 0..spec.frames as usize {
                    for px in [(16, 16), (120, 128)] {
                        let svg = svg_for(&d, theme, state, f, px);
                        assert!(!svg.contains("{{"), "{theme}/{state}/{f}: {svg}");
                    }
                }
            }
        }
    }

    #[test]
    fn frame_values_statics_and_size_statics_are_filled() {
        let d = def();
        let svg = svg_for(&d, "graphite", "a", 1, (16, 16));
        assert!(svg.contains("r=\"4\"") && svg.contains("fill=\"#00ff00\""));
        assert!(svg.contains("stroke=\"#ffffff\""), "theme static");
        assert!(svg.contains("stroke-width=\"6\""), "small box");
        assert!(
            svg_for(&d, "paper", "a", 0, (200, 200)).contains("stroke-width=\"2\""),
            "big box"
        );
        assert!(svg_for(&d, "paper", "a", 0, (200, 200)).contains("stroke=\"#000000\""));
        // A frame past the end wraps; an unknown theme falls back to the first.
        assert!(svg_for(&d, "nope", "a", 3, (16, 16)).contains("fill=\"#00ff00\""));
    }

    #[test]
    fn frame_zero_of_every_state_rasterises_to_something() {
        let d = def();
        for state in d.states.keys() {
            let img = rasterize(&svg_for(&d, "graphite", state, 0, (32, 32)), 32, 32);
            assert!(img.has_ink(), "{state}");
        }
    }

    #[test]
    fn frame_at_loops_from_loop_from_and_holds_one_shots() {
        let spec = |looping, from| AnimState {
            fps: 10.0,
            frames: 5,
            looping,
            loop_from: from,
        };
        assert_eq!(frame_at(&spec(true, None), 0), 0);
        assert_eq!(frame_at(&spec(true, None), 500), 0);
        assert_eq!(frame_at(&spec(true, Some(3)), 500), 3);
        assert_eq!(frame_at(&spec(true, Some(3)), 600), 4);
        assert_eq!(frame_at(&spec(true, Some(3)), 700), 3);
        assert_eq!(frame_at(&spec(false, None), 99_999), 4);
        assert_eq!(
            frame_at(
                &AnimState {
                    fps: 0.0,
                    frames: 5,
                    looping: true,
                    loop_from: None
                },
                900
            ),
            0
        );
    }

    #[test]
    fn pixel_and_glyph_come_from_the_definition() {
        let d = def();
        let s = pixel_for(&d, "paper", "a", 0).unwrap(); // paper lacks pixels: graphite's
        assert_eq!((s.w, s.h), (2, 2));
        assert_eq!((s.at(0, 0), s.at(1, 0)), (Some(0xff0000), None));
        assert_eq!(
            pixel_for(&d, "graphite", "a", 100).unwrap().at(0, 0),
            None,
            "second frame"
        );
        assert!(pixel_for(&d, "graphite", "b", 0).is_none());
        assert_eq!(glyph_for(&d, "a", 0), Some("x"));
        assert_eq!(glyph_for(&d, "a", 150), Some("y"));
        assert_eq!(glyph_for(&d, "zzz", 0), None);
    }

    #[test]
    fn a_one_shot_holds_its_last_pixel_frame_and_a_loop_wraps() {
        let mut d = def();
        assert_eq!(
            pixel_frame_at(&d, "graphite", "a", 300),
            Some(0),
            "3 of 3 wraps"
        );
        d.states.get_mut("a").unwrap().looping = false;
        assert_eq!(pixel_frame_at(&d, "graphite", "a", 300), Some(2));
        assert_eq!(pixel_frame_at(&d, "graphite", "b", 0), None);
    }

    #[test]
    fn a_sprite_image_is_nearest_neighbour_square_and_centred() {
        let s = Sprite {
            w: 2,
            h: 2,
            px: vec![Some(0xff_0000), None, None, Some(0x00_ff00)],
        };
        let img = sprite_image(&s, 8, 4);
        assert_eq!((img.w, img.h), (8, 4));
        assert_eq!(img.pixel(1, 0), [0, 0, 0, 0], "outside the square");
        assert_eq!(img.pixel(2, 0), [0xff, 0, 0, 0xff]);
        assert_eq!(img.pixel(3, 1), [0xff, 0, 0, 0xff], "no blending");
        assert_eq!(img.pixel(4, 1), [0, 0, 0, 0]);
        assert_eq!(img.pixel(5, 3), [0, 0xff, 0, 0xff]);
    }

    #[test]
    fn a_sprite_scales_by_a_whole_number_and_centres_what_is_left() {
        let s = Sprite {
            w: 32,
            h: 32,
            px: vec![Some(0x11_2233); 32 * 32],
        };
        // A 13 px cell: 16 x 8 cells is 208 px, 6 px squares are 192, 8 px each side.
        let img = sprite_image(&s, 208, 208);
        assert_eq!(img.pixel(7, 8)[3], 0);
        assert_eq!(img.pixel(8, 8), [0x11, 0x22, 0x33, 0xff]);
        assert_eq!(img.pixel(199, 199)[3], 0xff);
        assert_eq!(img.pixel(200, 199)[3], 0);
    }

    #[test]
    fn fine_frames_serve_the_states_they_have_and_pixel_the_rest() {
        let mut d = def();
        let fine = |rows: &str| {
            serde_json::from_value::<orrery_proto::AnimPixel>(serde_json::json!({
                "size": 1,
                "themes": {"graphite": {"a": {"fps": 10.0, "palette": ["#0000ff"], "frames": [[rows]]}}}
            }))
            .unwrap()
        };
        d.pixel_fine = Some(fine("a"));
        assert_eq!(picture_for(&d, "graphite", "a", 0).unwrap().w, 1, "fine");
        assert_eq!(pixel_for(&d, "graphite", "a", 0).unwrap().w, 2, "text path");
        assert_eq!(picture_frame_at(&d, "graphite", "a", 0), Some(0));
        assert!(picture_for(&d, "graphite", "b", 0).is_none());
        d.pixel_fine = None;
        assert_eq!(
            picture_for(&d, "graphite", "a", 0).unwrap().w,
            2,
            "older host"
        );
    }

    #[test]
    fn sixel_blends_an_edge_onto_the_themes_background() {
        let d = Arc::new(serde_json::from_value::<AnimDef>(serde_json::json!({
            "id": "t",
            "viewBox": [0, 0, 8, 16],
            "template": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 16\"><rect width=\"8\" height=\"16\" fill=\"#ffffff\" fill-opacity=\"0.2\"/></svg>",
            "slots": [],
            "themes": {"paper": {"statics": {}, "frames": {"a": [[]]}}},
            "states": {"a": {"fps": 1.0, "frames": 1, "loop": false}}
        })).unwrap());
        let caps = Caps {
            protocol: Some(Protocol::Sixel),
            cell_px: (8, 16),
        };
        let mut p = Player::new(d, 1);
        let seq = p
            .image("a", 0, (1, 1), &caps, Protocol::Sixel, "paper")
            .to_vec();
        // A fifth of white on paper's #f2f2f2: 245, 96 %, drawn; it used to be dropped.
        assert!(String::from_utf8_lossy(&seq).contains(";2;96;96;96"));
    }

    #[test]
    fn keys_past_z_index_the_palette_by_code_point() {
        let palette: Vec<String> = (0..40).map(|i| format!("#{i:02x}0000")).collect();
        let high = char::from_u32(u32::from('a') + 35).unwrap(); // past `z`: not ASCII
        let st = AnimPixelState {
            fps: 1.0,
            palette,
            frames: vec![vec![format!("a{high}.")]],
        };
        let s = sprite_of(&st, 0).unwrap();
        assert_eq!((s.w, s.h), (3, 1), "one pixel per key, not per byte");
        assert_eq!(
            (s.at(0, 0), s.at(1, 0), s.at(2, 0)),
            (Some(0), Some(0x23_0000), None)
        );
    }

    #[test]
    fn the_player_picks_by_mode_and_caches_images() {
        let mut p = Player::new(Arc::new(def()), 5);
        let caps = Caps {
            protocol: Some(Protocol::Kitty),
            cell_px: (8, 16),
        };
        let a = match p.draw(
            "a",
            0,
            (2, 1),
            &caps,
            Mode::Image(Protocol::Kitty),
            "graphite",
        ) {
            Draw::Image(b) => b.to_vec(),
            other => panic!("{other:?}"),
        };
        assert!(a.starts_with(b"\x1b_Ga=T"));
        let again = match p.draw(
            "a",
            0,
            (2, 1),
            &caps,
            Mode::Image(Protocol::Kitty),
            "graphite",
        ) {
            Draw::Image(b) => b.to_vec(),
            other => panic!("{other:?}"),
        };
        assert_eq!(a, again);
        assert_eq!(p.cache.len(), 1);
        match p.draw(
            "a",
            100,
            (2, 1),
            &caps,
            Mode::Image(Protocol::Sixel),
            "graphite",
        ) {
            Draw::Image(b) => assert!(b.starts_with(b"\x1bP")),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            p.draw("a", 0, (2, 1), &caps, Mode::Pixel, "graphite"),
            Draw::Pixel(_)
        ));
        assert_eq!(
            p.draw("a", 100, (2, 1), &caps, Mode::Glyphs, "graphite"),
            Draw::Glyph("y".into())
        );
        assert_eq!(
            p.draw(
                "nope",
                0,
                (2, 1),
                &caps,
                Mode::Image(Protocol::Kitty),
                "graphite"
            ),
            Draw::None
        );
        assert_eq!(p.frame("a", 100), Some(1));
    }
}
