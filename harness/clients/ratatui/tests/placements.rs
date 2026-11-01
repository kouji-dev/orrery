//! Plan 41 W3.2: placed surfaces in fullscreen (decision 0087) and the new
//! kinds (decision 0090), drawn the way `H1-Chrome-31-pane`, `-32-band`,
//! `H1-Content-28…30` and `HS-Screen-panes*` show them.
//!
//! The pane is 25% of the width, a sticky column from the top row to the
//! footer; under 18 columns for the pane or 40 for the thread it folds into
//! one band row. The band shows 3 rows, then `+N more`.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::paint::ThemeKind;
use orrery_client_ratatui::scrollback::lines_of;
use orrery_client_ratatui::theme::Theme;
use orrery_client_ratatui::widgets;
use orrery_proto::Surface;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::{Value, json};

fn frame(seq: u64, mut value: Value) -> Frame {
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

fn chart() -> Value {
    json!({ "t": "chart", "kind": "bars", "title": "Flaky tests",
            "labels": ["webhooks.retry", "checkout.e2e", "auth.refresh"],
            "series": [{ "label": "flaked", "values": [7, 4, 2] }] })
}

fn progress(label: &str) -> Value {
    json!({ "t": "progress", "label": label, "done": 62, "total": 100 })
}

/// A screen with `right` in the right pane and `band` in the band; each
/// entry is (id, owner, state, surface).
fn doc(right: &[(&str, &str, &str, Value)], band: &[(&str, &str, &str, Value)]) -> Value {
    let mut nodes = json!({
        "root": { "type": "layout", "mode": "fullscreen",
                  "children": ["thread", "dock", "input", "footer"],
                  "right": right.iter().map(|r| r.0).collect::<Vec<_>>() },
        "thread": { "type": "thread" },
        "dock": { "type": "dock", "band": band.iter().map(|r| r.0).collect::<Vec<_>>() },
        "input": { "type": "input", "placeholder": "Say something", "mode": "prompt" },
        "footer": { "type": "footer" }
    });
    let mut placed = json!({});
    for (list, placement) in [(right, "pane.right"), (band, "band")] {
        for (id, owner, state, surface) in list {
            nodes[*id] = json!({ "type": "surface", "surface": { "kind": surface } });
            placed[*id] = json!({ "id": id, "placement": placement, "owner": owner, "state": state,
                                  "title": format!("{id} title") });
        }
    }
    json!({ "root": "root", "nodes": nodes, "placed": placed })
}

fn app(width: u16, ui: Value) -> App {
    let mut app = App::new(width);
    app.apply(&frame(
        1,
        json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": ui } }),
    ));
    app.advance(10_000);
    app
}

fn draw(app: &mut App, w: u16, h: u16) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    app.draw(&mut buf);
    lines_of(&buf).join("\n")
}

fn ci() -> Vec<(&'static str, &'static str, &'static str, Value)> {
    vec![("ci", "ext:ci-watch", "live", chart())]
}

#[test]
fn a_pane_is_a_quarter_of_120_columns() {
    let mut a = app(120, doc(&ci(), &[]));
    let s = draw(&mut a, 120, 20);
    assert!(s.lines().all(|l| l.chars().count() <= 120));
    insta::assert_snapshot!("pane-120", s);
}

#[test]
fn a_pane_is_20_of_80_columns() {
    let mut a = app(80, doc(&ci(), &[]));
    let s = draw(&mut a, 80, 20);
    assert!(s.contains("ci title") && s.contains("ci-watch"), "{s}");
    insta::assert_snapshot!("pane-80", s);
}

#[test]
fn at_40_columns_the_pane_folds_into_a_band_row() {
    let mut a = app(40, doc(&ci(), &[]));
    let s = draw(&mut a, 40, 12);
    assert!(s.contains("▸ ci title"), "{s}");
    insta::assert_snapshot!("pane-folded-40", s);
}

