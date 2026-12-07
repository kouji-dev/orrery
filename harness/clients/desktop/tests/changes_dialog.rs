//! The kit's checkbox, icon switch and git-coloured tree row (`app/ui/sdk/ui.tsx`), and the Changes dialog
//! (`extensions/examples/changes/views/desktop.tsx`), headless with the desktop's params: a view's `orrery.app` and
//! `view.*` calls answered here as the host and a node would, git's answers from a fake repository.

mod common;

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
    /** Answers by the whole command line (`gh pr create …`, `git --no-optional-locks log …`), before git's below. */
    runs: Vec<(String, Value)>,
}

const ROOT: &str = "C:/p/pay";

/// A view (`dir`/`entry`) as the desktop window loads it (`window` and `desktop` set), answered from `repo`.
fn start(dir: &Path, entry: &str, repo: Arc<Mutex<Repo>>) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let tab = json!({ "terminal": "t-01", "name": "pay", "command": "claude", "cwd": ROOT, "machine": "this computer", "state": "running", "kind": "agent", "branch": "main" });
    let calls = Arc::clone(&repo);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        let props = {
            let mut r = calls.lock().unwrap();
            r.calls.push(json!({ "app": d }));
            if r.props.is_null() { json!({}) } else { r.props.clone() }
        };
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true }, "settings": {}, "shared": {} })),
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
        let ok = |out: &str| json!({ "code": 0, "stdout": out, "stderr": "", "truncated": false });
        let line = format!("{} {}", r["cmd"].as_str().unwrap_or_default(), args.join(" "));
        let answer = match r["t"].as_str().unwrap_or_default() {
            "view.exec" if repo.runs.iter().any(|(l, _)| *l == line) => repo.runs.iter().find(|(l, _)| *l == line).unwrap().1.clone(),
            // Marking a conflict resolved stages it, as git would: `UU path` becomes `M  path`.
            "view.exec" if matches!(args.as_slice(), ["add", "-A", "--", _]) => {
                repo.status = repo.status.replace(&format!("UU {}\0", args[3]), &format!("M  {}\0", args[3]));
                ok("")
            }
            "view.exec" => match args.as_slice() {
                [.., "status", "--porcelain=v1", "-z"] => ok(&repo.status),
                [.., "diff", "--numstat", "-z"] => ok(&repo.numstat),
                [.., "diff", "--cached", "--numstat", "-z"] => ok(&repo.cached),
                [.., "symbolic-ref", "--short", "-q", "HEAD"] => ok("main\n"),
                [.., "for-each-ref", _, _] => ok("origin/main\0ahead 2\n"),
                [.., "rev-parse", "--show-toplevel"] => ok(&format!("{ROOT}\n")),
                [.., "cat-file", "-s", _] => ok("100\n"),
                [.., "show", spec] => ok(repo.texts.iter().find(|(p, _)| spec.ends_with(p.as_str())).map_or("", |(_, t)| t.as_str())),
                _ => ok(""),
            },
            "view.read" => {
                let path = r["path"].as_str().unwrap_or_default();
                json!({ "text": repo.texts.iter().find(|(p, _)| path.ends_with(p.as_str())).map_or("", |(_, t)| t.as_str()) })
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
    Headless::start(config).expect("the view starts")
}

fn changes_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/examples/changes")
}

/// The board's colours, graphite (`palette` in the kit): `--vcs-modified`, `--vcs-conflicted`, `--vcs-deleted`.
const CHANGE: Color = Color(0x5e9c_f5ff);
const ATTN: Color = Color(0xd9a4_41ff);
const MUTED: Color = Color(0x8a8b_8cff);

fn colour(app: &Headless, selector: &str) -> Color {
    app.screen().span_style(selector).unwrap_or_else(|e| panic!("{selector}: {e}")).color
}
fn checked(app: &Headless, selector: &str) -> Option<Checked> {
    app.screen().accessibility_state(selector).unwrap_or_else(|e| panic!("{selector}: {e}")).checked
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
    let mut app = start(&dir, "views/panel.tsx", Arc::new(Mutex::new(Repo::default())));
    app.wait_for("text:seg tree").unwrap();
    (dir, app)
}

