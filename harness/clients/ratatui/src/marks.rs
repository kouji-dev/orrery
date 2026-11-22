//! The animated mark, drawn through `orrery-anim` (decision 0043, plan 38).
//!
//! The banner's 16 × 8 box and the status line's 2 × 1 box name an animation
//! and a state (`{ anim: "orrery", state }`). What goes in the box depends on
//! what the terminal can show, settled once at startup ([`configure`]):
//!
//! * **image** (Kitty, iTerm2, Sixel): ratatui keeps the box's cells blank and
//!   marked `skip`, so it never writes over the picture; after each frame
//!   [`emit`] writes the image escape at the box. The banner's frame is the
//!   definition's fine pixel frame (`pixelFine`, else `pixel`), nearest-neighbour
//!   by a whole number, centred; the status line's is its SVG, the whole 200 box,
//!   rasterised at four times the box where the terminal scales a picture down
//!   (Kitty, iTerm2) and at the box's own pixels on Sixel. Both cached.
//! * **pixel**: truecolor without images, half-blocks from the definition's
//!   pixel frames; the 2-cell box is the state's glyph, because the logo does
//!   not survive that size (decision 0121).
//! * **glyphs**: no truecolor, the definition's glyph for the state.
//!
//! The state is global because a terminal is: one process draws one screen.
//! Painting only *records* where an image goes; the bytes are written after
//! ratatui's own, inside the same synchronized update ([`crate::terminal::draw_frame`]).

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use orrery_anim::{Caps, Draw, Mode, Player, Protocol, encode, frame_at, picture_frame_at};
use orrery_cells::AnimRef;
use orrery_proto::AnimDef;
use ratatui::buffer::{Buffer, CellDiffOption};
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::paint::ThemeKind;
use crate::widgets::pixel;

/// Which box a mark fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The banner's 16 × 8 fill.
    Block,
    /// The status line's 2 × 1 mark.
    Tiny,
}

/// Images per kind: a screen has a banner and a status, a switcher a few more.
const MAX_SLOTS: u16 = 8;

/// Whether an image protocol was ever used, so exit can delete what is left.
static IMAGES: AtomicBool = AtomicBool::new(false);

/// Reduced motion (`[ui] motion`, `ORRERY_REDUCED_MOTION`): every mark holds its settled frame.
static REDUCED: AtomicBool = AtomicBool::new(false);

/// Hold every mark on its settled frame from now on, or let them play again.
pub fn set_reduced(on: bool) {
    REDUCED.store(on, Ordering::SeqCst);
}

/// Whether marks hold their settled frame.
#[must_use]
pub fn reduced() -> bool {
    REDUCED.load(Ordering::SeqCst)
}

/// How far into `state` the mark is drawn: `elapsed`, or under reduced motion the
/// settled frame's time: a loop's first frame, a one-shot's (`done`, `error`) last.
#[must_use]
pub fn shown_elapsed(def: &AnimDef, state: &str, elapsed: u64, reduced: bool) -> u64 {
    if !reduced {
        return elapsed;
    }
    // An hour is past the end of any one-shot, which then holds its last frame.
    if def.states.get(state).is_some_and(|s| !s.looping) {
        3_600_000
    } else {
        0
    }
}

struct Since {
    kind: Kind,
    anim: String,
    state: String,
    at: u64,
    seen: bool,
}

/// An image to put at a box once the frame's cells are written.
struct Placed {
    kind: Kind,
    slot: u16,
    rect: Rect,
    anim: String,
    state: String,
    theme: &'static str,
    /// When the state began (ms on the app's clock).
    at: u64,
    frame: usize,
}

/// What was last written for a placement.
struct Sent {
    rect: Rect,
    key: String,
}

struct Ctx {
    mode: Mode,
    caps: Caps,
    defs: BTreeMap<String, Arc<AnimDef>>,
    players: BTreeMap<(String, Kind, u16), Player>,
    since: Vec<Since>,
    placed: Vec<Placed>,
    /// Images (decision 0090) painted this frame: where, and their key.
    pictures: Vec<(Rect, String)>,
    /// What was last written for each image box, by slot.
    sent_pics: BTreeMap<u16, Sent>,
    sent: BTreeMap<(Kind, u16), Sent>,
    sent_size: Option<(u16, u16)>,
}

