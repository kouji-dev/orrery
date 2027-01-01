//! The desktop shell's UI tests share this: a fake node and host on the host channel that answers every call the
//! shell makes in the shapes the real host does (`app/src/{host,layout,saved,fsops,machines}.rs`,
//! `desktop/src/update.rs`), records every call and post, and lets a test change any answer; and the few ways to
//! reach a control that has no text or label (the bar's icons, a checkbox) by where it is drawn.
#![allow(dead_code)]

pub mod sessions;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// How long a test waits for something to go, or for a call that must not come.
pub const GONE: Duration = Duration::from_millis(1500);

type Reply = Arc<dyn Fn(&Value) -> Result<Value, String> + Send + Sync>;

/// The host's calls the shell makes (`call(...)`), answered.
const CALLS: &[&str] = &[
    "about",
    "accountAdd",
    "accountRemove",
    "accountState",
    "answer",
    "app",
    // `boot`: none by default (the answer `null`), so the shell mounts at once with no boot screen (`ui/boot.ts`).
    "boot",
    "bootRestart",
    "bootRetry",
    "browse",
    "consent",
    "extEnabled",
    "extensions",
    // `desktop/src/feedback.rs`: `about` says sending is on; `send` that it went.
    "feedback",
    "files",
    "fs",
    "git",
    "install",
    "launchers",
    "layout",
    "machineAdd",
    "machineCheck",
    "machineConnect",
    "machineInstall",
    "machineRemove",
    "machineRequest",
    "machines",
    "migration",
    "migrationImport",
    "migrationPreview",
    "migrationSources",
    "newSessionDefaults",
    "notifyPress",
    "openLog",
    "openLog",
    "configState",
    "configPutBack",
    "openConfig",
    // `desktop/src/pick.rs`: the system's dialog never opens in a test; cancelled unless a test answers a path.
    "pickPath",
    "processes",
    "remove",
    "saved",
    "savedAdd",
    "savedRemove",
    "session.close",
    "sessionMove",
    "sessionRemove",
    "sessionSave",
    "sessions",
    "folderMove",
    "folderOpen",
    "folderPin",
    "folderRemove",
    "folderSave",
    "lineSave",
    "shellDefault",
    "tabs",
    "tabsSave",
    // Text plus Enter for a program (`sendText`): taken, unless a test refuses it.
    "terminalSend",
    "shellRemove",
    "shellSave",
    "session.open",
    "session.send",
    "setting",
    "surface.press",
    "surfaces",
    "update",
    "viewCommands",
    "views",
    // `fsops.rs` `worktree_holds`: Orrery made it, and it holds nothing `git status` does not say.
    "worktree",
];
/// What the shell tells the host (`post(...)`): recorded only.
const POSTS: &[&str] = &[
    "askQuit",
    "blocks",
    "focus",
    "input",
    "keysToAgent",
    "machineInput",
    "menus",
    // A view's notice action pressed in the footer (board `#feedback-asks` 03): its id back to the host.
    "noticeAction",
    "quit",
    "quitHeard",
    "reload",
    "tray",
    "unsaved",
    "viewCommand",
    "viewFocus",
    "viewProps",
];

/// A refusal as the host writes one (`fsops.rs` `refused`): `explain` reads it back as `why. fix`.
pub fn refused(why: &str, fix: &str) -> String {
    json!({ "refused": { "why": why, "fix": fix } }).to_string()
}

/// A terminal as the node lists it.
pub fn agent(id: &str, name: &str, cwd: &str, state: &str) -> Value {
    json!({ "terminal": id, "name": name, "command": "claude", "cwd": cwd, "state": state })
}

