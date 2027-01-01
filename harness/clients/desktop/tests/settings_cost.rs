//! Settings › Cost (decision 0214, board `#settings-cost`): tiles, a chart and the list over the record's answer
//! (`orrery.ask.usage`), its empty and failed states, the smallest window, and a question asked while it is open.

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_core::{Points, Size};
use nsh_testing::Headless;
use serde_json::{Value, json};

type Answer = Arc<Mutex<Result<Value, String>>>;
struct Record {
    asks: Arc<Mutex<Vec<Value>>>,
    says: Answer,
}
impl Record {
    fn new(node: &Node, says: Result<Value, String>) -> Self {
        let me = Self {
            asks: Arc::default(),
            says: Arc::new(Mutex::new(says)),
        };
        let (asks, says) = (me.asks.clone(), me.says.clone());
        node.channel.handle("orrery.ask.usage", move |call| {
            asks.lock().unwrap().push(call.data().clone());
            call.reply(says.lock().unwrap().clone());
        });
        me
    }
    /// What the page asked for; not that it closed.
    fn asks(&self) -> Vec<Value> {
        let all = self.asks.lock().unwrap();
        all.iter()
            .filter(|a| a["done"].is_null())
            .cloned()
            .collect()
    }
    fn say(&self, v: Value) {
        *self.says.lock().unwrap() = Ok(v);
    }
}

/// A week as `ask_usage.rs` answers it: `n` questions, all of the last two days, the page's rows from `first` on.
fn week(n: u64, first: &str) -> Value {
    let days = ["24", "25", "26", "27", "28", "29", "30"];
    json!({
        "from": "2026-12-24", "to": "2026-12-30",
        "total": { "n": n, "failed": 1, "silent": 0, "about": 0, "unpriced": 0,
                   "in": 300_000, "cached": 168_000, "written": 81_000, "out": 57_000, "cost": 1.42, "pay": "plan" },
        "series": [{ "id": "app", "title": "Orrery", "tokens": 476_000, "cost": 0.52 },
                   { "id": "ext:backlog", "title": "Backlog", "tokens": 130_000, "cost": 0.9 }],
        "buckets": days.map(|d| match d {
            "29" => json!({ "at": "2026-12-29", "v": [62_000, 11_000], "n": 73, "cost": 0.25 }),
            "30" => json!({ "at": "2026-12-30", "v": [40_000, 0], "n": 9, "cost": 0.05 }),
            d => json!({ "at": format!("2026-12-{d}"), "v": [0, 0], "n": 0 }),
        }),
        "asked": [{ "id": "app", "title": "Orrery", "n": n - 1 }, { "id": "ext:backlog", "title": "Backlog", "n": 1 }],
        "unpriced": [],
        "rows": [
            { "at": first, "who": "app", "title": "Orrery", "what": "session-line", "tier": "simple", "model": "claude-haiku-5-5",
              "in": 1200, "written": 700, "cached": 800, "out": 60, "exact": true, "cost": 0.002, "result": "ok" },
            { "at": "2026-12-29T09:12:00+01:00", "who": "ext:backlog", "title": "Backlog", "tier": "intelligent",
              "model": "claude-opus-5-5", "result": "timeout" },
        ],
        "rowsTotal": n, "skipped": 0, "file": "~/.orrery/usage/ask.jsonl",
    })
}
const FIRST: &str = "2026-12-30T14:31:02+01:00";

fn open(node: &Node, size: Option<(f32, f32)>) -> Headless {
    let mut app = start_with(node, |config| {
        if let Some((w, h)) = size {
            config.viewport = Size::new(Points(w), Points(h));
        }
    });
    cost(&mut app);
    app
}

