//! What was typed is not lost: a view that reloads (dark/light, a new version of its extension) hands its unsaved text
//! to the next one, and no save writes over a change made on disk without asking. The Files extension's own view and
//! the language servers' Editor run headless on one channel, as one place of the window does, with the host's shared
//! values and a disk that takes writes answered here.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Map, Value, json};

/// What outlives a view: the files, the values its extension shares, and what was asked of the host and the node.
#[derive(Default)]
struct World {
    files: BTreeMap<String, String>,
    /// Where a write fails: a path, and all it holds.
    readonly: Option<&'static str>,
    /// What an agent writes to `a.ts` while the next copy goes to local history.
    meanwhile: Option<&'static str>,
    /// How long a write takes to answer.
    slow: Duration,
    shared: Map<String, Value>,
    /// The folder the Files pane's files were opened from.
    root: &'static str,
    /// The Files pane's file in front, and the ones its strip marks unsaved.
    shown: &'static str,
    dirty: BTreeSet<String>,
    calls: Vec<Value>,
}

/// One place of the window: a view starts on its channel, stops, and the next one starts on the same.
struct Slot {
    world: Arc<Mutex<World>>,
    channel: HostChannel,
}

impl Slot {
    fn new(world: World) -> Self {
        let world = Arc::new(Mutex::new(world));
        let channel = HostChannel::new();
        let mut params = Map::new();
        params.insert("window".into(), json!(true));
        params.insert("desktop".into(), json!(true));
        channel.set_params(params);
        let w = Arc::clone(&world);
        let views = channel.clone();
        channel.handle("orrery.app", move |call| {
            let d = call.data().clone();
            let mut w = w.lock().unwrap();
            w.calls.push(json!({ "app": d }));
            let answer = match d["op"].as_str().unwrap_or_default() {
                "state" => json!({ "focused": null, "tabs": [], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": w.shared, "desk": { "folders": [], "tabs": [], "panes": [], "sessions": [] } }),
                "props" => w.props(),
                "setShared" => {
                    let key = d["key"].as_str().unwrap_or_default().to_owned();
                    w.shared.insert(key.clone(), d["value"].clone());
                    // Told to every view of the extension, the one that set it too.
                    let told = json!({ "key": key, "value": d["value"] });
                    views.send("shared", told).unwrap();
                    Value::Null
                }
                "tabs" if d["ask"] == "updateItem" => {
                    let item = d["args"]["item"].as_str().unwrap_or_default().to_owned();
                    if d["args"]["dirty"] == true {
                        w.dirty.insert(item);
                    } else {
                        w.dirty.remove(&item);
                    }
                    Value::Null
                }
                _ => Value::Null,
            };
            drop(w);
            call.resolve(answer);
        });
        let w = Arc::clone(&world);
        channel.handle("orrery.view", move |call| {
            let r = call.data().clone();
            let (answer, slow) = {
                let mut w = w.lock().unwrap();
                (w.node(&r), w.slow)
            };
            let reply = move || match answer {
                Ok(v) => call.resolve(v),
                Err(e) => call.reply(Err(e.to_string())),
            };
            if r["t"] == "view.write" && !slow.is_zero() {
                std::thread::spawn(move || {
                    std::thread::sleep(slow);
                    reply();
                });
            } else {
                reply();
            }
        });
        Self { world, channel }
    }

    fn start(&self, dir: &Path, entry: &str) -> Headless {
        let bundle = orrery_app::bundles::view(dir, entry).expect("the view compiles");
        let mut config = EngineConfig::new(bundle);
        config.host = self.channel.clone();
        config.ui_sets = vec![nsh_base::registry()];
        config.viewport = Size::new(Points(700.0), Points(600.0));
        config.environment.os = nsh_core::platform::Os::Windows;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
        Headless::start(config).expect("the view starts")
    }

    fn shared(&self, key: &str) -> Value {
        let w = self.world.lock().unwrap();
        w.shared.get(key).cloned().unwrap_or(Value::Null)
    }
}

impl World {
    /// The Files pane's own props (`__pane`, decision 0184); none without a file in front.
    fn props(&self) -> Value {
        if self.shown.is_empty() {
            return Value::Null;
        }
        let items: Vec<Value> = [A, B]
            .iter()
            .map(|p| json!({ "id": p, "title": p, "dirty": self.dirty.contains(*p), "props": { "path": p, "root": self.root, "at": 1 } }))
            .collect();
        json!({ "__pane": { "id": "ed", "tab": "t1", "kind": "files:editor", "title": "Files", "items": items, "item": self.shown, "shown": true } })
    }

    /// The node's side: the files, no git repository, a watch that says nothing by itself.
    fn node(&mut self, r: &Value) -> Result<Value, Value> {
        self.calls.push(r.clone());
        let path = r["path"].as_str().unwrap_or_default().to_owned();
        match r["t"].as_str().unwrap_or_default() {
            "view.read" => match self.files.get(&path) {
                Some(text) => Ok(json!({ "text": text })),
                None => Err(
                    json!({ "error": format!("could not read `{path}`: no such file"), "code": "missing" }),
                ),
            },
            "view.write" if self.readonly.is_some_and(|p| path.starts_with(p)) => {
                Err(json!({ "error": format!("could not write `{path}`: the disk is full") }))
            }
            "view.write" => {
                let text = r["text"].as_str().unwrap_or_default().to_owned();
                if path.contains(".orrery")
                    && let Some(theirs) = self.meanwhile.take()
                {
                    self.files.insert(A.to_owned(), theirs.to_owned());
                }
                self.files.insert(path, text);
                Ok(json!({}))
            }
            "view.list" => {
                let names = self.files.keys().filter_map(|p| {
                    let name = p.strip_prefix(path.as_str())?.strip_prefix('\\')?;
                    Some(json!({ "name": name, "dir": false }))
                });
                Ok(json!({ "entries": names.collect::<Vec<_>>() }))
            }
            "view.watch" => Ok(json!({ "watch": path })),
            "view.exec" => Ok(
                json!({ "code": 128, "stdout": "", "stderr": "fatal: not a git repository", "truncated": false }),
            ),
            _ => Ok(Value::Null),
        }
    }
}

/// The order a reload stands on: the view that goes says its last word before the next one starts, and the next one's
/// first answer from the host holds it.
#[test]
fn a_view_that_stops_hands_over_before_the_next_starts() {
    let dir = std::env::temp_dir().join(format!("orrery-files-unsaved-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("panel.tsx"),
        r#"
import { setShared, shared } from "@getorrery/app";
import { cleanup, Text } from "@getorrery/app/ui";
import { Application } from "nsh/desktop";
export default function Panel() {
  cleanup(() => setShared("cleaned", true));
  Application.on("quit", () => setShared("left", "typed"));
  return <Text>{`left: ${shared("left") ?? "nothing"}`}</Text>;
}
"#,
    )
    .unwrap();
    let slot = Slot::new(World::default());
    let mut app = slot.start(&dir, "panel.tsx");
    app.wait_for("text:left: nothing").unwrap();
    drop(app);
    assert_eq!(slot.shared("left"), "typed", "said before the view is gone");
    // Why it is not done in a `cleanup`: a view that stops is freed, its cleanups are not called.
    assert_eq!(slot.shared("cleaned"), Value::Null);
    let mut next = slot.start(&dir, "panel.tsx");
    next.wait_for("text:left: typed").unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The session's folder, and two files in it.
const ROOT: &str = r"C:\p\shop";
const A: &str = r"C:\p\shop\a.ts";
const B: &str = r"C:\p\shop\b.ts";

/// The Files pane with `a.ts` and `b.ts` open, `a.ts` in front, each holding its own name.
fn files() -> Slot {
    Slot::new(World {
        files: [(A, "// a\n"), (B, "// b\n")]
            .map(|(p, t)| (p.to_owned(), t.to_owned()))
            .into(),
        root: ROOT,
        shown: A,
        ..World::default()
    })
}

impl Slot {
    /// The Files view, `name`'s text up.
    fn open(&self, name: &str) -> Headless {
        let dir = crate::common::here().join("../../extensions/views/files");
        let mut app = self.start(&dir, "views/file.tsx");
        app.wait_for(&format!("label:Text of {name}")).unwrap();
        app
    }

    /// The other file in front, as a press on its tab does.
    fn show(&self, app: &mut Headless, path: &'static str) {
        let props = {
            let mut w = self.world.lock().unwrap();
            w.shown = path;
            w.props()
        };
        app.send_host_event("tab.props", props).unwrap();
        let name = path.rsplit('\\').next().unwrap();
        app.wait_for(&format!("label:Text of {name}")).unwrap();
        settle(app);
    }

    fn file(&self, path: &str) -> Option<String> {
        self.world.lock().unwrap().files.get(path).cloned()
    }

    /// Another program writes the file; no watch says so.
    fn change(&self, path: &str, text: &str) {
        let mut w = self.world.lock().unwrap();
        w.files.insert(path.to_owned(), text.to_owned());
    }

    /// The texts of the local history, the oldest first.
    fn copies(&self) -> Vec<String> {
        let w = self.world.lock().unwrap();
        w.files
            .iter()
            .filter(|(p, _)| p.contains(r"\.orrery\history\"))
            .map(|(_, t)| t.clone())
            .collect()
    }

    fn notices(&self) -> Vec<String> {
        let w = self.world.lock().unwrap();
        w.calls
            .iter()
            .filter(|c| c["app"]["op"] == "notify")
            .map(|c| c["app"]["text"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    fn dirty(&self) -> Vec<String> {
        self.world.lock().unwrap().dirty.iter().cloned().collect()
    }
}

/// What was asked is done, and nothing waits but a timer.
fn settle(app: &mut Headless) {
    app.wait(Duration::from_millis(400)).unwrap();
}

fn typed(app: &mut Headless, name: &str, text: &str) {
    app.type_text(&format!("label:Text of {name}"), text)
        .unwrap();
    settle(app);
}

fn texts(app: &Headless) -> String {
    app.screen().texts().join(" | ")
}

/// The notice over a file that changed under unsaved edits.
const ASKS: &str = "text:/changed on disk while/";

#[test]
fn a_reload_keeps_the_text_of_the_shown_and_the_hidden_file() {
    let slot = files();
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "hidden words");
    slot.show(&mut app, B);
    typed(&mut app, "b.ts", "shown words");
    drop(app);

    let mut app = slot.open("b.ts");
    settle(&mut app);
    assert!(texts(&app).contains("shown words"), "{}", texts(&app));
    assert_eq!(slot.dirty(), [A, B], "both still say unsaved");
    slot.show(&mut app, A);
    assert!(texts(&app).contains("hidden words"), "{}", texts(&app));
    assert!(!app.screen().matches(ASKS).unwrap());
    // Past the second it waits before it calls a text lost.
    app.wait(Duration::from_millis(1200)).unwrap();
    assert!(slot.notices().is_empty(), "{:?}", slot.notices());
    assert_eq!(slot.shared("drafts@ed"), Value::Null, "taken");
    assert_eq!(slot.file(A).unwrap(), "// a\n", "a reload saves nothing");
}

#[test]
fn a_second_reload_at_once_keeps_the_text_too() {
    let slot = files();
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "first words");
    drop(app);
    let dir = crate::common::here().join("../../extensions/views/files");
    drop(slot.start(&dir, "views/file.tsx"));
    let mut app = slot.open("a.ts");
    settle(&mut app);
    assert!(texts(&app).contains("first words"), "{}", texts(&app));
}

#[test]
fn a_disk_changed_during_the_reload_asks() {
    let slot = files();
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "my words");
    drop(app);
    slot.change(A, "theirs\n");
    let mut app = slot.open("a.ts");
    app.wait_for(ASKS).unwrap();
    assert!(texts(&app).contains("my words"), "{}", texts(&app));
    assert_eq!(slot.file(A).unwrap(), "theirs\n");
}

/// The view before hung or crashed: the app still says unsaved, and no text came.
#[test]
fn a_lost_draft_is_named_and_the_dot_goes() {
    let slot = files();
    slot.world.lock().unwrap().dirty.insert(B.to_owned());
    let mut app = slot.open("a.ts");
    app.wait(Duration::from_millis(1500)).unwrap();
    assert_eq!(slot.notices(), ["Unsaved edits dropped: b.ts"]);
    assert!(slot.dirty().is_empty(), "{:?}", slot.dirty());
}

#[test]
fn save_all_leaves_a_hidden_file_changed_on_disk_and_names_it() {
    let slot = files();
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "hidden words");
    slot.show(&mut app, B);
    typed(&mut app, "b.ts", "shown words");
    slot.change(A, "theirs\n");
    app.press_key("ctrl+shift+s").unwrap();
    settle(&mut app);
    assert!(slot.file(B).unwrap().contains("shown words"));
    assert_eq!(slot.file(A).unwrap(), "theirs\n");
    assert_eq!(
        slot.notices(),
        ["Saved 1 of 2 files. a.ts changed on disk: show its tab to pick a version."]
    );
    assert_eq!(slot.dirty(), [A]);
    slot.show(&mut app, A);
    app.wait_for(ASKS).unwrap();
}

/// `a.ts` typed into, changed on disk, and ctrl+s pressed: it asks, nothing is written.
fn asked(slot: &Slot) -> Headless {
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "my words");
    slot.change(A, "theirs\n");
    app.press_key("ctrl+s").unwrap();
    app.wait_for(ASKS).unwrap();
    assert_eq!(slot.file(A).unwrap(), "theirs\n");
    app
}

#[test]
fn keep_mine_puts_the_disks_version_in_the_history_first() {
    let slot = files();
    let mut app = asked(&slot);
    app.press("text:Keep mine").unwrap();
    settle(&mut app);
    assert!(slot.file(A).unwrap().contains("my words"));
    assert!(!app.screen().matches(ASKS).unwrap());
    let w = slot.world.lock().unwrap();
    let writes: Vec<&Value> = w.calls.iter().filter(|c| c["t"] == "view.write").collect();
    assert_eq!(writes[0]["text"], "theirs\n", "kept before: {writes:?}");
    assert_eq!(writes[1]["path"], A, "{writes:?}");
}

#[test]
fn keep_mine_asks_again_when_the_disk_changed_during_the_copy() {
    let slot = files();
    let mut app = asked(&slot);
    slot.world.lock().unwrap().meanwhile = Some("theirs again\n");
    app.press("text:Keep mine").unwrap();
    settle(&mut app);
    app.wait_for(ASKS).unwrap();
    assert_eq!(slot.file(A).unwrap(), "theirs again\n");
    assert!(texts(&app).contains("my words"), "{}", texts(&app));
}

#[test]
fn keep_mine_writes_nothing_when_the_copy_fails() {
    let slot = files();
    slot.world.lock().unwrap().readonly = Some(r"C:\p\shop\.orrery");
    let mut app = asked(&slot);
    app.press("text:Keep mine").unwrap();
    app.wait_for("text:/could not be kept in local history first/")
        .unwrap();
    assert_eq!(slot.file(A).unwrap(), "theirs\n");
    assert!(texts(&app).contains("my words"), "{}", texts(&app));
}

#[test]
fn restore_keeps_the_disks_version() {
    let slot = files();
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "saved words ");
    app.press_key("ctrl+s").unwrap();
    settle(&mut app);
    let saved = slot.file(A).unwrap();
    assert!(saved.contains("saved words"), "{saved}");
    typed(&mut app, "a.ts", "unsaved words ");
    slot.change(A, "theirs\n");
    app.press_key("alt+l").unwrap();
    settle(&mut app);
    app.press_key("alt+j").unwrap();
    app.press("text:Restore this version").unwrap();
    app.wait_for("text:Restore a.ts?").unwrap();
    settle(&mut app);
    app.press_key("enter").unwrap();
    settle(&mut app);
    assert_eq!(slot.file(A).unwrap(), saved);
    let copies = slot.copies();
    assert!(copies.iter().any(|c| c == "theirs\n"), "{copies:?}");
    assert!(
        copies.iter().any(|c| c.contains("unsaved words")),
        "{copies:?}"
    );
    assert!(slot.dirty().is_empty(), "{:?}", slot.dirty());
}

#[test]
fn a_tab_left_during_its_save_does_not_ask_later() {
    let slot = files();
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "my words");
    slot.world.lock().unwrap().slow = Duration::from_millis(600);
    app.press_key("ctrl+s").unwrap();
    slot.show(&mut app, B);
    app.wait(Duration::from_millis(600)).unwrap();
    assert!(slot.dirty().is_empty(), "{:?}", slot.dirty());
    slot.show(&mut app, A);
    assert!(texts(&app).contains("my words"), "{}", texts(&app));
    assert!(!app.screen().matches(ASKS).unwrap());
}

/// Read during the save, the old text would come back, and the next save would write it over the new one.
#[test]
fn ctrl_r_during_a_save_reads_what_was_saved() {
    let slot = files();
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "my words ");
    slot.world.lock().unwrap().slow = Duration::from_millis(600);
    app.press_key("ctrl+s").unwrap();
    app.press_key("ctrl+r").unwrap();
    app.wait(Duration::from_millis(1000)).unwrap();
    assert!(slot.file(A).unwrap().contains("my words"));
    assert!(texts(&app).contains("my words"), "{}", texts(&app));
    assert!(slot.dirty().is_empty(), "{:?}", slot.dirty());
}

#[test]
fn keep_mine_outside_the_sessions_folder_says_the_disks_version_goes() {
    let slot = files();
    slot.world.lock().unwrap().root = r"C:\elsewhere";
    let mut app = asked(&slot);
    app.wait_for("text:/outside the session's folder/").unwrap();
    app.press("text:Keep mine").unwrap();
    settle(&mut app);
    assert!(slot.file(A).unwrap().contains("my words"));
    assert!(slot.copies().is_empty(), "{:?}", slot.copies());
}

/// The text a view hands over comes when its next one is up and typed into: what is typed stays, the older text goes to
/// the history; a file nothing was typed into takes it.
#[test]
fn drafts_that_come_late_replace_nothing() {
    let slot = files();
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "new words ");
    let draft = |base: &str, text: &str| json!({ "root": ROOT, "base": base, "text": text, "stale": false });
    let drafts = json!({ A: draft("// a\n", "old words\n"), B: draft("// b\n", "late words\n") });
    app.send_host_event("shared", json!({ "key": "drafts@ed", "value": drafts }))
        .unwrap();
    settle(&mut app);
    assert!(texts(&app).contains("new words"), "{}", texts(&app));
    assert_eq!(slot.copies(), ["old words\n"]);
    assert_eq!(
        slot.notices(),
        ["a.ts: what was typed before the reload is in its Local history"]
    );
    assert_eq!(slot.dirty(), [A, B]);
    slot.show(&mut app, B);
    assert!(texts(&app).contains("late words"), "{}", texts(&app));
}

