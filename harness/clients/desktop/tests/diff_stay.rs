//! The kit's `DiffStay` (`app/ui/sdk/ui.tsx`): new texts keep the change being read at its height, and its rule,
//! `stayAt`, on its own. In a view of the test's, headless with the desktop's params.

use crate::common;

use std::{path::PathBuf, time::Duration};

use common::{laid_out, rect};
use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// The view `source`, in a folder named after `name` that the test deletes at its end.
fn start(name: &str, source: &str) -> (PathBuf, Headless) {
    let dir = std::env::temp_dir().join(format!("orrery-diff-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("views")).unwrap();
    std::fs::write(dir.join("views/panel.tsx"), source).unwrap();
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    channel.handle("orrery.app", |call| call.resolve(Value::Null));
    channel.handle("orrery.view", |call| call.resolve(Value::Null));
    let bundle = orrery_app::bundles::view(&dir, "views/panel.tsx").expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(900.0), Points(700.0));
    (dir, Headless::start(config).expect("the view starts"))
}

const RULE: &str = r#"import { changesAt, stayAt, Text, View } from "@getorrery/app/ui";
const at = (...tops: [number, number, number?][]) => tops.map(([old, top, lines = 1]) => ({ old, lines, top }));
const was = at([10, 100], [40, 300], [90, 500]);
const box = (index: number, y: number) => ({ index, bounds: { origin: { y } } });
const hunk = (index: number, oldStart: number) => ({ index, oldStart, oldLines: 1 });
const patch = "--- a/x\n+++ b/x\n@@ -1,3 +1,4 @@\n a\n+@@ -7 +7 @@\n b\n c\n@@ -100,3 +101,3 @@ fn x\n d\n-e\n+f\n g\n";
export default () => (
  <View>
    <Text>{`added above ${stayAt(320, was, at([2, 100], [10, 260], [40, 460], [90, 660]))}`}</Text>
    <Text>{`removed above ${stayAt(320, was, at([40, 100], [90, 300]))}`}</Text>
    <Text>{`its change gone ${stayAt(320, was, at([10, 100], [90, 300]))}`}</Text>
    <Text>{`merged ${stayAt(520, was, at([10, 100], [38, 300, 60], [92, 900]))}`}</Text>
    <Text>{`folded again ${stayAt(480, was, at([10, 100], [40, 150], [90, 200]))}`}</Text>
    <Text>{`split below ${stayAt(480, was, at([10, 100], [40, 300], [45, 400], [90, 700]))}`}</Text>
    <Text>{`none left ${stayAt(320, was, [])}`}</Text>
    <Text>{`over the first ${stayAt(20, was, at([10, 400]))}`}</Text>
    <Text>{`in a patch ${changesAt([hunk(0, 1), hunk(1, 4)], [box(0, 20), box(1, 90)], patch).map((c) => `${c.old}@${c.top}`).join(" ")}`}</Text>
    <Text>{`in two texts ${changesAt([hunk(0, 1), hunk(1, 104)], [box(1, 90)]).map((c) => `${c.old}@${c.top}`).join(" ")}`}</Text>
  </View>
);
"#;

#[test]
fn stay_at_goes_back_to_the_change_that_was_read_by_its_old_line() {
    let (dir, mut app) = start("rule", RULE);
    for said in [
        "added above 480",
        "removed above 120",
        // Old line 10 is nearer 40 than 90 is.
        "its change gone 120",
        // Line 90 is in the change of 38 to 98 now, though 92 is nearer 90 than 38 is.
        "merged 320",
        // 180 under the change, in lines unfolded there: not past the next one, which was under it.
        "folded again 200",
        "split below 480",
        "none left 320",
        "over the first 20",
        // The hunks' fifth line is the second one's second, line 101 of the file (100 from 0). An added line that reads
        // like a header is none.
        "in a patch 1@20 100@90",
        "in two texts 104@90",
    ] {
        app.wait_for(&format!("text:{said}"))
            .unwrap_or_else(|e| panic!("{e}: {:?}", app.screen().texts()));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// 400 lines with one added after each 20th (`added 020` to `added 400`), and buttons for what an agent does meanwhile.
const DIFF: &str = r#"import { DiffStay, signal, Text, View } from "@getorrery/app/ui";
const three = (n: number) => String(n).padStart(3, "0");
const base = Array.from({ length: 400 }, (_, i) => `line ${three(i + 1)}`);
const added = base.flatMap((l, i) => (i % 20 === 19 ? [l, `added ${three(i + 1)}`] : [l]));
const fresh = Array.from({ length: 10 }, (_, i) => `fresh ${i}`);
export default function Panel() {
  const now = signal(added);
  const boxed = signal(NOTES);
  return (
    <View style={{ flexGrow: 1, flexDirection: "column" }}>
      <Text onPress={() => now.set([...fresh, ...added])}>add above</Text>
      <Text onPress={() => now.set(added.filter((l) => l !== "added 020"))}>take the first</Text>
      <Text onPress={() => (now.set([...fresh, ...added]), setTimeout(() => boxed.set(!boxed()), 5))}>add above then box</Text>
      <View style={{ height: 500 }}>
        <DiffStay
          style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
          layout="unified"
          oldValue={base.join("\n")}
          newValue={now().join("\n")}
          annotations={boxed() ? [{ id: "th", side: "new", line: now().indexOf("added 040") }] : []}
          renderAnnotation={() => <View style={{ height: 130 }}><Text>a thread</Text></View>}
        />
      </View>
    </View>
  );
}
"#;

/// A row that starts with `added` in the middle of the diff, as a selector.
fn in_view(app: &Headless) -> String {
    app.screen()
        .texts()
        .iter()
        .map(|t| format!("text:{}", t.trim()))
        .filter(|s| s.starts_with("text:added "))
        .find(|s| (150.0..450.0).contains(&rect(app, s).y))
        .unwrap_or_else(|| panic!("no added line in view: {:?}", app.screen().texts()))
}

/// Scrolls down past several changes, presses `what`, and checks the row that was read is where it was.
fn stays(notes: bool, what: &str) {
    let (dir, mut app) = start(
        &format!("stay-{notes}-{}", what.replace(' ', "-")),
        &DIFF.replace("NOTES", &notes.to_string()),
    );
    app.wait_for("text:added 020").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.wheel(
        "text:added 020",
        nsh_core::geometry::point(Points(0.0), Points(1500.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let row = in_view(&app);
    let y = rect(&app, &row).y;
    app.press(&format!("text:{what}")).unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    let back = rect(&app, &row).y;
    assert!((back - y).abs() < 1.0, "{row} was at {y}, is at {back}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lines_added_above_keep_the_change_at_its_height() {
    stays(false, "add above");
}

#[test]
fn a_change_undone_above_keeps_the_change_at_its_height() {
    stays(false, "take the first");
}

/// Review reads its patch and what its threads are placed by apart: the second answer does not end keeping the place.
#[test]
fn a_box_that_comes_after_the_new_lines_does_not_end_keeping_the_place() {
    stays(true, "add above then box");
}

/// A thread's box is laid out after the texts are: the place is set again once it has its height.
#[test]
fn a_thread_box_in_the_diff_keeps_the_place() {
    stays(true, "add above");
}

/// A diff of one long line, and one of 400 lines, in boxes of 300.
const SHORT: &str = r#"import { DiffStay, Text, View } from "@getorrery/app/ui";
const long = "a very long line ".repeat(40);
const many = Array.from({ length: 400 }, (_, i) => `row ${i}`).join("\n");
const box = (now: string, layout: string) => (
  <View style={{ height: 300 }}>
    <DiffStay style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} layout={layout} oldValue="" newValue={now} />
  </View>
);
export default () => (
  <View style={{ flexDirection: "column" }}>
    {box(long, "LAYOUT")}
    {box(many, "LAYOUT")}
    <Text>under</Text>
  </View>
);
"#;

/// nsh gives a diff's sides the height of their lines: the bar that scrolls one line sideways was under that line, in
/// the middle of the pane.
#[test]
fn a_short_diff_is_as_tall_as_its_box() {
    for layout in ["unified", "split"] {
        let (dir, mut app) = start(&format!("short-{layout}"), &SHORT.replace("LAYOUT", layout));
        app.wait_for("text:row 1").unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
        // How tall the views a text is in are, from the inside out.
        let around = |text: &str| -> Vec<f32> {
            let laid = laid_out(&app);
            let parents = app.screen().layout_nodes();
            let mut at = app.screen().id(text).unwrap();
            let mut tall = Vec::new();
            while let Some(n) = parents.iter().find(|n| n.id == at) {
                tall.extend(laid.iter().find(|(i, ..)| *i == at).map(|(_, r, _)| r.h));
                if n.parent == at {
                    break;
                }
                at = n.parent;
            }
            tall
        };
        let texts = app.screen().texts();
        let line = texts.iter().find(|t| t.contains("a very long")).unwrap();
        let short = around(&format!("text:{}", line.trim()));
        // The view that scrolls the line sideways and its side, inside the diff's own scroll and the box: a view of
        // the line's height alone among them is the fault.
        let full = short.iter().filter(|h| (**h - 300.0).abs() < 1.0).count();
        assert!(full >= 4, "{layout}: {short:?}");
        let long = around("text:row 1");
        assert!(
            long.iter().any(|h| *h > 4000.0),
            "{layout}: 400 lines keep their height: {long:?}"
        );
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }
}
