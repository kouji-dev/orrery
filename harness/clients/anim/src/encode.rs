//! Escape sequences that put an image in the terminal.

use crate::raster::RgbaImage;
use base64::{Engine, engine::general_purpose::STANDARD as B64};

const ESC: &str = "\x1b";

/// Kitty graphics: RGBA zlib-compressed (`o=z`) in base64 chunks of at most
/// 4096, `m=1` on every chunk but the last. Image id and placement id are
/// fixed, so a new frame replaces the previous one in place. `cols` x `rows`
/// is the cell box.
pub fn kitty(img: &RgbaImage, id: u32, cols: u16, rows: u16) -> Vec<u8> {
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&img.data, 6);
    let b64 = B64.encode(&packed);
    let chunks: Vec<&[u8]> = b64.as_bytes().chunks(4096).collect();
    let mut out = Vec::with_capacity(b64.len() + 64 * chunks.len());
    for (i, c) in chunks.iter().enumerate() {
        let more = u8::from(i + 1 < chunks.len());
        if i == 0 {
            out.extend_from_slice(
                format!(
                    "{ESC}_Ga=T,f=32,s={},v={},i={id},p=1,c={cols},r={rows},C=1,q=2,o=z,m={more};",
                    img.w, img.h
                )
                .as_bytes(),
            );
        } else {
            out.extend_from_slice(format!("{ESC}_Gm={more},q=2;").as_bytes());
        }
        out.extend_from_slice(c);
        out.extend_from_slice(format!("{ESC}\\").as_bytes());
    }
    out
}

/// Delete the image (and free its data). Send on drop and on a layout change.
pub fn kitty_delete(id: u32) -> Vec<u8> {
    format!("{ESC}_Ga=d,d=I,i={id},q=2{ESC}\\").into_bytes()
}

/// iTerm2 inline image (OSC 1337), sized in cells.
pub fn iterm2(img: &RgbaImage, cols: u16, rows: u16) -> Vec<u8> {
    let png = img.to_png().unwrap_or_default();
    format!(
        "{ESC}]1337;File=inline=1;size={};width={cols};height={rows};preserveAspectRatio=0:{}\x07",
        png.len(),
        B64.encode(&png)
    )
    .into_bytes()
}

/// Kitty graphics from a PNG file already in base64 (`f=100`, decision 0090's
/// `image`): chunked as [`kitty`] chunks, no decode on this side.
pub fn kitty_png_b64(png_b64: &str, id: u32, cols: u16, rows: u16) -> Vec<u8> {
    let chunks: Vec<&[u8]> = png_b64.as_bytes().chunks(4096).collect();
    let mut out = Vec::with_capacity(png_b64.len() + 64 * chunks.len());
    for (i, c) in chunks.iter().enumerate() {
        let more = u8::from(i + 1 < chunks.len());
        if i == 0 {
            out.extend_from_slice(
                format!("{ESC}_Ga=T,f=100,i={id},p=1,c={cols},r={rows},C=1,q=2,m={more};")
                    .as_bytes(),
            );
        } else {
            out.extend_from_slice(format!("{ESC}_Gm={more},q=2;").as_bytes());
        }
        out.extend_from_slice(c);
        out.extend_from_slice(format!("{ESC}\\").as_bytes());
    }
    out
}

/// iTerm2 inline image from any file already in base64 (PNG, JPEG, GIF …),
/// sized in cells.
pub fn iterm2_b64(file_b64: &str, cols: u16, rows: u16) -> Vec<u8> {
    let size = file_b64.trim_end_matches('=').len() * 3 / 4;
    format!("{ESC}]1337;File=inline=1;size={size};width={cols};height={rows};preserveAspectRatio=1:{file_b64}\x07").into_bytes()
}

/// The most colours a sixel image defines: the common terminal palette size.
const SIXEL_COLOURS: usize = 255;

