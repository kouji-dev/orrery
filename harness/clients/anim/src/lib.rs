//! `orrery-anim`: draws an animated vector in a terminal (decision 0043).
//!
//! Plain inputs only: an SVG string, a size, what the terminal answered. The
//! definition type lives in `orrery-proto`; a caller turns it into these.
//!
//! * [`raster`]: SVG to RGBA through `resvg`.
//! * [`detect`]: which inline-image protocol the terminal speaks, and its cell size.
//! * [`encode`]: Kitty, iTerm2 and Sixel escape sequences for an image.
//! * [`mode`]: image, pixel or glyphs.
//! * [`glue`]: a definition to SVG, pixel sprites, glyphs and a [`Player`] that picks.
//! * [`stdin`]: the real terminal input as a [`ReplySource`].
//! * [`player`]: frame index from elapsed time, and the encoded-frame cache.

pub mod detect;
pub mod encode;
pub mod glue;
pub mod mode;
pub mod player;
pub mod raster;
pub mod stdin;

pub use detect::{Caps, Protocol, ReplySource, probe, resolve};
pub use glue::{
    Draw, Player, Sprite, frame_at, glyph_for, picture_for, picture_frame_at, pixel_for,
    pixel_frame_at, sprite_image, sprite_of, svg_for,
};
pub use mode::{Mode, choose};
pub use player::{FrameCache, FrameKey, frame_index};
pub use raster::{RgbaImage, rasterize};
pub use stdin::StdinReplies;