impl Ctx {
    const fn new() -> Self {
        Self {
            mode: Mode::Pixel,
            caps: Caps {
                protocol: None,
                cell_px: orrery_anim::detect::DEFAULT_CELL,
            },
            defs: BTreeMap::new(),
            players: BTreeMap::new(),
            since: Vec::new(),
            placed: Vec::new(),
            pictures: Vec::new(),
            sent_pics: BTreeMap::new(),
            sent: BTreeMap::new(),
            sent_size: None,
        }
    }

    fn def_of(&self, id: &str) -> Option<Arc<AnimDef>> {
        self.defs.get(id).cloned().or_else(|| builtin(id))
    }

    /// Milliseconds the (`kind`, `state`) mark has been showing.
    fn elapsed(&mut self, kind: Kind, mark: &AnimRef, now: u64) -> (u64, u64) {
        if let Some(s) = self
            .since
            .iter_mut()
            .find(|s| s.kind == kind && s.anim == mark.anim && s.state == mark.state)
        {
            s.seen = true;
            return (now.saturating_sub(s.at), s.at);
        }
        self.since.push(Since {
            kind,
            anim: mark.anim.clone(),
            state: mark.state.clone(),
            at: now,
            seen: true,
        });
        (0, now)
    }

    fn player(&mut self, anim: &str, kind: Kind, slot: u16, def: Arc<AnimDef>) -> &mut Player {
        let id = 0x4f00 + (u32::from(kind == Kind::Tiny) << 4) + u32::from(slot);
        self.players
            .entry((anim.to_owned(), kind, slot))
            .or_insert_with(|| Player::new(def, id))
    }
}

static CTX: Mutex<Ctx> = Mutex::new(Ctx::new());

fn lock() -> MutexGuard<'static, Ctx> {
    CTX.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The host's own definition, when `id` is one it sends.
fn builtin(id: &str) -> Option<Arc<AnimDef>> {
    orrery_client_host::anim::builtin()
        .iter()
        .find(|d| d.id == id)
        .cloned()
}

/// Which frame a picture of `kind` shows: the banner's counts the fine pixel frames,
/// when the definition has them; the status line's the vector's.
fn image_frame(def: &AnimDef, kind: Kind, theme: &str, state: &str, elapsed: u64) -> usize {
    (kind == Kind::Block)
        .then(|| picture_frame_at(def, theme, state, elapsed))
        .flatten()
        .or_else(|| def.states.get(state).map(|s| frame_at(s, elapsed)))
        .unwrap_or(0)
}

/// The definition `id` names: the one the host sent, else the host's built-in
/// copy (a client that has not heard the definition still draws).
///
/// # Panics
///
/// If `id` is neither received nor built in: callers ask for `orrery`.
#[must_use]
pub fn def(id: &str) -> Arc<AnimDef> {
    lock()
        .def_of(id)
        .unwrap_or_else(|| panic!("no animation `{id}`"))
}

/// What the terminal answered (see `orrery_anim::probe`) and whether it has
/// truecolor: settles image, pixel or glyphs for the session. Clears what was
/// written before.
pub fn configure(caps: Caps, truecolor: bool, mono: bool) {
    let mut g = lock();
    g.mode = orrery_anim::choose(caps.protocol, truecolor, mono);
    // What an `image` can be drawn as: Kitty takes PNG as it came, iTerm2 any
    // file; Sixel needs pixels this build cannot decode, so it shows `alt`.
    orrery_cells::el::chart::show_images(match g.mode {
        Mode::Image(Protocol::Kitty) => &["image/png"],
        Mode::Image(Protocol::Iterm2) => &["image/"],
        _ => &[],
    });
    g.caps = caps;
    g.sent.clear();
    g.sent_size = None;
}

/// The mode chosen by [`configure`].
#[must_use]
pub fn mode() -> Mode {
    lock().mode
}

/// Take a definition the host sent. A replaced one drops its cached frames.
pub fn set_def(def: AnimDef) {
    let mut g = lock();
    g.players.retain(|(id, _, _), _| *id != def.id);
    g.sent.clear();
    g.defs.insert(def.id.clone(), Arc::new(def));
}

/// A new frame is about to be painted: forget where the last one put images,
/// and which states are no longer on screen.
pub fn begin_frame() {
    let mut g = lock();
    g.placed.clear();
    g.pictures.clear();
    g.since.retain(|s| s.seen);
    for s in &mut g.since {
        s.seen = false;
    }
}

