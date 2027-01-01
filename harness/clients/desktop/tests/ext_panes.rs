//! Extension panes end to end (decision 0184, plan 63 "The wire"). The fixture extension `notes`
//! (`tests/fixtures/ext-panes/notes`: `[pane.board]` with items, a panel that opens notes, a terminal `[action]`) runs
//! its real JSX views, bundled as the app bundles them, on the app's real host (`orrery_app::host::Core`: the `tabs`
//! op and its check, `command`, `props`), and the desktop's shell runs over the fake node. `other` (no pane of its own)
//! asks for `notes`' kind and is refused.
//!
//! What the window does that this does by hand (the gaps):
//! - the window's pass (`pass.rs`) makes a copy per `panes` entry: here a test starts the copy itself, on the key the
//!   shell gave it;
//! - `serve_shell` answers the shell's `answer`, `viewProps`, `viewCommand`, `focus` and `panes` (`views.rs`,
//!   `host.rs`): bridged here as they do it, since `serve_shell` would replace every answer of the fake node;
//! - the host's events to the shell go through a relay view on `core.shell` (`fixtures/ext-panes/relay`);
//! - a copy's pixels in its block: a view's headless screen is its own; the block's place is checked in `blocks`.

use crate::common;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use common::*;
use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use orrery_app::host::Core;
use serde_json::{Value, json};

fn fixtures() -> PathBuf {
    here().join("tests/fixtures/ext-panes")
}

const BOARD: &str = "notes:board";

// ── The rig: a workspace with the fixtures installed, the host, the relay, the shell ────────────────────────────

/// A workspace of its own under the temp folder, the fixtures installed where `extensions::scan` reads a
/// workspace's (`.orrery/extensions/<id>`); removed when dropped. Never the person's `~/.orrery`: it is only read.
struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "orrery-ext-panes-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        for id in ["notes", "other"] {
            copy(
                &fixtures().join(id),
                &root.join(".orrery/extensions").join(id),
            );
        }
        orrery_config::ade::trust_in_process(&root);
        Self(root)
    }
    fn extensions(&self) -> PathBuf {
        self.0.join(".orrery/extensions")
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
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

struct Rig {
    node: Node,
    app: Headless,
    core: Core,
    /// The host's events to the shell, as the relay handed them on (`{ relay, data }`).
    relayed: Arc<Mutex<Vec<Value>>>,
    /// Every `panes` the shell posted, as posted.
    panes: Arc<Mutex<Vec<Value>>>,
    _relay: Headless,
    ws: Workspace,
    _rt: tokio::runtime::Runtime,
}

/// The shell with the sessions `names` (in `C:/p/pay`, running) and `[[tabs]]` as `tabs`, over a host that has
/// `notes` and `other` installed; it waits for the first session's pane.
fn rig(names: &[&str], tabs: Value) -> Rig {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let ws = Workspace::new();
    let core = Core::new(rt.handle().clone(), ws.0.clone());

    let node = Node::new();
    let list: Vec<Value> = names
        .iter()
        .map(|n| json!({ "name": n, "dir": "C:/p/pay", "folder": "home" }))
        .collect();
    node.answer(
        "sessions",
        json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": list, "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }),
    );
    node.answer("tabs", json!({ "tabs": tabs, "dropped": [] }));
    let terms: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, n)| json!({ "terminal": format!("t-0{}", i + 1), "name": n, "command": "pwsh", "cwd": "C:/p/pay", "state": "running" }))
        .collect();
    node.terminals(json!(terms));
    // `paneKinds` as the host makes it from the installed manifests (`extensions.rs`).
    let kinds =
        orrery_app::extensions::pane_kinds(&orrery_app::extensions::shipped_in(&ws.extensions()));
    node.channel
        .handle("orrery.paneKinds", move |call| call.resolve(kinds.clone()));
    let panes: Arc<Mutex<Vec<Value>>> = Arc::default();
    {
        let (panes, core) = (Arc::clone(&panes), core.clone());
        // As `host.rs` reads it.
        node.channel.handle("orrery.panes", move |call| {
            panes.lock().unwrap().push(call.data().clone());
            core.shared.lock().screen_mut().panes = call.data()["panes"].clone();
        });
    }
    bridge(&node, &core);
    let relayed: Arc<Mutex<Vec<Value>>> = Arc::default();
    let relay = relay(&core, &node, &relayed);

    let mut app = start_desktop(&node);
    app.wait_for(&format!("label:Pane {}", names[0])).unwrap();
    app.wait(GONE / 3).unwrap();
    Rig {
        node,
        app,
        core,
        relayed,
        panes,
        _relay: relay,
        ws,
        _rt: rt,
    }
}

