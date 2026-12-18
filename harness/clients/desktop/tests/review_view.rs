//! Review's desktop view (`extensions/views/review/views/desktop.tsx`, chosen by `panel.tsx` when `desktop` is set),
//! headless with the desktop's params: the list from `git diff HEAD -M --numstat -z`, a file's patch read only when it
//! is shown, cached per path and dropped on `r`. git's answers come from a fake repository.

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
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true }, "settings": {}, "shared": {} })),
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