#[test]
fn the_band_shows_three_rows_then_how_many_more() {
    let rows: Vec<(&str, &str, &str, Value)> = ["a", "b", "c", "d", "e"]
        .into_iter()
        .map(|id| (id, "ext:deploy-bot", "live", progress("staging deploy")))
        .collect();
    let mut a = app(80, doc(&[], &rows));
    let s = draw(&mut a, 80, 14);
    assert!(s.contains("+2 more"), "{s}");
    insta::assert_snapshot!("band-cap", s);
}

#[test]
fn a_stopped_pane_is_dimmed_with_its_fix() {
    let mut a = app(80, doc(&[("ci", "ext:ci-watch", "stopped", chart())], &[]));
    let s = draw(&mut a, 80, 20);
    // 20 columns wrap the fix; both halves are there.
    assert!(
        s.contains("/ext restart") && s.contains("ci-watch stopped"),
        "{s}"
    );
    insta::assert_snapshot!("pane-stopped", s);
}

#[test]
fn a_loading_band_row_spins_in_its_owners_name() {
    let mut a = app(
        80,
        doc(&[], &[("d", "ext:deploy-bot", "loading", progress("x"))]),
    );
    let s = draw(&mut a, 80, 10);
    assert!(s.contains("deploy-bot starting"), "{s}");
    insta::assert_snapshot!("band-loading", s);
}

#[test]
fn without_colour_glyphs_and_labels_carry_the_pane() {
    let mut a = app(
        80,
        doc(&ci(), &[("d", "ext:deploy-bot", "stopped", progress("x"))]),
    )
    .with_theme_kind(ThemeKind::Mono);
    let s = draw(&mut a, 80, 20);
    assert!(s.contains("[error]"), "mono names the state: {s}");
    insta::assert_snapshot!("pane-mono", s);
}

#[test]
fn empty_placements_draw_nothing() {
    let mut with = app(80, doc(&[], &[]));
    let s = draw(&mut with, 80, 10);
    // No column and no band row: nothing but the input's own box.
    assert!(
        !s.contains('▸')
            && !s.contains('✕')
            && !s.lines().any(|l| l.ends_with('│') && !l.starts_with('│')),
        "{s}"
    );
}

#[test]
fn f6_moves_the_keys_in_and_x_or_esc_close_for_this_session() {
    let mut a = app(
        80,
        doc(
            &ci(),
            &[("d", "ext:deploy-bot", "live", progress("staging"))],
        ),
    );
    draw(&mut a, 80, 20);
    let key = |a: &mut App, c: KeyCode| a.key(KeyEvent::new(c, KeyModifiers::NONE));
    assert!(key(&mut a, KeyCode::F(6)).is_empty());
    let s = draw(&mut a, 80, 20);
    assert!(
        s.contains('┃') && s.contains("esc close"),
        "focus shows: {s}"
    );
    // x (the ✕) closes it and moves to the next.
    key(&mut a, KeyCode::Char('x'));
    let s = draw(&mut a, 80, 20);
    assert!(
        !s.contains("ci title") && s.contains("esc close"),
        "dismissed, the band row has the keys: {s}"
    );
    // Esc closes that one too and gives the keys back.
    key(&mut a, KeyCode::Esc);
    let s = draw(&mut a, 80, 20);
    assert!(
        !s.contains("staging") && !s.contains("esc close"),
        "closed, keys back at the input: {s}"
    );
}

#[test]
fn f6_past_the_last_leaves_without_closing() {
    let mut a = app(80, doc(&ci(), &[]));
    draw(&mut a, 80, 20);
    let key = |a: &mut App, c: KeyCode| a.key(KeyEvent::new(c, KeyModifiers::NONE));
    key(&mut a, KeyCode::F(6));
    key(&mut a, KeyCode::F(6));
    let s = draw(&mut a, 80, 20);
    assert!(
        s.contains("ci title") && !s.contains("esc close"),
        "still drawn, keys at the input: {s}"
    );
}

#[test]
fn a_band_row_does_not_move_the_threads_scroll() {
    let mut a = app(80, doc(&[], &[]));
    draw(&mut a, 80, 20);
    let before = a.scroll_offset();
    a.apply(&frame(
        2,
        json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui":
        doc(&[], &[("d", "ext:deploy-bot", "live", progress("staging"))]) } }),
    ));
    draw(&mut a, 80, 20);
    assert_eq!(a.scroll_offset(), before);
}