/// `orrery.about` as `layout.rs` answers it; the welcome seen, so the first run goes to Start.
pub fn about() -> Value {
    json!({
        "version": "0.30.0",
        "home": "C:/Users/me/.orrery",
        "userFile": "C:/Users/me/.orrery/config-ade.toml",
        "workspaceFile": "C:/p/shop/.orrery/config-ade.toml",
        "leader": "ctrl+space",
        "keys": { "preset": "orrery", "bind": {}, "terminal": null },
        "look": { "theme": "dark" },
        "welcome": { "seen": true, "version": "0.30.0" },
        "layout": { "right": [], "left": [], "below": [], "hidden": [] },
        "updates": { "mode": "notify", "channel": "stable", "service": "restart", "extensions": true },
        "notifications": { "needs-you": true, "done": true, "when": "unfocused" },
        "node": { "running": true },
    })
}

/// The version the fake updater says runs.
pub const CURRENT: &str = "0.30.3";

/// A release as `orrery.update { op: "changelog" }` lists it.
pub fn release(tag: &str, date: &str, summary: &str, commits: &[(&str, &str)]) -> Value {
    let commits: Vec<Value> = commits
        .iter()
        .map(|(t, m)| json!({ "type": t, "msg": m }))
        .collect();
    json!({ "tag": tag, "date": date, "summary": summary, "commits": commits })
}

/// `orrery.update { op: "changelog" }` by default: three releases, newest (the one running) first.
pub fn changelog() -> Value {
    json!({ "current": CURRENT, "releases": [
        release("v0.30.3", "2026-12-07", "Copy and paste in terminals.", &[("fix", "Right click pastes"), ("feat", "OSC 52 copies")]),
        release("v0.30.2", "2026-12-05", "Import as agents.", &[("fix", "The close button closes")]),
        release("v0.30.1", "2026-12-04", "The first patch.", &[("fix", "Typing reaches the terminal")]),
    ] })
}

/// `orrery.migrationSources` with the old ADE and cmux in these states (`found`, `none`, `imported`, `skipped`,
/// `unreadable`, `format`, `os`), each worded as the host words it; a `found` one asks at the first start.
pub fn sources(old_ade: &str, cmux: &str) -> Value {
    let row = |id: &str, name: &str, state: &str| {
        let (hint, why) = match (id, state) {
            ("old-ade", "found") => ("2 projects, 4 worktrees found", None),
            ("cmux", "found") => ("3 workspaces, 7 terminals found · last saved 2 h ago", None),
            ("cmux", "format") => (
                "3 workspaces found · saved in a newer format (version 2)",
                None,
            ),
            (_, "imported") => ("Imported Dec 8 · 2 new since", None),
            (_, "skipped") => ("Not asked at start · Import… still works", None),
            ("cmux", "unreadable") => (
                "Could not read its file: permission denied. Give your user read access to ~/Library/Application Support/cmux, then open this page again.",
                Some("Orrery could not read cmux’s file"),
            ),
            ("cmux", "os") => ("macOS only", Some("cmux runs on macOS only")),
            ("cmux", _) => (
                "Not found on this computer",
                Some("cmux has saved nothing on this computer"),
            ),
            _ => (
                "Not found on this computer",
                Some("Orrery ADE is not on this computer"),
            ),
        };
        json!({ "id": id, "name": name, "state": state, "hint": hint, "canImport": why.is_none(), "why": why, "ask": state == "found" })
    };
    json!([
        row("old-ade", "Orrery ADE", old_ade),
        row("cmux", "cmux", cmux)
    ])
}

/// A view as `orrery.views` lists it.
pub fn view(key: &str, title: &str, place: &str) -> Value {
    let (ext, surface) = key.split_once(':').unwrap_or((key, "panel"));
    json!({ "key": key, "ext": ext, "surface": surface, "title": title, "place": place, "dev": false, "hidden": false, "state": "ready", "detail": null })
}

/// `machines.rs` `validate`: the host refuses a name or an address that does not hold.
fn validate(d: &Value) -> Result<(), String> {
    let name = d["name"].as_str().unwrap_or_default();
    let address = d["ssh"].as_str().unwrap_or_default().trim();
    let name_ok = !name.is_empty()
        && name.len() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !name_ok || name.eq_ignore_ascii_case("local") {
        return Err(
            "Name it with letters, digits, `-`, `_` or `.` (32 at most), like devbox.".into(),
        );
    }
    if address.is_empty() || address.starts_with('-') || address.chars().any(char::is_whitespace) {
        return Err(
            "Write the address as ssh takes it: user@host, or a Host from your ssh config.".into(),
        );
    }
    Ok(())
}