/// `a.ts` holds "theirs", nothing typed, and its first saved copy ("saved words") is asked back.
fn restoring(slot: &Slot) -> Headless {
    let mut app = slot.open("a.ts");
    typed(&mut app, "a.ts", "saved words ");
    app.press_key("ctrl+s").unwrap();
    settle(&mut app);
    slot.change(A, "theirs\n");
    app.press_key("ctrl+r").unwrap();
    settle(&mut app);
    app.press_key("alt+l").unwrap();
    settle(&mut app);
    app.press_key("alt+j").unwrap();
    app.press("text:Restore this version").unwrap();
    app.wait_for("text:Restore a.ts?").unwrap();
    app
}

#[test]
fn words_typed_during_a_restore_stay_and_ask() {
    let slot = files();
    let mut app = restoring(&slot);
    slot.world.lock().unwrap().slow = Duration::from_millis(600);
    app.press("text:/^Restore$/").unwrap();
    typed(&mut app, "a.ts", "late words ");
    app.wait_for(ASKS).unwrap();
    assert!(texts(&app).contains("late words"), "{}", texts(&app));
    assert!(slot.file(A).unwrap().contains("saved words"));
    assert!(slot.copies().iter().any(|c| c == "theirs\n"));
    assert_eq!(slot.dirty(), [A]);
}

