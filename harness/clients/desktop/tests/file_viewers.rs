//! A file opens in the viewer for its ending, and Text is one press away (decision 0212). The desktop's shell runs over
//! the fake node; this stands in for the host's pass: it takes the shell's `panes`, and lists each copy with the state
//! a test gave its kind. `tests/fixtures/ext-viewers`: `files` (a stand-in for Files' pane), `grid` (`.csv`, `.tsv`),
//! `looper` (`.log`, runs for ever) and `crasher` (`.dat`, throws at run time); the kinds come from their manifests, read
//! as the app reads them.
//!
//! Not seen here: a copy's pixels in its block, and the real window with a viewer that loops (each copy runs on a
//! thread of its own there too).

mod common;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use common::*;
use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use orrery_app::host::Core;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ext-viewers");
const FILES: &str = "files:editor";
const GRID: &str = "grid:grid";
const CSV: &str = "C:/p/pay/prices.csv";

/// The kinds of the fixtures, as `extensions.rs` makes them from the manifests.
fn kinds() -> Value {
    orrery_app::extensions::pane_kinds(&orrery_app::extensions::shipped_in(Path::new(FIXTURES)))
}
/// `kinds()` with each one of `ext` changed by `f`; `None` takes it out.
fn kinds_with(ext: &str, f: impl Fn(Value) -> Option<Value>) -> Value {
    let mut all = kinds();
    let list = all["kinds"].as_array().unwrap().clone();
    all["kinds"] = list
        .into_iter()
        .filter_map(|k| if k["ext"] == ext { f(k) } else { Some(k) })
        .collect();
    all
}

struct Rig {
    node: Node,
    app: Headless,
    /// Every `panes` the shell posted: the copies it wants.
    panes: Arc<Mutex<Vec<Vec<String>>>>,
    /// The `props` each copy was last given, by its key.
    props: Arc<Mutex<HashMap<String, Value>>>,
    asks: u32,
}

