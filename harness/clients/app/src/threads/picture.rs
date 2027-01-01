//! The bytes of a picture that is commented on (decision 0227, proposed): checked, turned upright, kept as the app's own
//! copy, and drawn with its numbers for a message. [`numbered`] is the one function that draws on a picture.
//!
//! A copy is `<home>/state/threads/pictures/<session's key>/<id>/<its name>`; beside it stand the `numbered-<hash>.png`
//! made for messages, whose name says what is drawn, so a path an agent holds never shows other numbers. `dir` below is
//! the session's folder there.
//!
//! Limits: png and jpg, [`BYTES_MAX`] and [`PIXELS_MAX`]. A picture that had to be turned is encoded again, so its copy
//! has no EXIF and no colour profile.

use std::io::{Cursor, Read as _};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};
use parking_lot::Mutex;
use sha2::{Digest as _, Sha256};

use super::*;

/// The largest picture that takes a comment.
pub(crate) const BYTES_MAX: usize = 5 << 20;
const PIXELS_MAX: u64 = 40_000_000;
/// One that was turned can be larger than its file was.
const KEPT_MAX: usize = 20 << 20;
/// What a decoder may take, in bytes.
const MEMORY: u64 = 400 << 20;
/// The pictures of one session that have a comment.
pub(super) const KEPT: usize = 20;
/// Copies with no comment, of boxes that were closed: past it the oldest go at once, the others after [`UNUSED`].
const SPARE: usize = 10;
const UNUSED: Duration = Duration::from_secs(24 * 60 * 60);
/// The numbered copies of one picture.
const DRAWN: usize = 10;
/// The longest side of a numbered copy, in pixels.
const SIDE: u32 = 2_000;
/// The end of a long name: the path of a copy is then one that Windows opens.
const NAME_MAX: usize = 80;
/// The rings and badges, and what sets them off on any picture.
const INK: Rgba<u8> = Rgba([217, 30, 76, 255]);
const EDGE: Rgba<u8> = Rgba([255, 255, 255, 255]);

/// One picture at a time: decoded, the largest takes 320 MB.
static ONE: Mutex<()> = Mutex::new(());

/// A spot as it is drawn: its number, then percent from the left and from the top.
pub(super) type Numbered = (u32, f64, f64);

/// A picture as it is shown and kept: upright.
pub(super) struct Picture {
    /// Of the file's own bytes, before it was turned.
    pub id: String,
    pub bytes: Vec<u8>,
    format: ImageFormat,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    /// The picture `bytes` are, turned when its EXIF says so. Decoded whole: a damaged one is refused here.
    pub fn of(bytes: Vec<u8>) -> R<Self> {
        let _one = ONE.lock();
        let id = id_of(&bytes);
        let (format, turn, mut image) = decoded(&bytes)?;
        image.apply_orientation(turn);
        let (width, height) = (image.width(), image.height());
        let bytes = if turn == Orientation::NoTransforms {
            bytes
        } else {
            encoded(&image, format)?
        };
        if bytes.len() > KEPT_MAX {
            return no(
                "the picture is too large once it is turned upright",
                "Turn it in the system's app and save it, then comment on that one",
            );
        }
        Ok(Self {
            id,
            bytes,
            format,
            width,
            height,
        })
    }

    /// The app's own copy at `path`, upright already.
    pub fn kept(path: &Path, id: String) -> R<Self> {
        let bytes = bytes_of(path, KEPT_MAX)?;
        let (format, (width, height)) = {
            let (format, decoder) = decoder(&bytes)?;
            (format, decoder.dimensions())
        };
        Ok(Self {
            id,
            bytes,
            format,
            width,
            height,
        })
    }

    pub fn src(&self) -> String {
        let mime = self.format.to_mime_type();
        format!("data:{mime};base64,{}", STANDARD.encode(&self.bytes))
    }
}

/// The first 80 bits of the SHA-256 of `bytes`, in base32.
pub(super) fn id_of(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let word = |part: &[u8]| base32(part.iter().fold(0, |n, b| (n << 8) | u64::from(*b)));
    word(&hash[..5]) + &word(&hash[5..10])
}

pub(super) fn is_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
}

/// Whether a file is named as a picture that takes a comment.
pub(super) fn is_named(name: &str) -> bool {
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    ["png", "jpg", "jpeg"]
        .iter()
        .any(|k| end.eq_ignore_ascii_case(k))
}

fn is_drawn(name: &str) -> bool {
    let hash = name.strip_prefix("numbered-");
    hash.and_then(|n| n.strip_suffix(".png"))
        .is_some_and(is_id)
}

