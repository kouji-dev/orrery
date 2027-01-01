//! The kit's checkbox, icon switch and git-coloured tree row (`app/ui/sdk/ui.tsx`), and the Changes dialog
//! (`extensions/views/changes/views/desktop.tsx`), headless with the desktop's params: a view's `orrery.app` and
//! `view.*` calls answered here as the host and a node would, git's answers from a fake repository.

use crate::common;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use common::rect;
use nsh_core::{Checked, Color, Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// What the fake host and node hold: git's status (`-z`), the two numstats, file texts, and every call.
#[derive(Default)]
struct Repo {
    status: String,
    numstat: String,
    cached: String,
    texts: Vec<(String, String)>,
    calls: Vec<Value>,
    /// The view's props: `{ path, at }` when Files opened the dialog on a file.
    props: Value,
    /// HEAD's version of a file (`git show HEAD:<path>`); a file not listed here answers from `texts`.
    head: Vec<(String, String)>,
    /// What `threads.of` lists for the session, which the app has only then.
    marks: Vec<Value>,
    /// A file's size on disk, when it is not its text's (`readTextPart`).
    sizes: Vec<(String, u64)>,
    /// What `git diff HEAD` answers.
    patch: String,
    /// When the files on disk were written.
    written: u64,
    /// How long a whole read of a file under `ROOT` takes.
    slow: Duration,
}

const ROOT: &str = "C:/p/pay";

/// The app's state: a session of this folder in front.
fn state_in(cwd: &str) -> Value {
    let tab = json!({ "terminal": "t-01", "name": "pay", "command": "claude", "cwd": cwd, "machine": "this computer", "state": "running", "kind": "agent", "branch": "main" });
    json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true }, "settings": {}, "shared": {} })
}

/// A view (`dir`/`entry`) as the desktop window loads it (`window` and `desktop` set), answered from `repo`.
fn start(dir: &Path, entry: &str, repo: Arc<Mutex<Repo>>) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let calls = Arc::clone(&repo);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        let (props, marks) = {
            let mut r = calls.lock().unwrap();
            r.calls.push(json!({ "app": d }));
            (if r.props.is_null() { json!({}) } else { r.props.clone() }, r.marks.clone())
        };
        match d["op"].as_str().unwrap_or_default() {
            "state" => {
                let mut state = state_in(ROOT);
                if !marks.is_empty() {
                    state["desk"] = json!({ "folders": [], "tabs": [], "panes": [], "sessions": [{ "id": "pay", "sessionId": "s-pay", "name": "pay", "dir": ROOT, "machine": "this computer", "running": true }] });
                }
                call.resolve(state)
            }
            "threads" if d["ask"] == "of" => call.resolve(json!({ "session": d["session"], "marks": marks })),
            "props" => call.resolve(props),
            _ => call.resolve(Value::Null),
        }
    });
    let r2 = Arc::clone(&repo);
    channel.handle("orrery.view", move |call| {
        let r = call.data().clone();
        let mut repo = r2.lock().unwrap();
        repo.calls.push(r.clone());
        let args: Vec<String> = r["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        // HEAD's version of the file whose path ends `spec`.
        let head = |spec: &str| repo.head.iter().chain(&repo.texts).find(|(p, _)| spec.ends_with(p.as_str())).map_or("", |(_, t)| t.as_str());
        let ok = |out: &str| json!({ "code": 0, "stdout": out, "stderr": "", "truncated": false });
        let answer = match r["t"].as_str().unwrap_or_default() {
            "view.exec" => match args.as_slice() {
                [.., "status", "--porcelain=v1", "-z", "--untracked-files=all"] => ok(&repo.status),
                [.., "diff", "--numstat", "-z"] => ok(&repo.numstat),
                [.., "diff", "--cached", "--numstat", "-z"] => ok(&repo.cached),
                [.., "symbolic-ref", "--short", "-q", "HEAD"] => ok("main\n"),
                [.., "for-each-ref", _, _] => ok("origin/main\0ahead 2\n"),
                [.., "rev-parse", "--show-toplevel"] => ok(&format!("{}\n", r["cwd"].as_str().unwrap_or(ROOT))),
                [.., "cat-file", "-s", spec] => ok(&format!("{}\n", head(spec).len())),
                [.., "ls-tree", "-l", "HEAD", "--", path] => ok(&format!("100644 blob 1111 {:>7}\t{path}\n", head(path).len())),
                [_, _, "diff", "HEAD", ..] => ok(&repo.patch),
                [.., "show", spec, "--"] => ok(head(spec)),
                _ => ok(""),
            },
            "view.read" => {
                let path = r["path"].as_str().unwrap_or_default();
                let text = repo.texts.iter().find(|(p, _)| path.ends_with(p.as_str())).map_or("", |(_, t)| t.as_str());
                let size = repo.sizes.iter().find(|(p, _)| path.ends_with(p.as_str())).map_or(text.len() as u64, |(_, n)| *n);
                if r["from"].is_number() {
                    // Past the end: only how large the file is, and when it was written.
                    let answer = json!({ "text": "", "from": size, "to": size, "size": size, "modified": repo.written });
                    drop(repo);
                    return call.resolve(answer);
                }
                if size > 4 * 1024 * 1024 {
                    let why = json!({ "error": format!("`{path}` is {size} bytes, more than a view reads (4 MiB): open it in a terminal") });
                    drop(repo);
                    return call.reply(Err(why.to_string()));
                }
                let answer = json!({ "text": text });
                let slow = if path.starts_with(ROOT) { repo.slow } else { Duration::ZERO };
                if !slow.is_zero() {
                    std::thread::spawn(move || {
                        std::thread::sleep(slow);
                        call.resolve(answer);
                    });
                    return;
                }
                answer
            }
            "view.write" => {
                let (path, text) = (r["path"].as_str().unwrap_or_default().to_owned(), r["text"].as_str().unwrap_or_default().to_owned());
                if let Some(t) = repo.texts.iter_mut().find(|(p, _)| path.ends_with(p.as_str())) {
                    t.1 = text;
                }
                Value::Null
            }
            "view.list" => json!({ "entries": [] }),
            "view.watch" => json!({ "watch": "w-1" }),
            _ => Value::Null,
        };
        drop(repo);
        call.resolve(answer);
    });
    let bundle = orrery_app::bundles::view(dir, entry).expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(1100.0), Points(700.0));
    // A desktop, as the app runs it: a right click opens a row's menu.
    config.environment.os = nsh_core::platform::Os::Windows;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    Headless::start(config).expect("the view starts")
}

