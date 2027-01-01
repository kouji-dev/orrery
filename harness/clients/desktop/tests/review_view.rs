//! Review's desktop view (`extensions/views/review/views/desktop.tsx`, chosen by `panel.tsx` when `desktop` is set),
//! headless with the desktop's params: the list from `git diff HEAD -M --numstat -z`, a file's patch read only when it
//! is shown, cached per path and dropped on `r`. git's answers come from a fake repository. Its comments are the app's
//! threads (decision 0217), drawn between the lines.

use crate::common;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::rect;
use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// git's numstat (`-z`), the untracked files, the paths whose next patch read fails, and every `view.exec`'s args.
#[derive(Default)]
struct Repo {
    numstat: String,
    untracked: String,
    fail_once: Vec<String>,
    execs: Vec<Vec<String>>,
    /// What `threads.of` lists, and every `threads` call.
    marks: Vec<Value>,
    threads: Vec<Value>,
    /// Pictures the view asked its node for.
    images: usize,
    /// A file's patch when it is not `patch()`'s, and the same with every line of the file.
    patches: Vec<(String, String)>,
    whole: Vec<(String, String)>,
}

const ROOT: &str = "C:/p/pay";

/// The app's state: a session of this folder in front.
fn state_in(cwd: &str) -> Value {
    let tab = json!({ "terminal": "t-01", "name": "pay", "command": "claude", "cwd": cwd, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "branch": "main" });
    json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true }, "settings": {}, "shared": {}, "desk": { "folders": [], "tabs": [], "panes": [], "sessions": [{ "id": "pay", "sessionId": "s-pay", "name": "pay", "dir": cwd, "machine": orrery_app::machines::LOCAL, "running": true }] } })
}

/// A file's patch as `git diff HEAD -M -- <path>` prints it: one added line, `changed_<file stem>`.
fn patch(path: &str) -> String {
    let stem = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .split('.')
        .next()
        .unwrap_or_default();
    format!(
        "diff --git a/{path} b/{path}\nindex 1111111..2222222 100644\n--- a/{path}\n+++ b/{path}\n@@ -1 +1,2 @@\n keep\n+changed_{stem}\n"
    )
}

fn review_dir() -> PathBuf {
    common::here().join("../../extensions/views/review")
}

fn start(repo: Arc<Mutex<Repo>>) -> Headless {
    start_from(&review_dir(), repo)
}

fn start_from(dir: &Path, repo: Arc<Mutex<Repo>>) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let app = Arc::clone(&repo);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        if d["op"] == "threads" {
            let mut repo = app.lock().unwrap();
            repo.threads.push(d.clone());
            let answer = if d["ask"] == "of" {
                json!({ "session": d["session"], "marks": repo.marks })
            } else {
                json!({})
            };
            drop(repo);
            return call.resolve(answer);
        }
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(state_in(ROOT)),
            "props" => call.resolve(json!({})),
            _ => call.resolve(Value::Null),
        }
    });
    channel.handle("orrery.view", move |call| {
        let r = call.data().clone();
        let ok = |out: &str| json!({ "code": 0, "stdout": out, "stderr": "", "truncated": false });
        let answer = match r["t"].as_str().unwrap_or_default() {
            "view.exec" => {
                let args: Vec<String> = r["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect();
                let mut repo = repo.lock().unwrap();
                repo.execs.push(args.clone());
                if args.iter().any(|a| a == "--numstat") {
                    ok(&repo.numstat)
                } else if args.first().map(String::as_str) == Some("ls-files") {
                    ok(&repo.untracked)
                } else if let Some(i) = args.iter().position(|a| a == "--") {
                    let paths = &args[i + 1..];
                    if let Some(k) = repo.fail_once.iter().position(|p| paths.contains(p)) {
                        repo.fail_once.remove(k);
                        json!({ "code": 1, "stdout": "", "stderr": "fatal: bad object 2222222\n", "truncated": false })
                    } else {
                        let own = if args.iter().any(|a| a == "-U1000000") { &repo.whole } else { &repo.patches };
                        ok(&paths.iter().map(|p| own.iter().find(|(k, _)| k == p).map_or_else(|| patch(p), |(_, t)| t.clone())).collect::<String>())
                    }
                } else {
                    ok("")
                }
            }
            "view.image" => {
                repo.lock().unwrap().images += 1;
                Value::Null
            }
            "view.list" => json!({ "entries": [] }),
            "view.watch" => json!({ "watch": "w-1" }),
            _ => Value::Null,
        };
        call.resolve(answer);
    });
    let bundle = orrery_app::bundles::view(dir, "views/panel.tsx").expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(1100.0), Points(700.0));
    Headless::start(config).expect("the view starts")
}

