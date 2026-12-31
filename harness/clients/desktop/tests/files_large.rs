//! A file over the 4 MB one call reads opens in the Files pane: whole and read only up to 20 MB, by parts over it. The
//! Files extension's own view runs headless; the node's part read is answered here (its own tests hold what it cuts).

use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Map, Value, json};

const ROOT: &str = r"C:\p\shop";
const BIG: &str = r"C:\p\shop\big.log";
const SMALL: &str = r"C:\p\shop\small.log";
/// What one call of the node reads.
const PART: usize = 4 * 1024 * 1024;
/// The bytes of a row, its line end with them: no part's 4 MB ends with one.
const ROW: usize = 60;

/// `n` rows, each its number.
fn rows(n: usize) -> String {
    (1..=n)
        .map(|i| format!("{:<1$}\n", format!("row {i:07}"), ROW - 1))
        .collect()
}

#[derive(Default)]
struct Disk {
    /// Each file's text and when it was written.
    files: BTreeMap<&'static str, (String, u64)>,
    /// What `BIG` becomes once its second part is asked.
    written: Option<String>,
    /// How long a part takes to come.
    slow: Duration,
    /// A node from before parts.
    old: bool,
    /// `BIG` as the last commit has it, and git's `-U0` diff of it; no repository without.
    head: Option<(String, &'static str)>,
    shown: &'static str,
    calls: Vec<Value>,
}

impl Disk {
    fn props(&self) -> Value {
        let items: Vec<Value> = [BIG, SMALL]
            .iter()
            .map(|p| json!({ "id": p, "title": p, "props": { "path": p, "root": ROOT, "at": 1 } }))
            .collect();
        json!({ "__pane": { "id": "ed", "tab": "t1", "kind": "files:editor", "title": "Files", "items": items, "item": self.shown, "shown": true } })
    }

    fn node(&mut self, r: &Value) -> Result<Value, Value> {
        self.calls.push(r.clone());
        let path = r["path"].as_str().unwrap_or_default();
        match r["t"].as_str().unwrap_or_default() {
            "view.read" => {
                let from = r["from"].as_u64().filter(|_| !self.old);
                if from.is_some_and(|f| f > 0 && f < 1 << 50)
                    && let Some(text) = self.written.take()
                {
                    self.files.insert(BIG, (text, 2));
                }
                let Some((text, modified)) = self.files.get(path) else {
                    return Err(
                        json!({ "error": format!("could not read `{path}`"), "code": "missing" }),
                    );
                };
                let size = text.len();
                let Some(from) = from else {
                    return if size > PART {
                        Err(
                            json!({ "error": format!("`{path}` is {size} bytes, more than a view reads (4 MiB)") }),
                        )
                    } else {
                        Ok(json!({ "text": text }))
                    };
                };
                let from = usize::try_from(from).unwrap().min(size);
                let mut to = (from + PART).min(size);
                if to < size {
                    to = from + text[from..to].rfind('\n').unwrap() + 1;
                }
                Ok(
                    json!({ "text": text[from..to], "from": from, "to": to, "size": size, "modified": modified }),
                )
            }
            "view.watch" => Ok(json!({ "watch": path })),
            "view.exec" if self.head.is_some() => {
                let (text, diff) = self.head.as_ref().unwrap();
                let asked = |what: &str| r["args"].as_array().unwrap().iter().any(|a| a == what);
                let out = if asked("show") {
                    text
                } else if asked("diff") {
                    diff
                } else {
                    ""
                };
                Ok(json!({ "code": 0, "stdout": out, "stderr": "", "truncated": false }))
            }
            "view.exec" => Ok(
                json!({ "code": 128, "stdout": "", "stderr": "fatal: not a git repository", "truncated": false }),
            ),
            _ => Ok(Value::Null),
        }
    }
}

type Shared = Arc<Mutex<Disk>>;

/// The Files pane with both files open, `BIG` in front.
fn start(disk: Disk) -> (Headless, Shared) {
    let disk = Arc::new(Mutex::new(Disk { shown: BIG, ..disk }));
    let channel = HostChannel::new();
    let mut params = Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let d = Arc::clone(&disk);
    channel.handle("orrery.app", move |call| {
        let mut d = d.lock().unwrap();
        d.calls.push(json!({ "app": call.data() }));
        let answer = match call.data()["op"].as_str().unwrap_or_default() {
            "state" => json!({ "focused": null, "tabs": [], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {}, "desk": { "folders": [], "tabs": [], "panes": [], "sessions": [] } }),
            "props" => d.props(),
            _ => Value::Null,
        };
        drop(d);
        call.resolve(answer);
    });
    let d = Arc::clone(&disk);
    channel.handle("orrery.view", move |call| {
        let r = call.data().clone();
        let (answer, slow) = {
            let mut d = d.lock().unwrap();
            (d.node(&r), d.slow)
        };
        std::thread::spawn(move || {
            if r["from"].is_u64() {
                std::thread::sleep(slow);
            }
            match answer {
                Ok(v) => call.resolve(v),
                Err(e) => call.reply(Err(e.to_string())),
            }
        });
    });
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/files");
    let bundle = orrery_app::bundles::view(&dir, "views/file.tsx").expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(700.0), Points(600.0));
    config.environment.os = nsh_core::platform::Os::Windows;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    (Headless::start(config).expect("the view starts"), disk)
}

