//! Review's desktop view (`extensions/views/review/views/desktop.tsx`, chosen by `panel.tsx` when `desktop` is set),
//! headless with the desktop's params: the list from `git diff HEAD -M --numstat -z`, a file's patch read only when it
//! is shown, cached per path and dropped on `r`. git's answers come from a fake repository. Its comments are the app's
//! threads (decision 0217), drawn between the lines.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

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
}

const ROOT: &str = "C:/p/pay";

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

fn start(repo: Arc<Mutex<Repo>>) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let tab = json!({ "terminal": "t-01", "name": "pay", "command": "claude", "cwd": ROOT, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "branch": "main" });
    let app = Arc::clone(&repo);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        if d["op"] == "threads" {
            let mut repo = app.lock().unwrap();
            repo.threads.push(d.clone());
            let answer = if d["ask"] == "of" { json!({ "session": d["session"], "marks": repo.marks }) } else { json!({}) };
            drop(repo);
            return call.resolve(answer);
        }
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true }, "settings": {}, "shared": {}, "desk": { "folders": [], "tabs": [], "panes": [], "sessions": [{ "id": "pay", "sessionId": "s-pay", "name": "pay", "dir": ROOT, "machine": orrery_app::machines::LOCAL, "running": true }] } })),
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
                        ok(&paths.iter().map(|p| patch(p)).collect::<String>())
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
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/review");
    let bundle = orrery_app::bundles::view(&dir, "views/panel.tsx").expect("the view compiles");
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
