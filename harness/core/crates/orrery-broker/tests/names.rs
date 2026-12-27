//! The file that is opened is the one that was checked, however its name is written.

mod common;

use std::path::Path;

use common::Fixture;
use orrery_broker::Broker as _;
use orrery_platform::{Files as _, Os};
use orrery_policy::PendingCall;
use orrery_tools::ToolBudget;

/// Whether `path` could be read, with a token for what its name says.
async fn reads(fx: &Fixture, path: &Path) -> bool {
    let token = fx.token(&PendingCall::read(path.display().to_string()));
    let budget = ToolBudget::new(1_000, 1024);
    fx.broker.read(token, path, &budget).await.is_ok()
}

/// A write through a link changes the file it leads to, which is the one the rules were asked about.
#[tokio::test]
async fn a_write_through_a_link_leaves_the_link() {
    let fx = Fixture::new();
    std::fs::create_dir(fx.path("src")).unwrap();
    std::fs::write(fx.path("src/a.txt"), "old").unwrap();
    if Os::symlink_dir(&fx.path("src"), &fx.path("link")).is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    let path = fx.path("link/a.txt");
    let token = fx.token(&PendingCall::write(path.display().to_string()));
    let mut out = fx.broker.write(token, &path, true).await.expect("allowed");
    assert_eq!(out.target(), fx.path("src/a.txt"));
    out.write_all(b"new").await.unwrap();
    out.commit().await.unwrap();
    assert_eq!(std::fs::read(fx.path("src/a.txt")).unwrap(), b"new");
    assert!(std::fs::read_link(fx.path("link")).is_ok());
}

/// Links that go in circles are refused before anything is made on the disk.
#[tokio::test]
async fn a_link_to_itself_is_refused_with_the_reason() {
    let fx = Fixture::new();
    let link = fx.path("round");
    if Os::symlink_dir(&link, &link).is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    // Its token names no file, which `ALLOW_ALL` does not allow, so any other file's will do.
    let token = fx.token(&PendingCall::write("other.txt"));
    let Err(refused) = fx.broker.write(token, &link, true).await else {
        panic!("a link to itself was opened");
    };
    assert!(refused.to_string().contains("circles"), "{refused}");
}

/// A relative path is below the workspace for the rules, so it is for the file too.
#[tokio::test]
async fn a_relative_path_is_in_the_workspace() {
    let fx = Fixture::new();
    std::fs::write(fx.path("only-here.txt"), "x").unwrap();
    assert!(reads(&fx, Path::new("only-here.txt")).await);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_with_an_unreadable_name_opens_nothing() {
    use std::os::unix::ffi::OsStrExt as _;
    let fx = Fixture::new();
    let secret = tempfile::NamedTempFile::new().expect("a file outside the workspace");
    let link = fx.root.join(std::ffi::OsStr::from_bytes(b"a\xff"));
    std::os::unix::fs::symlink(secret.path(), &link).expect("the link");
    assert!(!reads(&fx, &link).await);
}

/// Written short, through a link; too long to follow once the link is replaced by where it points.
#[cfg(unix)]
#[tokio::test]
async fn a_path_too_long_to_follow_opens_nothing() {
    let fx = Fixture::new();
    let secret = tempfile::tempdir().expect("a folder outside the workspace");
    std::fs::write(secret.path().join("key"), "k").unwrap();
    let longest = if cfg!(target_os = "macos") {
        1024
    } else {
        4096
    };
    let mut deep = fx.root.clone();
    while deep.as_os_str().len() + 210 < longest {
        deep.push("d".repeat(100));
    }
    std::fs::create_dir_all(&deep).unwrap();
    std::os::unix::fs::symlink(&deep, fx.path("short")).unwrap();
    let inner = fx.path("short").join("b".repeat(220));
    std::fs::create_dir(&inner).unwrap();
    std::os::unix::fs::symlink(secret.path(), inner.join("l")).unwrap();
    let path = inner.join("l/key");
    assert!(path.exists(), "the system itself follows it");

    let call = PendingCall::read(path.display().to_string());
    // A rule about the workspace may match it: what counts is that it opens nothing.
    let token = fx.token(&call);
    let budget = ToolBudget::new(1_000, 1024);
    assert!(fx.broker.read(token, &path, &budget).await.is_err());
}
