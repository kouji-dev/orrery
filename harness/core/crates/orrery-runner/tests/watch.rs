//! Live changes against the git index, in a temp repository.

use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use orrery_runner::watch::{self, Batch, ChangeKind, EVENT};

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = Command::new("git")
        .args([
            "-c",
            "core.autocrlf=false",
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
        ])
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    std::fs::write(dir.path().join("a.txt"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(dir.path().join("gone.txt"), "x\ny\n").unwrap();
    std::fs::write(dir.path().join(".gitignore"), "ignored.log\n").unwrap();
    git(dir.path(), &["add", "-A"]);
    dir
}

/// Collect batches until `done` holds for the latest change set, or time out.
fn until(rx: &mpsc::Receiver<Batch>, done: impl Fn(&Batch) -> bool) -> Batch {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let b = rx
            .recv_timeout(left)
            .expect("a change batch before the deadline");
        if done(&b) {
            return b;
        }
    }
}

#[test]
fn watch_reports_changes_against_the_index() {
    let r = repo();
    let (tx, rx) = mpsc::channel();
    let w = watch::watch(r.path(), Duration::from_millis(150), move |b| {
        let _ = tx.send(b);
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(200));

    std::fs::write(r.path().join("a.txt"), "one\nTWO\nthree\nfour\n").unwrap();
    std::fs::write(r.path().join("new.rs"), "fn main() {}\n// x\n").unwrap();
    std::fs::remove_file(r.path().join("gone.txt")).unwrap();
    std::fs::write(r.path().join("ignored.log"), "noise\n").unwrap();

    let b = until(&rx, |b| b.totals.files == 3);
    let get = |p: &str| b.files.iter().find(|f| f.path == p).cloned().unwrap();
    let a = get("a.txt");
    assert_eq!((a.kind, a.add, a.del), (ChangeKind::Modified, 2, 1));
    let n = get("new.rs");
    assert_eq!((n.kind, n.add, n.del), (ChangeKind::Added, 2, 0));
    let g = get("gone.txt");
    assert_eq!((g.kind, g.add, g.del), (ChangeKind::Deleted, 0, 2));
    assert!(
        b.files.iter().all(|f| f.path != "ignored.log"),
        "ignored files are silent"
    );
    assert_eq!((b.totals.add, b.totals.del), (4, 3));

    // Reverting a file takes it out of the set with a `clean` change.
    std::fs::write(r.path().join("a.txt"), "one\ntwo\nthree\n").unwrap();
    let b = until(&rx, |b| {
        b.changed
            .iter()
            .any(|c| c.path == "a.txt" && c.kind == ChangeKind::Clean)
    });
    assert_eq!(b.totals.files, 2);
    assert_eq!(w.changeset().files.len(), 2);

    // The wire shape: an AG-UI CUSTOM event the encoder's type accepts.
    let ev = b.to_custom_event();
    assert_eq!(ev["name"], EVENT);
    let parsed: orrery_agui::AguiEvent = serde_json::from_value(ev).unwrap();
    assert!(matches!(parsed, orrery_agui::AguiEvent::Custom { .. }));
    w.stop();
}

#[test]
fn watch_diff_file_without_git_counts_lines_as_added() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("f.txt"), "a\nb\nc").unwrap();
    let c = watch::diff_file(dir.path(), "f.txt").unwrap();
    assert_eq!((c.kind, c.add, c.del), (ChangeKind::Added, 3, 0));
}

/// A `serve` running in the workspace writes its session store, audit and
/// task logs under `.orrery/`: none of it is the agent's work. The files a
/// person writes there (`config.toml`, `environment.toml`) still are.
#[test]
fn watch_ignores_the_harness_own_state() {
    let r = repo();
    let (tx, rx) = mpsc::channel();
    let w = watch::watch(r.path(), Duration::from_millis(150), move |b| {
        let _ = tx.send(b);
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(200));

    let state = r.path().join(".orrery");
    std::fs::create_dir_all(state.join("audit")).unwrap();
    std::fs::write(state.join("sessions.db"), b"SQLite format 3\0").unwrap();
    std::fs::write(state.join("sessions.db-wal"), b"wal").unwrap();
    std::fs::write(state.join("audit").join("log.jsonl"), "{}\n").unwrap();
    std::fs::write(state.join("credentials"), "token\n").unwrap();
    std::fs::write(r.path().join("a.txt.orrery-123456789.tmp"), "half\n").unwrap();
    std::fs::write(state.join("environment.toml"), "detect = true\n").unwrap();
    std::fs::write(r.path().join("work.rs"), "fn f() {}\n").unwrap();

    let b = until(&rx, |b| b.totals.files >= 2);
    std::thread::sleep(Duration::from_millis(400));
    let mut paths: Vec<String> = w.changeset().files.into_keys().collect();
    paths.sort();
    assert_eq!(paths, [".orrery/environment.toml", "work.rs"], "{b:?}");
    w.stop();
}
