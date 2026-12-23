//! A Markdown file's preview in the File tab (the Files extension's `views/file.tsx`), headless with the desktop's
//! params: it is drawn in the old ADE's reading look (the kit's `Markdown`), it scrolls (the wheel and the page
//! keys), and it shows a file's images.

use std::{collections::HashMap, path::PathBuf, time::Duration};

use nsh_core::{
    EventKind, EventPayload, MouseButton, MouseEvent, NodeId, Points, Size, geometry::point,
};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

const ROOT: &str = r"C:\p\shop";

/// The Files pane's own props (`__pane`, decision 0184): its items are the open files, `shown` the one in front.
/// Each item is `(path, at, line)`; `files_changes.rs`'s `pane_props`, for more than one file.
fn pane_props(items: &[(&str, u32, Option<u32>)], shown: &str) -> Value {
    let items: Vec<Value> = items
        .iter()
        .map(|(path, at, line)| {
            let mut props = json!({ "path": path, "root": ROOT, "at": at });
            if let Some(l) = line {
                props["line"] = json!(l);
            }
            json!({ "id": path, "title": path.rsplit(['\\', '/']).next().unwrap_or(path), "props": props })
        })
        .collect();
    json!({ "__pane": { "id": "ed", "tab": "t1", "kind": "files:editor", "title": "Files", "items": items, "item": shown, "shown": true } })
}

/// The File view showing `path` (holding `text`), its host answering as a node would.
fn file_view(path: &str, text: &str) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let tab = json!({ "terminal": "t-01", "name": "api", "command": "claude", "cwd": ROOT, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "run": "claude", "branch": "main" });
    let props = pane_props(&[(path, 1, None)], path);
    channel.handle("orrery.app", move |call| match call.data()["op"].as_str().unwrap_or_default() {
        "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {} })),
        "props" => call.resolve(props.clone()),
        _ => call.resolve(Value::Null),
    });
    let (file, body) = (path.to_owned(), text.to_owned());
    channel.handle("orrery.view", move |call| {
        let r = call.data().clone();
        match r["t"].as_str().unwrap_or_default() {
            "view.read" if r["path"] == file.as_str() => call.resolve(json!({ "text": body })),
            "view.read" => call.reply(Err(json!({ "error": "no such file" }).to_string())),
            "view.image" if r["path"] == format!(r"{ROOT}\docs\img\chart.png") => {
                call.resolve(json!({ "mime": "image/png", "base64": "iVBORw0KGgo=" }))
            }
            "view.image" => call.reply(Err(json!({ "error": "could not read it" }).to_string())),
            "view.watch" => call.resolve(json!({ "watch": "w-1" })),
            "view.exec" => {
                call.resolve(json!({ "code": 1, "stdout": "", "stderr": "", "truncated": false }))
            }
            _ => call.resolve(Value::Null),
        }
    });
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/files");
    let bundle =
        orrery_app::bundles::view(&dir, "views/file.tsx").expect("the Files view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(900.0), Points(600.0));
    Headless::start(config).expect("the File view starts")
}

/// A long document, opened and switched to Preview by its toggle.
fn preview(text: &str) -> Headless {
    let path = format!(r"{ROOT}\docs\readme.md");
    let mut app = file_view(&path, text);
    app.wait_for("text:/readme\\.md/").unwrap();
    app.wait_for("text:Preview").unwrap();
    // As a person does, after the Editor took the focus it asks for at opening (asked again for 200 ms).
    app.wait(Duration::from_millis(400)).unwrap();
    app.press("text:Preview").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app
}

const DOC: &str = "# Retry design\n\nWhy it **matters**, with `code` and a [link](https://x.y).\n\n## Steps\n\n- [x] done\n- [ ] open\n\n```rust\nfn main() {}\n```\n\n| Name | Size |\n|------|-----:|\n| a.rs | 12 |\n\n> A quote.\n";

fn long_doc() -> String {
    let mut s = DOC.to_owned();
    for i in 0..120 {
        s.push_str(&format!("\nParagraph {i:03}: some words to read.\n"));
    }
    s
}

fn top(app: &Headless, selector: &str) -> f32 {
    let id = app
        .screen()
        .id(selector)
        .unwrap_or_else(|e| panic!("{selector}: {e}"));
    app.screen()
        .layout_nodes()
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("{selector} is not laid out"))
        .bounds
        .origin
        .y
        .0
}