fn disk(big: String) -> Disk {
    Disk {
        files: [(BIG, (big, 1)), (SMALL, ("small words\n".to_owned(), 1))].into(),
        ..Disk::default()
    }
}

/// The other file in front, as a press on its tab does.
fn show(app: &mut Headless, disk: &Shared, path: &'static str) {
    let props = {
        let mut d = disk.lock().unwrap();
        d.shown = path;
        d.props()
    };
    app.send_host_event("tab.props", props).unwrap();
}

fn settle(app: &mut Headless) {
    app.wait(Duration::from_millis(500)).unwrap();
}

/// Up to 20 s: a debug build lays out megabytes.
fn wait(app: &mut Headless, selector: &str) {
    for _ in 0..40 {
        if app.screen().matches(selector).unwrap() {
            return;
        }
        settle(app);
    }
    panic!(
        "no {selector} in: {}",
        app.screen()
            .texts()
            .join(" | ")
            .chars()
            .take(2000)
            .collect::<String>()
    );
}

/// The bytes asked of `BIG`, one a part.
fn asked(disk: &Shared) -> Vec<u64> {
    let d = disk.lock().unwrap();
    d.calls
        .iter()
        .filter(|c| c["t"] == "view.read" && c["path"] == BIG)
        .filter_map(|c| c["from"].as_u64())
        .collect()
}

/// The parts read, without the asks for its size and time alone.
fn read(disk: &Shared) -> Vec<u64> {
    asked(disk).into_iter().filter(|f| *f < 1 << 50).collect()
}

const CHANGED: &str = "text:/changed on disk since it was read/";

#[test]
fn a_file_of_6_mb_opens_whole_and_read_only() {
    let (mut app, disk) = start(disk(rows(100_000)));
    wait(&mut app, "text:/row 0000001/");
    wait(&mut app, "text:/over 2 MB: it opens read only/");
    assert_eq!(read(&disk), [0, (PART / ROW * ROW) as u64]);
    // Its last line is there, and counted.
    app.press_key("ctrl+g").unwrap();
    wait(&mut app, "text:/of 100001/");
    app.type_text("label:Go to a line", "100000").unwrap();
    app.submit("label:Go to a line").unwrap();
    wait(&mut app, "text:/row 0100000/");
    // Typed into and saved, nothing is written.
    app.type_text("label:Text of big.log", "typed").unwrap();
    app.press_key("ctrl+s").unwrap();
    settle(&mut app);
    // Not in a row: the headless input itself keeps what is typed, read only or not.
    assert!(
        !app.screen()
            .matches("text:/typed *row|row .*typed/")
            .unwrap()
    );
    let d = disk.lock().unwrap();
    assert!(!d.calls.iter().any(|c| c["t"] == "view.write"));
}

#[test]
fn a_file_of_24_mb_opens_by_parts() {
    let (mut app, disk) = start(disk(rows(400_000)));
    wait(&mut app, "text:/Part 1 of 6 · 0 to 4 MB of 23 MB/");
    wait(&mut app, "text:/row 0000001/");
    assert_eq!(read(&disk), [0], "one part, not the file");
    app.press("text:Previous").ok();
    settle(&mut app);
    assert_eq!(read(&disk), [0], "there is none before it");

    app.press("text:Next").unwrap();
    wait(&mut app, "text:/Part 2 of 6/");
    // The first row of the second part, at its top.
    wait(&mut app, &format!("text:/row {:07}/", PART / ROW + 1));
    app.press("text:Last").unwrap();
    wait(&mut app, "text:/Part 6 of 6/");
    // Read back from the end: it starts with a whole row.
    wait(&mut app, "text:/row 0330096/");
    app.press_key("alt+pageup").unwrap();
    wait(&mut app, "text:/Part 5 of 6/");
    app.press_key("alt+home").unwrap();
    wait(&mut app, "text:/Part 1 of 6/");
    wait(&mut app, "text:/row 0000001/");
}