fn changes_dir() -> PathBuf {
    common::here().join("../../extensions/views/changes")
}

/// The board's colours, graphite (`palette` in the kit): `--vcs-modified`, `--vcs-conflicted`, `--vcs-deleted`.
const CHANGE: Color = Color(0x5e9c_f5ff);
const ATTN: Color = Color(0xd9a4_41ff);
const MUTED: Color = Color(0x8a8b_8cff);

fn colour(app: &Headless, selector: &str) -> Color {
    app.screen()
        .span_style(selector)
        .unwrap_or_else(|e| panic!("{selector}: {e}"))
        .color
}
fn checked(app: &Headless, selector: &str) -> Option<Checked> {
    app.screen()
        .accessibility_state(selector)
        .unwrap_or_else(|e| panic!("{selector}: {e}"))
        .checked
}

// ── The kit ───────────────────────────────────────────────────────────────────────────────────────────────────────

const KIT: &str = r#"import { Check, Seg, signal, strongest, Text, TreeRow, View } from "@getorrery/app/ui";
export default function Panel() {
  const seg = signal("tree");
  const asked = signal("none");
  return (
    <View>
      <Check state="on" name="box on" />
      <Check state="off" name="box off" />
      <Check state="some" name="box some" />
      <Check checked name="box checked" />
      <Check mixed name="box mixed" />
      <Check state="some" name="box press" onChange={(v) => asked.set(String(v))} />
      <Text>{`asked ${asked()}`}</Text>
      <Seg label="List layout" options={[{ value: "tree", icon: "branch", label: "Tree" }, { value: "flat", icon: "menu", label: "Flat" }]} value={seg()} onChange={(v) => seg.set(v)} />
      <Text>{`seg ${seg()}`}</Text>
      <TreeRow label="queue.ts" depth={2} git={{ state: "modified", add: 5, del: 2 }} check="off" checkName="stage queue.ts" />
      <TreeRow label="refunds.ts" depth={1} git={{ state: "deleted", del: 6 }} check="off" checkName="stage refunds.ts" />
      <TreeRow label="plain.ts" depth={0} check="on" checkName="stage plain.ts" />
      <TreeRow label="src" depth={0} folder open git={{ state: strongest(["added", "conflicted", "modified"]), count: 3 }} />
      <TreeRow label="docs" depth={0} folder git={{ state: strongest(["untracked", "renamed", undefined]), count: 2 }} />
    </View>
  );
}
"#;