fn repo(numstat: &str) -> Arc<Mutex<Repo>> {
    Arc::new(Mutex::new(Repo {
        numstat: numstat.to_owned(),
        ..Repo::default()
    }))
}

/// The paths of every patch read (`… -- <paths>`), in order.
fn patch_reads(repo: &Arc<Mutex<Repo>>) -> Vec<Vec<String>> {
    let repo = repo.lock().unwrap();
    repo.execs
        .iter()
        .filter_map(|a| {
            a.iter()
                .position(|x| x == "--")
                .map(|i| a[i + 1..].to_vec())
        })
        .collect()
}

fn list_reads(repo: &Arc<Mutex<Repo>>) -> usize {
    repo.lock()
        .unwrap()
        .execs
        .iter()
        .filter(|a| a.iter().any(|x| x == "--numstat"))
        .count()
}

/// Waits until a text on screen contains `part` (the diff's lines are spans: their exact split is the DiffView's).
fn wait_containing(app: &mut Headless, part: &str) {
    for _ in 0..50 {
        if app.screen().texts().iter().any(|t| t.contains(part)) {
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!("no text contains {part:?}: {:?}", app.screen().texts());
}

const THREE: &str = "5\t2\tsrc/a.ts\x003\t0\tsrc/b.ts\x000\t4\tlib/c.ts\0";

#[test]
fn the_list_shows_every_changed_file_with_its_counts_and_only_the_shown_files_patch_is_read() {
    let repo = repo(THREE);
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:a.ts").unwrap();
    // A row's counts are one text.
    for t in ["b.ts", "c.ts", "+5 −2", "+3", "−4"] {
        assert!(
            app.screen().texts().iter().any(|x| x.trim() == t),
            "{t} on screen: {:?}",
            app.screen().texts()
        );
    }
    wait_containing(&mut app, "changed_a");
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(
        patch_reads(&repo),
        vec![vec!["src/a.ts".to_owned()]],
        "only the shown file's patch"
    );
    assert_eq!(list_reads(&repo), 1);
}

#[test]
fn another_file_reads_one_patch_the_first_again_none_and_r_reads_the_list_and_the_shown_patch() {
    let repo = repo(THREE);
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:a.ts").unwrap();
    wait_containing(&mut app, "changed_a");

    app.press("text:b.ts").unwrap();
    wait_containing(&mut app, "changed_b");
    assert_eq!(patch_reads(&repo).len(), 2);
    assert_eq!(patch_reads(&repo)[1], vec!["src/b.ts".to_owned()]);

    app.press("text:a.ts").unwrap();
    wait_containing(&mut app, "changed_a");
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(
        patch_reads(&repo).len(),
        2,
        "a.ts came from the cache: {:?}",
        patch_reads(&repo)
    );

    app.press_key("r").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    wait_containing(&mut app, "changed_a");
    assert_eq!(list_reads(&repo), 2, "r reads the list again");
    let reads = patch_reads(&repo);
    assert_eq!(
        reads.len(),
        3,
        "r reads the shown file's patch again: {reads:?}"
    );
    assert_eq!(reads[2], vec!["src/a.ts".to_owned()]);
}

#[test]
fn a_failed_patch_read_says_why_and_the_fix_and_read_again_shows_the_diff() {
    let repo = repo(THREE);
    repo.lock().unwrap().fail_once = vec!["src/a.ts".to_owned()];
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:fatal: bad object 2222222").unwrap();
    // git's own failure: the fix is failure()'s generic one in review.ts.
    app.wait_for("text:Fix what git says, then press r.")
        .unwrap();
    app.press("text:Try again").unwrap();
    wait_containing(&mut app, "changed_a");
    assert!(
        !app.shows("fatal: bad object 2222222"),
        "the notice is gone"
    );
    assert_eq!(patch_reads(&repo).len(), 2);
}

/// 300 changed files in folders: drawn fast, one patch read, and nothing made while idle.
#[test]
fn many_changed_files_draw_fast_read_one_patch_and_make_nothing_while_idle() {
    let n = 300;
    let mut numstat = String::new();
    for i in 0..n {
        numstat.push_str(&format!(
            "{}\t{}\tsrc/area{}/part{}/file{i}.ts\0",
            i % 9 + 1,
            i % 4,
            i % 12,
            i % 5
        ));
    }
    let repo = repo(&numstat);
    let started = Instant::now();
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:file0.ts").unwrap();
    let drawn = started.elapsed();
    wait_containing(&mut app, "changed_file0");
    assert!(drawn < Duration::from_secs(5), "drawn in {drawn:?}");
    assert!(patch_reads(&repo).len() <= 1, "{:?}", patch_reads(&repo));
    // The windowed list measures its rows and fills its overscan after the first draw: let it settle.
    app.wait(Duration::from_millis(1500)).unwrap();
    let before = app
        .screen()
        .layout_nodes()
        .iter()
        .map(|v| v.id)
        .max()
        .unwrap_or(0);
    app.wait(Duration::from_secs(3)).unwrap();
    let nodes = app.screen().layout_nodes();
    let after = nodes.iter().map(|v| v.id).max().unwrap_or(0);
    eprintln!(
        "{n} files: drawn in {drawn:?}, {} views on screen, {after} made in all ({before} before idle)",
        nodes.len()
    );
    assert!(
        after <= before,
        "views made while idle: {before} -> {after}"
    );
    assert!(app.shows("file0.ts"), "the view stopped");
}

/// A thread shows between the lines, under the line its text is on now, from one more read of git: the file whole.
/// Another file, with no thread, reads its patch only. Reply opens the app's card; Review has no list of its own.
#[test]
fn a_thread_is_drawn_between_the_lines_and_only_its_file_is_read_whole() {
    let you = json!({ "kind": "person", "label": "You", "face": "YO", "tone": 0 });
    let repo = repo(THREE);
    repo.lock().unwrap().marks = vec![json!({
        "thread": "th-1",
        "place": { "file": "src/a.ts", "lines": [9, 9], "side": "new", "quote": "changed_a", "before": "keep" },
        "state": "open", "comments": 1, "toSend": 1, "by": you,
        "words": [{ "by": you, "at": 1_700_000_000_000_u64, "text": "Say why", "sent": false }]
    })];
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:Say why").unwrap();
    assert!(app.shows("moved from line 9"));
    assert!(!app.shows("Feedback"));
    let whole = |repo: &Arc<Mutex<Repo>>| {
        repo.lock()
            .unwrap()
            .execs
            .iter()
            .filter(|a| a.iter().any(|x| x == "-U1000000"))
            .count()
    };
    assert_eq!(whole(&repo), 1);
    app.press("text:Reply").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let asks = repo.lock().unwrap().threads.clone();
    assert_eq!(
        asks.iter().map(|a| &a["ask"]).collect::<Vec<_>>(),
        vec!["of", "open"],
        "asked once, then opened"
    );
    assert_eq!(asks[1]["thread"], "th-1");
    assert_eq!(asks[1]["session"], "s-pay");

    app.press("text:b.ts").unwrap();
    wait_containing(&mut app, "changed_b");
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(whole(&repo), 1, "no thread on b.ts: not read whole");
}

/// One of the person's threads on `src/a.ts`, on the line `quote`, with `words`: its text and whether it was sent.
fn mark(thread: &str, quote: &str, state: &str, words: &[(&str, bool)]) -> Value {
    let you = json!({ "kind": "person", "label": "You", "face": "YO", "tone": 0 });
    let said: Vec<Value> = words
        .iter()
        .map(|(text, sent)| json!({ "by": you, "at": 1_700_000_000_000_u64, "text": text, "sent": sent }))
        .collect();
    json!({
        "thread": thread,
        "place": { "file": "src/a.ts", "lines": [2, 2], "side": "new", "quote": quote },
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
    let repo = repo(THREE);
    repo.lock().unwrap().marks = vec![mark("th-1", "changed_a", "open", &[("Say why", false)])];
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:Say why").unwrap();
    assert!(app.shows("to send"));
    changed(
        &mut app,
        mark(
            "th-1",
            "changed_a",
            "open",
            &[("Say why", true), ("Because it retries", true)],
        ),
    );
    app.wait_for("text:Because it retries").unwrap();
    app.wait_for_gone("text:to send", Duration::from_secs(2))
        .unwrap();
    changed(
        &mut app,
        mark("th-1", "changed_a", "resolved", &[("Say why", true)]),
    );
    app.wait_for("text:✓").unwrap();
    assert!(!app.shows("Say why"), "a resolved thread folds");
}

/// An agent's words are letters, and a long answer does not push the diff out of the window: More opens the card.
#[test]
fn an_agents_long_answer_shows_its_first_lines_between_the_lines() {
    let repo = repo(THREE);
    let mut m = mark(
        "th-1",
        "changed_a",
        "open",
        &[("Say why", true), ("", true)],
    );
    let long: String = (1..=400).map(|i| format!("**reason** {i}\n")).collect();
    m["words"][1] = json!({
        "by": { "kind": "agent", "label": "pay", "face": "C", "tone": 2 },
        "at": 1_700_000_000_000_u64, "text": long, "sent": false, "done": true
    });
    repo.lock().unwrap().marks = vec![m];
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:agent").unwrap();
    assert!(app.shows("**reason** 6"), "{:?}", app.screen().texts());
    assert!(!app.shows("**reason** 7"));
    assert!(app.shows("says it is done"));
    assert!(!app.shows("to send"), "its words need no sending");
    let (first, reply) = (rect(&app, "text:Say why"), rect(&app, "text:Reply"));
    assert!(reply.y - first.y < 400.0, "{first:?} to {reply:?}");
    app.press("text:More").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let asks = repo.lock().unwrap().threads.clone();
    assert_eq!(
        (
            &asks.last().unwrap()["ask"],
            &asks.last().unwrap()["thread"]
        ),
        (&json!("open"), &json!("th-1"))
    );
}

// ── The place in the diff ─────────────────────────────────────────────────────────────────────────────────────────

/// The patch of a file of 400 lines with `word 020` to `word 380` added after each 20th, a hunk each, and with `fresh`
/// lines added at its top; then the same with every line of the file.
fn long(path: &str, word: &str, fresh: usize) -> (String, String) {
    let head = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n");
    let line = |i: usize| format!(" line {i:03}\n");
    let top: String = (0..fresh).map(|i| format!("+fresh {i}\n")).collect();
    let mut hunks = String::new();
    if fresh > 0 {
        hunks += &format!("@@ -1,3 +1,{} @@\n{top}", fresh + 3);
        hunks.extend((1..=3).map(line));
    }
    let mut whole = format!("@@ -1,400 +1,{} @@\n{top}", 400 + 19 + fresh);
    for i in 1..=400 {
        whole += &line(i);
        if i % 20 == 0 && i < 400 {
            let added = format!("+{word} {i:03}\n");
            whole += &added;
            let start = i - 2;
            hunks += &format!("@@ -{start},6 +{},7 @@\n", start + fresh + i / 20 - 1);
            hunks.extend((start..=i).map(line));
            hunks += &added;
            hunks.extend((i + 1..=i + 3).map(line));
        }
    }
    (format!("{head}{hunks}"), format!("{head}{whole}"))
}

/// Review on `src/a.ts` and `src/b.ts`, both long, scrolled down in the first; a row of it in view, as a selector.
fn scrolled() -> (Arc<Mutex<Repo>>, Headless, String) {
    let repo = repo("19\t0\tsrc/a.ts\x0019\t0\tsrc/b.ts\0");
    repo.lock().unwrap().patches = vec![
        ("src/a.ts".to_owned(), long("src/a.ts", "alpha", 0).0),
        ("src/b.ts".to_owned(), long("src/b.ts", "bravo", 0).0),
    ];
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:alpha 020").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.wheel(
        "text:alpha 020",
        nsh_core::geometry::point(Points(0.0), Points(1500.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let row = app
        .screen()
        .texts()
        .iter()
        .map(|t| format!("text:{}", t.trim()))
        .filter(|s| s.starts_with("text:alpha "))
        .find(|s| (200.0..600.0).contains(&rect(&app, s).y))
        .unwrap_or_else(|| panic!("no added line in view: {:?}", app.screen().texts()));
    (repo, app, row)
}

#[test]
fn another_files_change_keeps_the_scroll_and_the_diff_drawn() {
    let (repo, mut app, row) = scrolled();
    let (y, node) = (rect(&app, &row).y, app.screen().id(&row).unwrap());
    repo.lock().unwrap().numstat = "19\t0\tsrc/a.ts\x0026\t0\tsrc/b.ts\0".to_owned();
    app.press_key("r").unwrap();
    app.wait_for("text:+26").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert_eq!(
        app.screen().id(&row).unwrap(),
        node,
        "the diff was made anew"
    );
    assert_eq!(rect(&app, &row).y, y);
}

#[test]
fn its_own_change_keeps_the_place() {
    let (repo, mut app, row) = scrolled();
    let y = rect(&app, &row).y;
    {
        let mut repo = repo.lock().unwrap();
        repo.numstat = "29\t0\tsrc/a.ts\x0019\t0\tsrc/b.ts\0".to_owned();
        repo.patches[0].1 = long("src/a.ts", "alpha", 10).0;
    }
    app.press_key("r").unwrap();
    app.wait_for("text:+29").unwrap();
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
}

/// Two sessions with a change in a file of the same path: the second one's is another file, read from its top.
#[test]
fn another_sessions_file_of_the_same_path_opens_at_its_top() {
    let (repo, mut app, row) = scrolled();
    repo.lock().unwrap().patches[0].1 = long("src/a.ts", "charlie", 0).0;
    app.send_host_event("app.state", state_in("C:/p/other"))
        .unwrap();
    app.wait_for("text:charlie 020").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(app.shows("charlie 020"), "{:?}", app.screen().texts());
    assert!(app.screen().id(&row).is_err(), "the other session's patch");
}

/// nsh draws nothing of a patch cut in a hunk, and says nothing: the pane says it.
#[test]
fn a_patch_cut_short_says_so() {
    let repo = repo(THREE);
    repo.lock().unwrap().patches = vec![(
        "src/a.ts".to_owned(),
        "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1,9 +1,9 @@\n one\n"
            .to_owned(),
    )];
    let mut app = start(Arc::clone(&repo));
    wait_containing(&mut app, "cannot be read whole here");
}

/// nsh counts a patch's lines through its hunks: a thread in the second one stands under its own line all the same.
#[test]
fn a_thread_in_a_later_hunk_stands_under_its_line() {
    let repo = repo("19\t0\tsrc/a.ts\0");
    let (patch, whole) = long("src/a.ts", "alpha", 0);
    {
        let mut repo = repo.lock().unwrap();
        repo.patches = vec![("src/a.ts".to_owned(), patch)];
        repo.whole = vec![("src/a.ts".to_owned(), whole)];
        let mut mark = mark("th-1", "alpha 040", "open", &[("Say why", false)]);
        // 40 lines of the file and the one added before it.
        mark["place"]["lines"] = json!([42, 42]);
        repo.marks = vec![mark];
    }
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:Say why").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let y = |s: &str| rect(&app, s).y;
    assert!(
        y("text:alpha 040") < y("text:Say why") && y("text:Say why") < y("text:line 041"),
        "{:?}",
        app.screen().texts()
    );
}

/// Review in an app from before its comments (decision 0217): the view's files, without `threads` and `DiffStay`.
#[test]
fn a_draft_keeps_its_field_and_its_words_while_it_is_typed_and_when_its_line_leaves_the_diff() {
    let dir = std::env::temp_dir().join(format!("orrery-review-queue-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("views")).unwrap();
    for f in std::fs::read_dir(review_dir().join("views")).unwrap() {
        let f = f.unwrap();
        let text = std::fs::read_to_string(f.path()).unwrap();
        let own = "export const threads = (app as { threads?: typeof app.threads }).threads;";
        assert_eq!(text.contains(own), f.file_name() == "review.ts");
        let text = text.replace(
            own,
            "export const threads = undefined as typeof app.threads | undefined;",
        );
        let stay = "(kit as { DiffStay?: typeof kit.DiffStay }).DiffStay ?? DiffView";
        assert_eq!(text.contains(stay), f.file_name() == "desktop.tsx");
        let text = text.replace(stay, "DiffView");
        std::fs::write(dir.join("views").join(f.file_name()), text).unwrap();
    }
    let repo = repo("1\t0\tsrc/a.ts\0");
    repo.lock().unwrap().patches = vec![(
        "src/a.ts".to_owned(),
        "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1,2 +1,2 @@\n one\n two\n@@ -700,1 +700,2 @@\n keep\n+changed_a\n".to_owned(),
    )];
    let mut app = start_from(&dir, Arc::clone(&repo));
    app.wait_for("text:changed_a").unwrap();
    app.press("text:701").unwrap();
    // The file's line, not the diff's count of it.
    app.wait_for("text:Comment on line 701").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let diff = app.screen().id("text:changed_a").unwrap();
    let field = app.screen().id("text:Comment on line 701").unwrap();
    app.type_text("text:Comment on line 701", "Say why")
        .unwrap();
    app.wait_for("text:Say why").unwrap();
    assert_eq!(app.screen().id("text:changed_a").unwrap(), diff);
    assert_eq!(app.screen().id("text:Say why").unwrap(), field);
    // The agent takes that change back while the comment is typed.
    repo.lock().unwrap().patches[0].1 = "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1,2 +1,3 @@\n one\n two\n+three\n".to_owned();
    app.send_host_event(
        "view.changed",
        json!({ "watch": "w-1", "path": format!("{ROOT}/src/a.ts") }),
    )
    .unwrap();
    app.wait_for("text:three").unwrap();
    wait_containing(&mut app, "this line is not in its diff now");
    app.wait_for("text:Say why").unwrap();
    app.press("text:Comment").unwrap();
    app.wait_for("text:Review · 1 comment in 1 file").unwrap();
    // It quotes the line it was begun on.
    app.wait_for("text:“changed_a”").unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// Threads whose lines are gone are counted over the diff, open ones only; a press asks for the session's list.
#[test]
fn threads_that_stand_nowhere_now_are_counted_over_the_diff() {
    let repo = repo(THREE);
    repo.lock().unwrap().marks = vec![
        mark("th-1", "changed_a", "open", &[("Say why", false)]),
        mark("th-2", "vanished(now);", "open", &[("Lost one", false)]),
        mark("th-3", "nowhere(now);", "open", &[("Lost two", false)]),
        mark("th-4", "nothing(now);", "resolved", &[("Done", true)]),
    ];
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:2 comments cannot be found here now")
        .unwrap();
    app.press("text:2 comments cannot be found here now")
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let asks = repo.lock().unwrap().threads.clone();
    let open = asks.last().unwrap();
    assert_eq!(
        (&open["ask"], &open["session"]),
        (&json!("open"), &json!("s-pay"))
    );
    assert!(open["thread"].is_null(), "the list, not a card: {open}");
    // Found again: nothing is said.
    for id in ["th-2", "th-3"] {
        changed(&mut app, mark(id, "changed_a", "open", &[("Here", false)]));
    }
    app.wait_for_gone(
        "text:2 comments cannot be found here now",
        Duration::from_secs(2),
    )
    .unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|t| t.contains("cannot be found"))
    );
}

/// A comment's words can come from an agent: a picture in them is its words, asked of nobody.
#[test]
fn a_picture_in_a_comment_asks_for_nothing() {
    let repo = repo(THREE);
    let text = "![the shot](https://example.invalid/a.png)\n\n![the file](C:/p/pay/a.png)";
    repo.lock().unwrap().marks = vec![mark("th-1", "changed_a", "open", &[(text, false)])];
    let mut app = start(Arc::clone(&repo));
    // A picture that is drawn has no text of its own: its name shows only in its place.
    app.wait_for("text:the shot").unwrap();
    app.wait_for("text:the file").unwrap();
    assert_eq!(app.screen().count("id:md-image").unwrap(), 0);
    assert_eq!(repo.lock().unwrap().images, 0);
}

#[test]
fn a_binary_file_reads_no_patch_and_says_there_are_no_lines() {
    let repo = repo("-\t-\tassets/logo.png\0");
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:Binary file: no lines to show.").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(patch_reads(&repo).is_empty(), "{:?}", patch_reads(&repo));
}

#[test]
fn an_empty_range_says_no_changes() {
    let repo = repo("");
    let mut app = start(Arc::clone(&repo));
    app.wait_for("text:No changes since the last commit.")
        .unwrap();
    assert!(patch_reads(&repo).is_empty());
}
