//! The person's own actions (`orrery_workspace`, harness decision
//! 0051) on real repositories: read bounded to the workspace, commit, push to
//! a bare remote on disk. System `git`, no network.

use std::path::Path;
use std::process::Command;

use orrery_proto::WorkspaceErrorCode;
use orrery_workspace::{self as workspace, WorkspaceError};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    let p = dir.path();
    git(p, &["init", "-q", "--initial-branch=main"]);
    git(p, &["config", "user.email", "t@example.test"]);
    git(p, &["config", "user.name", "T"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    std::fs::write(p.join("README.md"), "hello\n").unwrap();
    git(p, &["add", "."]);
    git(p, &["commit", "-q", "-m", "first"]);
    dir
}

#[test]
fn read_answers_a_file_inside_the_workspace() {
    let dir = repo();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();
    let file = workspace::read(dir.path(), "src/main.rs").unwrap();
    assert_eq!(file.text, "fn main() {}\n");
    assert_eq!(file.bytes, 13);
    assert_eq!(file.path, "src/main.rs");
    // `./` and a `..` that stays inside are fine.
    assert!(workspace::read(dir.path(), "./src/../README.md").is_ok());
    // An absolute path inside the workspace is taken too.
    let abs = dir.path().join("README.md").display().to_string();
    assert_eq!(workspace::read(dir.path(), &abs).unwrap().text, "hello\n");
}

/// `base` (harness decision 0056): the index's side of a change, so a client
/// far from the disk can draw the diff the live changes count.
#[test]
fn read_base_answers_the_index_side_of_a_change() {
    let dir = repo();
    let p = dir.path();
    std::fs::write(p.join("README.md"), "hello\nworld\n").unwrap();
    assert_eq!(
        workspace::read_base(p, "README.md").unwrap().text,
        "hello\n"
    );
    assert_eq!(
        workspace::read(p, "README.md").unwrap().text,
        "hello\nworld\n"
    );
    // The reply says which side it is, so a client can tell a node that ignored `base` (decision 0057).
    assert!(workspace::read_base(p, "README.md").unwrap().base);
    assert!(!workspace::read(p, "README.md").unwrap().base);
    // Untracked: no base, the file is new.
    std::fs::write(p.join("new.txt"), "n\n").unwrap();
    let new = workspace::read_base(p, "new.txt").map(drop).unwrap_err();
    assert_eq!(new.code(), WorkspaceErrorCode::NotFound);
    // A workspace that is a folder of a larger repository reads its own file.
    std::fs::create_dir_all(p.join("sub")).unwrap();
    std::fs::write(p.join("sub/a.txt"), "one\n").unwrap();
    git(p, &["add", "sub/a.txt"]);
    std::fs::write(p.join("sub/a.txt"), "two\n").unwrap();
    assert_eq!(
        workspace::read_base(&p.join("sub"), "a.txt").unwrap().text,
        "one\n"
    );
    // Never outside the workspace.
    let out = workspace::read_base(&p.join("sub"), "../README.md")
        .map(drop)
        .unwrap_err();
    assert_eq!(out.code(), WorkspaceErrorCode::OutsideWorkspace);
}

#[test]
fn read_refuses_what_is_outside_too_large_binary_or_missing() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("ws");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(parent.path().join("secret.txt"), "no\n").unwrap();
    let code = |r: Result<_, WorkspaceError>| r.map(drop).unwrap_err().code();

    assert_eq!(
        code(workspace::read(&root, "../secret.txt")),
        WorkspaceErrorCode::OutsideWorkspace
    );
    let abs = parent.path().join("secret.txt").display().to_string();
    assert_eq!(
        code(workspace::read(&root, &abs)),
        WorkspaceErrorCode::OutsideWorkspace
    );
    assert_eq!(
        code(workspace::read(&root, "nope.txt")),
        WorkspaceErrorCode::NotFound
    );
    std::fs::create_dir_all(root.join("dir")).unwrap();
    assert_eq!(
        code(workspace::read(&root, "dir")),
        WorkspaceErrorCode::NotAFile
    );
    std::fs::write(root.join("big.txt"), vec![b'a'; (1 << 20) + 1]).unwrap();
    let big = workspace::read(&root, "big.txt").unwrap_err();
    assert_eq!(big.code(), WorkspaceErrorCode::TooLarge);
    assert!(big.to_string().contains("IDE mode"), "says the fix: {big}");
    std::fs::write(root.join("img.png"), [0x89, b'P', b'N', b'G', 0, 1, 2]).unwrap();
    let bin = workspace::read(&root, "img.png").unwrap_err();
    assert_eq!(bin.code(), WorkspaceErrorCode::Binary);
    assert!(bin.to_string().contains("binary"), "{bin}");
    std::fs::write(root.join("latin1.txt"), [b'c', b'a', 0xE9]).unwrap();
    assert_eq!(
        code(workspace::read(&root, "latin1.txt")),
        WorkspaceErrorCode::Binary
    );
    assert_eq!(
        code(workspace::read(&root, " ")),
        WorkspaceErrorCode::BadRequest
    );
}

