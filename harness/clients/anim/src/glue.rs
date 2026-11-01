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

/// Which pixel frame plays `elapsed_ms` in (they always repeat).
#[must_use]
pub fn pixel_frame_at(st: &AnimPixelState, elapsed_ms: u64) -> usize {
    if st.frames.is_empty() || st.fps <= 0.0 {
        return 0;
    }
    ((elapsed_ms as f64 * st.fps / 1000.0) as u64 % st.frames.len() as u64) as usize
}

/// The pixel sprite of a state's frame, from the definition's fallback.
#[must_use]
pub fn pixel_for(def: &AnimDef, theme: &str, state: &str, elapsed_ms: u64) -> Option<Sprite> {
    let st = pixel_state(def, theme, state)?;
    sprite_of(st, pixel_frame_at(st, elapsed_ms))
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
        let (w, h) = Self::box_px(cells, caps);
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
        let (def, id) = (self.def.clone(), self.kitty_id);
        let (theme_owned, state_owned) = (theme.to_owned(), state.to_owned());
        self.cache.get_or_insert_with(key, || {
            let img: RgbaImage = rasterize(
                &svg_for(&def, &theme_owned, &state_owned, frame, (w, h)),
                w,
                h,
            );
            match protocol {
                Protocol::Kitty => encode::kitty(&img, id, cells.0, cells.1),
                Protocol::Iterm2 => encode::iterm2(&img, cells.0, cells.1),
                Protocol::Sixel => encode::sixel(&img),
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