/// The fake node and host: every call and post the shell makes, in order, and the answers.
#[derive(Clone)]
pub struct Node {
    pub channel: HostChannel,
    log: Arc<Mutex<Vec<(String, Value)>>>,
    replies: Arc<Mutex<HashMap<String, Reply>>>,
    next: Arc<AtomicU32>,
}

impl Node {
    pub fn new() -> Self {
        let channel = HostChannel::new();
        let mut params = serde_json::Map::new();
        params.insert("cwd".into(), json!("C:/p/shop"));
        params.insert("leader".into(), json!("ctrl+space"));
        params.insert(
            "sizes".into(),
            json!({ "right": 39, "left": 32, "below": 10 }),
        );
        params.insert("mono".into(), json!(false));
        params.insert("window".into(), json!(true));
        params.insert("desktop".into(), json!(true));
        params.insert("version".into(), json!("0.30.0"));
        channel.set_params(params);
        let node = Self {
            channel,
            log: Arc::default(),
            replies: Arc::default(),
            // The first terminal the node opens is `t-11`.
            next: Arc::new(AtomicU32::new(11)),
        };
        for name in CALLS
            .iter()
            .chain(POSTS)
            .copied()
            .chain(std::iter::once("request"))
        {
            let me = node.clone();
            node.channel.handle(format!("orrery.{name}"), move |call| {
                let data = call.data().clone();
                me.log.lock().unwrap().push((name.to_owned(), data.clone()));
                // Whatever a test answers, the host's own list comes first: a command it refuses is refused here too.
                // A worktree or a branch to remove passes as one Orrery made (`git_in`'s own tests hold that rule).
                if name == "git" {
                    let args: Vec<String> =
                        serde_json::from_value(data["args"].clone()).unwrap_or_default();
                    let made = args.last().map(|a| (a.clone(), a.clone()));
                    if let Err(why) = orrery_app::fsops::git_allowed(&args, made.as_slice()) {
                        return call.reply(Err(why));
                    }
                }
                let key = if name == "request" {
                    format!("request:{}", data["t"].as_str().unwrap_or_default())
                } else {
                    name.to_owned()
                };
                // `update` answers per op (`update:changelog`) when a test set one, else as a whole.
                let custom = {
                    let replies = me.replies.lock().unwrap();
                    let per_op = (name == "update")
                        .then(|| {
                            replies.get(&format!(
                                "update:{}",
                                data["op"].as_str().unwrap_or_default()
                            ))
                        })
                        .flatten();
                    per_op.or_else(|| replies.get(&key)).cloned()
                };
                let answer = match custom {
                    Some(f) => f(&data),
                    None => me.default_reply(&key, &data),
                };
                call.reply(answer);
            });
        }
        node
    }