/// Headings in the old ADE's sizes (28 and 20, medium), inline code in the mono font, the code block's language
/// label, a table's cells, the quote's text.
#[test]
fn the_preview_draws_headings_code_and_a_table() {
    let app = preview(DOC);
    let h1 = app.screen().span_style("text:Retry design").unwrap();
    let h2 = app.screen().span_style("text:Steps").unwrap();
    assert_eq!((h1.font_size.0, h2.font_size.0), (28.0, 20.0));
    assert!(h1.font_weight >= 500);
    let shown = app.screen().texts().join(" | ");
    for part in ["rust", "fn main() {}", "Name", "a.rs", "12", "A quote."] {
        assert!(shown.contains(part), "{part} not in {shown}");
    }
}

/// The preview is a scroll view as tall as the tab, its document taller; the wheel moves it.
#[test]
fn the_preview_scrolls_with_the_wheel() {
    let mut app = preview(&long_doc());
    let scrolls: Vec<_> = app
        .screen()
        .layout_nodes()
        .into_iter()
        .filter(|n| !n.hidden && !n.scroll.as_ref().is_some_and(|s| s.horizontal))
        .filter(|n| {
            n.scroll
                .as_ref()
                .and_then(|s| s.content_size)
                .is_some_and(|c| c.height.0 > n.bounds.size.height.0 + 100.0)
        })
        .collect();
    let frame = scrolls
        .first()
        .unwrap_or_else(|| panic!("no scroll view taller inside than out"))
        .clone();
    assert!(
        frame.bounds.size.height.0 <= 600.0,
        "the preview is {:?} tall: it grew to its document",
        frame.bounds.size
    );
    let before = top(&app, "text:Retry design");
    // The wheel goes to the innermost scroll view under the pointer, as the window's does.
    app.wheel(
        "text:Paragraph 001: some words to read.",
        point(Points(0.0), Points(300.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(top(&app, "text:Retry design"), before - 300.0);
}

/// Source then Preview again keeps the preview where it was (it is hidden, not made again).
#[test]
fn the_preview_keeps_its_place_through_source() {
    let mut app = preview(&long_doc());
    app.wheel(
        "text:Paragraph 001: some words to read.",
        point(Points(0.0), Points(500.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    let kept = top(&app, "text:Paragraph 020: some words to read.");
    app.press("text:Source").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.press("text:Preview").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(top(&app, "text:Paragraph 020: some words to read."), kept);
}

/// Raw HTML shows as text (never read as markup), and front matter as a small yaml card, not a rule and a heading.
#[test]
fn raw_html_is_text_and_front_matter_is_a_card() {
    let app = preview("---\ntitle: Retry\n---\n\n# Body\n\n<b>bold?</b>\n");
    let shown = app.screen().texts().join(" | ");
    assert!(shown.contains("<b>bold?</b>"), "{shown}");
    assert!(
        shown.contains("yaml") && shown.contains("title: Retry"),
        "{shown}"
    );
}

/// An empty file shows the empty state, not a blank page.
#[test]
fn an_empty_file_says_there_is_nothing_to_preview() {
    let app = preview("");
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|t| t.contains("Nothing to preview"))
    );
}

/// Preview alone: the page keys scroll it, though the hidden Editor keeps the focus; Home goes back to the top.
#[test]
fn the_page_keys_scroll_the_preview_shown_alone() {
    let mut app = preview(&long_doc());
    let before = top(&app, "text:Retry design");
    app.press_key("pagedown").unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    let paged = top(&app, "text:Retry design");
    assert!(
        paged < before - 200.0,
        "pagedown moved it from {before} to {paged}"
    );
    app.press_key("down").unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert!(top(&app, "text:Retry design") < paged, "down moved it");
    app.press_key("home").unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(top(&app, "text:Retry design"), before);
    app.press_key("end").unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    let end = top(&app, "text:Retry design");
    assert!(end < paged, "end went further than a page: {end}");
    app.press_key("space").unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(top(&app, "text:Retry design"), end, "never past the end");
}

/// Source beside the preview: the keys are the Editor's (its caret moves), the preview stays where it is.
#[test]
fn with_source_beside_it_the_keys_are_the_editors() {
    let mut app = preview(&long_doc());
    app.press("text:Both").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let before = top(&app, "text:Retry design");
    app.press_key("down").unwrap();
    app.press_key("down").unwrap();
    app.press_key("pagedown").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    let shown = app.screen().texts().join(" | ");
    assert!(
        shown.contains("Ln ") && !shown.contains("Ln 1,"),
        "the caret did not move: {shown}"
    );
    assert_eq!(top(&app, "text:Retry design"), before, "the preview moved");
}

/// A local image beside the file is read (`view.image`) and shown as an Image; one that cannot be read is its alt
/// text, never a broken box.
#[test]
fn a_local_image_shows_and_a_missing_one_is_its_alt_text() {
    let mut app =
        preview("# Pics\n\n![A chart](./img/chart.png)\n\n![Gone picture](img/gone.png)\n");
    app.wait_for("text:Gone picture").unwrap();
    assert_eq!(
        app.screen().count("id:md-image").unwrap(),
        1,
        "one Image: the local png"
    );
    assert!(
        !app.screen().texts().contains(&"A chart"),
        "the shown image's alt text is drawn too"
    );
}

// ── The middle button's autoscroll ──────────────────────────────────────────
// The harness has no mouse buttons other than a finger's press: the mouse events are dispatched here as
// nsh-platform-windows' `input.rs` sends them (`mouse_moved`, `mouse_up`: to the view under the pointer and each view
// around it, innermost first). No middle press is dispatched: the backend reports none.

const MIDDLE: Option<MouseButton> = Some(MouseButton::Middle);
const LEFT: Option<MouseButton> = Some(MouseButton::Left);

/// The middle of the view `selector` names, in the root's points.
fn middle_of(app: &Headless, selector: &str) -> (f32, f32) {
    let id = app
        .screen()
        .id(selector)
        .unwrap_or_else(|e| panic!("{selector}: {e}"));
    let b = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("{selector} is not laid out"))
        .bounds;
    (
        b.origin.x.0 + b.size.width.0 / 2.0,
        b.origin.y.0 + b.size.height.0 / 2.0,
    )
}

fn left_of(app: &Headless, selector: &str) -> f32 {
    let id = app
        .screen()
        .id(selector)
        .unwrap_or_else(|e| panic!("{selector}: {e}"));
    app.screen()
        .layout_nodes()
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("{selector} is not laid out"))
        .bounds
        .origin
        .x
        .0
}

/// The mouse at `at` over the view `over` and every view around it: `kind`, the button `held`, the one `released`.
fn mouse(
    app: &mut Headless,
    over: &str,
    kind: EventKind,
    at: (f32, f32),
    held: Option<MouseButton>,
    released: Option<MouseButton>,
) {
    let id = app
        .screen()
        .id(over)
        .unwrap_or_else(|e| panic!("{over}: {e}"));
    let parents: HashMap<NodeId, NodeId> = app
        .screen()
        .layout_nodes()
        .into_iter()
        .map(|n| (n.id, n.parent))
        .collect();
    let mut chain = vec![id];
    while let Some(&p) = parents.get(chain.last().unwrap()) {
        if chain.contains(&p) {
            break;
        }
        chain.push(p);
    }
    let mut e = MouseEvent::new(
        point(Points(at.0), Points(at.1)),
        point(Points(at.0), Points(at.1)),
        Default::default(),
        held,
    );
    e.button = released;
    for v in chain {
        app.engine()
            .control()
            .dispatch_event(v, kind, EventPayload::Mouse(e));
    }
    app.settle();
}

fn running(app: &Headless) -> bool {
    app.screen().count("id:md-autoscroll").unwrap() == 1
}

const PARA: &str = "text:Paragraph 001: some words to read.";

/// Held and moved below where it went down, the page scrolls down while it is held, faster the farther; above, back
/// up; the release ends it and the page stays.
#[test]
fn a_middle_hold_scrolls_the_page_down_and_back() {
    let mut app = preview(&long_doc());
    let before = top(&app, "text:Retry design");
    let (x, y) = middle_of(&app, PARA);
    mouse(&mut app, PARA, EventKind::MouseMove, (x, y), MIDDLE, None);
    assert!(running(&app), "the hold did not start the autoscroll");
    mouse(
        &mut app,
        PARA,
        EventKind::MouseMove,
        (x, y + 150.0),
        MIDDLE,
        None,
    );
    app.wait(Duration::from_millis(250)).unwrap();
    let down = top(&app, "text:Retry design");
    assert!(
        down < before - 50.0,
        "it did not scroll down: {before} -> {down}"
    );
    mouse(
        &mut app,
        PARA,
        EventKind::MouseMove,
        (x, y - 150.0),
        MIDDLE,
        None,
    );
    app.wait(Duration::from_millis(150)).unwrap();
    let back = top(&app, "text:Retry design");
    assert!(back > down, "it did not scroll back up: {down} -> {back}");
    mouse(
        &mut app,
        PARA,
        EventKind::MouseUp,
        (x, y - 150.0),
        None,
        MIDDLE,
    );
    assert!(!running(&app), "the release did not end it");
    let ended = top(&app, "text:Retry design");
    app.wait(Duration::from_millis(150)).unwrap();
    assert_eq!(
        top(&app, "text:Retry design"),
        ended,
        "it kept scrolling after the release"
    );
}

/// A click (released where it went down) stays on: the pointer moved away scrolls the page; the next press ends it,
/// and its release starts nothing; esc ends one too.
#[test]
fn a_middle_click_scrolls_on_move_and_ends_on_the_next_press() {
    let mut app = preview(&long_doc());
    let before = top(&app, "text:Retry design");
    let (x, y) = middle_of(&app, PARA);
    mouse(&mut app, PARA, EventKind::MouseUp, (x, y), None, MIDDLE);
    assert!(running(&app), "the click did not start the autoscroll");
    app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(
        top(&app, "text:Retry design"),
        before,
        "it moved with the pointer where it was clicked"
    );
    mouse(
        &mut app,
        PARA,
        EventKind::MouseMove,
        (x, y + 150.0),
        None,
        None,
    );
    app.wait(Duration::from_millis(250)).unwrap();
    assert!(
        top(&app, "text:Retry design") < before - 50.0,
        "the move did not scroll it"
    );
    mouse(
        &mut app,
        PARA,
        EventKind::MouseMove,
        (x, y + 150.0),
        LEFT,
        None,
    );
    assert!(!running(&app), "a press did not end it");
    mouse(
        &mut app,
        PARA,
        EventKind::MouseUp,
        (x, y + 150.0),
        None,
        LEFT,
    );
    assert!(!running(&app), "the press's release started it again");
    mouse(&mut app, PARA, EventKind::MouseUp, (x, y), None, MIDDLE);
    assert!(running(&app));
    app.press_key("escape").unwrap();
    app.settle();
    assert!(!running(&app), "esc did not end it");
}

/// Started on a table wider than the page, the pointer's sideways distance moves the table; the page stays.
#[test]
fn over_a_wide_table_sideways_moves_the_table_not_the_page() {
    let mut doc = String::from("# Wide\n\n| ");
    for c in 'A'..='J' {
        doc.push_str(&format!("Column{c} with a long header | "));
    }
    doc.push_str("\n|");
    doc.push_str(&"---|".repeat(10));
    doc.push_str("\n| ");
    doc.push_str(&"cell | ".repeat(10));
    doc.push('\n');
    let mut app = preview(&doc);
    const TABLE: &str = "text:/ColumnA with a long header/";
    let (page, table) = (top(&app, "text:Wide"), left_of(&app, TABLE));
    let (x, y) = middle_of(&app, TABLE);
    mouse(&mut app, TABLE, EventKind::MouseUp, (x, y), None, MIDDLE);
    mouse(
        &mut app,
        TABLE,
        EventKind::MouseMove,
        (x + 200.0, y),
        None,
        None,
    );
    app.wait(Duration::from_millis(250)).unwrap();
    assert!(
        left_of(&app, TABLE) < table - 50.0,
        "the table did not move sideways: {table} -> {}",
        left_of(&app, TABLE)
    );
    assert_eq!(top(&app, "text:Wide"), page, "the page moved");
    app.press_key("escape").unwrap();
}

/// The left button held and moved, then released, never autoscrolls (it selects text, as before).
#[test]
fn the_left_button_does_not_autoscroll() {
    let mut app = preview(&long_doc());
    let before = top(&app, "text:Retry design");
    let (x, y) = middle_of(&app, PARA);
    mouse(&mut app, PARA, EventKind::MouseMove, (x, y), LEFT, None);
    mouse(
        &mut app,
        PARA,
        EventKind::MouseMove,
        (x, y + 150.0),
        LEFT,
        None,
    );
    mouse(
        &mut app,
        PARA,
        EventKind::MouseUp,
        (x, y + 150.0),
        None,
        LEFT,
    );
    app.wait(Duration::from_millis(150)).unwrap();
    assert!(!running(&app));
    assert_eq!(top(&app, "text:Retry design"), before);
}