/// Where and how one mark is painted.
pub struct Spot<'a> {
    /// Which box.
    pub kind: Kind,
    /// Which animation and state.
    pub mark: &'a AnimRef,
    /// The part of the box on screen.
    pub area: Rect,
    /// The box's size in cells.
    pub full: (u16, u16),
    /// The palette.
    pub theme: ThemeKind,
    /// How a glyph is styled.
    pub glyph: Style,
    /// The app's clock.
    pub now_ms: u64,
}

enum Plan {
    Sprite(orrery_anim::Sprite),
    Glyph(String),
    Image(Rect),
    Nothing,
}

/// Paint one mark into `buf`. In image mode that is a reserved blank box and a
/// note for [`emit`]; otherwise the pixel mark or the glyph itself.
pub fn draw(spot: &Spot<'_>, buf: &mut Buffer) {
    // Mono says the word instead (the element draws `[state]`).
    if spot.theme.mono() || spot.area.width == 0 || spot.area.height == 0 {
        return;
    }
    let mut g = lock();
    let Some(def) = g.def_of(&spot.mark.anim) else {
        return;
    };
    // An older host's definition has no `static`: the banner plays its `idle`.
    let idle;
    let mark = if def.states.contains_key(&spot.mark.state) {
        spot.mark
    } else {
        idle = AnimRef {
            anim: spot.mark.anim.clone(),
            state: "idle".into(),
        };
        &idle
    };
    let (elapsed, since_at) = g.elapsed(spot.kind, mark, spot.now_ms);
    let elapsed = shown_elapsed(&def, &mark.state, elapsed, reduced());
    let theme = if spot.theme == ThemeKind::Paper {
        "paper"
    } else {
        "graphite"
    };
    // The terminal's sixteen colours cannot show the sprites: glyphs.
    let mode = if spot.theme == ThemeKind::Ansi16 {
        Mode::Glyphs
    } else {
        g.mode
    };
    let caps = g.caps;
    let plan = match mode {
        Mode::Image(_) => {
            // The picture is as big as the sprite (16 x 8 cells for the mark)
            // at the box's top left, where the pixel mark sits: a wider box
            // (the banner leaves room beside it) does not stretch it.
            let (cw, ch) = match (spot.kind, &def.pixel) {
                (Kind::Block, Some(p)) => {
                    let side = u16::try_from(p.size).unwrap_or(u16::MAX);
                    (side.min(spot.full.0), side.div_ceil(2).min(spot.full.1))
                }
                _ => spot.full,
            };
            let slot = u16::try_from(g.placed.iter().filter(|p| p.kind == spot.kind).count())
                .unwrap_or(MAX_SLOTS);
            if spot.area.width >= cw && spot.area.height >= ch && slot < MAX_SLOTS {
                let frame = image_frame(&def, spot.kind, theme, &mark.state, elapsed);
                g.placed.push(Placed {
                    kind: spot.kind,
                    slot,
                    rect: Rect::new(spot.area.x, spot.area.y, cw, ch),
                    anim: mark.anim.clone(),
                    state: mark.state.clone(),
                    theme,
                    at: since_at,
                    frame,
                });
                Plan::Image(Rect::new(spot.area.x, spot.area.y, cw, ch))
            } else {
                // Partly scrolled off: a picture cannot be cropped here.
                Plan::Nothing
            }
        }
        m => match g.player(&mark.anim, spot.kind, 0, def.clone()).draw(
            &mark.state,
            elapsed,
            spot.full,
            &caps,
            // A definition with no glyphs keeps its braille.
            if spot.kind == Kind::Tiny && !def.glyphs.is_empty() {
                Mode::Glyphs
            } else {
                m
            },
            theme,
        ) {
            Draw::Pixel(s) => Plan::Sprite(s),
            Draw::Glyph(t) => Plan::Glyph(t),
            _ => Plan::Nothing,
        },
    };
    drop(g);
    match plan {
        Plan::Sprite(s) => match spot.kind {
            Kind::Block => pixel::paint_sprite(&s, spot.area, buf),
            Kind::Tiny => pixel::paint_tiny(&s, spot.area, buf),
        },
        Plan::Glyph(t) => {
            let (x, y) = match spot.kind {
                Kind::Block => (spot.area.x + spot.full.0 / 2, spot.area.y + spot.full.1 / 2),
                Kind::Tiny => (spot.area.x, spot.area.y),
            };
            if y < spot.area.y + spot.area.height
                && let Some(cell) = buf.cell_mut((x, y))
            {
                cell.set_symbol(&t).set_style(spot.glyph);
            }
        }
        Plan::Image(r) => {
            // Blank, and never written by ratatui while the picture covers it.
            // When it leaves, the cells differ from what they were, so ratatui
            // writes them again and that erases a Sixel or iTerm2 image.
            for y in r.y..r.y + r.height {
                for x in r.x..r.x + r.width {
                    if let Some(cell) = buf.cell_mut((x, y)) {
                        cell.reset();
                        cell.set_diff_option(CellDiffOption::Skip);
                    }
                }
            }
        }
        Plan::Nothing => {}
    }
}