/// The session `api` beside a Files pane with `files` (the first shown), or alone when there are none. `open`:
/// `[layout.open]`. `states`: the `state` and `detail` a kind's copy is listed with, `ready` for the rest.
fn rig(files: &[&str], open: Value, kinds: Value, states: &[(&'static str, Value)]) -> Rig {
    let node = Node::new();
    node.answer(
        "sessions",
        json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": [{ "name": "api", "dir": "C:/p/pay", "folder": "home" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }),
    );
    node.terminals(json!([{ "terminal": "t-01", "name": "api", "command": "pwsh", "cwd": "C:/p/pay", "state": "running" }]));
    let tab = if files.is_empty() {
        json!({ "panes": ["api"], "shown": true })
    } else {
        json!({ "split": "row", "panes": ["api", FILES], "items": { FILES: files }, "item": { FILES: files[0] }, "shown": true })
    };
    node.answer("tabs", json!({ "tabs": [tab], "dropped": [] }));
    let mut about = about();
    about["layout"]["open"] = open;
    node.answer("about", about);
    node.channel
        .handle("orrery.paneKinds", move |call| call.resolve(kinds.clone()));

    let panes: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let states: HashMap<&str, Value> = states.iter().cloned().collect();
    let (seen, to) = (Arc::clone(&panes), node.channel.clone());
    node.channel.handle("orrery.panes", move |call| {
        let list = call.data()["panes"].as_array().cloned().unwrap_or_default();
        let views: Vec<Value> = list
            .iter()
            .map(|p| {
                let kind = format!(
                    "{}:{}",
                    p["ext"].as_str().unwrap(),
                    p["pane"].as_str().unwrap()
                );
                let title = p["pane"].as_str().unwrap();
                let mut v = view(p["key"].as_str().unwrap(), title, "pane");
                v["ext"] = p["ext"].clone();
                if let Some(s) = states.get(kind.as_str()) {
                    v["state"] = s["state"].clone();
                    v["detail"] = s["detail"].clone();
                }
                v
            })
            .collect();
        seen.lock().unwrap().push(
            list.iter()
                .map(|p| p["key"].as_str().unwrap().to_owned())
                .collect(),
        );
        let _ = to.send("views", json!(views));
    });
    let props: Arc<Mutex<HashMap<String, Value>>> = Arc::default();
    let given = Arc::clone(&props);
    node.on("viewProps", move |d| {
        given
            .lock()
            .unwrap()
            .insert(d["key"].as_str().unwrap().to_owned(), d["props"].clone());
        Ok(Value::Null)
    });

    let mut app = start_desktop(&node);
    app.wait_for("label:Pane api").unwrap();
    Rig {
        node,
        app,
        panes,
        props,
        asks: 0,
    }
}
/// `prices.csv` restored in a Files pane, the person's choice for `.csv` being Grid.
fn chosen() -> Rig {
    let mut r = rig(&[CSV], json!({ "csv": GRID }), kinds(), &[]);
    r.drawn(GRID);
    r
}

impl Rig {
    fn until<T>(&mut self, what: &str, mut f: impl FnMut(&Self) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(v) = f(self) {
                return v;
            }
            assert!(
                Instant::now() < end,
                "{what} never came; copies {:?}, blocks {:?}",
                self.panes.lock().unwrap().last(),
                self.node.calls("blocks").last()
            );
            self.app.wait(Duration::from_millis(50)).unwrap();
        }
    }
    /// The id of the Files pane.
    fn pane(&mut self) -> String {
        self.until("a Files pane", |r| {
            let panes = r.panes.lock().unwrap();
            let key = panes.last()?.iter().find(|k| k.starts_with(FILES))?;
            key.split_once('@').map(|(_, id)| id.to_owned())
        })
    }
    /// Waits until `kind`'s copy, and no other, has the Files pane's place.
    fn drawn(&mut self, kind: &str) {
        let pane = self.pane();
        let want = format!("{kind}@{pane}");
        self.until(&format!("{want} in the pane"), |r| {
            let blocks = r.node.calls("blocks").pop()?;
            let mine: Vec<&str> = blocks["blocks"]
                .as_array()?
                .iter()
                .filter_map(|b| b["key"].as_str())
                .filter(|k| k.ends_with(&format!("@{pane}")))
                .collect();
            (mine == [want.as_str()]).then_some(())
        });
    }
    /// Files' tree, Search or an action: `desk.<what>` as the host hands it to the shell.
    fn ask(&mut self, what: &str, args: Value) {
        self.asks += 1;
        let id = self.asks.to_string();
        self.app
            .send_host_event(
                "view.ask",
                json!({ "id": id, "key": "files:tree", "ext": "files", "ask": "tabs", "what": what, "args": args }),
            )
            .unwrap();
        let node = self.node.clone();
        let a = node.wait_call(&mut self.app, "answer", |a| a["id"] == id.as_str());
        assert_eq!(a["ok"], true, "{what} was not done: {a}");
    }
    fn open(&mut self, path: &str, props: Value) {
        self.ask(
            "openItem",
            json!({ "kind": FILES, "item": { "id": path, "title": path.rsplit('/').next(), "props": props } }),
        );
    }
    fn dirty(&mut self, path: &str, dirty: bool) {
        let pane = self.pane();
        self.ask(
            "updateItem",
            json!({ "pane": pane, "item": path, "patch": { "dirty": dirty } }),
        );
    }
    /// What the shell wrote under `[layout.open]`, in order.
    fn written(&self) -> Vec<(String, String)> {
        self.node
            .calls("setting")
            .iter()
            .filter(|s| s["key"][1] == "open")
            .map(|s| {
                let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
                (text(&s["key"][2]), text(&s["value"]))
            })
            .collect()
    }
    /// How many times the shell asked for a copy of `kind` it had not just before.
    fn starts(&self, kind: &str) -> usize {
        let panes = self.panes.lock().unwrap();
        let has: Vec<bool> = panes
            .iter()
            .map(|l| l.iter().any(|k| k.starts_with(kind)))
            .collect();
        (0..has.len())
            .filter(|&i| has[i] && (i == 0 || !has[i - 1]))
            .count()
    }
}

fn csv(value: &str) -> (String, String) {
    ("csv".to_owned(), value.to_owned())
}

#[test]
fn a_file_opens_in_its_viewer_from_the_tree_search_and_an_action() {
    let mut r = rig(&[], json!({}), kinds(), &[]);
    // As the tree, Search (a line) and `files.open` give a file.
    r.open(CSV, json!({ "path": CSV, "root": "C:/p/pay", "at": 1 }));
    r.drawn(GRID);
    r.open(
        "C:/p/pay/b.csv",
        json!({ "path": "C:/p/pay/b.csv", "root": "C:/p/pay", "line": 40, "at": 2 }),
    );
    r.drawn(GRID);
    r.open("C:/p/pay/c.tsv", json!({ "path": "C:/p/pay/c.tsv" }));
    r.drawn(GRID);
    let pane = r.pane();
    let (files, grid) = (format!("{FILES}@{pane}"), format!("{GRID}@{pane}"));
    assert_eq!(
        r.panes.lock().unwrap().last().unwrap(),
        &[files.clone(), grid.clone()],
        "one copy for three files"
    );
    assert!(r.written().is_empty(), "opening a file wrote the choice");

    r.app.press("label:b.csv").unwrap();
    r.until("the viewer's file", |r| {
        let props = r.props.lock().unwrap();
        (props.get(&grid)?["file"]["path"] == "C:/p/pay/b.csv").then_some(())
    });
    let props = r.props.lock().unwrap();
    assert_eq!(
        props[&grid]["file"],
        json!({ "path": "C:/p/pay/b.csv", "root": "C:/p/pay", "line": 40, "at": 2 })
    );
    let me = &props[&grid]["__pane"];
    assert_eq!(me["shown"], true, "{me}");
    assert!(
        me["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i.get("props").is_none()),
        "a viewer reads what the other files were opened with: {me}"
    );
    let own = &props[&files]["__pane"];
    assert_eq!(
        (own["shown"].as_bool(), own["drawnBy"].as_str()),
        (Some(false), Some(GRID)),
        "{own}"
    );
}

#[test]
fn a_file_asked_for_as_its_changes_is_files_own_until_a_viewer_is_pressed() {
    let mut r = rig(&[], json!({ "csv": GRID }), kinds(), &[]);
    r.open(CSV, json!({ "path": CSV, "form": "changes" }));
    r.drawn(FILES);
    r.app.press("label:Grid").unwrap();
    r.drawn(GRID);
}

#[test]
fn a_file_no_viewer_opens_has_no_switch_and_one_copy() {
    let mut r = rig(&["C:/p/pay/main.rs"], json!({}), kinds(), &[]);
    r.drawn(FILES);
    assert!(r.app.screen().id("label:Show main.rs as").is_err());
    assert_eq!(r.panes.lock().unwrap().last().unwrap().len(), 1);
}

#[test]
fn text_is_one_press_away_and_is_remembered() {
    let mut r = chosen();
    r.app.wait_for("label:Show prices.csv as").unwrap();
    r.app.press("label:Text").unwrap();
    r.drawn(FILES);
    r.app
        .wait_for("text:✓ .csv files open as Text from now on")
        .unwrap();
    assert_eq!(r.written(), [csv("text")], "one write for a press");
    // Every file of the ending, this one and the next.
    r.open("C:/p/pay/b.csv", json!({}));
    r.drawn(FILES);
    r.app.press("label:Grid").unwrap();
    r.drawn(GRID);
    r.app
        .wait_for("text:✓ .csv files open as Grid from now on")
        .unwrap();
    assert_eq!(r.written(), [csv("text"), csv(GRID)]);
}

#[test]
fn text_shows_although_the_choice_cannot_be_saved() {
    let mut r = chosen();
    r.node.on("setting", |_| {
        Err(refused("config-ade.toml is read-only", "make it writable"))
    });
    r.app.press("label:Text").unwrap();
    r.drawn(FILES);
    r.app
        .wait_for("text:/^✗ Shown as Text, not saved: config-ade\\.toml is read-only/")
        .unwrap();
    // The file read again, with the choice it still has: the press holds.
    r.app
        .send_host_event("config.changed", json!({ "unknown": [] }))
        .unwrap();
    r.app.wait(GONE / 3).unwrap();
    r.drawn(FILES);
}

#[test]
fn a_choice_changed_in_the_file_shows_at_once() {
    let mut r = chosen();
    let mut about = about();
    about["layout"]["open"] = json!({ "csv": "text" });
    r.node.answer("about", about);
    r.app
        .send_host_event("config.changed", json!({ "unknown": [] }))
        .unwrap();
    r.drawn(FILES);
    assert!(r.written().is_empty());
}

#[test]
fn a_viewer_that_stops_gives_text_and_says_so_once() {
    let stopped = json!({ "state": "stopped", "detail": "it did not compile" });
    let named = kinds_with("grid", |mut k| {
        k["extTitle"] = json!("CSV Grid");
        Some(k)
    });
    let mut r = rig(&[CSV], json!({ "csv": GRID }), named, &[(GRID, stopped)]);
    let line = "text:✗ “CSV Grid” stopped: “it did not compile”. prices.csv is shown as Text; press Grid to try again.";
    r.app.wait_for(line).unwrap();
    r.drawn(FILES);
    r.app.wait(GONE / 2).unwrap();
    assert_eq!(r.starts(GRID), 1, "it was started again by itself");
    assert!(r.written().is_empty(), "the choice was changed");
    // Tried again, once a press.
    r.app.press("label:Grid").unwrap();
    r.until("a second start", |r| (r.starts(GRID) == 2).then_some(()));
    r.drawn(FILES);
    r.app.wait(GONE / 2).unwrap();
    assert_eq!(r.starts(GRID), 2);
}

#[test]
fn an_unsaved_file_stays_text() {
    let mut r = chosen();
    r.dirty(CSV, true);
    r.drawn(FILES);
    r.app.press("label:Grid").unwrap();
    r.app
        .wait_for("text:✗ Save prices.csv first (ctrl+s): Grid shows the file on disk")
        .unwrap();
    r.drawn(FILES);
    // Saved (an autosave between two words): still Text, until a press.
    r.dirty(CSV, false);
    r.app.wait(GONE / 3).unwrap();
    r.drawn(FILES);
    r.app.press("label:Grid").unwrap();
    r.drawn(GRID);
}

#[test]
fn a_viewer_turned_off_gives_text() {
    let mut r = chosen();
    r.app
        .send_host_event("paneKinds", kinds_with("grid", |_| None))
        .unwrap();
    r.drawn(FILES);
    r.app.wait_for_gone("label:Grid", GONE).unwrap();
    // On again: the choice was kept.
    r.app.send_host_event("paneKinds", kinds()).unwrap();
    r.drawn(GRID);
}

#[test]
fn a_folders_viewer_waits_for_a_press_and_is_not_remembered() {
    // The folder's own extension has the id of the one the person chose.
    let folders = kinds_with("grid", |mut k| {
        k["workspace"] = json!(true);
        Some(k)
    });
    let mut r = rig(
        &[CSV, "C:/p/pay/b.csv"],
        json!({ "csv": GRID }),
        folders,
        &[],
    );
    r.drawn(FILES);
    assert_eq!(r.starts(GRID), 0, "it ran before a press");
    r.app.press("label:this folder's Grid").unwrap();
    r.drawn(GRID);
    r.app
        .wait_for("text:✓ Grid is this folder's own: shown for this file, not remembered")
        .unwrap();
    // This file alone; and Text only ends this showing.
    r.app.press("label:b.csv").unwrap();
    r.drawn(FILES);
    r.app.press("label:prices.csv").unwrap();
    r.drawn(GRID);
    r.app.press("label:Text").unwrap();
    r.drawn(FILES);
    assert!(r.written().is_empty(), "{:?}", r.written());
}

#[test]
fn a_folders_viewer_called_text_is_told_from_text() {
    let folders = kinds_with("grid", |mut k| {
        k["workspace"] = json!(true);
        k["title"] = json!("Text");
        Some(k)
    });
    let mut r = rig(&[CSV], json!({}), folders, &[]);
    r.app.press("label:this folder's Text").unwrap();
    r.drawn(GRID);
    // The one label that reads Text alone is the real one.
    r.app.press("label:Text").unwrap();
    r.drawn(FILES);
}

#[test]
fn a_files_name_stands_quoted_in_the_apps_lines() {
    let odd = "C:/p/pay/a. ✓ Saved.csv";
    let mut r = rig(&[odd], json!({}), kinds(), &[]);
    r.app
        .wait_for("text:“a. ✓ Saved.csv” opened with Grid.")
        .unwrap();
    r.dirty(odd, true);
    r.drawn(FILES);
    r.app.press("label:Grid").unwrap();
    r.app
        .wait_for("text:✗ Save “a. ✓ Saved.csv” first (ctrl+s): Grid shows the file on disk")
        .unwrap();
}

#[test]
fn a_restored_tab_opens_in_the_viewer() {
    let mut r = rig(&[CSV, "C:/p/pay/main.rs"], json!({}), kinds(), &[]);
    r.drawn(GRID);
    r.app.press("label:main.rs").unwrap();
    r.drawn(FILES);
}

#[test]
fn the_first_file_of_an_ending_nobody_chose_says_which_viewer_opened_it() {
    let mut r = rig(&[CSV, "C:/p/pay/b.csv"], json!({}), kinds(), &[]);
    r.app.wait_for("text:prices.csv opened with Grid.").unwrap();
    // The footer's button, after the strip's own.
    r.app.press("label:Text >> nth=1").unwrap();
    r.drawn(FILES);
    r.node
        .clone()
        .wait_call(&mut r.app, "setting", |s| s["value"] == "text");
    assert_eq!(r.written(), [csv("text")]);
}

#[test]
fn two_viewers_and_no_choice_give_text_and_a_list_of_both() {
    let mut two = kinds();
    let mut sheet = two["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["kind"] == GRID)
        .unwrap()
        .clone();
    sheet["kind"] = json!("sheets:sheet");
    sheet["ext"] = json!("sheets");
    sheet["pane"] = json!("sheet");
    sheet["title"] = json!("Sheet");
    two["kinds"].as_array_mut().unwrap().push(sheet);
    let mut r = rig(&[CSV], json!({}), two, &[]);
    r.drawn(FILES);
    r.app.press("label:Other ways to show prices.csv").unwrap();
    r.app.press("text:Sheet").unwrap();
    r.drawn("sheets:sheet");
    assert_eq!(r.written(), [csv("sheets:sheet")]);
}

#[test]
fn commands_shows_the_file_in_front_another_way() {
    let mut r = chosen();
    let run = |r: &mut Rig| {
        commands(&mut r.app);
        r.app.wait_for("text:Type a command").unwrap();
        r.app
            .type_text("text:Type a command", "another way")
            .unwrap();
        r.app
            .wait_for("text:Show the file in front another way")
            .unwrap();
        r.app.press_key("enter").unwrap();
    };
    run(&mut r);
    r.drawn(FILES);
    let mut r = rig(&["C:/p/pay/main.rs"], json!({}), kinds(), &[]);
    r.drawn(FILES);
    run(&mut r);
    r.app
        .wait_for("text:✗ Nothing else opens .rs files here.")
        .unwrap();
}

// ── Text, whatever the viewer does: the fixtures' real copies ───────────────────────────────────────────────────

/// A workspace of its own with the fixtures installed, removed when dropped; the host that runs their copies.
struct Host {
    root: PathBuf,
    core: Core,
    _rt: tokio::runtime::Runtime,
}
impl Host {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "orrery-ext-viewers-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        copy(Path::new(FIXTURES), &root.join(".orrery/extensions"));
        orrery_config::ade::trust_in_process(&root);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), root.clone());
        Self {
            root,
            core,
            _rt: rt,
        }
    }
    /// The copy `kind` has in the Files pane, running with the props the shell gave it.
    fn copy(&self, r: &mut Rig, kind: &str) -> Headless {
        let key = format!("{kind}@{}", r.pane());
        let props = r.until("the copy's props", |r| {
            r.props.lock().unwrap().get(&key).cloned()
        });
        self.core.registry.lock().props.insert(key.clone(), props);
        let (ext, pane) = kind.split_once(':').unwrap();
        let channel = HostChannel::new();
        self.core.serve_view(&channel, &key, ext, pane);
        let bundle = orrery_app::bundles::view(
            &self.root.join(".orrery/extensions").join(ext),
            &format!("views/{pane}.tsx"),
        )
        .expect("the viewer compiles");
        let mut config = EngineConfig::new(bundle);
        config.host = channel;
        config.ui_sets = vec![nsh_base::registry()];
        config.viewport = Size::new(Points(520.0), Points(320.0));
        Headless::start(config).expect("the viewer starts")
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            copy(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

#[test]
fn the_copies_read_the_file_and_who_draws_it() {
    let host = Host::new();
    let mut r = rig(&[], json!({}), kinds(), &[]);
    r.open(CSV, json!({ "path": CSV, "line": 12 }));
    r.drawn(GRID);
    let mut grid = host.copy(&mut r, GRID);
    grid.wait_for(&format!("text:Grid of {CSV} line 12"))
        .unwrap();
    grid.wait_for("text:shown").unwrap();
    let mut files = host.copy(&mut r, FILES);
    files
        .wait_for(&format!("text:hidden · drawn by {GRID}"))
        .unwrap();
}

#[test]
fn text_is_one_press_away_from_a_viewer_that_runs_for_ever() {
    const SPIN: &str = "looper:spin";
    let host = Host::new();
    let mut r = rig(&["C:/p/pay/build.log"], json!({}), kinds(), &[]);
    r.drawn(SPIN);
    let mut spin = host.copy(&mut r, SPIN);
    spin.wait_for("text:Spinning").unwrap();
    spin.wait(Duration::from_millis(600)).unwrap();
    r.app
        .press("label:Show build.log as >> label:Text")
        .unwrap();
    r.drawn(FILES);
    r.until("the copy let go", |r| {
        let panes = r.panes.lock().unwrap();
        (!panes.last()?.iter().any(|k| k.starts_with(SPIN))).then_some(())
    });
    // Ended as the window ends a copy nobody uses: the loop is cut, not waited for.
    let (over, ended) = mpsc::channel();
    std::thread::spawn(move || {
        drop(spin);
        let _ = over.send(());
    });
    // A guard against a hang, not a speed: a busy machine takes what it takes.
    ended
        .recv_timeout(Duration::from_secs(120))
        .expect("the copy that loops never ended");
}

#[test]
fn text_is_one_press_away_from_a_viewer_that_throws_while_it_runs() {
    const CRASH: &str = "crasher:crash";
    let host = Host::new();
    let mut r = rig(&["C:/p/pay/a.dat"], json!({}), kinds(), &[]);
    r.drawn(CRASH);
    let mut crash = host.copy(&mut r, CRASH);
    let end = Instant::now() + Duration::from_secs(5);
    while crash.wait(Duration::from_millis(50)).is_ok() {
        assert!(Instant::now() < end, "it never threw");
    }
    // The host lists it as ready all along: nothing falls back by itself, and Text answers.
    r.drawn(CRASH);
    r.app.press("label:Show a.dat as >> label:Text").unwrap();
    r.drawn(FILES);
}
