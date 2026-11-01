//! SVG to pixels.

use resvg::{tiny_skia, usvg};

/// Straight (non-premultiplied) RGBA, row-major, `w * h * 4` bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl RgbaImage {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.w + x) * 4) as usize;
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }

    /// Any pixel with alpha.
    pub fn has_ink(&self) -> bool {
        self.data.chunks_exact(4).any(|p| p[3] != 0)
    }

    /// PNG bytes (iTerm2 wants a file format).
    pub fn to_png(&self) -> Option<Vec<u8>> {
        let mut pm = tiny_skia::Pixmap::new(self.w, self.h)?;
        for (dst, src) in pm.pixels_mut().iter_mut().zip(self.data.chunks_exact(4)) {
            let c = tiny_skia::ColorU8::from_rgba(src[0], src[1], src[2], src[3]);
            *dst = c.premultiply();
        }
        pm.encode_png().ok()
    }
}

/// Render `svg` into a `w_px` x `h_px` transparent canvas, scaled to fit and
/// centred. A malformed SVG or a zero size gives a blank canvas, never a panic:
/// a broken mark must not take the terminal down.
pub fn rasterize(svg: &str, w_px: u32, h_px: u32) -> RgbaImage {
    let blank = |w: u32, h: u32| RgbaImage {
        w,
        h,
        data: vec![0; (w * h * 4) as usize],
    };
    if w_px == 0 || h_px == 0 {
        return blank(w_px, h_px);
    }
    let Ok(tree) = usvg::Tree::from_str(svg, &usvg::Options::default()) else {
        return blank(w_px, h_px);
    };
    let Some(mut pm) = tiny_skia::Pixmap::new(w_px, h_px) else {
        return blank(w_px, h_px);
    };
    let size = tree.size();
    let s = (w_px as f32 / size.width()).min(h_px as f32 / size.height());
    let dx = (w_px as f32 - size.width() * s) / 2.0;
    let dy = (h_px as f32 - size.height() * s) / 2.0;
    let ts = tiny_skia::Transform::from_scale(s, s).post_translate(dx, dy);
    resvg::render(&tree, ts, &mut pm.as_mut());
    let mut data = Vec::with_capacity((w_px * h_px * 4) as usize);
    for p in pm.pixels() {
        let c = p.demultiply();
        data.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    RgbaImage {
        w: w_px,
        h: h_px,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
      <defs>
        <linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient>
        <radialGradient id="r"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#0f0"/></radialGradient>
        <filter id="f"><feDropShadow dx="2" dy="2" stdDeviation="2"/></filter>
        <filter id="b"><feGaussianBlur stdDeviation="1"/></filter>
      </defs>
      <circle cx="50" cy="50" r="30" fill="url(#r)" filter="url(#f)"/>
      <circle cx="50" cy="50" r="40" fill="none" stroke="url(#g)" stroke-width="6"
              stroke-dasharray="20 10" opacity="0.9" transform="rotate(30 50 50)" filter="url(#b)"/>
    </svg>"##;

    #[test]
    fn a_gradient_stroked_svg_rasterises_at_the_asked_size() {
        let img = rasterize(SVG, 60, 40);
        assert_eq!((img.w, img.h), (60, 40));
        assert_eq!(img.data.len(), 60 * 40 * 4);
        assert!(img.has_ink());
        // The 100x100 art is centred in a 60x40 box: the left margin is clear,
        // the middle is painted.
        assert_eq!(img.pixel(1, 20)[3], 0);
        assert!(img.pixel(30, 20)[3] > 0);
    }

    #[test]
    fn gradient_and_shadow_change_colour_across_the_shape() {
        let img = rasterize(SVG, 100, 100);
        assert_ne!(img.pixel(50, 50), img.pixel(50, 30));
    }

    #[test]
    fn a_broken_svg_is_blank_not_a_panic() {
        let img = rasterize("<svg", 8, 8);
        assert_eq!((img.w, img.h), (8, 8));
        assert!(!img.has_ink());
        assert!(!rasterize(SVG, 0, 0).has_ink());
    }

    #[test]
    fn png_has_the_signature() {
        let png = rasterize(SVG, 16, 16).to_png().unwrap();
        assert_eq!(&png[..4], &[0x89, b'P', b'N', b'G']);
    }
}