/// The kit's pieces in a view of their own, in a folder of this test's (`name`), deleted at its end.
fn kit(name: &str) -> (PathBuf, Headless) {
    let dir = std::env::temp_dir().join(format!("orrery-kit-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("views")).unwrap();
    std::fs::write(dir.join("views/panel.tsx"), KIT).unwrap();
    let mut app = start(
        &dir,
        "views/panel.tsx",
        Arc::new(Mutex::new(Repo::default())),
    );
    app.wait_for("text:seg tree").unwrap();
    (dir, app)
}

#[test]
fn the_checkbox_says_on_off_and_some_and_a_press_asks_for_on() {
    let (dir, mut app) = kit("check");
    assert_eq!(checked(&app, "label:box on"), Some(Checked::True));
    assert_eq!(checked(&app, "label:box off"), Some(Checked::False));
    assert_eq!(checked(&app, "label:box some"), Some(Checked::Mixed));
    assert_eq!(
        checked(&app, "label:box checked"),
        Some(Checked::True),
        "`checked` still works"
    );
    assert_eq!(
        checked(&app, "label:box mixed"),
        Some(Checked::Mixed),
        "`mixed` still works"
    );
    let r = rect(&app, "label:box on");
    assert!(r.w >= 24.0 && r.h >= 24.0, "a 24-point press area: {r:?}");
    app.press("label:box press").unwrap();
    app.wait_for("text:asked true").unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_icon_switch_picks_and_says_which_is_on() {
    let (dir, mut app) = kit("seg");
    assert_eq!(checked(&app, "label:Tree"), Some(Checked::True));
    assert_eq!(checked(&app, "label:Flat"), Some(Checked::False));
    let r = rect(&app, "label:Flat");
    assert!(
        (r.w - 24.0).abs() < 0.5 && (r.h - 24.0).abs() < 0.5,
        "24 × 24: {r:?}"
    );
    app.press("label:Flat").unwrap();
    app.wait_for("text:seg flat").unwrap();
    assert_eq!(checked(&app, "label:Flat"), Some(Checked::True));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_rows_name_takes_its_git_colour_and_a_folder_the_strongest_of_what_it_holds() {
    let (dir, app) = kit("row");
    assert_eq!(colour(&app, "text:queue.ts"), CHANGE);
    let gone = app.screen().span_style("text:refunds.ts").unwrap();
    assert_eq!(gone.color, MUTED);
    assert!(
        gone.decoration.line_through,
        "a deleted name is struck through"
    );
    assert_ne!(
        colour(&app, "text:plain.ts"),
        CHANGE,
        "an unchanged name keeps the ink"
    );
    assert_eq!(
        colour(&app, "text:src"),
        ATTN,
        "a conflict is the strongest"
    );
    assert_eq!(
        colour(&app, "text:docs"),
        CHANGE,
        "a rename over a new file"
    );
    assert!(
        app.screen().shows("+5") && app.screen().shows("−2") && app.screen().shows("M"),
        "the counts and the letter"
    );
    // The checkbox moves right with its row: 14 a level, the first level's at the row's left.
    let (top, one, two) = (
        rect(&app, "label:stage plain.ts"),
        rect(&app, "label:stage refunds.ts"),
        rect(&app, "label:stage queue.ts"),
    );
    assert!(
        (one.x - top.x - 14.0).abs() < 0.5 && (two.x - top.x - 28.0).abs() < 0.5,
        "{top:?} {one:?} {two:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

// ── The Changes dialog ────────────────────────────────────────────────────────────────────────────────────────────

/// `src/q.ts` partly staged (+2 −1 unstaged, +5 −2 staged), `src/b.ts` changed, `src/i.ts` in conflict, `new.txt` new.
fn repo() -> Arc<Mutex<Repo>> {
    Arc::new(Mutex::new(Repo {
        status: "MM src/q.ts\0 M src/b.ts\0UU src/i.ts\0?? new.txt\0".to_owned(),
        numstat: "2\t1\tsrc/q.ts\x003\t0\tsrc/b.ts\0".to_owned(),
        cached: "5\t2\tsrc/q.ts\0".to_owned(),
        texts: vec![
            ("src/q.ts".to_owned(), "a\nb\nadded line\n".to_owned()),
            (
                "src/i.ts".to_owned(),
                "a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> main\nb\n".to_owned(),
            ),
        ],
        head: vec![
            ("src/q.ts".to_owned(), "a\nb\n".to_owned()),
            ("src/i.ts".to_owned(), "a\nb\n".to_owned()),
        ],
        ..Repo::default()
    }))
}

fn dialog(repo: Arc<Mutex<Repo>>) -> Headless {
    start(&changes_dir(), "views/desktop.tsx", repo)
}

/// How many times `path` was read whole.
fn whole_reads(repo: &Arc<Mutex<Repo>>, path: &str) -> usize {
    repo.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| {
            c["t"] == "view.read"
                && c["from"].is_null()
                && c["path"].as_str().is_some_and(|p| p.ends_with(path))
        })
        .count()
}

/// How many times git was asked what changed.
fn list_reads(repo: &Arc<Mutex<Repo>>) -> usize {
    repo.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| {
            c["args"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == "status"))
        })
        .count()
}

/// Whether the view ran a git call with `arg` among its arguments.
fn git_asked(repo: &Arc<Mutex<Repo>>, arg: &str) -> bool {
    repo.lock().unwrap().calls.iter().any(|c| {
        c["t"] == "view.exec"
            && c["args"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == arg))
    })
}

#[test]
fn one_tree_lists_each_changed_file_once_with_no_git_groups() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    assert!(
        app.screen().shows("+10 −3"),
        "the header sums staged and unstaged: {:?}",
        app.screen().texts()
    );
    for gone in [
        "STAGED",
        "UNSTAGED",
        "Staged",
        "Unstaged",
        "CONFLICTS",
        "Conflicts",
        "Commit",
        "Stage all",
        "Unstage all",
        "Discard",
    ] {
        assert!(
            !app.screen().shows(gone),
            "{gone}: the dialog is read-only, one list"
        );
    }
    for label in [
        "label:Stage src/q.ts",
        "label:Stage src/b.ts",
        "label:Stage src/",
        "label:Commit message",
        "label:More git",
    ] {
        assert!(
            !app.screen().matches(label).unwrap(),
            "{label}: nothing to stage or commit"
        );
    }
    let once = app
        .screen()
        .texts()
        .iter()
        .filter(|t| format!("{t}") == "q.ts")
        .count();
    assert_eq!(once, 1, "a file staged and unstaged is one row");
    assert_eq!(
        colour(&app, "text:i.ts >> nth=0"),
        ATTN,
        "a conflict keeps its colour"
    );
    assert_eq!(colour(&app, "text:b.ts"), CHANGE, "a modified file is blue");
    assert_ne!(
        colour(&app, "text:src >> nth=0"),
        CHANGE,
        "a folder is never coloured"
    );
    assert_ne!(
        colour(&app, "text:src >> nth=0"),
        ATTN,
        "a folder is never coloured"
    );
}

#[test]
fn a_file_both_staged_and_unstaged_shows_its_change_against_head() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    app.press("text:q.ts").unwrap();
    app.wait_for("text:added line").unwrap();
    assert!(
        git_asked(&repo, "HEAD:src/q.ts"),
        "the old side is HEAD's blob"
    );
    assert!(
        repo.lock()
            .unwrap()
            .calls
            .iter()
            .any(|c| c["t"] == "view.read"
                && c["path"].as_str().is_some_and(|p| p.ends_with("src/q.ts"))),
        "the new side is read from disk"
    );
}

/// One of the person's threads on `src/q.ts`, on the line `quote`, with `words`: its text and whether it was sent.
fn mark(thread: &str, quote: &str, state: &str, words: &[(&str, bool)]) -> Value {
    let you = json!({ "kind": "person", "label": "You", "face": "YO", "tone": 0 });
    let said: Vec<Value> = words
        .iter()
        .map(|(text, sent)| json!({ "by": you, "at": 1_700_000_000_000_u64, "text": text, "sent": sent }))
        .collect();
    json!({
        "thread": thread,
        "place": { "file": "src/q.ts", "lines": [3, 3], "side": "new", "quote": quote },
        "state": state, "comments": words.len(), "toSend": words.iter().filter(|w| !w.1).count(), "by": you,
        "words": said
    })
}

fn changed(app: &mut Headless, mark: Value) {
    app.send_host_event(
        "app.threads",
        json!({ "session": "s-pay", "marks": [mark], "gone": [] }),
    )
    .unwrap();
}

/// nsh draws an annotation once: what changes in its thread after that still shows, an answer, sent, resolved.
#[test]
fn a_thread_drawn_between_the_lines_shows_what_changes_in_it() {
    let repo = repo();
    repo.lock().unwrap().marks = vec![mark("th-1", "added line", "open", &[("Say why", false)])];
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    app.press("text:q.ts").unwrap();
    app.wait_for("text:Say why").unwrap();
    assert!(app.shows("to send"));
    changed(
        &mut app,
        mark(
            "th-1",
            "added line",
            "open",
            &[("Say why", true), ("Because it retries", true)],
        ),
    );
    app.wait_for("text:Because it retries").unwrap();
    app.wait_for_gone("text:to send", Duration::from_secs(2))
        .unwrap();
    changed(
        &mut app,
        mark("th-1", "added line", "resolved", &[("Say why", true)]),
    );
    app.wait_for("text:✓").unwrap();
    assert!(!app.shows("Say why"), "a resolved thread folds");
}