#[test]
fn a_restore_writes_nothing_when_the_file_cannot_be_copied() {
    let slot = files();
    let mut app = restoring(&slot);
    slot.world.lock().unwrap().readonly = Some(r"C:\p\shop\.orrery");
    app.press("text:/^Restore$/").unwrap();
    app.wait_for("text:/could not be kept in local history first/")
        .unwrap();
    assert_eq!(slot.file(A).unwrap(), "theirs\n");
}

/// The language servers' Editor, `a.ts` typed in its path field and open.
fn language_editor(slot: &Slot) -> Headless {
    let dir = crate::common::here().join("../../extensions/crates/orrery-ext-lsp");
    let mut app = slot.start(&dir, "views/panel.tsx");
    app.wait_for("label:The file to open").unwrap();
    app.type_text("label:The file to open", A).unwrap();
    app.submit("label:The file to open").unwrap();
    app.wait_for("label:Text of a.ts").unwrap();
    app
}

#[test]
fn both_editors_keep_windows_line_ends() {
    for open in [|s: &Slot| s.open("a.ts"), language_editor] {
        let slot = files();
        slot.change(A, "one\r\ntwo\r\n");
        let mut app = open(&slot);
        typed(&mut app, "a.ts", "my words ");
        app.press_key("ctrl+s").unwrap();
        settle(&mut app);
        let saved = slot.file(A).unwrap();
        assert!(saved.contains("my words"), "{saved:?}");
        assert_eq!(saved.matches("\r\n").count(), 2, "{saved:?}");
        assert_eq!(saved.matches('\n').count(), 2, "{saved:?}");
        assert!(texts(&app).contains("my words"), "{}", texts(&app));
        assert_eq!(slot.shared("unsaved").as_array().map_or(0, Vec::len), 0);
        assert!(slot.dirty().is_empty(), "{:?}", slot.dirty());
    }
}

/// The language servers' Editor is no pane: it says its unsaved file by name (`unsaved`) and hands its text over the
/// same way.
#[test]
fn the_language_editor_keeps_its_text_and_says_it_is_unsaved() {
    let slot = files();
    let mut app = language_editor(&slot);
    assert_eq!(slot.shared("unsaved"), json!([]));
    typed(&mut app, "a.ts", "my words");
    assert_eq!(slot.shared("unsaved"), json!(["a.ts"]));
    drop(app);

    let dir = crate::common::here().join("../../extensions/crates/orrery-ext-lsp");
    let mut app = slot.start(&dir, "views/panel.tsx");
    app.wait_for("label:Text of a.ts").unwrap();
    settle(&mut app);
    assert!(texts(&app).contains("my words"), "{}", texts(&app));
    assert_eq!(slot.shared("unsaved"), json!(["a.ts"]));
    assert_eq!(slot.shared("draft"), Value::Null, "taken");
    app.press_key("ctrl+s").unwrap();
    settle(&mut app);
    assert!(slot.file(A).unwrap().contains("my words"));
    assert_eq!(slot.shared("unsaved"), json!([]));
}
