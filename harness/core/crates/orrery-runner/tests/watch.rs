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
    // Generous: it returns as soon as the batch comes, and a busy machine delivered one after 10 s.
    let deadline = Instant::now() + Duration::from_secs(30);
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

/// Security review M6: the watcher (the node's user, root on an instance)
/// never reads through a link the session made, never reads a file without
/// bound, and holds a bounded set.
#[test]
fn watch_never_follows_a_symlink() {
    let r = repo();
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.txt");
    std::fs::write(&secret, "one\ntwo\nthree\n").unwrap();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&secret, r.path().join("peek.txt"));
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&secret, r.path().join("peek.txt"));
    if made.is_err() {
        eprintln!("skipped: this account cannot make symlinks");
        return;
    }
    let c = watch::diff_file(r.path(), "peek.txt").expect("a change");
    assert!(c.symlink, "{c:?}");
    assert_eq!(c.kind, ChangeKind::Added);
    assert_eq!((c.add, c.del), (0, 0), "the target was not read: {c:?}");
    // A dangling link is a link, not a removed directory.
    std::fs::remove_file(&secret).unwrap();
    let c = watch::diff_file(r.path(), "peek.txt").expect("a change");
    assert!(c.symlink && c.kind == ChangeKind::Added, "{c:?}");
    // On the wire it has no line counts, as binary content has none.
    let mut set = watch::ChangeSet::default();
    assert!(set.apply(&c));
}

#[test]
fn watch_reports_a_big_file_by_size_without_reading_it() {
    let r = repo();
    let big = vec![b'x'; usize::try_from(watch::MAX_READ).unwrap() + 10];
    std::fs::write(r.path().join("big.txt"), &big).unwrap();
    let c = watch::diff_file(r.path(), "big.txt").expect("a change");
    assert_eq!(c.kind, ChangeKind::Added);
    assert_eq!(c.size, Some(watch::MAX_READ + 10));
    assert!(c.binary && c.add == 0 && c.del == 0, "{c:?}");
    // A tracked file grown past the cap: modified, by size.
    std::fs::write(r.path().join("a.txt"), &big).unwrap();
    let c = watch::diff_file(r.path(), "a.txt").expect("a change");
    assert_eq!(
        (c.kind, c.size),
        (ChangeKind::Modified, Some(watch::MAX_READ + 10))
    );
}

#[cfg(unix)]
#[test]
fn watch_skips_what_is_not_a_regular_file() {
    let r = repo();
    let fifo = r.path().join("pipe");
    let ok = Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        eprintln!("skipped: no mkfifo");
        return;
    }
    // Would block forever if it were opened for reading.
    assert!(watch::diff_file(r.path(), "pipe").is_none());
}

#[test]
fn watch_holds_a_bounded_set() {
    let mut set = watch::ChangeSet::default();
    let change = |n: usize| watch::FileChanged {
        path: format!("f{n}"),
        kind: ChangeKind::Added,
        add: 1,
        del: 0,
        binary: false,
        symlink: false,
        size: None,
    };
    for n in 0..watch::MAX_TRACKED {
        assert!(set.apply(&change(n)));
    }
    assert!(
        !set.apply(&change(watch::MAX_TRACKED)),
        "full: a new path is dropped"
    );
    assert!(set.apply(&change(0)), "a path it holds still updates");
    let mut clean = change(1);
    clean.kind = ChangeKind::Clean;
    assert!(set.apply(&clean));
    assert!(set.apply(&change(watch::MAX_TRACKED)), "room again");
    assert_eq!(set.files.len(), watch::MAX_TRACKED);
}

#[test]
fn a_workspace_that_already_holds_work_reports_it_at_once() {
    let r = repo();
    git(r.path(), &["commit", "-q", "-m", "base"]);
    std::fs::write(r.path().join("a.txt"), "one\nTWO\nthree\n").unwrap();
    std::fs::write(r.path().join("new.rs"), "fn main() {}\n").unwrap();
    std::fs::write(r.path().join("ignored.log"), "noise\n").unwrap();
    std::fs::create_dir_all(r.path().join(".orrery")).unwrap();
    std::fs::write(r.path().join(".orrery/sessions.db"), "state").unwrap();

    let seen = watch::scan(r.path());
    let paths: Vec<&str> = seen.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "new.rs"], "{seen:?}");

    // The watch starts from it: published before any file moves.
    let (tx, rx) = mpsc::channel();
    let w = watch::watch(r.path(), Duration::from_millis(150), move |b| {
        let _ = tx.send(b);
    })
    .unwrap();
    let b = until(&rx, |b| b.totals.files == 2);
    let a = b.files.iter().find(|f| f.path == "a.txt").unwrap();
    assert_eq!((a.kind, a.add, a.del), (ChangeKind::Modified, 1, 1));

    // A commit moves only `.git`: a rescan sees the set empty again.
    git(r.path(), &["add", "-A"]);
    git(r.path(), &["commit", "-q", "-m", "work"]);
    w.rescan();
    let b = until(&rx, |b| b.totals.files == 0);
    assert!(
        b.changed.iter().all(|c| c.kind == ChangeKind::Clean) && b.changed.len() == 2,
        "{b:?}"
    );
    w.stop();
}

#[test]
fn line_endings_count_as_git_diff_does() {
    let r = repo();
    git(r.path(), &["config", "core.autocrlf", "true"]);
    // the index holds LF; the disk has CRLF on every line and one real change
    std::fs::write(r.path().join("a.txt"), "one\r\nTWO\r\nthree\r\n").unwrap();
    std::fs::write(r.path().join("gone.txt"), "x\r\ny\r\n").unwrap();
    let seen = watch::scan(r.path());
    let a = seen
        .iter()
        .find(|f| f.path == "a.txt")
        .expect("a.txt changed");
    assert_eq!(
        (a.kind, a.add, a.del),
        (ChangeKind::Modified, 1, 1),
        "{seen:?}"
    );
    assert!(
        seen.iter().all(|f| f.path != "gone.txt"),
        "a CRLF-only file is clean: {seen:?}"
    );
}