/// What a file of at most `max` bytes holds.
pub(super) fn bytes_of(path: &Path, max: usize) -> R<Vec<u8>> {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|f| f.take(max as u64 + 1).read_to_end(&mut bytes));
    if let Err(e) = read {
        return no(
            format!("the picture cannot be read ({e})"),
            "Check that the file is there and that you may open it",
        );
    }
    if bytes.len() > max {
        return no(
            format!("the picture is over {} MB", max >> 20),
            "Save it smaller, then comment on that one",
        );
    }
    Ok(bytes)
}

fn damaged<T>(e: &image::ImageError) -> R<T> {
    no(
        format!("the picture does not read ({e})"),
        "Save it again as a png or jpg, then comment on that one",
    )
}

/// Its size is checked before anything is decoded.
fn decoder(bytes: &[u8]) -> R<(ImageFormat, impl ImageDecoder)> {
    let format = match image::guess_format(bytes) {
        Ok(format @ (ImageFormat::Png | ImageFormat::Jpeg)) => format,
        _ => {
            return no(
                "only a png or jpg picture takes a comment",
                "Save it as a png, then comment on that one",
            );
        }
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(MEMORY);
    reader.limits(limits);
    let decoder = match reader.into_decoder() {
        Ok(decoder) => decoder,
        Err(e) => return damaged(&e),
    };
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > PIXELS_MAX {
        return no(
            format!("the picture has {w} x {h} pixels, over the 40 million a comment takes"),
            "Save it smaller, then comment on that one",
        );
    }
    Ok((format, decoder))
}

fn decoded(bytes: &[u8]) -> R<(ImageFormat, Orientation, DynamicImage)> {
    let (format, mut decoder) = decoder(bytes)?;
    // An EXIF that does not read turns nothing.
    let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    match DynamicImage::from_decoder(decoder) {
        Ok(image) => Ok((format, turn, image)),
        Err(e) => damaged(&e),
    }
}

fn encoded(image: &DynamicImage, format: ImageFormat) -> R<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    let done = if format == ImageFormat::Jpeg {
        // The encoder takes no alpha and no 16 bits.
        image
            .to_rgb8()
            .write_with_encoder(JpegEncoder::new_with_quality(&mut out, 92))
    } else {
        image.write_to(&mut out, format)
    };
    match done {
        Ok(()) => Ok(out.into_inner()),
        Err(e) => damaged(&e),
    }
}

/// The app's copy of the picture `id`.
pub(super) fn find(dir: &Path, id: &str) -> Option<PathBuf> {
    let of = dir.join(id);
    let names = std::fs::read_dir(&of)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok());
    let name = names.filter(|n| is_named(n) && !is_drawn(n)).min()?;
    Some(of.join(name))
}

fn unwritten(path: &Path, e: &io::Error) -> CallError {
    CallError::refused(
        format!("the picture was not kept: {}: {e}", path.display()),
        "Check that the folder is writable and the disk is not full, then try again",
    )
}

/// A file to copy as a session's picture.
#[derive(Debug)]
pub(super) struct Source {
    pub from: PathBuf,
    pub dir: PathBuf,
    /// What it was when the person pressed a place in it.
    pub id: Option<String>,
}

impl Source {
    /// Copies it, when that is not done already: where the copy is.
    pub fn keep(&self) -> R<PathBuf> {
        let bytes = bytes_of(&self.from, BYTES_MAX)?;
        let id = id_of(&bytes);
        if self.id.as_ref().is_some_and(|was| *was != id) {
            return changed();
        }
        if let Some(there) = find(&self.dir, &id) {
            return Ok(there);
        }
        let picture = Picture::of(bytes)?;
        let name = self.from.file_name().unwrap_or_default().to_string_lossy();
        let over = name.chars().count().saturating_sub(NAME_MAX);
        let mut name: String = name.chars().skip(over).collect();
        if is_drawn(&name) {
            name.insert_str(0, "picture-");
        }
        let to = self.dir.join(&picture.id).join(name);
        std::fs::create_dir_all(self.dir.join(&picture.id))
            .and_then(|()| atomic::write_private(&to, &picture.bytes))
            .map_err(|e| unwritten(&to, &e))?;
        Ok(to)
    }
}

pub(super) fn changed<T>() -> R<T> {
    no(
        "the picture changed since you saw it",
        "Press the place again",
    )
}