/// What `serve_shell` answers the shell, for the calls a view's pane needs (`views.rs`, `host.rs`).
fn bridge(node: &Node, core: &Core) {
    let c = core.clone();
    node.on("answer", move |d| {
        let waiting = d["id"]
            .as_str()
            .and_then(|id| c.registry.lock().asks.remove(id));
        if let Some((_, view)) = waiting {
            if d["ok"] == true {
                view(Ok(d.get("value").cloned().unwrap_or(Value::Null)));
            } else {
                let mut r = d.clone();
                if let Some(o) = r.as_object_mut() {
                    o.remove("id");
                }
                view(Err(r.to_string()));
            }
        }
        Ok(Value::Null)
    });
    let c = core.clone();
    node.on("viewProps", move |d| {
        if let Some(key) = d["key"].as_str() {
            let mut s = c.registry.lock();
            if let Some(ch) = s.channels.get(key) {
                let _ = ch.send("tab.props", d["props"].clone());
            }
            s.props.insert(key.to_owned(), d["props"].clone());
        }
        Ok(Value::Null)
    });
    let c = core.clone();
    node.on("viewCommand", move |d| {
        let s = c.registry.lock();
        if let Some(ch) = d["key"].as_str().and_then(|k| s.channels.get(k)) {
            let _ = ch.send("command", d.clone());
        }
        Ok(Value::Null)
    });
    let c = core.clone();
    node.on("focus", move |d| {
        let mut s = c.shared.lock();
        s.focus = d["tab"].clone();
        s.own = d["own"].clone();
        s.tabs = d["tabs"].clone();
        s.desk = d["desk"].clone();
        let state = json!({ "focused": null, "tabs": [], "desk": s.desk });
        for ch in c.registry.lock().channels.values() {
            let _ = ch.send("app.state", state.clone());
        }
        Ok(Value::Null)
    });
}

/// A view on `core.shell` that hands the host's events to the shell back (`relay.tsx`); the test sends them on.
fn relay(core: &Core, node: &Node, seen: &Arc<Mutex<Vec<Value>>>) -> Headless {
    let (to, seen) = (node.channel.clone(), Arc::clone(seen));
    core.shell.handle("orrery.app", move |call| {
        let d = call.data().clone();
        if let Some(name) = d["relay"].as_str() {
            seen.lock().unwrap().push(d.clone());
            let _ = to.send(name, d["data"].clone());
            return call.resolve(Value::Null);
        }
        // The kit's own reads (`state`, `props`) as it loads.
        call.resolve(json!({ "focused": null, "tabs": [] }));
    });
    let bundle = orrery_app::bundles::view(&fixtures().join("relay"), "relay.tsx")
        .expect("the relay compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = HostChannel::clone(&core.shell);
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(120.0), Points(40.0));
    Headless::start(config).expect("the relay starts")
}

/// A view of an installed fixture (`ext`'s `entry`) running as the host runs it, under `key`.
fn view(rig: &Rig, key: &str, ext: &str, surface: &str, entry: &str) -> Headless {
    let channel = HostChannel::new();
    rig.core.serve_view(&channel, key, ext, surface);
    rig.core
        .registry
        .lock()
        .channels
        .insert(key.to_owned(), channel.clone());
    let bundle = orrery_app::bundles::view(&rig.ws.extensions().join(ext), entry)
        .expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(520.0), Points(320.0));
    Headless::start(config).expect("the view starts")
}