/// A symbolic link that leads out of the workspace is refused. Unix only:
/// making one on Windows needs a privilege a test machine may not have.
#[cfg(unix)]
#[test]
fn read_refuses_a_link_that_leads_out() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("ws");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(parent.path().join("secret.txt"), "no\n").unwrap();
    std::os::unix::fs::symlink(parent.path().join("secret.txt"), root.join("link")).unwrap();
    assert_eq!(
        workspace::read(&root, "link").unwrap_err().code(),
        WorkspaceErrorCode::OutsideWorkspace
    );
}

#[test]
fn commit_takes_every_change_or_only_the_paths_named() {
    let dir = repo();
    let p = dir.path();
    std::fs::write(p.join("README.md"), "hello\nworld\n").unwrap();
    std::fs::write(p.join("new.txt"), "new\n").unwrap();
    std::fs::write(p.join("later.txt"), "later\n").unwrap();

    let made = workspace::commit(p, "only new", Some(&["new.txt".to_owned()])).unwrap();
    assert_eq!(made.sha, git(p, &["rev-parse", "HEAD"]));
    assert_eq!(
        git(p, &["show", "--name-only", "--format=", "HEAD"]),
        "new.txt"
    );

    let all = workspace::commit(p, "the rest", None).unwrap();
    assert_eq!(all.sha, git(p, &["rev-parse", "HEAD"]));
    assert_eq!(git(p, &["log", "-1", "--format=%s"]), "the rest");
    assert!(
        git(p, &["status", "--porcelain"]).is_empty(),
        "everything committed"
    );

    let none = workspace::commit(p, "again", None).unwrap_err();
    assert_eq!(none.code(), WorkspaceErrorCode::NothingToCommit);
    assert!(none.to_string().contains("change a file first"), "{none}");
    assert_eq!(
        workspace::commit(p, "  ", None).unwrap_err().code(),
        WorkspaceErrorCode::BadRequest
    );
    assert_eq!(
        workspace::commit(p, "m", Some(&["../x".to_owned()]))
            .unwrap_err()
            .code(),
        WorkspaceErrorCode::OutsideWorkspace
    );
}

#[test]
fn commit_and_push_outside_a_repository_say_so() {
    let plain = tempfile::tempdir().unwrap();
    // A directory with no repository above it: the temp dir's own parents are
    // not repositories on a test machine, but say so explicitly to be sure.
    let inner = plain.path().join("plain");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(inner.join("a.txt"), "a\n").unwrap();
    let git_ceiling = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(&inner)
        .output()
        .unwrap();
    if git_ceiling.status.success() {
        // The temp dir sits inside a repository on this machine; nothing to prove.
        return;
    }
    let e = workspace::commit(&inner, "m", None).unwrap_err();
    assert_eq!(e.code(), WorkspaceErrorCode::NotARepository);
    assert!(e.to_string().contains("git init"), "{e}");
    assert_eq!(
        workspace::push(&inner).unwrap_err().code(),
        WorkspaceErrorCode::NotARepository
    );
}

#[test]
fn push_sets_the_upstream_once_then_pushes_and_reports_a_refusal() {
    let dir = repo();
    let p = dir.path();
    let none = workspace::push(p).unwrap_err();
    assert_eq!(none.code(), WorkspaceErrorCode::NoRemote);
    assert!(none.to_string().contains("git remote add origin"), "{none}");

    let remote = tempfile::tempdir().unwrap();
    git(
        remote.path(),
        &["init", "-q", "--bare", "--initial-branch=main"],
    );
    git(p, &["checkout", "-q", "-b", "agent/s1"]);
    git(
        p,
        &[
            "remote",
            "add",
            "origin",
            &remote.path().display().to_string(),
        ],
    );

    let first = workspace::push(p).unwrap();
    assert!(first.ok, "{}", first.output);
    assert_eq!(
        git(remote.path(), &["rev-parse", "agent/s1"]),
        git(p, &["rev-parse", "HEAD"]),
        "the session's branch is on the remote"
    );
    assert_eq!(
        git(p, &["rev-parse", "--abbrev-ref", "agent/s1@{u}"]),
        "origin/agent/s1",
        "and is its upstream now"
    );

    std::fs::write(p.join("b.txt"), "b\n").unwrap();
    workspace::commit(p, "second", None).unwrap();
    let again = workspace::push(p).unwrap();
    assert!(again.ok, "{}", again.output);
    assert_eq!(
        git(remote.path(), &["rev-parse", "agent/s1"]),
        git(p, &["rev-parse", "HEAD"])
    );

    // Someone else moved the remote branch: the push is refused, as a value.
    let other = tempfile::tempdir().unwrap();
    git(
        other.path(),
        &[
            "clone",
            "-q",
            "-b",
            "agent/s1",
            &remote.path().display().to_string(),
            ".",
        ],
    );
    git(other.path(), &["config", "user.email", "o@example.test"]);
    git(other.path(), &["config", "user.name", "O"]);
    std::fs::write(other.path().join("c.txt"), "c\n").unwrap();
    git(other.path(), &["add", "."]);
    git(other.path(), &["commit", "-q", "-m", "theirs"]);
    git(other.path(), &["push", "-q"]);
    std::fs::write(p.join("d.txt"), "d\n").unwrap();
    workspace::commit(p, "mine", None).unwrap();
    let refused = workspace::push(p).unwrap();
    assert!(!refused.ok, "a non-fast-forward is refused");
    assert!(
        refused.output.contains("rejected") || refused.output.contains("fetch first"),
        "git's own words: {}",
        refused.output
    );
}