/// Settings, then its Cost page.
fn cost(app: &mut Headless) {
    ready(app);
    app.press(&bar_icon(app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^Cost$/ >> nth=0").unwrap();
    // The page's title, beside its row in the list.
    app.wait_for("text:/^Cost$/ >> nth=1").unwrap();
}

#[test]
fn cost_shows_tiles_a_chart_and_the_list() {
    let node = Node::new();
    let record = Record::new(&node, Ok(week(212, FIRST)));
    let mut app = open(&node, None);
    app.wait_for("text:24 to 30 December").unwrap();
    app.wait_for("text:606k").unwrap();
    app.wait_for("text:212 questions, 1 failed").unwrap();
    app.wait_for("text:$1.42").unwrap();
    app.wait_for("text:your plan is not billed").unwrap();
    app.wait_for(
        "label:Tokens each day, 24 to 30 December, by who asked. Most on 29 December: 73 thousand.",
    )
    .unwrap();
    app.wait_for("text:100k").unwrap();
    app.wait_for("text:14:31").unwrap();
    app.wait_for("text:/Session line · claude-haiku-5-5/")
        .unwrap();
    app.wait_for("text:✕ Timed out").unwrap();
    app.wait_for("text:1 to 50 of 212").unwrap();
    app.wait_for(
        "text:Not counted here: your own sessions, and an agent that a view started by itself.",
    )
    .unwrap();
    assert_eq!(record.asks().len(), 1, "one reading for one opening");

    app.press("label:Year").unwrap();
    app.press("label:Model").unwrap();
    app.press("text:Older").unwrap();
    let last = record.asks().pop().unwrap();
    assert_eq!(
        (&last["range"], &last["by"], &last["page"]),
        (&json!("year"), &json!("model"), &json!(1))
    );
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:606k", GONE).unwrap();
    let all = record.asks.lock().unwrap();
    assert_eq!(
        all.last(),
        Some(&json!({ "done": true })),
        "the host lets the record go"
    );
}

#[test]
fn nothing_is_read_before_the_page_opens() {
    let node = Node::new();
    let record = Record::new(&node, Ok(week(212, FIRST)));
    let mut app = start(&node);
    ready(&mut app);
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(record.asks().is_empty());
}

#[test]
fn cost_with_no_record_points_to_your_agent() {
    let node = Node::new();
    let mut none = week(1, FIRST);
    none["series"] = json!([]);
    Record::new(&node, Ok(none));
    let mut app = open(&node, None);
    app.wait_for("text:Nothing asked yet").unwrap();
    assert!(
        !app.shows("Tokens") && !app.shows("Day"),
        "no tiles of zeros, no range"
    );
    app.press("text:/^Your agent$/ >> nth=1").unwrap();
    app.wait_for("text:[new-session.ask] on").unwrap();
}

#[test]
fn a_range_with_nothing_keeps_its_axis_and_its_switch() {
    let node = Node::new();
    let mut none = week(1, FIRST);
    none["total"] = json!({ "n": 0, "failed": 0, "silent": 0, "about": 0, "unpriced": 0 });
    none["buckets"] = json!([{ "at": "2026-12-30", "v": [0, 0], "n": 0 }]);
    none["rows"] = json!([]);
    none["rowsTotal"] = json!(0);
    Record::new(&node, Ok(none));
    let mut app = open(&node, None);
    app.wait_for("text:Nothing asked in this week").unwrap();
    app.wait_for("text:$0.00").unwrap();
    app.wait_for("label:Month").unwrap();
    assert!(!app.shows("Questions"));
}

/// 640 by 400: the page is 358 wide, two tiles to a row, and nothing is drawn past its right edge.
#[test]
fn cost_fits_the_smallest_window() {
    let node = Node::new();
    Record::new(&node, Ok(week(212, FIRST)));
    let mut app = open(&node, Some((640.0, 400.0)));
    app.wait_for("text:606k").unwrap();
    app.wait_for("text:1.9k in, 800 cache, 60 out").unwrap();
    assert!(!app.shows("When"), "the list has no header");
    let (tokens, input, cache) = (
        rect(&app, "text:/^Tokens$/"),
        rect(&app, "text:/^Input$/"),
        rect(&app, "text:/^From the cache$/"),
    );
    assert!(
        tokens.y == input.y && cache.y > tokens.y,
        "two tiles to a row"
    );
    for text in ["text:/^Older$/", "text:$0.002", "text:14:31", "label:Model"] {
        let r = rect(&app, text);
        assert!(
            r.x + r.w <= 640.0 - 16.0 - 18.0,
            "{text} ends at {}",
            r.x + r.w
        );
    }
}

#[test]
fn the_arrow_keys_walk_the_bars_and_escape_lets_go_first() {
    let node = Node::new();
    Record::new(&node, Ok(week(212, FIRST)));
    let mut app = start_desktop(&node);
    cost(&mut app);
    app.wait_for("text:606k").unwrap();
    // Tab reaches the chart; no more stops than the dialog has.
    for _ in 0..60 {
        app.press_key("tab").unwrap();
        app.press_key("end").unwrap();
        app.wait(Duration::from_millis(60)).unwrap();
        if app.shows("Wednesday 30 December") {
            break;
        }
    }
    app.wait_for("text:Wednesday 30 December").unwrap();
    app.press_key("left").unwrap();
    app.wait_for("text:Tuesday 29 December").unwrap();
    app.wait_for("text:62,000").unwrap();
    app.wait_for("text:73 questions · $0.25").unwrap();
    app.press_key("home").unwrap();
    app.wait_for("text:Thursday 24 December").unwrap();
    app.wait_for("text:Nothing asked").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Thursday 24 December", GONE)
        .unwrap();
    assert!(app.shows("606k"), "the first Esc lets go of the bar only");
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:606k", GONE).unwrap();
}

#[test]
fn a_question_asked_while_open_appears() {
    let node = Node::new();
    let record = Record::new(&node, Ok(week(212, FIRST)));
    let mut app = open(&node, None);
    app.wait_for("text:14:31").unwrap();
    record.say(week(213, "2026-12-30T14:32:00+01:00"));
    for _ in 0..5 {
        node.channel.send("ask.recorded", json!({})).unwrap();
    }
    app.wait_for("text:14:32").unwrap();
    app.wait_for("text:213 questions, 1 failed").unwrap();
    app.wait(Duration::from_millis(2500)).unwrap();
    assert!(
        record.asks().len() <= 3,
        "five events, two readings: {:?}",
        record.asks()
    );
}

#[test]
fn a_later_page_does_not_move() {
    let node = Node::new();
    let record = Record::new(&node, Ok(week(212, FIRST)));
    let mut app = open(&node, None);
    app.wait_for("text:14:31").unwrap();
    record.say(week(212, "2026-12-30T11:05:00+01:00"));
    app.press("text:Older").unwrap();
    app.wait_for("text:11:05").unwrap();
    app.wait_for("text:51 to 100 of 212").unwrap();
    record.say(week(213, "2026-12-30T11:06:00+01:00"));
    node.channel.send("ask.recorded", json!({})).unwrap();
    app.wait_for("text:51 to 100 of 213").unwrap();
    assert!(
        app.shows("11:05") && !app.shows("11:06"),
        "no row slides under the eye"
    );
}

#[test]
fn a_record_that_cannot_be_opened_says_so() {
    let node = Node::new();
    let why = "Orrery may not open ~/.orrery/usage/ask.jsonl: access denied";
    let record = Record::new(
        &node,
        Err(refused(
            why,
            "Give your user read access to it, then try again.",
        )),
    );
    let mut app = open(&node, None);
    app.wait_for("text:The questions cannot be read").unwrap();
    app.wait_for("text:/access denied. Give your user read access/")
        .unwrap();
    record.say(week(212, FIRST));
    app.press("text:Try again").unwrap();
    app.wait_for("text:606k").unwrap();
}