    /// The answer the real host gives when a test set none.
    fn default_reply(&self, key: &str, d: &Value) -> Result<Value, String> {
        Ok(match key {
            "request:terminal.list" => json!({ "terminals": [] }),
            // The host answers an attach as the node does with `v: 2`, less the snapshot (sent as output); no `state`
            // or `size`, so the listed state stands and no test but the one that says so draws another's size.
            "request:terminal.attach" => json!({ "terminal": d["terminal"], "sub": 1, "seq": 0 }),
            "request:terminal.detach" => json!({}),
            "request:terminal.open" => {
                json!({ "terminal": format!("t-{}", self.next.fetch_add(1, Ordering::SeqCst)) })
            }
            "launchers" => json!([
                { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "resume": ["--resume", "{session}"], "glyph": "C", "color": "#d97757", "found": true },
                { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": ["--full-auto"], "install": null, "state": "bell", "resume": [], "glyph": "X", "color": "#10a37f", "found": true },
                { "ext": "pi", "id": "pi", "title": "Pi", "command": "pi", "args": [], "install": "https://example.test/pi", "found": false },
            ]),
            "views" | "surfaces" | "viewCommands" | "browse" | "processes" => json!([]),
            "saved" => json!({ "projects": [], "savedAgents": [] }),
            "machines" => json!([
                { "name": orrery_app::machines::LOCAL, "ssh": null, "how": "local", "detail": null, "unused": false, "local": true, "state": "connected" },
            ]),
            "extensions" => json!({ "installed": [], "broken": [] }),
            "about" => about(),
            // `config_watch.rs`: the files read, and every key is known.
            "configState" => json!({ "unknown": [] }),
            "configPutBack" => {
                json!({ "aside": "C:/Users/me/.orrery/config-ade.unreadable-1.toml" })
            }
            "openConfig" => json!({}),
            // `desktop/src/update.rs`: nothing to update to, the running version and three releases.
            "update" if d["op"] == "changelog" => changelog(),
            "update" if d["op"] == "install" => {
                json!({ "state": "downloading", "current": CURRENT })
            }
            "update" => json!({ "state": "none", "current": CURRENT }),
            "feedback" if d["op"] == "about" => {
                json!({ "on": true, "version": "0.30.0", "system": "Windows", "mail": "maintainer@example.test" })
            }
            "feedback" => json!({ "ok": true }),
            "setting" | "layout" | "machineAdd" => {
                if key == "machineAdd" {
                    validate(d)?;
                }
                json!({ "file": "C:/Users/me/.orrery/config-ade.toml" })
            }
            "machineCheck" => {
                validate(d)?;
                json!({ "state": "ready", "version": "0.5.0" })
            }
            // Not a repository: New agent shows no branch.
            "git" => {
                json!({ "code": 128, "out": "", "err": "fatal: not a git repository (or any of the parent directories): .git" })
            }
            "worktree" => {
                json!({ "made": true, "keys": [], "unseen": 0, "holds": null, "whole": true })
            }
            "files" => json!({ "paths": [], "capped": false }),
            "pickPath" => json!({ "path": null }),
            "install" | "remove" => json!({ "text": "done" }),
            // `enabled.rs`: the new state and the file written.
            "extEnabled" => {
                json!({ "id": d["id"], "enabled": d["enabled"], "file": "C:/Users/me/.orrery/config.toml" })
            }
            "savedAdd" => json!({ "name": "project" }),
            // `sessions.rs`: every store call answers the whole list (empty here; `common/sessions.rs` keeps one).
            // The open tabs (plan 61): none saved, and a save answers what it was given.
            "tabs" => json!({ "tabs": [], "dropped": [] }),
            "tabsSave" => json!({ "tabs": d["tabs"], "dropped": [] }),
            "sessions" | "sessionSave" | "sessionRemove" | "sessionMove" | "folderSave"
            | "folderRemove" | "folderMove" | "folderOpen" | "lineSave" | "shellSave"
            | "shellRemove" | "shellDefault" | "newSessionDefaults" => {
                json!({ "folders": [], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] })
            }
            // `sessions.rs`: no old ADE on this computer; an import adds nothing.
            "migrationPreview" => {
                json!({ "found": false, "file": null, "projects": 0, "worktrees": 0, "agents": [], "folders": [], "skipped": [] })
            }
            // `migrationSources`: neither app here, so the first start asks nothing; cmux is macOS only.
            "migrationSources" => sources("none", "os"),
            "migrationImport" => {
                json!({ "folders": [], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [], "imported": { "folders": 0, "sessions": 0 } })
            }
            // `migration`: no old ADE to ask about; the rest answer nothing in particular.
            _ => Value::Null,
        })
    }

    /// Answers `name` (`about`, `request:terminal.open`, or one `update` op as `update:changelog`) with what `f` gives, from now on.
    pub fn on(
        &self,
        name: &str,
        f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static,
    ) {
        self.replies
            .lock()
            .unwrap()
            .insert(name.to_owned(), Arc::new(f));
    }