#[test]
fn a_file_changed_between_two_parts_is_read_again() {
    let mut there = disk(rows(100_000));
    there.written = Some(rows(100_000).replace("row", "own"));
    let (mut app, disk) = start(there);
    wait(&mut app, "text:/own 0000001/");
    settle(&mut app);
    let second = (PART / ROW * ROW) as u64;
    assert_eq!(
        read(&disk),
        [0, second, 0, second],
        "once more, from its start"
    );
    assert!(!app.screen().matches(CHANGED).unwrap());

    // Written later, as a log is: it says so, and is read again by a press only.
    let now = rows(100_001).replace("row", "new");
    disk.lock().unwrap().files.insert(BIG, (now, 3));
    app.send_host_event("view.changed", json!({ "watch": BIG, "path": BIG }))
        .unwrap();
    wait(&mut app, CHANGED);
    assert_eq!(read(&disk).len(), 4);
    assert!(app.screen().matches("text:/own 0000001/").unwrap());
    app.press("text:Read again").unwrap();
    wait(&mut app, "text:/new 0000001/");
    settle(&mut app);
    assert!(!app.screen().matches(CHANGED).unwrap());
}

/// A small file open in the pane that grows past what one call reads stays open, read only.
#[test]
fn a_file_that_grows_past_4_mb_stays_open() {
    let (mut app, disk) = start(disk("little words\n".to_owned()));
    wait(&mut app, "text:/little words/");
    disk.lock().unwrap().files.insert(BIG, (rows(100_000), 2));
    app.send_host_event("view.changed", json!({ "watch": BIG, "path": BIG }))
        .unwrap();
    wait(&mut app, "text:/over 2 MB: it opens read only/");
    wait(&mut app, "text:/row 0000001/");
}

#[test]
fn an_older_node_is_named_with_what_to_do() {
    let mut there = disk(rows(100_000));
    there.old = true;
    let (mut app, _disk) = start(there);
    wait(&mut app, "text:Too large to show");
    wait(&mut app, "text:/Commands › Restart service/");
}

/// Pretty JSON, 260 KB of the same short lines, 4,000 of them changed all through it: nsh's diff would hold the view for
/// a minute. It opens on its text, and its Changes form sends to Changes.
#[test]
fn too_many_changed_lines_are_not_compared() {
    let mut there = disk(format!("first\n{}last\n", "}\n".repeat(130_000)));
    there.head = Some((
        "}\n".repeat(130_002),
        "@@ -1,2000 +1,2000 @@\n@@ -100000,2000 +100000,2000 @@\n",
    ));
    let (mut app, disk) = start(there);
    wait(&mut app, "label:Text of big.log");
    app.press("text:Changes").unwrap();
    wait(
        &mut app,
        "text:Too many lines changed to compare the whole file",
    );
    app.press("text:Open in Changes").unwrap();
    settle(&mut app);
    let d = disk.lock().unwrap();
    let sent = d.calls.iter().find(|c| c["app"]["op"] == "setShared");
    assert_eq!(sent.unwrap()["app"]["value"]["path"], BIG);
}

/// Another tab shown while the parts come: they stop, land in no other tab, and the file is read when it shows again.
#[test]
fn a_tab_left_while_its_parts_come_stops_them() {
    let mut there = disk(rows(300_000));
    there.slow = Duration::from_millis(400);
    let (mut app, disk) = start(there);
    wait(&mut app, "text:/Reading big.log: \\d+ of 17 MB/");
    show(&mut app, &disk, SMALL);
    wait(&mut app, "text:/small words/");
    let so_far = read(&disk).len();
    app.wait(Duration::from_millis(1500)).unwrap();
    assert!(
        so_far < 5 && read(&disk).len() == so_far,
        "{:?}",
        read(&disk)
    );
    assert!(app.screen().matches("text:/small words/").unwrap());
    assert!(!app.screen().matches("text:/row 0000001/").unwrap());

    disk.lock().unwrap().slow = Duration::ZERO;
    show(&mut app, &disk, BIG);
    wait(&mut app, "text:/row 0000001/");
    assert_eq!(read(&disk).len(), so_far + 5, "all its parts, once");
}