/// Removes the copies no comment uses: those over a day old, and the oldest past [`SPARE`].
pub(super) fn sweep(dir: &Path, used: &HashSet<String>, now: SystemTime) {
    let mut unused: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_str().is_none_or(|n| !used.contains(n)))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    unused.sort_unstable_by(|a, b| b.cmp(a));
    for (i, (at, path)) in unused.iter().enumerate() {
        if i >= SPARE || now.duration_since(*at).is_ok_and(|age| age > UNUSED) {
            // One that is open now goes at the next sweep.
            let _ = std::fs::remove_dir_all(path);
        }
    }
    // Only an empty one goes.
    let _ = std::fs::remove_dir(dir);
}

/// The path of the picture `id` with `spots` drawn on it, drawn once for the same spots.
pub(super) fn drawn(dir: &Path, id: &str, spots: &[Numbered]) -> R<PathBuf> {
    let Some(kept) = find(dir, id) else {
        return no(
            "Orrery's copy of it is gone",
            "Comment on the picture again to send it along",
        );
    };
    let of = dir.join(id);
    let name = |spots| format!("numbered-{}.png", id_of(format!("{spots:?}").as_bytes()));
    let to = of.join(name(spots));
    if to.is_file() {
        return Ok(to);
    }
    let bytes = {
        let _one = ONE.lock();
        let (_, _, image) = decoded(&bytes_of(&kept, KEPT_MAX)?)?;
        encoded(&numbered(image, spots).into(), ImageFormat::Png)?
    };
    atomic::write_private(&to, bytes).map_err(|e| unwritten(&to, &e))?;
    let mut all: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(&of)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(is_drawn) && e.path() != to)
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort_unstable_by(|a, b| b.cmp(a));
    for (_, old) in all.iter().skip(DRAWN - 1) {
        let _ = std::fs::remove_file(old);
    }
    Ok(to)
}

/// Three columns and five rows a digit, the left column first in a row's bits.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// Where a spot is drawn on a picture of `w` by `h`, in pixels.
struct Drawn {
    /// The ring: the middle is the place itself.
    at: (f64, f64),
    ring: f64,
    /// The badge, a pill: its middle, its half height and its half width.
    badge: (f64, f64),
    half: f64,
    wide: f64,
    /// A dot of a digit.
    dot: f64,
}

impl Drawn {
    fn of((w, h): (u32, u32), (n, x, y): Numbered) -> Self {
        let (w, h) = (f64::from(w), f64::from(h));
        let half = (w.max(h) / 60.0).clamp(9.0, 24.0).round();
        let ring = (half * 0.8).round();
        let dot = (half / 4.5).floor();
        // Each digit has three columns, and one between two.
        let text = (4 * n.to_string().len() - 1) as f64 * dot;
        let wide = half.max(text / 2.0 + half / 2.0);
        let at = (x / 100.0 * w, y / 100.0 * h);
        let away = ring + 2.0;
        let right = at.0 + away + 2.0 * wide;
        let up = at.1 - away - 2.0 * half;
        let badge = (
            if right <= w {
                at.0 + away + wide
            } else {
                at.0 - away - wide
            },
            if up >= 0.0 {
                at.1 - away - half
            } else {
                at.1 + away + half
            },
        );
        Self {
            at,
            ring,
            badge,
            half,
            wide,
            dot,
        }
    }

    /// The colour of the pixel whose middle is `(x, y)`; `None` where the picture stays.
    fn colour(&self, digits: &[usize], x: f64, y: f64) -> Option<Rgba<u8>> {
        let (dx, dy) = (x - self.badge.0, y - self.badge.1);
        let pill = (dx.abs() - (self.wide - self.half)).max(0.0).hypot(dy);
        if pill <= self.half {
            let left = (4 * digits.len() - 1) as f64 * self.dot / 2.0;
            let column = ((dx + left) / self.dot).floor();
            let row = ((dy + 2.5 * self.dot) / self.dot).floor();
            let on = column >= 0.0 && (0.0..5.0).contains(&row) && {
                let (column, row) = (column as usize, row as usize);
                let digit = digits.get(column / 4);
                digit.is_some_and(|d| {
                    column % 4 < 3 && DIGITS[*d][row] & (0b100 >> (column % 4)) != 0
                })
            };
            return Some(if on { EDGE } else { INK });
        }
        let off = ((x - self.at.0).hypot(y - self.at.1) - self.ring).abs();
        if off <= 1.5 {
            return Some(INK);
        }
        (pill <= self.half + 1.5 || off <= 3.0).then_some(EDGE)
    }
}