    /// Answers `name` with `value`, always.
    pub fn answer(&self, name: &str, value: Value) {
        self.on(name, move |_| Ok(value.clone()));
    }

    /// The terminals the node holds when the shell asks.
    pub fn terminals(&self, list: Value) {
        self.answer("request:terminal.list", json!({ "terminals": list }));
    }

    /// The data of every `name` the shell sent (`request:<t>` for a node request), in order.
    pub fn calls(&self, name: &str) -> Vec<Value> {
        let log = self.log.lock().unwrap();
        match name.strip_prefix("request:") {
            Some(t) => log
                .iter()
                .filter(|(n, d)| n == "request" && d["t"] == t)
                .map(|(_, d)| d.clone())
                .collect(),
            None => log
                .iter()
                .filter(|(n, _)| n == name)
                .map(|(_, d)| d.clone())
                .collect(),
        }
    }

    fn everything(&self) -> String {
        let log = self.log.lock().unwrap();
        log.iter()
            .filter(|(n, _)| n != "blocks" && n != "focus")
            .map(|(n, d)| format!("{n} {d}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Waits for a `name` the shell sends that `pred` takes; it is the test's failure when none comes.
    pub fn wait_call(
        &self,
        app: &mut Headless,
        name: &str,
        pred: impl Fn(&Value) -> bool,
    ) -> Value {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(v) = self.calls(name).into_iter().find(|v| pred(v)) {
                return v;
            }
            assert!(
                Instant::now() < end,
                "the shell never sent a matching `{name}`; it sent:\n{}",
                self.everything()
            );
            app.wait(Duration::from_millis(50)).unwrap();
        }
    }

    /// Lets the shell run a while, then checks it sent no `name` that `pred` takes.
    pub fn never(&self, app: &mut Headless, name: &str, pred: impl Fn(&Value) -> bool) {
        app.wait(Duration::from_millis(400)).unwrap();
        let sent: Vec<Value> = self.calls(name).into_iter().filter(|v| pred(v)).collect();
        assert!(
            sent.is_empty(),
            "the shell sent `{name}` it must not have: {sent:?}"
        );
    }
}

/// A Send question takes no press in its first half second.
pub fn settled(app: &mut Headless) {
    app.wait(Duration::from_millis(600)).unwrap();
}

/// Sessions as the host lists them since decision 0179 (every one in a folder): `list` goes into the open folder `home`,
/// in front; an empty list is no folder at all (the first-run empty state). Returns `(folders, sessions)`.
pub fn homed(list: Value) -> (Value, Value) {
    let list: Vec<Value> = list.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return (json!([]), json!([]));
    }
    let sessions = list
        .into_iter()
        .map(|mut s| (s["folder"] = json!("home"), s).1)
        .collect::<Vec<_>>();
    (
        json!([{ "name": "home", "open": true, "shown": true }]),
        json!(sessions),
    )
}

/// This crate's folder in the checkout the tests run in, never the one another worktree built them from: a program built
/// there is refused, with what to touch.
pub fn here() -> PathBuf {
    orrery_app::bundles::checkout(env!("CARGO_MANIFEST_DIR"))
        .unwrap_or_else(|why| panic!("{why}"))
        .join("harness/clients/desktop")
}

/// The app's own shell, headless, at the board's 1280 by 800 points, over `node`.
pub fn start(node: &Node) -> Headless {
    start_with(node, |_| {})
}

/// As `start`, on a Windows desktop: the mouse's right button and the system's menus are there.
pub fn start_desktop(node: &Node) -> Headless {
    start_with(node, |config| {
        config.environment.os = nsh_core::platform::Os::Windows;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    })
}

pub fn start_with(node: &Node, change: impl FnOnce(&mut EngineConfig)) -> Headless {
    // Refuses a program another worktree built: its tests are not the ones on this disk.
    here();
    let mut config = EngineConfig::new(orrery_desktop::shell());
    config.host = node.channel.clone();
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(1280.0), Points(800.0));
    change(&mut config);
    Headless::start(config).expect("the desktop shell starts")
}