/// `notes`' panel, once its commands reached the shell (the host's `view.ask` relayed).
fn panel(rig: &mut Rig) -> Headless {
    let mut p = view(rig, "notes:panel", "notes", "panel", "views/panel.tsx");
    p.wait_for("text:ready").unwrap();
    let relayed = Arc::clone(&rig.relayed);
    until(&mut rig.app, "the panel's commands at the shell", || {
        let n = relayed
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r["data"]["ask"]["op"] == "command")
            .count();
        (n >= 2).then_some(())
    });
    p
}

/// `notes`' pane copy of `pane`, as the window's pass would start it.
fn board(rig: &Rig, pane: &str) -> Headless {
    view(
        rig,
        &format!("{BOARD}@{pane}"),
        "notes",
        "board",
        "panes/board.tsx",
    )
}

fn until<T>(app: &mut Headless, what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < end, "{what} never came");
        app.wait(Duration::from_millis(50)).unwrap();
    }
}

/// Presses the panel's button for `id` and waits for the shell's answer to the `openItem` it makes: `{ id, ok, value }`.
fn open(rig: &mut Rig, panel: &mut Headless, id: &str) -> Value {
    let before = rig.node.calls("answer").len();
    panel.press(&format!("text:Open {id}")).unwrap();
    let node = rig.node.clone();
    let a = until(
        &mut rig.app,
        &format!("the answer to openItem {id}"),
        || node.calls("answer").get(before).cloned(),
    );
    assert_eq!(a["ok"], true, "openItem {id} was not done: {a}");
    let pane = a["value"]["pane"].as_str().unwrap_or_default().to_owned();
    panel
        .wait_for(&format!("text:opened {id} in {pane}"))
        .unwrap();
    a
}

fn pane_of(a: &Value) -> String {
    a["value"]["pane"]
        .as_str()
        .expect("the answer names the pane")
        .to_owned()
}

/// The last `desk` the shell posted (with `focus`) once `pred` holds for it.
fn desk_when(rig: &mut Rig, pred: impl Fn(&Value) -> bool) -> Value {
    let node = rig.node.clone();
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let last = node
            .calls("focus")
            .pop()
            .map(|f| f["desk"].clone())
            .unwrap_or(Value::Null);
        if pred(&last) {
            return last;
        }
        assert!(
            Instant::now() < end,
            "the desk never matched; the last: {last}"
        );
        rig.app.wait(Duration::from_millis(50)).unwrap();
    }
}
fn pane_in<'a>(desk: &'a Value, id: &str) -> Option<&'a Value> {
    desk["panes"].as_array()?.iter().find(|p| p["id"] == id)
}
fn item_ids(p: &Value) -> Vec<String> {
    p["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["id"].as_str().map(str::to_owned))
        .collect()
}

fn one_session() -> Rig {
    rig(&["api"], json!([{ "panes": ["api"], "shown": true }]))
}

// ── The specs ────────────────────────────────────────────────────────────────────────────────────────────────────

#[test]
fn open_item_with_no_pane_opens_it_right_of_the_session_and_each_new_item_adds_a_sub_tab() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    let pane = pane_of(&open(&mut r, &mut panel, "alpha.md"));
    r.app.wait_for("text:Notes").unwrap();
    r.app.wait_for("label:alpha.md").unwrap();
    // n + 1: the session's tab, the session then the pane, in a row.
    let d = desk_when(&mut r, |d| pane_in(d, &pane).is_some());
    let tabs = d["tabs"].as_array().unwrap();
    assert_eq!(tabs.len(), 1, "{d}");
    assert_eq!(tabs[0]["layout"], "row", "{d}");
    assert_eq!(tabs[0]["panes"].as_array().unwrap().len(), 2, "{d}");
    assert_eq!(
        tabs[0]["panes"][1],
        json!(pane),
        "not right of the session: {d}"
    );
    let p = pane_in(&d, &pane).unwrap();
    assert_eq!(
        (p["kind"].as_str(), item_ids(p), p["item"].as_str()),
        (Some(BOARD), vec!["alpha.md".to_owned()], Some("alpha.md"))
    );

    // A second item: a sub-tab in the same pane, shown.
    assert_eq!(pane_of(&open(&mut r, &mut panel, "beta.md")), pane);
    r.app.wait_for("label:beta.md").unwrap();
    let d = desk_when(&mut r, |d| {
        pane_in(d, &pane).is_some_and(|p| p["item"] == "beta.md")
    });
    assert_eq!(
        item_ids(pane_in(&d, &pane).unwrap()),
        ["alpha.md", "beta.md"]
    );
    assert_eq!(
        d["tabs"][0]["panes"].as_array().unwrap().len(),
        2,
        "a second pane opened: {d}"
    );

    // The same id again: shown, nothing added.
    assert_eq!(pane_of(&open(&mut r, &mut panel, "alpha.md")), pane);
    let d = desk_when(&mut r, |d| {
        pane_in(d, &pane).is_some_and(|p| p["item"] == "alpha.md")
    });
    assert_eq!(
        item_ids(pane_in(&d, &pane).unwrap()),
        ["alpha.md", "beta.md"]
    );
}