/// A palette for the opaque pixels of `img` by median cut, and each pixel's
/// index into it (`u16::MAX` for a transparent one). Colours are binned to
/// 6 bits a channel first, so a large image stays cheap; each palette entry is
/// the mean of the pixels in its box.
fn quantise(img: &RgbaImage, max: usize) -> (Vec<[u8; 3]>, Vec<u16>) {
    use std::collections::HashMap;
    let key = |p: &[u8]| {
        (u32::from(p[0] >> 2) << 12) | (u32::from(p[1] >> 2) << 6) | u32::from(p[2] >> 2)
    };
    // bin -> (sum r, sum g, sum b, count)
    let mut bins: HashMap<u32, [u64; 4]> = HashMap::new();
    for p in img.data.chunks_exact(4).filter(|p| p[3] >= 128) {
        let e = bins.entry(key(p)).or_default();
        e[0] += u64::from(p[0]);
        e[1] += u64::from(p[1]);
        e[2] += u64::from(p[2]);
        e[3] += 1;
    }
    let mut boxes: Vec<Vec<(u32, [u64; 4])>> = vec![bins.into_iter().collect()];
    while boxes.len() < max {
        // Split the box holding the most pixels that still has two bins.
        let Some((at, _)) = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .max_by_key(|(_, b)| b.iter().map(|(_, e)| e[3]).sum::<u64>())
        else {
            break;
        };
        let mut b = boxes.swap_remove(at);
        let range = |ch: u32| {
            let v = b.iter().map(|(k, _)| (*k >> ch) & 63);
            v.clone().max().unwrap_or(0) - v.min().unwrap_or(0)
        };
        let ch = [12, 6, 0]
            .into_iter()
            .max_by_key(|&c| range(c))
            .unwrap_or(10);
        b.sort_by_key(|(k, _)| (*k >> ch) & 63);
        let total: u64 = b.iter().map(|(_, e)| e[3]).sum();
        let (mut run, mut cut) = (0u64, 1usize);
        for (i, (_, e)) in b.iter().enumerate() {
            run += e[3];
            if run * 2 >= total {
                cut = (i + 1).clamp(1, b.len() - 1);
                break;
            }
        }
        let hi = b.split_off(cut);
        boxes.push(b);
        boxes.push(hi);
    }
    let mut palette = Vec::with_capacity(boxes.len());
    let mut of_bin: HashMap<u32, u16> = HashMap::new();
    for (i, b) in boxes.iter().enumerate() {
        let n: u64 = b.iter().map(|(_, e)| e[3]).sum::<u64>().max(1);
        let mean = |c: usize| (b.iter().map(|(_, e)| e[c]).sum::<u64>() / n) as u8;
        palette.push([mean(0), mean(1), mean(2)]);
        for (k, _) in b {
            of_bin.insert(*k, i as u16);
        }
    }
    let idx = img
        .data
        .chunks_exact(4)
        .map(|p| {
            if p[3] < 128 {
                u16::MAX
            } else {
                of_bin[&key(p)]
            }
        })
        .collect();
    (palette, idx)
}

/// The background a picture is flattened onto for a theme. Paper sets the
/// terminal's default background to this (decision 0017); graphite draws on the
/// terminal's own, which nothing asks for, so this is the theme's.
#[must_use]
pub fn background_of(theme: &str) -> [u8; 3] {
    if theme == "paper" {
        [0xf2, 0xf2, 0xf2]
    } else {
        [0x12, 0x13, 0x15]
    }
}