#[test]
fn the_checkbox_says_on_off_and_some_and_a_press_asks_for_on() {
    let (dir, mut app) = kit("check");
    assert_eq!(checked(&app, "label:box on"), Some(Checked::True));
    assert_eq!(checked(&app, "label:box off"), Some(Checked::False));
    assert_eq!(checked(&app, "label:box some"), Some(Checked::Mixed));
    assert_eq!(checked(&app, "label:box checked"), Some(Checked::True), "`checked` still works");
    assert_eq!(checked(&app, "label:box mixed"), Some(Checked::Mixed), "`mixed` still works");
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
    assert!((r.w - 24.0).abs() < 0.5 && (r.h - 24.0).abs() < 0.5, "24 × 24: {r:?}");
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
    assert!(gone.decoration.line_through, "a deleted name is struck through");
    assert_ne!(colour(&app, "text:plain.ts"), CHANGE, "an unchanged name keeps the ink");
    assert_eq!(colour(&app, "text:src"), ATTN, "a conflict is the strongest");
    assert_eq!(colour(&app, "text:docs"), CHANGE, "a rename over a new file");
    assert!(app.screen().shows("+5") && app.screen().shows("−2") && app.screen().shows("M"), "the counts and the letter");
    // The checkbox moves right with its row: 14 a level, the first level's at the row's left.
    let (top, one, two) = (rect(&app, "label:stage plain.ts"), rect(&app, "label:stage refunds.ts"), rect(&app, "label:stage queue.ts"));
    assert!((one.x - top.x - 14.0).abs() < 0.5 && (two.x - top.x - 28.0).abs() < 0.5, "{top:?} {one:?} {two:?}");
    let _ = std::fs::remove_dir_all(dir);
}

// ── The Changes dialog ────────────────────────────────────────────────────────────────────────────────────────────

/// `src/q.ts` partly staged, `src/b.ts` changed, `src/i.ts` in conflict, `new.txt` new.
fn repo() -> Arc<Mutex<Repo>> {
    Arc::new(Mutex::new(Repo {
        status: "MM src/q.ts\0 M src/b.ts\0UU src/i.ts\0?? new.txt\0".to_owned(),
        numstat: "2\t1\tsrc/q.ts\x003\t0\tsrc/b.ts\0".to_owned(),
        cached: "5\t2\tsrc/q.ts\0".to_owned(),
        texts: vec![("src/q.ts".to_owned(), "a\nb\n".to_owned())],
        ..Repo::default()
    }))
}

fn dialog(repo: Arc<Mutex<Repo>>) -> Headless {
    start(&changes_dir(), "views/desktop.tsx", repo)
}

fn git_runs(repo: &Arc<Mutex<Repo>>, verb: &str) -> Vec<Vec<String>> {
    repo.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c["t"] == "view.exec")
        .map(|c| c["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_owned()).collect::<Vec<_>>())
        .filter(|a| a.first().map(String::as_str) == Some(verb))
        .collect()
}

#[test]
fn the_groups_boxes_follow_their_files_and_a_folders_box_stages_what_it_holds() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:STAGED").unwrap();
    app.wait_for("text:UNSTAGED").unwrap();
    assert_eq!(checked(&app, "label:Unstage every file"), Some(Checked::True));
    assert_eq!(checked(&app, "label:Stage every file"), Some(Checked::Mixed), "q.ts is staged in part");
    assert_eq!(checked(&app, "label:Stage src/q.ts"), Some(Checked::Mixed));
    assert_eq!(checked(&app, "label:Stage src/b.ts"), Some(Checked::False));
    assert_eq!(colour(&app, "text:i.ts >> nth=0"), ATTN, "the row in the list, before the pane's path");
    assert_eq!(colour(&app, "text:b.ts"), CHANGE);
    app.press("label:Stage src/").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(
        // src/i.ts is under Conflicts, not in Unstaged's folder.
        git_runs(&repo, "add").contains(&["add", "--", "src/q.ts", "src/b.ts"].map(str::to_owned).to_vec()),
        "{:?}",
        git_runs(&repo, "add")
    );
    app.press("label:Unstage src/q.ts").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(git_runs(&repo, "reset").contains(&["reset", "-q", "--", "src/q.ts"].map(str::to_owned).to_vec()));
}

