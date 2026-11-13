//! What `orrery serve` shares with the rest of the command tree; the command
//! itself is `orrery-node`'s, beside the node it hosts sessions like.

use std::time::Duration;

/// How often a connected client's frames are merged. 33ms is a frame at 30Hz,
/// which is what a terminal can actually show.
pub const TICK: Duration = Duration::from_millis(33);