#[test]
fn the_shell_names_each_open_pane_to_the_host_as_the_host_reads_it() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    let pane = pane_of(&open(&mut r, &mut panel, "alpha.md"));
    let want =
        json!([{ "key": format!("{BOARD}@{pane}"), "ext": "notes", "pane": "board", "id": pane }]);
    let panes = Arc::clone(&r.panes);
    // `host.rs` reads `orrery.panes` as `{ panes: [...] }`; anything else makes no copy at all.
    let last = until(&mut r.app, "a `panes` post", || {
        panes.lock().unwrap().last().cloned()
    });
    until(&mut r.app, "the host to read the open pane", || {
        (panes.lock().unwrap().last().map(|p| p["panes"].clone()) == Some(want.clone()))
            .then_some(())
    });
    assert_eq!(
        r.core.shared.lock().screen.panes,
        want,
        "the host read no pane from {last}"
    );
    // Closed: the host is told it is gone.
    r.app.press("label:Close pane >> nth=1").unwrap();
    until(&mut r.app, "the host to drop the pane", || {
        (r.core.shared.lock().screen.panes == json!([])).then_some(())
    });
}

/// Decision 0219: the host learns which session each pane is on, before it is told of the pane.
#[test]
fn the_host_is_told_each_panes_session() {
    let mut r = rig(
        &["api", "web"],
        json!([{ "panes": ["api"], "shown": true }, { "panes": ["web"] }]),
    );
    let mut panel = panel(&mut r);
    let pane = pane_of(&open(&mut r, &mut panel, "alpha.md"));
    let key = format!("{BOARD}@{pane}");
    let node = r.node.clone();
    let on = |f: &Value| f["own"][&key]["name"].as_str().map(str::to_owned);
    until(&mut r.app, "its session", || {
        (on(&node.calls("focus").pop()?).as_deref() == Some("api")).then_some(())
    });
    // Another one in front: the pane stays on its own.
    r.app
        .send_host_event("session.show", json!({ "name": "web" }))
        .unwrap();
    until(&mut r.app, "web in front", || {
        let f = node.calls("focus").pop()?;
        (f["tab"]["name"] == "web").then_some(())
    });
    assert_eq!(
        on(&node.calls("focus").pop().unwrap()).as_deref(),
        Some("api")
    );
    assert_eq!(
        node.calls("focus").pop().unwrap()["own"][&key]["terminal"],
        "t-01"
    );
}