/// A thread whose lines are gone is counted over the diff; a press asks for the session's list.
#[test]
fn a_thread_that_stands_nowhere_now_is_counted_over_the_diff() {
    let repo = repo();
    repo.lock().unwrap().marks = vec![
        mark("th-1", "added line", "open", &[("Say why", false)]),
        mark("th-2", "vanished(now);", "open", &[("Lost", false)]),
    ];
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    app.press("text:q.ts").unwrap();
    app.wait_for("text:1 comment cannot be found here now")
        .unwrap();
    app.press("text:1 comment cannot be found here now")
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let asks: Vec<Value> = repo
        .lock()
        .unwrap()
        .calls
        .iter()
        .map(|c| c["app"].clone())
        .filter(|a| a["op"] == "threads" && a["ask"] == "open")
        .collect();
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert!(asks[0]["thread"].is_null(), "the list, not a card");
}

#[test]
fn flat_lists_each_file_with_its_folder_and_saves_the_setting() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    assert_eq!(
        checked(&app, "label:Tree"),
        Some(Checked::True),
        "Tree unless the setting says flat"
    );
    app.press("label:Flat").unwrap();
    app.wait_for("text:b.ts").unwrap();
    assert_eq!(checked(&app, "label:Flat"), Some(Checked::True));
    let saved = repo.lock().unwrap().calls.iter().any(|c| {
        c["app"]["op"] == "setSetting" && c["app"]["key"] == "list" && c["app"]["value"] == "flat"
    });
    assert!(saved, "the switch writes [extensions.changes] list");
}

#[test]
fn a_clean_folder_says_no_changes() {
    let repo = Arc::new(Mutex::new(Repo::default()));
    let mut app = dialog(repo);
    app.wait_for("text:No changes").unwrap();
}