/// An image's box was painted at `rect` (decision 0090): keep its cells
/// blank and skipped, and have [`emit`] write the picture there. Only in
/// image mode, and only a box wholly on screen.
pub fn picture(rect: Rect, key: &str, buf: &mut Buffer) {
    let mut g = lock();
    if !matches!(g.mode, Mode::Image(_)) || g.pictures.len() >= usize::from(MAX_SLOTS) {
        return;
    }
    g.pictures.push((rect, key.to_owned()));
    drop(g);
    for y in rect.y..rect.y + rect.height {
        for x in rect.x..rect.x + rect.width {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.reset();
                cell.set_diff_option(CellDiffOption::Skip);
            }
        }
    }
}

/// Whether the mark on screen has moved on to another frame since it was
/// drawn: the tick that redraws at the state's fps, and only while the box is
/// visible (nothing is placed when it scrolled away).
#[must_use]
pub fn due(now_ms: u64) -> bool {
    if reduced() {
        return false;
    }
    let g = lock();
    g.placed.iter().any(|p| {
        g.def_of(&p.anim).is_some_and(|d| {
            image_frame(&d, p.kind, p.theme, &p.state, now_ms.saturating_sub(p.at)) != p.frame
        })
    })
}

/// Write the images painted since [`begin_frame`] to `out`, after the frame's
/// cells and inside its synchronized update. Writes nothing for a placement
/// whose picture is already there; deletes a Kitty image whose box is gone.
/// `size` is the terminal's, so a resize (which clears the screen) writes
/// everything again.
///
/// # Errors
///
/// Whatever `out` said.
pub fn emit<W: Write>(out: &mut W, size: (u16, u16)) -> io::Result<()> {
    let mut g = lock();
    if g.sent_size != Some(size) {
        g.sent.clear();
        g.sent_pics.clear();
        g.sent_size = Some(size);
    }
    let Mode::Image(protocol) = g.mode else {
        return Ok(());
    };
    let caps = g.caps;
    let mut bytes: Vec<u8> = Vec::new();
    // Placements that left: Kitty keeps the picture until told, the others
    // are erased by ratatui rewriting the cells.
    let live: Vec<(Kind, u16)> = g.placed.iter().map(|p| (p.kind, p.slot)).collect();
    let gone: Vec<(Kind, u16)> = g
        .sent
        .keys()
        .filter(|k| !live.contains(k))
        .copied()
        .collect();
    for k in gone {
        g.sent.remove(&k);
        if protocol == Protocol::Kitty {
            let id = 0x4f00 + (u32::from(k.0 == Kind::Tiny) << 4) + u32::from(k.1);
            bytes.extend(encode::kitty_delete(id));
        }
    }
    let placed = std::mem::take(&mut g.placed);
    for p in &placed {
        let key = format!("{}/{}/{}/{}", p.anim, p.state, p.frame, p.theme);
        if g.sent
            .get(&(p.kind, p.slot))
            .is_some_and(|s| s.rect == p.rect && s.key == key)
        {
            continue;
        }
        let Some(def) = g.def_of(&p.anim) else {
            continue;
        };
        let cells = (p.rect.width, p.rect.height);
        let player = g.player(&p.anim, p.kind, p.slot, def);
        let sprite = (p.kind == Kind::Block)
            .then(|| player.sprite_image(&p.state, p.frame, cells, &caps, protocol, p.theme))
            .flatten()
            .map(<[u8]>::to_vec);
        let seq = match (sprite, p.kind) {
            (Some(s), _) => s,
            (None, Kind::Block) => player
                .image(&p.state, p.frame, cells, &caps, protocol, p.theme)
                .to_vec(),
            (None, Kind::Tiny) => player
                .image_hd(&p.state, p.frame, cells, &caps, protocol, p.theme)
                .to_vec(),
        };
        // No DECSDM (?80): it draws a Sixel at the screen's top left, not at the cursor,
        // and no mark sits on the last line, where a Sixel would scroll the screen.
        bytes.extend(encode::at_cell(p.rect.x, p.rect.y, &seq));
        g.sent.insert((p.kind, p.slot), Sent { rect: p.rect, key });
    }
    g.placed = placed;
    // Images: written once per box and key; a Kitty one whose box left is
    // deleted (ids from 0x4f40, one per box on screen).
    let pictures = std::mem::take(&mut g.pictures);
    let n = u16::try_from(pictures.len()).unwrap_or(MAX_SLOTS);
    let gone: Vec<u16> = g.sent_pics.keys().filter(|k| **k >= n).copied().collect();
    for k in gone {
        g.sent_pics.remove(&k);
        if protocol == Protocol::Kitty {
            bytes.extend(encode::kitty_delete(0x4f40 + u32::from(k)));
        }
    }
    for (slot, (rect, key)) in pictures.iter().enumerate() {
        let slot = u16::try_from(slot).unwrap_or(MAX_SLOTS);
        let id = 0x4f40 + u32::from(slot);
        if g.sent_pics
            .get(&slot)
            .is_some_and(|s| s.rect == *rect && s.key == *key)
        {
            continue;
        }
        let Some((_, data)) = orrery_cells::el::chart::picture(key) else {
            continue;
        };
        let seq = match protocol {
            Protocol::Kitty => encode::kitty_png_b64(&data, id, rect.width, rect.height),
            Protocol::Iterm2 => encode::iterm2_b64(&data, rect.width, rect.height),
            Protocol::Sixel => continue,
        };
        bytes.extend(encode::at_cell(rect.x, rect.y, &seq));
        g.sent_pics.insert(
            slot,
            Sent {
                rect: *rect,
                key: key.clone(),
            },
        );
    }
    g.pictures = pictures;
    if !bytes.is_empty() {
        IMAGES.store(true, Ordering::SeqCst);
        out.write_all(&bytes)?;
    }
    Ok(())
}