fn surface(v: Value) -> Surface {
    serde_json::from_value(v).expect("a surface")
}

fn widget(s: &Surface, width: u16, theme: Theme) -> String {
    let h = widgets::measure(s, width).max(1);
    let mut buf = Buffer::empty(Rect::new(0, 0, width, h));
    widgets::render(s, buf.area, &mut buf, &theme);
    lines_of(&buf).join("\n")
}

#[test]
fn every_chart_kind_draws() {
    let labels = json!(["Mon", "Tue", "Wed", "Thu", "Fri"]);
    let one = json!([{ "label": "runs", "values": [14, 18, 11, 22, 16] }]);
    let parts = json!([{ "label": "pass", "values": [12, 14, 8, 17, 12] },
                       { "label": "flaky", "values": [2, 3, 2, 4, 3] },
                       { "label": "fail", "values": [0, 1, 1, 1, 1] }]);
    let cases = [
        ("bars", labels.clone(), one.clone()),
        ("columns", labels.clone(), one.clone()),
        ("stacked", labels.clone(), parts),
        ("line", labels.clone(), one.clone()),
        ("area", labels.clone(), one.clone()),
        (
            "scatter",
            json!([]),
            json!([{ "label": "runs", "values": [2, 3, 5, 4, 8, 5, 11, 6, 14, 6.5, 17, 7] }]),
        ),
        (
            "sparkline",
            json!([]),
            json!([{ "label": "p95 latency", "values": [120, 180, 160, 240, 380, 520, 460, 300] }]),
        ),
        (
            "donut",
            json!(["test", "build", "deploy", "lint"]),
            json!([{ "label": "share", "values": [62, 21, 11, 6] }]),
        ),
        (
            "gauge",
            json!([]),
            json!([{ "label": "CI minutes", "values": [1240, 2000] }]),
        ),
    ];
    for (kind, labels, series) in cases {
        let s = surface(
            json!({ "kind": { "t": "chart", "kind": kind, "title": kind, "labels": labels, "series": series } }),
        );
        insta::assert_snapshot!(format!("chart-{kind}"), widget(&s, 60, Theme::colour()));
        insta::assert_snapshot!(
            format!("chart-{kind}-mono-40"),
            widget(&s, 40, Theme::monochrome())
        );
    }
}

#[test]
fn a_raster_draws_two_pixels_a_cell() {
    let cells: Vec<u32> = (0..14 * 8)
        .map(|i| [0x2b2f36, 0x8b4652, 0xe06c7a][i % 3])
        .collect();
    let s = surface(
        json!({ "kind": { "t": "raster", "w": 14, "h": 8, "cells": cells,
        "labels": { "rows": ["webhooks", "checkout", "auth", "search", "billing", "sync", "export", "admin"],
                    "cols": ["Oct 18", "Oct 31"] },
        "legend": [{ "colour": 0x2b2f36, "label": "0" }, { "colour": 0x8b4652, "label": "2" }, { "colour": 0xe06c7a, "label": "5+" }],
        "alt": "Test failures, 14 days × 8 suites" } }),
    );
    let colour = widget(&s, 60, Theme::colour());
    assert!(colour.contains('▀'), "{colour}");
    insta::assert_snapshot!("raster", colour);
    insta::assert_snapshot!("raster-mono-40", widget(&s, 40, Theme::monochrome()));
}

#[test]
fn an_image_without_a_protocol_is_its_alt() {
    let s = surface(
        json!({ "kind": { "t": "image", "mime": "image/png", "data": "iVBORw0KGgo=",
        "alt": "Checkout page with the Pay button disabled", "title": "checkout-page.png", "w": 1280, "h": 800 } }),
    );
    let out = widget(&s, 60, Theme::colour());
    assert!(
        out.contains("Checkout page with the Pay button disabled"),
        "{out}"
    );
    insta::assert_snapshot!("image-alt", out);
}
