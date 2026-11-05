//! Decision 0043: the mark names an animation and a state. The banner's block
//! and the 2-cell seg carry `{ anim, state }`; the box is the element's.

use orrery_cells::el::render;
use orrery_cells::{AnimRef, Fill, Item, Seg, golden};
use serde_json::json;

fn banner(state: &str, w: usize) -> Vec<Item> {
    let props = json!({ "harness": "h", "version": "1", "path": "~/p", "branch": "main",
        "trusted": true, "model": "m", "provider": "p", "state": state });
    render("banner", props, w, false).expect("banner renders")
}

fn status(state: &str) -> Vec<Item> {
    let props = json!({ "state": state, "title": "T", "elapsed": "1s", "detail": "d" });
    render("status", props, 80, false).expect("status renders")
}

#[test]
fn the_banner_block_names_the_animation_and_the_state() {
    let items = banner("loading", 80);
    let Some(Item::Blk(b)) = items.first() else {
        panic!("a block first: {items:?}")
    };
    assert_eq!(b.fill, Fill::Pixel(AnimRef::orrery("loading")));
    assert_eq!((b.w, b.h), (17, Some(8)), "the box is the element's");
    let row = golden::rows(&items, 80).remove(0);
    assert_eq!(row["blk"]["anim"], "orrery");
    assert_eq!(row["blk"]["state"], "loading");
    assert_eq!(row["blk"]["kind"], "pixel");
}

#[test]
fn the_banner_at_rest_names_static_and_the_status_keeps_idle() {
    let items = banner("idle", 80);
    let Some(Item::Blk(b)) = items.first() else {
        panic!("a block first: {items:?}")
    };
    assert_eq!(b.fill, Fill::Pixel(AnimRef::orrery("static")));
    let row = golden::rows(&banner("idle", 40), 40).remove(0);
    assert!(row.to_string().contains("px:static"), "{row}");
    let items = status("idle");
    let Some(Item::Line(l)) = items.first() else {
        panic!("a line: {items:?}")
    };
    assert_eq!(l.first(), Some(&Seg::Px(AnimRef::orrery("idle"))));
}

#[test]
fn the_status_mark_is_two_cells_naming_the_animation() {
    let items = status("thinking");
    let Some(Item::Line(l)) = items.first() else {
        panic!("a line: {items:?}")
    };
    let Some(Seg::Px(mark)) = l.first() else {
        panic!("the mark first: {l:?}")
    };
    assert_eq!(
        *mark,
        AnimRef {
            anim: "orrery".into(),
            state: "thinking".into()
        }
    );
    assert_eq!(l.first().map(Seg::width), Some(2));
}

#[test]
fn a_preview_block_names_no_animation() {
    let row = golden::rows(
        &[Item::Blk(orrery_cells::Blk {
            w: 4,
            h: Some(1),
            fill: Fill::Preview {
                lines: vec![],
                theme: "paper".into(),
            },
            lines: vec![],
        })],
        20,
    )
    .remove(0);
    assert_eq!(row["blk"]["kind"], "html");
    assert!(row["blk"].get("anim").is_none());
}