/// What to write on exit so no Kitty image outlives the session on the
/// alternate screen, or `None` when none was written.
#[must_use]
pub fn cleanup() -> Option<&'static str> {
    IMAGES
        .swap(false, Ordering::SeqCst)
        .then_some("\x1b_Ga=d,d=A,q=2\x1b\\")
}

/// Serialises tests that configure the one global state.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

/// Back to the defaults: pixel mode, no definitions received. For tests.
#[doc(hidden)]
pub fn reset() {
    *lock() = Ctx::new();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot<'a>(kind: Kind, mark: &'a AnimRef, full: (u16, u16), theme: ThemeKind) -> Spot<'a> {
        Spot {
            kind,
            mark,
            area: Rect::new(2, 1, full.0, full.1),
            full,
            theme,
            glyph: Style::default(),
            now_ms: 0,
        }
    }

    fn lock_tests() -> MutexGuard<'static, ()> {
        let g = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        reset();
        g
    }

    fn caps(p: Option<Protocol>) -> Caps {
        Caps {
            protocol: p,
            cell_px: (8, 16),
        }
    }

    #[test]
    fn pixel_mode_paints_the_definitions_sprite_in_the_banner_box() {
        let _t = lock_tests();
        configure(caps(None), true, false);
        let mark = AnimRef::orrery("idle");
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 12));
        begin_frame();
        draw(
            &spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite),
            &mut buf,
        );
        let drawn = buf.content.iter().filter(|c| c.symbol() != " ").count();
        assert!(drawn > 20, "{drawn}");
        assert!(
            buf.content
                .iter()
                .all(|c| c.diff_option != CellDiffOption::Skip),
            "no box is reserved without images"
        );
        let mut out = Vec::new();
        emit(&mut out, (30, 12)).unwrap();
        assert!(out.is_empty(), "nothing to write beyond the cells");
    }

    /// Without images the status line is the state's dot, growing and shrinking,
    /// not the logo in braille (decision 0121).
    #[test]
    fn pixel_mode_draws_the_status_line_as_a_dot_that_pulses() {
        let _t = lock_tests();
        configure(caps(None), true, false);
        let mark = AnimRef::orrery("thinking");
        let symbol = |now: u64| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));
            begin_frame();
            draw(
                &Spot {
                    now_ms: now,
                    ..spot(Kind::Tiny, &mark, (2, 1), ThemeKind::Graphite)
                },
                &mut buf,
            );
            buf[(2, 1)].symbol().to_owned()
        };
        let first = symbol(1_000);
        let seen: Vec<String> = (0..6).map(|i| symbol(1_000 + i * 140)).collect();
        assert_eq!(seen[0], first);
        for frame in ["·", "•", "●", "◉"] {
            assert!(seen.iter().any(|s| s == frame), "{frame} in {seen:?}");
        }
    }

    #[test]
    fn glyph_mode_draws_the_states_glyph_and_mono_draws_nothing() {
        let _t = lock_tests();
        configure(caps(None), false, false);
        let mark = AnimRef::orrery("error");
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));
        begin_frame();
        draw(
            &spot(Kind::Tiny, &mark, (2, 1), ThemeKind::Ansi16),
            &mut buf,
        );
        assert_eq!(buf[(2, 1)].symbol(), "◉");
        assert_eq!(buf[(3, 1)].symbol(), " ");
        let mut mono = Buffer::empty(Rect::new(0, 0, 10, 3));
        draw(&spot(Kind::Tiny, &mark, (2, 1), ThemeKind::Mono), &mut mono);
        assert!(mono.content.iter().all(|c| c.symbol() == " "));
    }

    #[test]
    fn image_mode_reserves_the_box_and_emit_writes_the_escape_once_per_frame() {
        let _t = lock_tests();
        configure(caps(Some(Protocol::Kitty)), true, false);
        let mark = AnimRef::orrery("idle");
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 12));
        begin_frame();
        draw(
            &spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite),
            &mut buf,
        );
        assert!(
            buf[(2, 1)].diff_option == CellDiffOption::Skip
                && buf[(17, 8)].diff_option == CellDiffOption::Skip
                && buf[(18, 8)].diff_option != CellDiffOption::Skip
                && buf[(2, 9)].diff_option != CellDiffOption::Skip
        );
        assert!(
            buf.content.iter().all(|c| c.symbol() == " "),
            "the cells stay blank"
        );

        let mut out = Vec::new();
        emit(&mut out, (30, 12)).unwrap();
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(
            text.starts_with("\x1b7\x1b[2;3H\x1b_Ga=T,"),
            "cursor saved, moved to the box: {:?}",
            &text[..40]
        );
        assert!(
            text.contains(",c=16,r=8,") && text.ends_with("\x1b8"),
            "sized in cells, cursor restored"
        );

        // The same frame again writes nothing; a new one does; a resize does.
        begin_frame();
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 12));
        draw(
            &spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite),
            &mut buf,
        );
        let mut again = Vec::new();
        emit(&mut again, (30, 12)).unwrap();
        assert!(again.is_empty());
        begin_frame();
        let mut later = spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite);
        later.now_ms = 3000;
        draw(&later, &mut Buffer::empty(Rect::new(0, 0, 30, 12)));
        // `idle` breathes over 3.25 s: a different frame.
        let mut moved = Vec::new();
        emit(&mut moved, (30, 12)).unwrap();
        let mut resized = Vec::new();
        emit(&mut resized, (40, 12)).unwrap();
        assert!(!resized.is_empty(), "a resize writes everything again");
    }

    #[test]
    fn a_box_that_leaves_deletes_its_kitty_image_and_is_not_redrawn() {
        let _t = lock_tests();
        configure(caps(Some(Protocol::Kitty)), true, false);
        let mark = AnimRef::orrery("idle");
        begin_frame();
        draw(
            &spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite),
            &mut Buffer::empty(Rect::new(0, 0, 30, 12)),
        );
        emit(&mut Vec::new(), (30, 12)).unwrap();
        // Scrolled half off: the visible part is shorter than the box.
        begin_frame();
        let mut half = spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite);
        half.area.height = 4;
        draw(&half, &mut Buffer::empty(Rect::new(0, 0, 30, 12)));
        assert!(!due(10_000), "nothing placed: nothing to tick");
        let mut out = Vec::new();
        emit(&mut out, (30, 12)).unwrap();
        assert_eq!(out, encode::kitty_delete(0x4f00));
        assert_eq!(cleanup(), Some("\x1b_Ga=d,d=A,q=2\x1b\\"));
        assert_eq!(cleanup(), None);
    }

    #[test]
    fn a_sixel_is_drawn_at_its_box_not_at_the_top_left_of_the_screen() {
        let _t = lock_tests();
        configure(caps(Some(Protocol::Sixel)), true, false);
        let mark = AnimRef::orrery("idle");
        begin_frame();
        draw(
            &spot(Kind::Tiny, &mark, (2, 1), ThemeKind::Paper),
            &mut Buffer::empty(Rect::new(0, 0, 30, 12)),
        );
        let mut out = Vec::new();
        emit(&mut out, (30, 12)).unwrap();
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(
            text.contains("\x1b[2;3H\x1bP0;1;0q"),
            "at the box: {text:?}"
        );
        // DECSDM puts the picture at the screen's origin, whatever the cursor says.
        assert!(!text.contains("\x1b[?80h"), "{text:?}");
    }

    #[test]
    fn the_tick_is_due_only_when_the_frame_changed_and_the_box_is_visible() {
        let _t = lock_tests();
        configure(caps(Some(Protocol::Kitty)), true, false);
        let mark = AnimRef::orrery("thinking"); // the status line's picture: 12 fps
        begin_frame();
        draw(
            &spot(Kind::Tiny, &mark, (2, 1), ThemeKind::Graphite),
            &mut Buffer::empty(Rect::new(0, 0, 30, 12)),
        );
        assert!(!due(40), "still frame 0");
        assert!(due(90), "frame 1 at 83 ms");
    }

    #[test]
    fn the_status_lines_picture_is_the_vector_at_four_times_the_box() {
        let _t = lock_tests();
        configure(caps(Some(Protocol::Kitty)), true, false);
        let mark = AnimRef::orrery("thinking");
        begin_frame();
        draw(
            &spot(Kind::Tiny, &mark, (2, 1), ThemeKind::Graphite),
            &mut Buffer::empty(Rect::new(0, 0, 30, 12)),
        );
        let mut out = Vec::new();
        emit(&mut out, (30, 12)).unwrap();
        let d = def("orrery");
        // Displayed at 16 x 16: that picks the size entry; rasterised at 64 x 64.
        let svg = orrery_anim::svg_for(&d, "graphite", "thinking", 0, (16, 16));
        let want = orrery_anim::rasterize(&svg, 64, 64);
        let kitty = encode::kitty(&want, 0x4f10, 2, 1);
        assert!(
            out.windows(kitty.len()).any(|w| w == kitty),
            "the sharp vector, scaled down by c= and r="
        );
    }

    #[test]
    fn on_sixel_the_status_lines_picture_is_native_pixels() {
        let _t = lock_tests();
        configure(caps(Some(Protocol::Sixel)), true, false);
        let mark = AnimRef::orrery("thinking");
        begin_frame();
        draw(
            &spot(Kind::Tiny, &mark, (2, 1), ThemeKind::Graphite),
            &mut Buffer::empty(Rect::new(0, 0, 30, 12)),
        );
        let mut out = Vec::new();
        emit(&mut out, (30, 12)).unwrap();
        // The raster size in the Sixel header: Sixel cannot scale.
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("\"1;1;16;16"), "{}", &text[..40]);
    }

    #[test]
    fn the_banners_picture_is_the_fine_frames_nearest_neighbour() {
        let _t = lock_tests();
        let d = def("orrery");
        let sprite = orrery_anim::picture_for(&d, "graphite", "static", 0).unwrap();
        assert_eq!((sprite.w, sprite.h), (32, 32), "4 x 4 squares in 128 px");
        assert_eq!(banner_picture("static"), sprite_seq(&sprite));
    }

    /// What a banner in `state` writes on Kitty, at 8 x 16 cells.
    fn banner_picture(state: &str) -> Vec<u8> {
        configure(caps(Some(Protocol::Kitty)), true, false);
        let mark = AnimRef::orrery(state);
        begin_frame();
        draw(
            &spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite),
            &mut Buffer::empty(Rect::new(0, 0, 30, 12)),
        );
        let mut out = Vec::new();
        emit(&mut out, (30, 12)).unwrap();
        out
    }

    fn sprite_seq(sprite: &orrery_anim::Sprite) -> Vec<u8> {
        let img = orrery_anim::sprite_image(sprite, 128, 128);
        encode::at_cell(2, 1, &encode::kitty(&img, 0x4f00, 16, 8))
    }

    #[test]
    fn a_state_without_fine_frames_plays_the_coarse_ones_in_the_picture() {
        let _t = lock_tests();
        let d = def("orrery");
        let sprite = orrery_anim::pixel_for(&d, "graphite", "thinking", 0).unwrap();
        assert_eq!(sprite.w, 16);
        assert_eq!(banner_picture("thinking"), sprite_seq(&sprite));
    }

    #[test]
    fn a_definition_without_fine_frames_still_draws_the_banner() {
        let _t = lock_tests();
        let mut d = (*def("orrery")).clone();
        d.pixel_fine = None;
        set_def(d);
        let d = def("orrery");
        let sprite = orrery_anim::pixel_for(&d, "graphite", "static", 0).unwrap();
        assert_eq!(banner_picture("static"), sprite_seq(&sprite));
    }

    #[test]
    fn the_text_path_keeps_the_coarse_frames() {
        let _t = lock_tests();
        configure(caps(None), true, false);
        let mark = AnimRef::orrery("static");
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 12));
        begin_frame();
        draw(
            &spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite),
            &mut buf,
        );
        let d = def("orrery");
        let sprite = orrery_anim::pixel_for(&d, "graphite", "static", 0).unwrap();
        assert_eq!(sprite.w, 16);
        let mut want = Buffer::empty(Rect::new(0, 0, 30, 12));
        pixel::paint_sprite(&sprite, Rect::new(2, 1, 16, 8), &mut want);
        assert_eq!(buf, want);
    }

    #[test]
    fn the_banners_picture_ticks_at_the_pixel_frames_fps() {
        let _t = lock_tests();
        configure(caps(Some(Protocol::Kitty)), true, false);
        let mark = AnimRef::orrery("thinking"); // pixel frames: 28 over 5.6 s
        begin_frame();
        draw(
            &spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite),
            &mut Buffer::empty(Rect::new(0, 0, 30, 12)),
        );
        assert!(!due(90), "the vector would have moved on at 83 ms");
        assert!(due(210), "pixel frame 1 at 200 ms");
    }

    #[test]
    fn a_definition_without_static_plays_idle_in_the_banner() {
        let _t = lock_tests();
        let mut d = (*def("orrery")).clone();
        d.states.remove("static");
        set_def(d);
        configure(caps(None), true, false);
        let mark = AnimRef::orrery("static");
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 12));
        begin_frame();
        draw(
            &spot(Kind::Block, &mark, (16, 8), ThemeKind::Graphite),
            &mut buf,
        );
        assert!(buf.content.iter().any(|c| c.symbol() != " "), "not blank");
    }

    /// Reduced motion: whatever the clock says, a running state's mark is its first frame
    /// and `done` its last, in the picture and in the pixel mark alike.
    #[test]
    fn reduced_motion_draws_the_settled_frame() {
        let d = def("orrery");
        let thinking: Vec<usize> = [0, 700, 5_000, 9_999]
            .into_iter()
            .map(|t| {
                let e = shown_elapsed(&d, "thinking", t, true);
                image_frame(&d, Kind::Block, "graphite", "thinking", e)
            })
            .collect();
        assert!(thinking.iter().all(|f| *f == 0), "{thinking:?}");
        let done = shown_elapsed(&d, "done", 0, true);
        let last = d.states["done"].frames as usize - 1;
        assert_eq!(image_frame(&d, Kind::Tiny, "graphite", "done", done), last);
        assert_eq!(
            shown_elapsed(&d, "thinking", 700, false),
            700,
            "full motion plays"
        );
    }

    #[test]
    fn a_definition_the_host_sent_replaces_the_built_in() {
        let _t = lock_tests();
        let mut d = (*def("orrery")).clone();
        d.glyphs.get_mut("idle").unwrap().frames = vec!["Q".into()];
        set_def(d);
        configure(caps(None), false, false);
        let mark = AnimRef::orrery("idle");
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));
        begin_frame();
        draw(
            &spot(Kind::Tiny, &mark, (2, 1), ThemeKind::Ansi16),
            &mut buf,
        );
        assert_eq!(buf[(2, 1)].symbol(), "Q");
    }
}