#[test]
fn the_panes_copy_draws_its_item_where_the_pane_is_and_reads_its_own_pane() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    open(&mut r, &mut panel, "alpha.md");
    let pane = pane_of(&open(&mut r, &mut panel, "beta.md"));
    let key = format!("{BOARD}@{pane}");
    // What the copy is told of itself.
    let node = r.node.clone();
    let props = node.wait_call(&mut r.app, "viewProps", |d| {
        d["key"] == key.as_str() && d["props"]["__pane"]["item"] == "beta.md"
    });
    let me = &props["props"]["__pane"];
    assert_eq!(
        (
            me["id"].as_str(),
            me["kind"].as_str(),
            me["shown"].as_bool()
        ),
        (Some(pane.as_str()), Some(BOARD), Some(true)),
        "{me}"
    );
    assert_eq!(item_ids(me), ["alpha.md", "beta.md"]);
    // Its block: inside the pane, right of the session's.
    let b = until(&mut r.app, "the copy's block", || {
        node.calls("blocks").pop().and_then(|b| {
            b["blocks"]
                .as_array()
                .and_then(|l| l.iter().find(|x| x["key"] == key.as_str()).cloned())
        })
    });
    assert!(
        b["x"].as_f64().unwrap() > 400.0
            && b["w"].as_f64().unwrap() > 100.0
            && b["h"].as_f64().unwrap() > 100.0,
        "not in the pane: {b}"
    );
    assert_eq!(
        b["round"],
        json!([0, 0, 7, 7]),
        "it covers the card's round foot"
    );

    // The copy itself, on the real host: it draws the shown note and what `desk.pane()` gives it.
    let mut copy = board(&r, &pane);
    copy.wait_for("text:Note beta.md").unwrap();
    copy.wait_for(&format!(
        "text:pane {pane} · {BOARD} · alpha.md,beta.md · shows beta.md · shown"
    ))
    .unwrap();
    // A sub-tab pressed in the shell: the copy shows that note.
    r.app.press("label:alpha.md").unwrap();
    copy.wait_for("text:Note alpha.md").unwrap();
}

#[test]
fn a_sub_tab_pressed_shows_its_close_closes_it_and_the_last_one_closed_closes_the_pane() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    open(&mut r, &mut panel, "alpha.md");
    let pane = pane_of(&open(&mut r, &mut panel, "beta.md"));
    r.app.press("label:alpha.md").unwrap();
    desk_when(&mut r, |d| {
        pane_in(d, &pane).is_some_and(|p| p["item"] == "alpha.md")
    });
    r.app.press("label:Close beta.md").unwrap();
    r.app.wait_for_gone("label:beta.md", GONE).unwrap();
    let d = desk_when(&mut r, |d| {
        pane_in(d, &pane).is_some_and(|p| item_ids(p) == ["alpha.md"])
    });
    assert_eq!(pane_in(&d, &pane).unwrap()["item"], "alpha.md");
    r.app.press("label:Close alpha.md").unwrap();
    r.app.wait_for_gone("text:Notes", GONE).unwrap();
    let d = desk_when(&mut r, |d| pane_in(d, &pane).is_none());
    assert_eq!(
        d["tabs"][0]["panes"].as_array().unwrap().len(),
        1,
        "the session's pane stays: {d}"
    );
    r.app.wait_for("label:Pane api").unwrap();
}