#[test]
fn a_clean_folder_offers_refresh_and_it_reads_git_again() {
    let repo = Arc::new(Mutex::new(Repo::default()));
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:Refresh").unwrap();
    let reads = |r: &Arc<Mutex<Repo>>| {
        r.lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| {
                c["t"] == "view.exec"
                    && c["args"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|x| x == "status"))
            })
            .count()
    };
    let before = reads(&repo);
    app.press("text:Refresh").unwrap();
    app.wait_for("text:No changes").unwrap();
    for _ in 0..50 {
        if reads(&repo) > before {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(reads(&repo) > before, "Refresh runs git status again");
}

#[test]
fn a_binary_file_says_there_is_no_preview() {
    let repo = Arc::new(Mutex::new(Repo {
        status: " M logo.png\0".to_owned(),
        numstat: "-\t-\tlogo.png\0".to_owned(),
        texts: vec![("logo.png".to_owned(), "\u{0}PNG".to_owned())],
        ..Repo::default()
    }));
    let mut app = dialog(repo);
    app.wait_for("text:Binary file: no preview").unwrap();
}

#[test]
fn a_large_diff_is_folded_until_shown_anyway() {
    let repo = Arc::new(Mutex::new(Repo {
        status: " M package-lock.json\0".to_owned(),
        numstat: "4210\t3987\tpackage-lock.json\0".to_owned(),
        texts: vec![("package-lock.json".to_owned(), "{}\n".to_owned())],
        ..Repo::default()
    }));
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:Large diff: 8,197 lines changed")
        .unwrap();
    assert!(
        !repo
            .lock()
            .unwrap()
            .calls
            .iter()
            .any(|c| c["t"] == "view.read"),
        "a folded diff is never read"
    );
    app.press("text:Show anyway").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(!app.screen().shows("Show anyway"));
}

// ── Large files ───────────────────────────────────────────────────────────────────────────────────────────────────

/// `data/big.json`, a file of `size` bytes on disk with the status `xy`, one line changed.
fn big(xy: &str, size: u64) -> Repo {
    Repo {
        status: format!("{xy} data/big.json\0"),
        numstat: "1\t0\tdata/big.json\0".to_owned(),
        sizes: vec![("data/big.json".to_owned(), size)],
        ..Repo::default()
    }
}

#[test]
fn a_file_over_one_megabyte_draws_its_change() {
    let old: String = (0..60_000)
        .map(|i| format!("  \"key{i:06}\": \"value\",\n"))
        .collect();
    assert!(old.len() > 1024 * 1024);
    let mut repo = big(" M", old.len() as u64);
    repo.texts = vec![("data/big.json".to_owned(), format!("{old}last line\n"))];
    repo.head = vec![("data/big.json".to_owned(), old)];
    let mut app = dialog(Arc::new(Mutex::new(repo)));
    app.wait_for("text:last line").unwrap();
}

/// A JSON file on one line, as a build writes it. With its colours, nsh goes through every word for each word of the line,
/// and the dialog answers nothing from about 10 seconds on.
#[test]
fn a_changed_line_of_a_megabyte_is_drawn_and_the_dialog_still_answers() {
    let line = |last: u32| {
        let items: Vec<String> = (0..25_000)
            .map(|i| {
                format!(
                    "{{\"id\":{i},\"name\":\"item {i}\",\"v\":[1,2,{}]}}",
                    if i == 12_000 { last } else { 3 }
                )
            })
            .collect();
        format!("[{}]\n", items.join(","))
    };
    let (old, new) = (line(3), line(4));
    assert!(old.len() > 1024 * 1024);
    let mut repo = big(" M", new.len() as u64);
    repo.texts = vec![("data/big.json".to_owned(), new)];
    repo.head = vec![("data/big.json".to_owned(), old)];
    let repo = Arc::new(Mutex::new(repo));
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:1 change").unwrap();
    for _ in 0..100 {
        if app
            .screen()
            .texts()
            .iter()
            .any(|t| t.starts_with("[{\"id\":0,"))
        {
            break;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|t| t.starts_with("[{\"id\":0,")),
        "the line is drawn"
    );
    app.wait(Duration::from_secs(10)).unwrap();
    let before = list_reads(&repo);
    app.press("label:Refresh").unwrap();
    for _ in 0..50 {
        if list_reads(&repo) > before {
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!("the dialog does not answer");
}

#[test]
fn a_file_over_four_megabytes_draws_gits_patch_and_takes_no_comment() {
    let mut big = big(" M", 5 * 1024 * 1024);
    big.patch = "diff --git a/data/big.json b/data/big.json\n--- a/data/big.json\n+++ b/data/big.json\n@@ -9000,2 +9000,3 @@\n before\n+only in the patch\n after\n".to_owned();
    let mut mark = mark("th-1", "before", "open", &[("Say why", false)]);
    mark["place"]["file"] = json!("data/big.json");
    big.marks = vec![mark];
    let repo = Arc::new(Mutex::new(big));
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:only in the patch").unwrap();
    assert!(app.shows("9001"), "the file's own line numbers");
    app.wait_for("text:This file is 5.0 MB: its changed lines and 3 around each are shown, without comments.")
        .unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|t| t.contains("cannot be found")),
        "its comment is not lost, only not drawn"
    );
    assert_eq!(whole_reads(&repo, "data/big.json"), 0);
}

#[test]
fn a_new_file_over_four_megabytes_opens_in_files() {
    let repo = Arc::new(Mutex::new(big("??", 5 * 1024 * 1024)));
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:This new file is 5.0 MB: a file over 4 MB is not drawn here.")
        .unwrap();
    app.press("text:Open in Files").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let runs = app_runs(&repo);
    assert!(
        runs.contains("open-file") && runs.contains("C:/p/pay/data/big.json"),
        "{runs}"
    );
}

/// An app from before `readTextPart` and `DiffStay`: the view's files without what they take from a newer kit.
#[test]
fn an_older_app_draws_changes_and_says_what_a_large_file_needs() {
    let dir = std::env::temp_dir().join(format!("orrery-changes-older-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("views")).unwrap();
    for f in std::fs::read_dir(changes_dir().join("views")).unwrap() {
        let f = f.unwrap();
        let mut text = std::fs::read_to_string(f.path()).unwrap();
        for (file, own, older) in [
            (
                "changes.ts",
                "(app as { readTextPart?: typeof app.readTextPart }).readTextPart",
                "(undefined as typeof app.readTextPart | undefined)",
            ),
            ("changes.ts", "\"readTextPart\" in app", "false"),
            (
                "diffpane.tsx",
                "(kit as { DiffStay?: typeof kit.DiffStay }).DiffStay ?? DiffView",
                "DiffView",
            ),
        ] {
            if f.file_name() == file {
                assert!(text.contains(own), "{file}: {own}");
                text = text.replace(own, older);
            }
        }
        std::fs::write(dir.join("views").join(f.file_name()), text).unwrap();
    }
    let repo = Arc::new(Mutex::new(Repo {
        status: "?? data/big.json\0 M src/q.ts\0".to_owned(),
        numstat: "1\t0\tsrc/q.ts\0".to_owned(),
        texts: vec![("src/q.ts".to_owned(), "keep\nadded line\n".to_owned())],
        head: vec![("src/q.ts".to_owned(), "keep\n".to_owned())],
        sizes: vec![("data/big.json".to_owned(), 5 * 1024 * 1024)],
        ..Repo::default()
    }));
    let mut app = start(&dir, "views/desktop.tsx", Arc::clone(&repo));
    app.wait_for("text:2 changes").unwrap();
    app.press("text:big.json").unwrap();
    app.wait_for("text:This file is over 4 MB: an Orrery this old does not show its change.")
        .unwrap();
    app.wait_for("text:Update Orrery on this computer, or run git diff on it in a terminal.")
        .unwrap();
    app.press("text:q.ts").unwrap();
    app.wait_for("text:added line").unwrap();
    // New texts reach the diff drawn, with nothing to say whether they are new.
    repo.lock().unwrap().texts[0].1 = "keep\nadded lines\n".to_owned();
    app.send_host_event(
        "view.changed",
        json!({ "watch": "w-1", "path": format!("{ROOT}/src/q.ts") }),
    )
    .unwrap();
    app.wait_for("text:added lines").unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// A read of a file is dropped when the session in front is in another folder by then, also for a file of the same path.
#[test]
fn a_slow_read_does_not_draw_over_another_folders_file() {
    let repo = Arc::new(Mutex::new(Repo {
        status: " M src/q.ts\0".to_owned(),
        numstat: "1\t0\tsrc/q.ts\0".to_owned(),
        texts: vec![
            (
                "other/src/q.ts".to_owned(),
                "keep\nin the other\n".to_owned(),
            ),
            ("src/q.ts".to_owned(), "keep\nin pay\n".to_owned()),
        ],
        head: vec![("src/q.ts".to_owned(), "keep\n".to_owned())],
        slow: Duration::from_secs(1),
        ..Repo::default()
    }));
    let mut app = dialog(Arc::clone(&repo));
    for _ in 0..50 {
        if whole_reads(&repo, "pay/src/q.ts") > 0 {
            break;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    assert!(whole_reads(&repo, "pay/src/q.ts") > 0);
    app.send_host_event("app.state", state_in("C:/p/other"))
        .unwrap();
    app.wait_for("text:in the other").unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    assert!(app.shows("in the other") && !app.shows("in pay"));
}

/// The folder changes at each of an agent's saves: only the shown file's own change reads its texts again.
#[test]
fn another_files_save_reads_no_text_again_and_an_edit_with_the_same_counts_shows() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    app.press("text:q.ts").unwrap();
    app.wait_for("text:added line").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let before = whole_reads(&repo, "src/q.ts");
    let saved = |app: &mut Headless, path: &str| {
        app.send_host_event(
            "view.changed",
            json!({ "watch": "w-1", "path": format!("{ROOT}/{path}") }),
        )
        .unwrap();
        app.wait(Duration::from_millis(1800)).unwrap();
    };
    let listed = list_reads(&repo);
    saved(&mut app, "src/b.ts");
    assert!(list_reads(&repo) > listed, "the folder was read again");
    assert_eq!(whole_reads(&repo, "src/q.ts"), before);
    {
        let mut repo = repo.lock().unwrap();
        repo.written = 1;
        let text = repo
            .texts
            .iter_mut()
            .find(|(p, _)| p == "src/q.ts")
            .unwrap();
        text.1 = text.1.replace("added line", "other line");
    }
    saved(&mut app, "src/q.ts");
    app.wait_for("text:other line").unwrap();
}

// ── The place in the diff ─────────────────────────────────────────────────────────────────────────────────────────

/// 400 lines, and the same with `word 020` to `word 400` added after each 20th.
fn long(word: &str) -> (String, String) {
    let line = |i: usize| format!("line {i:03}\n");
    let old = (1..=400).map(line).collect();
    let new = (1..=400)
        .map(|i| {
            line(i)
                + &(if i % 20 == 0 {
                    format!("{word} {i:03}\n")
                } else {
                    String::new()
                })
        })
        .collect();
    (old, new)
}

/// The dialog on `src/q.ts` and `src/b.ts`, both long, scrolled down in the first; a row of it in view, as a selector.
fn scrolled() -> (Arc<Mutex<Repo>>, Headless, String) {
    let (q_old, q_new) = long("quebec");
    let (b_old, b_new) = long("bravo");
    let repo = Arc::new(Mutex::new(Repo {
        status: " M src/b.ts\0 M src/q.ts\0".to_owned(),
        numstat: "20\t0\tsrc/b.ts\x0020\t0\tsrc/q.ts\0".to_owned(),
        texts: vec![
            ("src/q.ts".to_owned(), q_new),
            ("src/b.ts".to_owned(), b_new),
        ],
        head: vec![
            ("src/q.ts".to_owned(), q_old),
            ("src/b.ts".to_owned(), b_old),
        ],
        ..Repo::default()
    }));
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:2 changes").unwrap();
    app.press("text:q.ts").unwrap();
    app.wait_for("text:quebec 020").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.wheel(
        "text:quebec 020",
        nsh_core::geometry::point(Points(0.0), Points(1500.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let row = app
        .screen()
        .texts()
        .iter()
        .map(|t| format!("text:{}", t.trim()))
        .filter(|s| s.starts_with("text:quebec "))
        .find(|s| (200.0..600.0).contains(&rect(&app, s).y))
        .unwrap_or_else(|| panic!("no added line in view: {:?}", app.screen().texts()));
    (repo, app, row)
}

#[test]
fn another_files_change_keeps_the_scroll_and_the_diff_drawn() {
    let (repo, mut app, row) = scrolled();
    let (y, node) = (rect(&app, &row).y, app.screen().id(&row).unwrap());
    repo.lock().unwrap().numstat = "27\t0\tsrc/b.ts\x0020\t0\tsrc/q.ts\0".to_owned();
    app.press("label:Refresh").unwrap();
    app.wait_for("text:+47 −0").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert_eq!(
        app.screen().id(&row).unwrap(),
        node,
        "the diff was made anew"
    );
    assert_eq!(rect(&app, &row).y, y);
}

#[test]
fn its_own_change_keeps_the_place_and_another_file_opens_at_its_top() {
    let (repo, mut app, row) = scrolled();
    let y = rect(&app, &row).y;
    {
        let mut repo = repo.lock().unwrap();
        repo.numstat = "20\t0\tsrc/b.ts\x0030\t0\tsrc/q.ts\0".to_owned();
        let fresh: String = (0..10).map(|i| format!("fresh {i}\n")).collect();
        repo.texts[0].1.insert_str(0, &fresh);
    }
    app.press("label:Refresh").unwrap();
    app.wait_for("text:+50 −0").unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    let back = rect(&app, &row).y;
    assert!((back - y).abs() < 1.0, "{row} was at {y}, is at {back}");
    // The new lines were drawn, above.
    app.wheel(
        &row,
        nsh_core::geometry::point(Points(0.0), Points(-9000.0)),
    )
    .unwrap();
    app.wait_for("text:fresh 0").unwrap();
    // The place is this file's: another one opens at its top.
    app.wheel(
        "text:fresh 0",
        nsh_core::geometry::point(Points(0.0), Points(1500.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press("text:b.ts").unwrap();
    app.wait_for("text:bravo 020").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(app.shows("bravo 020"), "{:?}", app.screen().texts());
}

/// A conflicted file is a row with `U` and its diff against HEAD, markers and all: nothing to resolve here.
#[test]
fn a_conflicted_file_is_a_row_with_u_and_its_diff() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    app.press("text:i.ts >> nth=0").unwrap();
    app.wait_for("text:theirs").unwrap();
    app.wait_for("text:U").unwrap();
    for gone in [
        "Ours",
        "Theirs",
        "Both",
        "Continue",
        "Abort",
        "Mark resolved",
    ] {
        assert!(
            !app.screen().shows(gone),
            "{gone}: the conflicts flow is gone"
        );
    }
    assert!(git_asked(&repo, "HEAD:src/i.ts"));
}

/// Many changed files in folders, as a long branch has: the dialog draws them and stays alive. `ORRERY_TEST_ROWS`
/// sets how many (plan 61, "Why Changes is slow").
#[test]
fn many_changed_files_draw_and_the_view_stays_alive() {
    let n: usize = std::env::var("ORRERY_TEST_ROWS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let mut status = String::new();
    let mut numstat = String::new();
    for i in 0..n {
        let path = format!("src/area{}/part{}/file{i}.ts", i % 12, i % 5);
        status.push_str(&format!(" M {path}\0"));
        numstat.push_str(&format!("{}\t{}\t{path}\0", i % 9 + 1, i % 4));
    }
    let repo = Arc::new(Mutex::new(Repo {
        status,
        numstat,
        ..Repo::default()
    }));
    let started = std::time::Instant::now();
    let mut app = dialog(repo);
    app.wait_for(&format!("text:{n} changes")).unwrap();
    let drawn = started.elapsed();
    app.wait(std::time::Duration::from_secs(3)).unwrap();
    assert!(app.shows(&format!("{n} changes")), "the view stopped");
    let nodes = app.screen().layout_nodes();
    eprintln!(
        "{n} files: drawn in {drawn:?}, {} views on screen, {} made in all",
        nodes.len(),
        nodes.iter().map(|v| v.id).max().unwrap_or(0)
    );
}

/// A file handed over from Files that is far down a long list: its row is scrolled into view (only the rows near
/// the view exist, so a row that shows was scrolled to), its folders opened, and it is the one picked.
#[test]
fn a_file_handed_over_far_down_the_list_is_scrolled_to() {
    let mut status = String::new();
    let mut numstat = String::new();
    for i in 0..300 {
        let path = format!("src/area{:02}/part{}/file{i:03}.ts", i % 12, i % 5);
        status.push_str(&format!(" M {path} "));
        numstat.push_str(&format!("1	0	{path} "));
    }
    // Sorted, `src/area11/part4/file299.ts` is among the last rows.
    let props = json!({ "path": format!("{ROOT}/src/area11/part4/file299.ts"), "at": 1 });
    let repo = Arc::new(Mutex::new(Repo {
        status,
        numstat,
        props,
        ..Repo::default()
    }));
    let mut app = dialog(repo);
    app.wait_for("text:300 changes").unwrap();
    app.wait_for("text:file299.ts").unwrap();
    assert!(
        !app.shows("file000.ts"),
        "the top of the list is out of view: {:?}",
        app.screen().texts().iter().take(30).collect::<Vec<_>>()
    );
}

/// What the view asked the app to run (`run(name, args)`), as text.
fn app_runs(repo: &Arc<Mutex<Repo>>) -> String {
    repo.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c["app"]["op"] == "run")
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn two_presses_only_pick_and_a_right_click_opens_the_rows_menu() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    app.press("text:b.ts").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.press("text:b.ts >> nth=0").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(
        !app_runs(&repo).contains("open-file"),
        "a second press opened the file: {}",
        app_runs(&repo)
    );
    app.right_click("text:b.ts >> nth=0").unwrap();
    for item in [
        "Open diff",
        "Open file",
        "Rename…",
        "Open in default app",
        "Show in file manager",
        "Delete",
    ] {
        app.wait_for(&format!("text:{item}"))
            .unwrap_or_else(|e| panic!("{item}: {e}"));
    }
    app.press("text:Open in default app").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let runs = app_runs(&repo);
    assert!(
        runs.contains("\"open\"") && runs.contains("C:/p/pay/src/b.ts"),
        "{runs}"
    );
    app.wait_for_gone("text:Show in file manager", Duration::from_secs(2))
        .expect("the menu closes after a pick");
}

// ── Feedback asks (board `#feedback-asks` 04): Refresh and the pane button's state ───────────────────────────────

/// What the view told its pane button (`desk.self.status`), in order.
fn statuses(repo: &Arc<Mutex<Repo>>) -> Vec<Value> {
    repo.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c["app"]["op"] == "status")
        .map(|c| c["app"]["status"].clone())
        .collect()
}

#[test]
fn refresh_reads_git_again_and_tells_the_pane_button_loading_then_the_count() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:4 changes").unwrap();
    // The first read: loading, then every changed file once, as the dialog counts them.
    assert_eq!(
        statuses(&repo),
        vec![json!({ "loading": true }), json!({ "count": 4 })]
    );
    let r = rect(&app, "label:Refresh");
    assert!(
        (r.w - 24.0).abs() < 0.5,
        "the kit's small icon button: {r:?}"
    );
    let before = repo.lock().unwrap().calls.len();
    app.press("label:Refresh").unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while statuses(&repo).len() < 4 {
        assert!(
            std::time::Instant::now() < end,
            "Refresh told nothing: {:?}",
            statuses(&repo)
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
    assert_eq!(
        statuses(&repo)[2..],
        [json!({ "loading": true }), json!({ "count": 4 })]
    );
    let after = repo.lock().unwrap().calls[before..].to_vec();
    assert!(
        after.iter().any(|c| c["t"] == "view.exec"
            && c["args"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == "status"))),
        "git was read again"
    );
    assert!(
        !after.iter().any(|c| c["t"] == "view.write"),
        "Refresh only reads"
    );
}

const ASKS: &str = r#"import { Tab, Tabs, Text, View, signal } from "@getorrery/app/ui";
import { notify } from "@getorrery/app";
export default function Panel() {
  const ran = signal(0);
  notify("Deleted note Release checklist", { action: { label: "Undo", run: () => (ran.set(ran() + 1), "Note restored") } });
  return (
    <View>
      <Tabs>
        <Tab title="Notes" on count={3} />
        <Tab title="Progress" count={0} />
        <Tab title="Done" count={120} />
      </Tabs>
      <Text>{`ran ${ran()}`}</Text>
    </View>
  );
}
"#;

/// Feedback asks 02 and 03 in a view of their own: the kit `Tab`'s count, and a notice's action run by its view.
fn asks() -> (PathBuf, Arc<Mutex<Repo>>, Headless) {
    let dir = std::env::temp_dir().join(format!("orrery-kit-asks-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("views")).unwrap();
    std::fs::write(dir.join("views/panel.tsx"), ASKS).unwrap();
    let repo = Arc::new(Mutex::new(Repo::default()));
    let mut app = start(&dir, "views/panel.tsx", Arc::clone(&repo));
    app.wait_for("text:ran 0").unwrap();
    (dir, repo, app)
}

#[test]
fn a_tab_count_is_a_muted_badge_hidden_at_0_and_99_plus_past_99() {
    let (dir, _, app) = asks();
    let texts = app.screen().texts();
    let has = |t: &str| texts.iter().any(|x| x.trim() == t);
    assert!(has("3"), "Notes counts 3: {texts:?}");
    assert!(has("99+"), "past 99 reads 99+: {texts:?}");
    assert!(!has("0"), "0 shows nothing: {texts:?}");
    assert!(!has("120"), "never the raw number past 99: {texts:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_notice_action_stays_in_its_view_and_runs_when_the_host_routes_the_press_back() {
    let (dir, repo, mut app) = asks();
    let asked = repo
        .lock()
        .unwrap()
        .calls
        .iter()
        .find(|c| c["app"]["op"] == "notify")
        .cloned()
        .expect("the notice was sent");
    // Only its label and the view's own id cross: never the code.
    assert_eq!(asked["app"]["action"]["label"], "Undo");
    let id = asked["app"]["action"]["id"]
        .as_str()
        .expect("an id")
        .to_owned();
    assert_eq!(
        asked["app"]["action"].as_object().unwrap().len(),
        2,
        "label and id only: {asked}"
    );
    // A made-up id runs nothing.
    app.send_host_event("notice.action", json!({ "id": "nobody" }))
        .unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert!(app.screen().shows("ran 0"));
    app.send_host_event("notice.action", json!({ "id": id }))
        .unwrap();
    app.wait_for("text:ran 1").unwrap();
    // What `run` returned is said in its place.
    let said = repo
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c["app"]["op"] == "notify")
        .count();
    assert_eq!(said, 2, "the result said as a notice");
    // Pressed once: a second press of the same id runs nothing.
    app.send_host_event("notice.action", json!({ "id": id }))
        .unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert!(app.screen().shows("ran 1"));
    let _ = std::fs::remove_dir_all(dir);
}

// ── The list changes while it is shown ────────────────────────────────────────────────────────────────────────────

/// Twenty folders of five files, without the ones in `gone`, each file's added lines `lines` (0: a new file).
fn many(gone: &[usize], lines: usize) -> (String, String, Vec<String>) {
    let (mut status, mut numstat, mut rows) = (String::new(), String::new(), Vec::new());
    for d in 0..20 {
        let files: Vec<usize> = (0..5).filter(|f| !gone.contains(&(d * 5 + f))).collect();
        if !files.is_empty() {
            rows.push(format!("d{d:02} {}", files.len()));
        }
        for f in files {
            // A file's own count changes with `lines`; every fourth one is new, with none.
            if (d + f) % 4 == 0 {
                status.push_str(&format!("?? d{d:02}/f{d:02}{f}.rs\0"));
                rows.push(format!("f{d:02}{f}.rs A"));
            } else {
                let add = d * 5 + f + lines;
                status.push_str(&format!(" M d{d:02}/f{d:02}{f}.rs\0"));
                numstat.push_str(&format!("{add}\t0\td{d:02}/f{d:02}{f}.rs\0"));
                rows.push(format!("f{d:02}{f}.rs +{add} M"));
            }
        }
    }
    (status, numstat, rows)
}

/// The changed files' list, by its scroll view, and what each 22-point row in view draws: its texts, left to right.
fn list_rows(app: &Headless) -> (String, Vec<String>) {
    let nodes = app.screen().layout_nodes();
    let list = nodes
        .iter()
        .find(|n| {
            n.scroll
                .as_ref()
                .and_then(|s| s.content_size)
                .is_some_and(|c| c.height > n.bounds.size.height)
                && n.bounds.origin.x.0 < 10.0
        })
        .expect("the list scrolls");
    let (top, foot) = (
        list.bounds.origin.y.0,
        list.bounds.origin.y.0 + list.bounds.size.height.0,
    );
    let right = list.bounds.size.width.0;
    let mut texts: Vec<(f32, f32, String)> = nodes
        .iter()
        .filter(|n| !n.hidden && n.bounds.origin.x.0 < right && n.bounds.size.width.0 > 0.0)
        .filter_map(|n| {
            let y = n.bounds.origin.y.0 + n.bounds.size.height.0 / 2.0;
            let t = n.text.as_ref()?.text.text.clone();
            (y > top + 22.0 && y < foot - 22.0 && !t.is_empty()).then_some((
                y,
                n.bounds.origin.x.0,
                t,
            ))
        })
        .collect();
    texts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut rows: Vec<(f32, Vec<String>)> = Vec::new();
    for (y, _, t) in texts {
        match rows.last_mut() {
            Some((at, row)) if y - *at < 11.0 => row.push(t),
            _ => rows.push((y, vec![t])),
        }
    }
    (
        format!("view:{}", list.id),
        rows.into_iter().map(|(_, r)| r.join(" ")).collect(),
    )
}

#[test]
fn a_list_that_changes_while_scrolled_draws_every_row_whole() {
    let (status, numstat, mut all) = many(&[], 1);
    let repo = Arc::new(Mutex::new(Repo {
        status,
        numstat,
        ..Repo::default()
    }));
    let mut app = dialog(Arc::clone(&repo));
    // As the window runs it: views out of sight are made over the next frames (a test makes them all at once).
    app.engine().control().set_content_culling(true);
    app.wait_for("text:100 changes").unwrap();
    let whole = |app: &Headless, all: &[String], step: &str| {
        let (_, drawn) = list_rows(app);
        assert!(drawn.len() > 15, "{step}: {drawn:?}");
        let from = all.iter().position(|r| *r == drawn[0]);
        let want = from.map(|i| &all[i..(i + drawn.len()).min(all.len())]);
        assert_eq!(
            want,
            Some(&drawn[..]),
            "{step}: a row draws all it holds, and none is skipped"
        );
    };
    whole(&app, &all, "first");
    for step in 0..24_usize {
        let (list, _) = list_rows(&app);
        let by = [300.0, 700.0, -400.0, 250.0][step % 4];
        let _ = app.scroll(&list, Points(by)); // At an end already: it stays.
        // Files come and go in the folders in view and out of it, and some counts change.
        let gone: Vec<usize> = (0..100)
            .filter(|i| (i * 7 + step * 13) % 11 < step % 5)
            .collect();
        let (status, numstat, rows) = many(&gone, 1 + step / 3);
        all = rows;
        let reads = list_reads(&repo);
        {
            let mut r = repo.lock().unwrap();
            (r.status, r.numstat) = (status, numstat);
        }
        app.press_key("r").unwrap();
        if step % 3 == 0 {
            // No session in front for a moment, twice, the second time before the rows out of sight are made.
            for ms in [40, step as u64 * 2] {
                let mut none = state_in(ROOT);
                none["focused"] = Value::Null;
                app.host().send("app.state", none).unwrap();
                app.wait(Duration::from_millis(20)).unwrap();
                app.host().send("app.state", state_in(ROOT)).unwrap();
                app.wait(Duration::from_millis(ms)).unwrap();
            }
        }
        if step % 2 == 0 {
            let _ = app.scroll(&list, Points(-by / 2.0)); // As the answer comes.
        }
        for _ in 0..50 {
            if list_reads(&repo) > reads {
                break;
            }
            app.wait(Duration::from_millis(20)).unwrap();
        }
        // Read and shown again, then the rows out of sight made.
        app.wait_for(&format!("text:{} changes", 100 - gone.len()))
            .unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
        whole(&app, &all, &format!("step {step}"));
    }
}