#[test]
fn flat_lists_each_file_with_its_folder_and_saves_the_setting() {
    let repo = repo();
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:UNSTAGED").unwrap();
    assert_eq!(checked(&app, "label:Tree"), Some(Checked::True), "Tree unless the setting says flat");
    app.press("label:Flat").unwrap();
    app.wait_for("text:b.ts").unwrap();
    assert_eq!(checked(&app, "label:Flat"), Some(Checked::True));
    assert!(!app.screen().matches("label:Stage src/").unwrap(), "no folder rows in Flat");
    let saved = repo.lock().unwrap().calls.iter().any(|c| c["app"]["op"] == "setSetting" && c["app"]["key"] == "list" && c["app"]["value"] == "flat");
    assert!(saved, "the switch writes [extensions.changes] list");
}

#[test]
fn a_clean_folder_says_no_changes() {
    let repo = Arc::new(Mutex::new(Repo::default()));
    let mut app = dialog(repo);
    app.wait_for("text:No changes").unwrap();
    app.wait_for(&format!("text:The working tree in {ROOT} is clean.")).unwrap();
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
    app.wait_for("text:Large diff: 8,197 lines changed").unwrap();
    assert!(!repo.lock().unwrap().calls.iter().any(|c| c["t"] == "view.read"), "a folded diff is never read");
    app.press("text:Show anyway").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(!app.screen().shows("Show anyway"));
}

