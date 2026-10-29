//! What to draw with: the image, the pixel mark, or glyphs.

use crate::detect::Protocol;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Image(Protocol),
    Pixel,
    Glyphs,
}

/// Mono (no colour wanted) is glyphs even where images work; otherwise the
/// best the terminal can show.
pub fn choose(protocol: Option<Protocol>, truecolor: bool, mono: bool) -> Mode {
    if mono {
        return Mode::Glyphs;
    }
    match (protocol, truecolor) {
        (Some(p), _) => Mode::Image(p),
        (None, true) => Mode::Pixel,
        (None, false) => Mode::Glyphs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Protocol::*;

    #[test]
    fn the_mode_table() {
        let cases = [
            (Some(Kitty), true, false, Mode::Image(Kitty)),
            (Some(Sixel), false, false, Mode::Image(Sixel)),
            (Some(Iterm2), true, true, Mode::Glyphs),
            (None, true, false, Mode::Pixel),
            (None, false, false, Mode::Glyphs),
            (None, true, true, Mode::Glyphs),
        ];
        for (p, t, m, want) in cases {
            assert_eq!(choose(p, t, m), want, "{p:?} truecolor={t} mono={m}");
        }
    }
}