#[test]
fn an_unsaved_item_asks_before_it_closes_and_cancel_keeps_it() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    let pane = pane_of(&open(&mut r, &mut panel, "alpha.md"));
    // The pane marks its own item, as the SDK sends it (`desk.self.updateItem(id, { dirty: true })`).
    let mut copy = board(&r, &pane);
    copy.wait_for("text:Note alpha.md").unwrap();
    copy.press("text:Mark unsaved").unwrap();
    copy.wait_for("text:unsaved: ok").unwrap();
    r.app.wait_for("label:/^alpha\\.md, unsaved$/").unwrap();
    r.app.press("label:Close alpha.md").unwrap();
    r.app.wait_for("text:Close alpha.md?").unwrap();
    r.app
        .wait_for("text:alpha.md has unsaved changes.")
        .unwrap();
    r.app.press("text:Cancel").unwrap();
    r.app.wait_for_gone("text:Close alpha.md?", GONE).unwrap();
    r.app.wait_for("label:/^alpha\\.md, unsaved$/").unwrap();
    desk_when(&mut r, |d| {
        pane_in(d, &pane).is_some_and(|p| p["items"][0]["dirty"] == true)
    });
    // Discard: it goes, and the pane with it.
    r.app.press("label:Close alpha.md").unwrap();
    r.app.press("text:Discard").unwrap();
    r.app.wait_for_gone("text:Notes", GONE).unwrap();
}

/// Audit B3: the leader's `q` asks about unsaved items first, as Commands' Quit does; Cancel quits nothing.
#[test]
fn the_leaders_q_asks_before_a_quit_drops_an_unsaved_item() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    let pane = pane_of(&open(&mut r, &mut panel, "alpha.md"));
    let mut copy = board(&r, &pane);
    copy.wait_for("text:Note alpha.md").unwrap();
    copy.press("text:Mark unsaved").unwrap();
    copy.wait_for("text:unsaved: ok").unwrap();
    r.app.wait_for("label:/^alpha\\.md, unsaved$/").unwrap();
    r.app
        .send_host_event("leader", json!({ "key": null }))
        .unwrap();
    r.app
        .send_host_event("leader", json!({ "key": "q" }))
        .unwrap();
    r.app.wait_for("text:Close alpha.md?").unwrap();
    r.app.press("text:Cancel").unwrap();
    r.app.wait_for_gone("text:Close alpha.md?", GONE).unwrap();
    let node = r.node.clone();
    node.never(&mut r.app, "quit", |_| true);
    r.app.wait_for("label:/^alpha\\.md, unsaved$/").unwrap();
}

/// Any view may run `quit` (`command.run("quit")`): the question is the app's all the same.
#[test]
fn a_views_quit_command_asks_about_unsaved_files() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    let pane = pane_of(&open(&mut r, &mut panel, "alpha.md"));
    let mut copy = board(&r, &pane);
    copy.wait_for("text:Note alpha.md").unwrap();
    copy.press("text:Mark unsaved").unwrap();
    r.app.wait_for("label:/^alpha\\.md, unsaved$/").unwrap();
    r.app
        .send_host_event(
            "view.ask",
            json!({ "id": "a-quit", "key": "notes:panel", "ext": "notes", "ask": { "op": "run", "name": "quit", "args": [] } }),
        )
        .unwrap();
    r.app.wait_for("text:Close alpha.md?").unwrap();
    let node = r.node.clone();
    node.never(&mut r.app, "quit", |_| true);
}

#[test]
fn a_surface_that_says_unsaved_is_named_in_the_question() {
    let mut r = one_session();
    let node = r.node.clone();
    let views = json!([common::view("notes:panel", "Notes list", "pane.right")]);
    node.channel.send("views", views).unwrap();
    // Names as they come: one plain line each, anything else is no name.
    let value = json!(["a.ts\nfake", 7, "b.ts", ""]);
    r.app
        .send_host_event(
            "view.shared",
            json!({ "ext": "notes", "key": "unsaved", "value": value }),
        )
        .unwrap();
    node.wait_call(&mut r.app, "unsaved", |d| {
        d["names"] == json!(["notes: a.ts fake", "notes: b.ts"])
    });
    r.app.press("label:Close").unwrap();
    r.app
        .wait_for("text:notes: a.ts fake and 1 more have unsaved changes.")
        .unwrap();
    r.app.press("text:Cancel").unwrap();
    // Its extension is gone: nobody can save it any more.
    node.channel.send("views", json!([])).unwrap();
    until(&mut r.app, "nothing unsaved", || {
        (node.calls("unsaved").last()?["names"] == json!([])).then_some(())
    });
}

