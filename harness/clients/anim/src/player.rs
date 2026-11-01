//! Which frame, and the encoded frames already built.

use std::collections::HashMap;

/// Frame at `elapsed_ms` for `fps`. Looping wraps; a one-shot holds the last.
pub fn frame_index(elapsed_ms: u64, fps: u32, frames: usize, looping: bool) -> usize {
    if frames == 0 || fps == 0 {
        return 0;
    }
    let n = elapsed_ms * fps as u64 / 1000;
    if looping {
        (n % frames as u64) as usize
    } else {
        (n as usize).min(frames - 1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FrameKey {
    pub state: String,
    pub frame: usize,
    pub w: u32,
    pub h: u32,
    pub theme: String,
}

/// Encoded frames by (state, frame, size, theme). A resize or theme change
/// makes new keys; [`FrameCache::retain_size`] drops the stale ones.
#[derive(Default)]
pub struct FrameCache {
    map: HashMap<FrameKey, Vec<u8>>,
}

impl FrameCache {
    pub fn get_or_insert_with(&mut self, key: FrameKey, build: impl FnOnce() -> Vec<u8>) -> &[u8] {
        self.map.entry(key).or_insert_with(build)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Keep only entries of this size and theme.
    pub fn retain_size(&mut self, w: u32, h: u32, theme: &str) {
        self.map
            .retain(|k, _| k.w == w && k.h == h && k.theme == theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_math() {
        assert_eq!(frame_index(0, 10, 4, true), 0);
        assert_eq!(frame_index(100, 10, 4, true), 1);
        assert_eq!(frame_index(450, 10, 4, true), 0); // 4 wraps
        assert_eq!(frame_index(10_000, 10, 4, false), 3);
        assert_eq!(frame_index(500, 0, 4, true), 0);
        assert_eq!(frame_index(500, 10, 0, true), 0);
    }

    fn key(frame: usize, w: u32) -> FrameKey {
        FrameKey {
            state: "idle".into(),
            frame,
            w,
            h: 8,
            theme: "graphite".into(),
        }
    }

    #[test]
    fn cache_builds_once_per_key() {
        let mut c = FrameCache::default();
        let mut builds = 0;
        for _ in 0..3 {
            c.get_or_insert_with(key(0, 15), || {
                builds += 1;
                vec![1]
            });
        }
        assert_eq!(builds, 1);
        c.get_or_insert_with(key(1, 15), || vec![2]);
        c.get_or_insert_with(key(0, 30), || vec![3]);
        assert_eq!(c.len(), 3);
        c.retain_size(30, 8, "graphite");
        assert_eq!(c.len(), 1);
        assert!(!c.is_empty());
    }
}