/// The dialog's Create pull request: title and body from the branch's one commit, `gh pr create` with them, then the
/// new pull request's number. gh answers from this test: nothing reaches GitHub.
#[test]
fn create_pull_request_drafts_from_the_commit_and_says_the_new_number() {
    let repo = repo();
    let q = "git --no-optional-locks";
    let ok = |out: &str| json!({ "code": 0, "stdout": out, "stderr": "", "truncated": false });
    let create = "gh pr create --head fix/login --base main --title Add the login page --body It replaces the old form.";
    repo.lock().unwrap().runs = vec![
        ("gh auth status".to_owned(), ok("")),
        (format!("{q} rev-parse --abbrev-ref HEAD"), ok("fix/login
")),
        (format!("{q} rev-parse --abbrev-ref --symbolic-full-name @{{u}}"), ok("origin/fix/login
")),
        (format!("{q} rev-list --count @{{u}}..HEAD"), ok("0
")),
        (format!("{q} symbolic-ref --short refs/remotes/origin/HEAD"), ok("origin/main
")),
        (format!("{q} branch -r --format=%(refname:short)"), ok("origin/HEAD
origin/main
origin/fix/login
")),
        (format!("{q} log --format=%s%x1f%b%x1e origin/main..HEAD"), ok("Add the login pageIt replaces the old form.

")),
        ("gh pr view fix/login --json number,url,state".to_owned(), json!({ "code": 1, "stdout": "", "stderr": "no pull requests found", "truncated": false })),
        (create.to_owned(), ok("https://github.com/o/r/pull/7
")),
    ];
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:UNSTAGED").unwrap();
    app.press("label:More git").unwrap();
    app.press("text:Create pull request…").unwrap();
    app.wait_for("text:Pull request for fix/login").unwrap();
    app.wait_for("text:← fix/login · 1 commit").unwrap();
    app.press("text:Create pull request").unwrap();
    app.wait_for("text:Pull request #7 created").unwrap();
    assert!(app.screen().shows("https://github.com/o/r/pull/7"));
    let gh: Vec<String> = repo.lock().unwrap().calls.iter().filter(|c| c["cmd"] == "gh").map(|c| c["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_owned()).collect::<Vec<_>>().join(" ")).collect();
    assert!(gh.iter().any(|l| format!("gh {l}") == create), "gh ran: {gh:?}");
}

/// A merge stopped on `src/i.ts`: Conflicts above Staged with the operation, Ours on the hunk writes the file without
/// its markers, Mark resolved is refused while a marker is left, and Continue runs only once nothing is unmerged.
#[test]
fn a_conflict_shows_above_staged_and_is_resolved_hunk_by_hunk() {
    let repo = Arc::new(Mutex::new(Repo {
        status: "UU src/i.ts\0M  src/q.ts\0".to_owned(),
        cached: "1\t0\tsrc/q.ts\0".to_owned(),
        texts: vec![
            ("src/i.ts".to_owned(), "a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> main\nb\n".to_owned()),
            ("MERGE_HEAD".to_owned(), "0123456789abcdef\n".to_owned()),
            ("MERGE_MSG".to_owned(), "Merge branch 'main' into fix\n".to_owned()),
        ],
        // git names the merge's head while it is in progress, conflicts or none.
        runs: vec![(
            "git --no-optional-locks rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD".to_owned(),
            json!({ "code": 0, "stdout": "MERGE_HEAD", "stderr": "", "truncated": false }),
        )],
        ..Repo::default()
    }));
    let mut app = dialog(Arc::clone(&repo));
    app.wait_for("text:CONFLICTS").unwrap();
    app.wait_for("text:Merging main into main").unwrap();
    assert!(rect(&app, "text:CONFLICTS").y < rect(&app, "text:STAGED").y, "Conflicts sits above Staged");
    assert_eq!(colour(&app, "text:i.ts >> nth=0"), ATTN, "the row in the list, before the pane's path");
    app.wait_for("text:Conflict 1 · line 2").unwrap();

    let continued = |repo: &Arc<Mutex<Repo>>| git_runs(repo, "-c").iter().any(|a| a.join(" ") == "-c core.editor=true merge --continue");
    app.press("text:Continue").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(!continued(&repo), "Continue is off while a file is unmerged");

    app.press("text:Mark resolved").unwrap();
    app.wait_for("text:src/i.ts still has 1 conflict.").unwrap();
    assert!(git_runs(&repo, "add").is_empty(), "nothing staged while a marker is left");

    app.press("text:Ours").unwrap();
    app.wait_for("text:No conflict markers left").unwrap();
    let wrote = repo.lock().unwrap().calls.iter().any(|c| c["t"] == "view.write" && c["path"].as_str().is_some_and(|p| p.ends_with("src/i.ts")) && c["text"] == "a\nours\nb\n");
    assert!(wrote, "Ours writes the file with its side and no markers");

    app.press("text:Mark resolved").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(git_runs(&repo, "add").contains(&["add", "-A", "--", "src/i.ts"].map(str::to_owned).to_vec()));
    app.wait(Duration::from_millis(300)).unwrap();
    app.press("text:Continue").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(continued(&repo), "Continue runs once nothing is unmerged: {:?}", git_runs(&repo, "-c"));
}

/// Many changed files in folders, as a long branch has: the dialog draws them and stays alive. `ORRERY_TEST_ROWS`
/// sets how many (plan 61, "Why Changes is slow").
#[test]
fn many_changed_files_draw_and_the_view_stays_alive() {
    let n: usize = std::env::var("ORRERY_TEST_ROWS").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    let mut status = String::new();
    let mut numstat = String::new();
    for i in 0..n {
        let path = format!("src/area{}/part{}/file{i}.ts", i % 12, i % 5);
        status.push_str(&format!(" M {path}\0"));
        numstat.push_str(&format!("{}\t{}\t{path}\0", i % 9 + 1, i % 4));
    }
    let repo = Arc::new(Mutex::new(Repo { status, numstat, ..Repo::default() }));
    let started = std::time::Instant::now();
    let mut app = dialog(repo);
    app.wait_for("text:UNSTAGED").unwrap();
    let drawn = started.elapsed();
    app.wait(std::time::Duration::from_secs(3)).unwrap();
    assert!(app.shows("UNSTAGED"), "the view stopped");
    let nodes = app.screen().layout_nodes();
    eprintln!("{n} files: drawn in {drawn:?}, {} views on screen, {} made in all", nodes.len(), nodes.iter().map(|v| v.id).max().unwrap_or(0));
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
    let repo = Arc::new(Mutex::new(Repo { status, numstat, props, ..Repo::default() }));
    let mut app = dialog(repo);
    app.wait_for("text:UNSTAGED").unwrap();
    app.wait_for("text:file299.ts").unwrap();
    assert!(!app.shows("file000.ts"), "the top of the list is out of view: {:?}", app.screen().texts().iter().take(30).collect::<Vec<_>>());
}