#[test]
fn the_host_is_told_what_is_unsaved_when_it_changes() {
    let mut r = one_session();
    let node = r.node.clone();
    node.wait_call(&mut r.app, "unsaved", |d| d["names"] == json!([]));
    let mut panel = panel(&mut r);
    let pane = pane_of(&open(&mut r, &mut panel, "alpha.md"));
    let mut copy = board(&r, &pane);
    copy.wait_for("text:Note alpha.md").unwrap();
    copy.press("text:Mark unsaved").unwrap();
    node.wait_call(&mut r.app, "unsaved", |d| d["names"] == json!(["alpha.md"]));
    r.app.press("label:Close alpha.md").unwrap();
    r.app.press("text:Discard").unwrap();
    until(&mut r.app, "nothing unsaved", || {
        (node.calls("unsaved").last()?["names"] == json!([])).then_some(())
    });
    let revs: Vec<u64> = node
        .calls("unsaved")
        .iter()
        .filter_map(|d| d["rev"].as_u64())
        .collect();
    assert_eq!(revs, [1, 2, 3], "one post a change, each with its own rev");
}

#[test]
fn a_full_tab_puts_the_new_pane_in_a_tab_of_its_own() {
    let mut r = rig(
        &["a", "b", "c"],
        json!([{ "split": "row", "panes": ["a", "b", "c"], "shown": true }]),
    );
    let mut panel = panel(&mut r);
    let pane = pane_of(&open(&mut r, &mut panel, "alpha.md"));
    r.app.wait_for("label:Tab Notes").unwrap();
    let d = desk_when(&mut r, |d| pane_in(d, &pane).is_some());
    let tabs = d["tabs"].as_array().unwrap();
    assert_eq!(tabs.len(), 2, "{d}");
    assert_eq!(tabs[0]["panes"].as_array().unwrap().len(), 3, "{d}");
    assert_eq!(tabs[1]["panes"], json!([pane]), "{d}");
    assert_eq!(d["tab"], tabs[1]["id"], "the new tab is not in front: {d}");
}