// ── Controls with no text or label, found where they are drawn ─────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    fn mid_y(&self) -> f32 {
        self.y + self.h / 2.0
    }
}

/// Every view laid out, in tree order (a view before what it holds), with whether it is hidden.
pub fn laid_out(app: &Headless) -> Vec<(u32, Rect, bool)> {
    app.screen()
        .layout_nodes()
        .into_iter()
        .map(|n| {
            let b = n.bounds;
            (
                n.id,
                Rect {
                    x: b.origin.x.0,
                    y: b.origin.y.0,
                    w: b.size.width.0,
                    h: b.size.height.0,
                },
                n.hidden,
            )
        })
        .collect()
}

/// Where the one view `selector` names is drawn.
pub fn rect(app: &Headless, selector: &str) -> Rect {
    let id = app.screen().id(selector).unwrap_or_else(|e| panic!("{e}"));
    laid_out(app)
        .into_iter()
        .find(|(i, ..)| *i == id)
        .map(|(_, r, _)| r)
        .unwrap_or_else(|| panic!("`{selector}` is not laid out"))
}

/// The innermost view drawn at a point, as a selector a press finds its pressable around.
pub fn at(app: &Headless, x: f32, y: f32) -> String {
    let id = laid_out(app)
        .into_iter()
        .filter(|(_, r, hidden)| !hidden && r.has(x, y))
        .last()
        .map(|(id, ..)| id)
        .unwrap_or_else(|| panic!("nothing is drawn at {x},{y}"));
    format!("view:{id}")
}

/// The field under a Field's label (`text:FOLDER`): the label, its 6-point gap, then the 28-point field.
pub fn field_after(app: &Headless, label: &str) -> String {
    let r = rect(app, label);
    at(app, r.x + 12.0, r.y + r.h + 6.0 + 14.0)
}

/// What is drawn `dx` points left of the middle of the view `selector` names (a row's checkbox before its title).
pub fn left_of(app: &Headless, selector: &str, dx: f32) -> String {
    let r = rect(app, selector);
    at(app, r.x - dx, r.mid_y())
}

/// The `size`-point square views (icon buttons) on the line of the view `anchor` names, left to right; of views
/// drawn at one place (a wrapper and its button) the innermost.
pub fn squares_near(app: &Headless, size: f32, anchor: &str) -> Vec<String> {
    let line = rect(app, anchor).mid_y();
    squares(app, size, |r| (r.mid_y() - line).abs() < 12.0)
}

fn squares(app: &Headless, size: f32, keep: impl Fn(&Rect) -> bool) -> Vec<String> {
    let mut found: Vec<(u32, Rect)> = Vec::new();
    for (id, r, hidden) in laid_out(app) {
        if hidden || (r.w - size).abs() > 0.5 || (r.h - size).abs() > 0.5 || r.y < 0.0 || !keep(&r)
        {
            continue;
        }
        match found.iter_mut().find(|(_, f)| (f.x - r.x).abs() < 0.5) {
            Some(same) => *same = (id, r),
            None => found.push((id, r)),
        }
    }
    found.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    found
        .into_iter()
        .map(|(id, _)| format!("view:{id}"))
        .collect()
}

/// A top bar's icon button, by the label a screen reader says for it: an icon has no words to find it by.
pub fn bar_icon(_app: &Headless, which: &str) -> String {
    format!("label:{which}")
}
pub const SETTINGS: &str = "Settings";
pub const ADDONS: &str = "Add-ons";
pub const MACHINES: &str = "Machines";
pub const BELL: &str = "Needs you";
pub const NEXT: &str = "Next session";
pub const PREVIOUS: &str = "Previous session";
pub const SIDEBAR: &str = "Sidebar";

/// The shell is up: the top bar's Settings icon is drawn (it is always there, whatever the screen).
pub fn ready(app: &mut Headless) {
    app.wait_for("label:Settings").unwrap();
}

/// Opens the Commands palette by its route, the leader then `:` (the app's wiring runs it).
pub fn commands(app: &mut Headless) {
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": ":" }))
        .unwrap();
}