/// `picture` with a ring at the exact place of each of `spots` and its number beside it, up and to the right, turned
/// inwards at an edge; at most [`SIDE`] pixels on its longest side.
pub(super) fn numbered(picture: DynamicImage, spots: &[Numbered]) -> RgbaImage {
    let picture = if picture.width().max(picture.height()) > SIDE {
        picture.resize(SIDE, SIDE, FilterType::Triangle)
    } else {
        picture
    };
    let mut out = picture.into_rgba8();
    let size = out.dimensions();
    for spot in spots {
        let d = Drawn::of(size, *spot);
        let digits: Vec<usize> = spot
            .0
            .to_string()
            .bytes()
            .map(|b| usize::from(b - b'0'))
            .collect();
        let far = d.ring + 2.0 * (d.wide.max(d.half)) + 6.0;
        let from = |at: f64| (at - far).max(0.0) as u32;
        let to = |at: f64, side: u32| ((at + far).max(0.0) as u32).min(side);
        for y in from(d.at.1)..to(d.at.1, size.1) {
            for x in from(d.at.0)..to(d.at.0, size.0) {
                if let Some(c) = d.colour(&digits, f64::from(x) + 0.5, f64::from(y) + 0.5) {
                    out.put_pixel(x, y, c);
                }
            }
        }
    }
    out
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const GREY: Rgba<u8> = Rgba([128, 128, 128, 255]);

    fn plain(w: u32, h: u32) -> DynamicImage {
        RgbaImage::from_pixel(w, h, GREY).into()
    }

    /// A png of one grey; `shade` makes its bytes another picture's.
    pub(in crate::threads) fn png(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let image = RgbaImage::from_pixel(w, h, Rgba([shade, 128, 128, 255]));
        encoded(&image.into(), ImageFormat::Png).unwrap()
    }

    /// A jpg whose EXIF says `orientation`, its left half dark.
    fn jpg(w: u32, h: u32, orientation: u8) -> Vec<u8> {
        let image = RgbaImage::from_fn(w, h, |x, _| {
            let shade = if x < w / 2 { 10 } else { 245 };
            Rgba([shade, shade, shade, 255])
        });
        let bytes = encoded(&image.into(), ImageFormat::Jpeg).unwrap();
        // One entry, 0x0112, in a little-endian TIFF.
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
        let mut out = bytes[..2].to_vec();
        out.extend([0xff, 0xe1]);
        out.extend((exif.len() as u16 + 2).to_be_bytes());
        out.extend(exif);
        out.extend(&bytes[2..]);
        out
    }

    fn why<T>(r: R<T>) -> String {
        match r {
            Err(e @ CallError::Refused { .. }) => e.said(),
            Err(e) => panic!("an error with no fix: {e}"),
            Ok(_) => panic!("it was taken"),
        }
    }

    #[test]
    fn numbers_are_drawn_at_their_percent() {
        for (w, h, side) in [(800, 600, 800), (4_000, 1_000, 2_000)] {
            for (n, x, y) in [
                (1, 50.0, 50.0),
                (2, 1.0, 1.0),
                (10, 99.0, 1.0),
                (1, 99.0, 99.0),
                (10, 1.0, 99.0),
            ] {
                let out = numbered(plain(w, h), &[(n, x, y)]);
                let size = out.dimensions();
                assert_eq!(size.0, side);
                assert_eq!(size.1, h * side / w);
                let (cx, cy) = (
                    x / 100.0 * f64::from(size.0),
                    y / 100.0 * f64::from(size.1),
                );
                let at = |x: f64, y: f64| *out.get_pixel(x as u32, y as u32);
                assert_eq!(at(cx, cy), GREY, "the place itself stays as it was");
                let d = Drawn::of(size, (n, x, y));
                // The side of the ring away from the badge, inside the picture or not drawn at all.
                let inwards = if d.badge.0 > cx { -d.ring } else { d.ring };
                if (0.0..f64::from(size.0)).contains(&(cx + inwards)) {
                    assert_eq!(at(cx + inwards, cy), INK, "{n} at {x}, {y}");
                }
                assert_eq!(d.badge.0 > cx, x < 99.0, "turned inwards at the right");
                assert_eq!(d.badge.1 < cy, y > 1.0, "turned inwards at the top");
                assert!(d.badge.0 - d.wide >= 0.0 && d.badge.0 + d.wide <= f64::from(size.0));
                assert!(d.badge.1 - d.half >= 0.0 && d.badge.1 + d.half <= f64::from(size.1));
                // The badge has its own ground, and its digits are on it.
                assert_eq!(at(d.badge.0, d.badge.1 - d.half + 1.0), INK);
                let (l, t) = ((d.badge.0 - d.wide) as u32, (d.badge.1 - d.half) as u32);
                // Clear of the badge's own edge.
                let (wide, high) = (d.wide as u32 / 2, d.half as u32 / 2);
                let lit = (t + high..t + 3 * high)
                    .flat_map(|y| (l + wide..l + 3 * wide).map(move |x| (x, y)))
                    .filter(|(x, y)| *out.get_pixel(*x, *y) == EDGE)
                    .count();
                assert!(lit > 0, "no digit of {n}");
            }
        }
        let two = numbered(plain(800, 600), &[(2, 50.0, 50.0)]);
        assert_ne!(two, numbered(plain(800, 600), &[(1, 50.0, 50.0)]));
        assert_ne!(two, numbered(plain(800, 600), &[(10, 50.0, 50.0)]));
    }

    #[test]
    fn a_phones_photo_is_turned_before_the_percent() {
        let photo = jpg(64, 32, 6);
        let id = id_of(&photo);
        let p = Picture::of(photo).unwrap();
        assert_eq!(p.id, id, "known by the file's own bytes");
        assert_eq!((p.width, p.height), (32, 64));
        assert!(!p.bytes.windows(4).any(|w| w == b"Exif"));
        let (_, turn, image) = decoded(&p.bytes).unwrap();
        assert_eq!(turn, Orientation::NoTransforms);
        // Turned a quarter to the right: what was its left is its top.
        let shade = |y: u32| image.to_rgb8().get_pixel(16, y).0[0];
        assert!(shade(4) < 80 && shade(60) > 180, "{} {}", shade(4), shade(60));
        let as_it_is = jpg(64, 32, 1);
        let p = Picture::of(as_it_is.clone()).unwrap();
        assert_eq!((p.width, p.height), (64, 32));
        assert_eq!(p.bytes, as_it_is, "not encoded again");
        assert!(p.src().starts_with("data:image/jpeg;base64,"));
    }

    /// What a PNG's chunk ends in.
    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0_u32, |crc, b| {
            (0..8).fold(crc ^ u32::from(*b), |c, _| {
                (c >> 1) ^ (0xedb8_8320 * (c & 1))
            })
        })
    }

    #[test]
    fn what_is_no_picture_or_too_large_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let of = |name: &str, bytes: &[u8]| {
            let from = dir.path().join(name);
            std::fs::write(&from, bytes).unwrap();
            let source = Source {
                from,
                dir: dir.path().join("kept"),
                id: None,
            };
            why(source.keep())
        };
        assert!(of("a.gif", b"GIF89a\x01\0\x01\0\0\0\0;").contains("only a png or jpg"));
        assert!(of("text.png", b"no picture").contains("only a png or jpg"));
        let whole = png(64, 64, 7);
        assert!(of("cut.png", &whole[..whole.len() / 2]).contains("Save it again"));
        let mut large = whole.clone();
        large.resize(BYTES_MAX + 1, 0);
        assert!(of("large.png", &large).contains("over 5 MB"));
        // Its first chunk says 30,000 by 30,000: the signature, a length, then what the sum is of.
        let mut wide = whole;
        wide[16..20].copy_from_slice(&30_000_u32.to_be_bytes());
        wide[20..24].copy_from_slice(&30_000_u32.to_be_bytes());
        let sum = crc(&wide[12..29]);
        wide[29..33].copy_from_slice(&sum.to_be_bytes());
        let said = of("wide.png", &wide);
        assert!(said.contains("30000 x 30000") && said.contains("Save it smaller"), "{said}");
        assert!(!dir.path().join("kept").exists(), "nothing is written");
    }

    #[test]
    fn ten_numbered_copies_stay_and_the_same_numbers_are_drawn_once() {
        let home = tempfile::tempdir().unwrap();
        let (from, dir) = (home.path().join("a.png"), home.path().join("kept"));
        std::fs::write(&from, png(40, 40, 1)).unwrap();
        let source = Source {
            from,
            dir: dir.clone(),
            id: None,
        };
        let kept = source.keep().unwrap();
        assert_eq!(source.keep().unwrap(), kept, "kept once");
        let id = id_of(&std::fs::read(&kept).unwrap());
        let first = drawn(&dir, &id, &[(1, 5.0, 5.0)]).unwrap();
        assert_eq!(drawn(&dir, &id, &[(1, 5.0, 5.0)]).unwrap(), first);
        for n in 2..14 {
            assert!(drawn(&dir, &id, &[(n, 5.0, 5.0)]).unwrap().is_file());
        }
        // The picture itself, and ten.
        assert_eq!(std::fs::read_dir(dir.join(&id)).unwrap().count(), DRAWN + 1);
        assert_eq!(find(&dir, &id), Some(kept));
    }
}