#[test]
fn open_panes_and_their_items_are_saved_and_come_back_after_a_restart() {
    let saved = {
        let mut r = one_session();
        let mut panel = panel(&mut r);
        open(&mut r, &mut panel, "alpha.md");
        open(&mut r, &mut panel, "beta.md");
        r.app.press("label:alpha.md").unwrap();
        let node = r.node.clone();
        let save = node.wait_call(&mut r.app, "tabsSave", |d| {
            d["tabs"][0]["item"][BOARD] == "alpha.md"
        });
        let t = &save["tabs"][0];
        assert_eq!(t["panes"], json!(["api", BOARD]), "{save}");
        assert_eq!(t["split"], "row", "{save}");
        assert_eq!(
            t["items"],
            json!({ BOARD: ["alpha.md", "beta.md"] }),
            "{save}"
        );
        assert_eq!(t["item"], json!({ BOARD: "alpha.md" }), "{save}");
        save["tabs"].clone()
    };
    // A restart with that `[[tabs]]`: the pane, its items, the one shown.
    let mut r = rig(&["api"], saved);
    r.app.wait_for("text:Notes").unwrap();
    r.app.wait_for("label:alpha.md").unwrap();
    r.app.wait_for("label:beta.md").unwrap();
    let d = desk_when(&mut r, |d| {
        d["panes"]
            .as_array()
            .is_some_and(|l| l.iter().any(|p| p["kind"] == BOARD))
    });
    let p = d["panes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == BOARD)
        .unwrap();
    assert_eq!(
        (item_ids(p), p["item"].as_str()),
        (
            vec!["alpha.md".to_owned(), "beta.md".to_owned()],
            Some("alpha.md")
        )
    );
    assert!(
        r.app.screen().id("text:/is not installed/").is_err(),
        "restored as missing"
    );
}

#[test]
fn another_extension_opening_this_ones_pane_is_refused_with_the_fix() {
    let mut r = one_session();
    let mut other = view(&r, "other:panel", "other", "panel", "views/panel.tsx");
    other.wait_for("text:ready").unwrap();
    other.press("text:Open their notes").unwrap();
    other.wait_for("text:/^refused: `other` declares no pane kind `notes:board` \\/ declare a \\[pane\\.<id>\\] in other's orrery\\.toml/").unwrap();
    // Refused at the host: the shell never heard of it.
    assert!(
        !r.relayed
            .lock()
            .unwrap()
            .iter()
            .any(|x| x["data"]["ask"] == "tabs"),
        "the host passed it on"
    );
    r.app.wait_for_gone("text:Notes", GONE).unwrap();
}

#[test]
fn a_pane_whose_extension_is_not_installed_says_so_in_the_pane() {
    let mut r = rig(
        &["api"],
        json!([{ "split": "row", "panes": ["api", "gone:board"], "shown": true }]),
    );
    r.app
        .wait_for("text:The gone extension is not installed.")
        .unwrap();
    r.app.wait_for("text:Open Extensions").unwrap();
    // No copy runs for it: no block, and the host makes none (`pass.rs` skips a kind nobody declares).
    let node = r.node.clone();
    node.never(&mut r.app, "blocks", |b| {
        b["blocks"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|x| x["key"].as_str().is_some_and(|k| k.starts_with("gone:")))
    });
}

/// Audit 2026-12-17 A2: the desktop's window read the views but not the manifests' described actions, so `orrery
/// command list` named none until a view had loaded and declared it (decision 0186 §6).
#[test]
fn a_manifests_action_is_known_to_the_desktop_before_any_view_loads() {
    use orrery_app::window::{
        Look,
        pass::{Closed, Pass},
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let ws = Workspace::new();
    let dir = ws.extensions().join("memo");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("orrery.toml"),
        "[extension]\napi = \"orrery-ext/2\"\nid = \"memo\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[action.jot]\ntitle = \"Jot\"\ndescription = \"Jots a memo down.\"\nexposed = true\n",
    )
    .unwrap();
    let core = Core::new(rt.handle().clone(), ws.0.clone());
    let config = orrery_app::layout::AdeConfig {
        leader: String::new(),
        file: Default::default(),
    };
    let look = Look::new("test", Arc::new(|| Err("no shell here".to_owned())));
    let mut sys = Closed;
    let mut pass = Pass::new(&mut sys, &core, &config, &look);
    assert!(pass.tick(&mut sys, &core, &config, &look));
    let jot = core
        .actions()
        .into_iter()
        .find(|a| a.action.id == "memo.jot")
        .expect("listed before any view loads");
    assert!(jot.action.exposed && !jot.loaded, "{jot:?}");
}

#[test]
fn the_terminal_action_shows_in_a_terminal_panes_header_and_runs_its_command() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    r.app.wait_for("label:New note").unwrap();
    r.app.press("label:New note").unwrap();
    let node = r.node.clone();
    node.wait_call(&mut r.app, "viewCommand", |d| {
        d["key"] == "notes:panel" && d["name"] == "notes.new"
    });
    panel.wait_for("text:notes.new ran").unwrap();
}

#[test]
fn a_panes_own_action_shows_in_its_header_and_runs_its_command() {
    let mut r = one_session();
    let mut panel = panel(&mut r);
    open(&mut r, &mut panel, "alpha.md");
    // `[action.clear-notes] on = "pane:board"`: in the Notes pane's header, not the terminal's.
    r.app.wait_for("label:Clear notes").unwrap();
    assert!(
        r.app.screen().id("label:Clear notes >> nth=1").is_err(),
        "shown on more than its own pane"
    );
    r.app.press("label:Clear notes").unwrap();
    panel.wait_for("text:notes.clear ran").unwrap();
}
