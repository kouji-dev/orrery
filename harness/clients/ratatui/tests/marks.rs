//! The banner's and the status line's mark, drawn through `orrery-anim`
//! (decision 0043, plan 38 task 5): the image path writes an escape at the
//! box, the pixel path draws the definition's sprite, the glyph path its glyph.
//!
//! The state is process-global (one terminal), so the tests take turns.

use std::sync::{Mutex, MutexGuard, PoisonError};

use orrery_agui::Frame;
use orrery_anim::{Caps, Protocol};
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::marks;
use orrery_client_ratatui::paint::ThemeKind;
use orrery_client_ratatui::scrollback::lines_of;
use ratatui::buffer::{Buffer, CellDiffOption};
use ratatui::layout::Rect;

static TURN: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    let g = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    marks::reset();
    g
}

fn frame(seq: u64, value: serde_json::Value) -> Frame {
    let mut value = value;
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

fn screen_doc(state: &str) -> serde_json::Value {
    serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true, "model": "local · m", "state": state },
            "thread": { "type": "thread" },
            "input": { "type": "input", "placeholder": "Say something", "mode": "prompt",
                       "commands": [{ "name": "/model", "args": "", "summary": "pick a model" }] },
            "footer": { "type": "footer", "children": ["status"] },
            "status": { "type": "status", "state": state, "title": "ready" }
        }
    })
}

fn app(kind: ThemeKind, state: &str, cols: u16) -> App {
    let mut app = App::new(cols).with_theme_kind(kind);
    app.apply(&frame(
        1,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": screen_doc(state) } }),
    ));
    app
}

fn draw(app: &mut App, cols: u16) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, cols, 20));
    app.draw(&mut buf);
    buf
}

fn caps(p: Option<Protocol>) -> Caps {
    Caps {
        protocol: p,
        cell_px: (8, 16),
    }
}

/// Rows of `buf` as text, trailing space trimmed.
fn text(buf: &Buffer) -> String {
    lines_of(buf).join("\n")
}

#[test]
fn pixel_path_banner_at_100_columns() {
    let _t = turn();
    marks::configure(caps(None), true, false);
    let mut a = app(ThemeKind::Graphite, "idle", 100);
    let buf = draw(&mut a, 100);
    insta::assert_snapshot!("pixel-100", text(&buf));
    assert!(
        buf.content
            .iter()
            .all(|c| c.diff_option != CellDiffOption::Skip),
        "no box is reserved without an image protocol"
    );
}

#[test]
fn pixel_path_at_40_columns_drops_the_banner_box_and_keeps_the_status_mark() {
    let _t = turn();
    marks::configure(caps(None), true, false);
    let mut a = app(ThemeKind::Graphite, "thinking", 40);
    let buf = draw(&mut a, 40);
    insta::assert_snapshot!("pixel-40", text(&buf));
}

#[test]
fn glyph_path_draws_the_definitions_glyph() {
    let _t = turn();
    marks::configure(caps(None), false, false);
    let mut a = app(ThemeKind::Ansi16, "error", 100);
    let buf = draw(&mut a, 100);
    insta::assert_snapshot!("glyph-100", text(&buf));
    assert!(text(&buf).contains('◉'), "the error glyph");
}

#[test]
fn image_path_reserves_the_boxes_and_writes_the_escape_at_them() {
    let _t = turn();
    marks::configure(caps(Some(Protocol::Kitty)), true, false);
    let mut a = app(ThemeKind::Graphite, "idle", 100);
    let buf = draw(&mut a, 100);
    // The banner box is 16 x 8 and ratatui must not write into it.
    let reserved: Vec<(u16, u16)> = (0..20u16)
        .flat_map(|y| (0..100u16).map(move |x| (x, y)))
        .filter(|&(x, y)| buf[(x, y)].diff_option == CellDiffOption::Skip)
        .collect();
    assert!(
        reserved.len() >= 16 * 8,
        "the banner box and the status mark: {}",
        reserved.len()
    );
    let (x0, y0) = *reserved.iter().min_by_key(|&&(x, y)| (y, x)).unwrap();
    let mut out = Vec::new();
    marks::emit(&mut out, (100, 20)).unwrap();
    let text = String::from_utf8_lossy(&out).into_owned();
    assert!(
        text.contains(&format!("\x1b7\x1b[{};{}H\x1b_Ga=T,", y0 + 1, x0 + 1)),
        "the banner's image goes at its top-left cell ({x0},{y0}): {:?}",
        &text[..text.len().min(80)]
    );
    assert!(
        text.contains(",c=16,r=8,"),
        "sized to the box: {:?}",
        &text[..text.len().min(90)]
    );
    assert_eq!(text.matches("_Ga=T,").count(), 1, "one image for one box");
}

#[test]
fn the_two_cell_mark_is_an_image_too_when_the_banner_box_is_dropped() {
    let _t = turn();
    marks::configure(caps(Some(Protocol::Sixel)), true, false);
    let mut a = app(ThemeKind::Graphite, "thinking", 40);
    let buf = draw(&mut a, 40);
    let reserved: Vec<(u16, u16)> = (0..20u16)
        .flat_map(|y| (0..40u16).map(move |x| (x, y)))
        .filter(|&(x, y)| buf[(x, y)].diff_option == CellDiffOption::Skip)
        .collect();
    assert_eq!(
        reserved,
        vec![(3, 0), (4, 0)],
        "the title's 2 x 1 mark, nothing else"
    );
    let mut out = Vec::new();
    marks::emit(&mut out, (40, 20)).unwrap();
    let text = String::from_utf8_lossy(&out).into_owned();
    assert!(
        text.starts_with("7[1;4HP0;1;0q"),
        "{:?}",
        &text[..text.len().min(60)]
    );
}

#[test]
fn the_image_ticks_at_the_states_fps_and_only_while_on_screen() {
    let _t = turn();
    marks::configure(caps(Some(Protocol::Kitty)), true, false);
    let mut a = app(ThemeKind::Graphite, "thinking", 100);
    draw(&mut a, 100);
    assert!(!marks::due(20), "inside frame 0");
    assert!(marks::due(200), "the banner's pixel frames: past 175 ms");
    // Nothing placed once the frame has no mark in it: the tick is not due.
    marks::begin_frame();
    assert!(!marks::due(1_000_000));
}

#[test]
fn a_definition_the_host_sends_is_drawn_from() {
    let _t = turn();
    let mut def = (*marks::def("orrery")).clone();
    def.glyphs.get_mut("static").unwrap().frames = vec!["Z".into()];
    marks::configure(caps(None), false, false);
    let mut a = app(ThemeKind::Ansi16, "idle", 100);
    a.apply(&orrery_agui::anim_frame(&def));
    let buf = draw(&mut a, 100);
    assert!(text(&buf).contains('Z'), "{}", text(&buf));
}

#[test]
fn mono_draws_no_mark_at_all() {
    let _t = turn();
    marks::configure(caps(Some(Protocol::Kitty)), true, false);
    let mut a = app(ThemeKind::Mono, "idle", 100);
    let buf = draw(&mut a, 100);
    assert!(
        buf.content
            .iter()
            .all(|c| c.diff_option != CellDiffOption::Skip)
    );
    let mut out = Vec::new();
    marks::emit(&mut out, (100, 20)).unwrap();
    assert!(out.is_empty());
}