/// `img` with its partly transparent pixels blended onto `bg`, for Sixel, whose
/// pixels are on or off. A fully transparent pixel stays so.
#[must_use]
pub fn flatten(img: &RgbaImage, bg: [u8; 3]) -> RgbaImage {
    let mut data = img.data.clone();
    for p in data.chunks_exact_mut(4) {
        let a = u32::from(p[3]);
        if a == 0 {
            continue;
        }
        for (c, b) in p.iter_mut().zip(bg) {
            *c = ((u32::from(*c) * a + u32::from(b) * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 0xff;
    }
    RgbaImage {
        w: img.w,
        h: img.h,
        data,
    }
}

/// Sixel with at most 255 colours chosen by median cut. `P2=1`: pixels with
/// alpha under 128 are left unset, so the terminal background shows through.
pub fn sixel(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = (img.w as usize, img.h as usize);
    let (palette, idx) = quantise(img, SIXEL_COLOURS);
    let mut used = vec![false; palette.len()];
    for &i in idx.iter().filter(|&&i| i != u16::MAX) {
        used[usize::from(i)] = true;
    }
    let mut out = format!("{ESC}P0;1;0q\"1;1;{w};{h}").into_bytes();
    for (c, _) in used.iter().enumerate().filter(|(_, u)| **u) {
        let [r, g, b] = palette[c];
        let pct = |v: u8| (u32::from(v) * 100 + 127) / 255;
        out.extend_from_slice(format!("#{c};2;{};{};{}", pct(r), pct(g), pct(b)).as_bytes());
    }
    for band in (0..h).step_by(6) {
        let rows = (h - band).min(6);
        let mut first = true;
        for (c, _) in used.iter().enumerate().filter(|(_, u)| **u) {
            let mut line = Vec::with_capacity(w);
            let mut any = false;
            for x in 0..w {
                let mut bits = 0u8;
                for r in 0..rows {
                    if idx[(band + r) * w + x] == c as u16 {
                        bits |= 1 << r;
                    }
                }
                any |= bits != 0;
                line.push(63 + bits);
            }
            if !any {
                continue;
            }
            if !first {
                out.push(b'$');
            }
            first = false;
            out.extend_from_slice(format!("#{c}").as_bytes());
            rle(&line, &mut out);
        }
        out.push(b'-');
    }
    out.extend_from_slice(format!("{ESC}\\").as_bytes());
    out
}

fn rle(line: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < line.len() {
        let ch = line[i];
        let mut n = 1;
        while i + n < line.len() && line[i + n] == ch {
            n += 1;
        }
        if n > 3 {
            out.extend_from_slice(format!("!{n}").as_bytes());
            out.push(ch);
        } else {
            out.extend(std::iter::repeat_n(ch, n));
        }
        i += n;
    }
}

/// Draw `seq` with its top-left at 0-based cell (`col`, `row`), leaving the
/// cursor where it was (DECSC / DECRC around the write).
pub fn at_cell(col: u16, row: u16, seq: &[u8]) -> Vec<u8> {
    let mut out = format!("{ESC}7{ESC}[{};{}H", row + 1, col + 1).into_bytes();
    out.extend_from_slice(seq);
    out.extend_from_slice(format!("{ESC}8").as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_pixel_is_blended_onto_the_background_and_a_clear_one_stays_clear() {
        let img = RgbaImage {
            w: 3,
            h: 1,
            data: vec![255, 255, 255, 128, 10, 20, 30, 255, 9, 9, 9, 0],
        };
        let flat = flatten(&img, [0, 0, 0]);
        assert_eq!(
            flat.pixel(0, 0),
            [128, 128, 128, 255],
            "half white on black"
        );
        assert_eq!(flat.pixel(1, 0), [10, 20, 30, 255], "opaque is untouched");
        assert_eq!(flat.pixel(2, 0)[3], 0, "transparent stays");
        // Under the 128 the encoder used to drop: drawn now, as a faint edge.
        let faint = RgbaImage {
            w: 1,
            h: 1,
            data: vec![255, 255, 255, 51],
        };
        let seq = String::from_utf8(sixel(&flatten(&faint, [0, 0, 0]))).unwrap();
        assert!(seq.contains(";2;20;20;20"), "{seq}");
    }

    #[test]
    fn png_data_goes_to_kitty_and_iterm2_as_it_came() {
        let b64 = "iVBORw0KGgo=";
        let k = String::from_utf8(kitty_png_b64(b64, 7, 4, 2)).unwrap();
        assert!(
            k.starts_with("\x1b_Ga=T,f=100,i=7,p=1,c=4,r=2")
                && k.contains(b64)
                && k.ends_with("\x1b\\"),
            "{k:?}"
        );
        let i = String::from_utf8(iterm2_b64(b64, 4, 2)).unwrap();
        assert!(
            i.starts_with("\x1b]1337;File=inline=1;size=8;width=4;height=2")
                && i.ends_with(":iVBORw0KGgo=\x07"),
            "{i:?}"
        );
    }
    use crate::raster::rasterize;

    fn solid(w: u32, h: u32, px: [u8; 4]) -> RgbaImage {
        RgbaImage {
            w,
            h,
            data: px.repeat((w * h) as usize),
        }
    }

    /// Pixels that do not compress, so the encoders chunk.
    fn noisy(w: u32, h: u32) -> RgbaImage {
        let mut x = 0x2545_f491_u32;
        let data = (0..w * h * 4)
            .map(|i| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                if i % 4 == 3 { 255 } else { (x >> 8) as u8 }
            })
            .collect();
        RgbaImage { w, h, data }
    }

    #[test]
    fn kitty_data_is_zlib_of_the_rgba() {
        let img = noisy(16, 16);
        let s = String::from_utf8(kitty(&img, 3, 2, 1)).unwrap();
        assert!(s.contains(",o=z,"), "{s}");
        let body: String = s
            .split("\x1b\\")
            .filter(|p| !p.is_empty())
            .map(|p| p.split_once(';').unwrap().1.to_owned())
            .collect();
        let packed = B64.decode(body).unwrap();
        assert_eq!(
            miniz_oxide::inflate::decompress_to_vec_zlib(&packed).unwrap(),
            img.data
        );
        // A flat image is much smaller than its raw base64.
        let flat = kitty(&solid(64, 64, [1, 2, 3, 255]), 3, 2, 1);
        assert!(flat.len() < 400, "{}", flat.len());
    }

    #[test]
    fn sixel_keeps_a_gradients_colours_apart_with_a_cut_palette() {
        // 256 distinct greys: the old 6x7x6 cube had 6 grey levels at best.
        let data: Vec<u8> = (0..256u32)
            .flat_map(|v| [v as u8, v as u8, v as u8, 255])
            .collect();
        let img = RgbaImage { w: 256, h: 1, data };
        let t = String::from_utf8(sixel(&img)).unwrap();
        let defs = t.matches(";2;").count();
        assert!((64..=255).contains(&defs), "{defs} colours");
        // A two-colour image gets exactly its two colours.
        let mut two = solid(8, 6, [200, 30, 30, 255]);
        two.data[..16].copy_from_slice(&[10, 200, 10, 255].repeat(4));
        let t = String::from_utf8(sixel(&two)).unwrap();
        assert_eq!(t.matches(";2;").count(), 2, "{t}");
        assert!(t.contains(";2;78;12;12"), "{t}");
    }

    #[test]
    fn sixel_has_the_dcs_header_and_string_terminator() {
        let s = sixel(&solid(4, 12, [255, 0, 0, 255]));
        assert!(
            s.starts_with(b"\x1bP0;1;0q"),
            "P2=1 for a transparent background"
        );
        assert!(s.ends_with(b"\x1b\\"));
        let t = String::from_utf8(s).unwrap();
        assert!(t.contains("\"1;1;4;12"));
        assert_eq!(t.matches('-').count(), 2, "two six-row bands");
    }

    #[test]
    fn sixel_skips_transparent_pixels_and_caps_the_palette() {
        let blank = String::from_utf8(sixel(&solid(3, 6, [0, 0, 0, 0]))).unwrap();
        assert!(
            !blank.contains(";2;"),
            "no colour defined for an empty image"
        );
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>"##;
        let t = String::from_utf8(sixel(&rasterize(svg, 64, 12))).unwrap();
        assert!(t.matches(";2;").count() <= 256);
    }

    #[test]
    fn kitty_chunks_at_4096_with_m_flags() {
        let img = noisy(64, 64);
        let s = String::from_utf8(kitty(&img, 7, 15, 8)).unwrap();
        let parts: Vec<&str> = s.split("\x1b\\").filter(|p| !p.is_empty()).collect();
        assert!(parts.len() > 2);
        assert!(parts[0].starts_with("\x1b_Ga=T,f=32,s=64,v=64,i=7,p=1,c=15,r=8"));
        assert!(parts[0].contains(",m=1;"));
        for mid in &parts[1..parts.len() - 1] {
            assert!(mid.starts_with("\x1b_Gm=1"));
        }
        assert!(parts[parts.len() - 1].starts_with("\x1b_Gm=0"));
        for p in &parts {
            assert!(p.split_once(';').unwrap().1.len() <= 4096);
        }
    }

    #[test]
    fn kitty_single_chunk_is_m0_and_delete_names_the_id() {
        let s = String::from_utf8(kitty(&solid(2, 2, [0, 0, 0, 255]), 9, 1, 1)).unwrap();
        assert!(s.contains(",m=0;") && s.ends_with("\x1b\\"));
        assert_eq!(kitty_delete(9), b"\x1b_Ga=d,d=I,i=9,q=2\x1b\\");
    }

    #[test]
    fn iterm2_is_an_osc_1337_inline_file() {
        let s = String::from_utf8(iterm2(&solid(4, 4, [9, 9, 9, 255]), 15, 8)).unwrap();
        assert!(s.starts_with("\x1b]1337;File=inline=1;size="));
        assert!(s.contains("width=15;height=8"));
        assert!(s.ends_with('\x07'));
        assert!(s.contains(":iVBOR"), "base64 of a PNG signature");
    }

    #[test]
    fn writes_save_and_restore_the_cursor() {
        assert_eq!(at_cell(2, 3, b"X"), b"\x1b7\x1b[4;3HX\x1b8");
    }
}
