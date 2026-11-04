//! Plan 36 task 2: a package's client is started by its runtime, holds the
//! terminal when it has the `tty` grant, and is contained like any extension.

use std::path::Path;
use std::time::Duration;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::runtime::RuntimeDef;
use orrery_host_rpc::client::{ClientProcess, client_command};
use tokio::process::Command;

const PKG: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "acme-ui"
version = "0.1.0"
runtime = "node"

[[provides.clients]]
id    = "acme"
role  = "human"
entry = "dist/client.mjs"

[grants]
client = ["draw", "tty"]
"#;

fn manifest() -> ExtensionManifest {
    ExtensionManifest::from_toml_str(PKG, "acme-ui/orrery.toml").unwrap()
}

fn args(command: &Command) -> Vec<String> {
    command
        .as_std()
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_runtime_starts_the_clients_entry_not_its_default() {
    let def: RuntimeDef = orrery_host_rpc::first_party::node();
    let root = Path::new("/pkg");
    let command = client_command(&def, &manifest(), root, "dist/client.mjs").unwrap();
    let joined = args(&command).join(" ");
    assert!(joined.contains("client.mjs"), "{joined}");
    assert!(!joined.contains("index.mjs"), "{joined}");
}

#[test]
fn a_native_client_is_linked_not_spawned_and_says_so() {
    let src = PKG.replace("runtime = \"node\"", "runtime = \"native\"");
    let m = ExtensionManifest::from_toml_str(&src, "acme-ui/orrery.toml").unwrap();
    let def = orrery_host_rpc::first_party::process();
    let why = client_command(&def, &m, Path::new("/pkg"), "dist/client.mjs").unwrap_err();
    assert!(why.contains("native"), "{why}");
    assert!(why.contains("linked"), "{why}");
}

fn sleeper() -> Command {
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "ping -n 600 127.0.0.1 > NUL"]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 600"]);
        c
    };
    c.env("ORRERY_ENDPOINT", "stdio");
    c
}

fn pid_alive(pid: u32) -> bool {
    if cfg!(windows) {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .expect("tasklist");
        String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
    } else {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success())
    }
}

async fn gone(pid: u32) -> bool {
    for _ in 0..200 {
        if !pid_alive(pid) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test]
async fn a_tty_client_keeps_the_terminal_and_has_no_stdio_channel() {
    let mut p = ClientProcess::start(sleeper(), true).expect("starts");
    assert!(p.take_stdio().is_none(), "the terminal is not the pipe");
    assert!(p.is_alive());
    let pid = p.pid().expect("has a pid");
    drop(p);
    assert!(gone(pid).await, "the child outlived its owner");
}

/// A group of its own is what left bare `orrery` hanging on Unix: the kernel
/// stops a background group at its first touch of the terminal.
#[cfg(unix)]
#[tokio::test]
async fn a_tty_client_stays_in_our_process_group_and_any_other_leads_its_own() {
    let group_of = |pid: u32| {
        // SAFETY: plain query on a child we hold.
        unsafe { libc::getpgid(pid as i32) }
    };
    // SAFETY: plain query.
    let ours = unsafe { libc::getpgrp() };

    let tty = ClientProcess::start(sleeper(), true).expect("starts");
    assert_eq!(group_of(tty.pid().unwrap()), ours);

    let piped = ClientProcess::start(sleeper(), false).expect("starts");
    let pid = piped.pid().unwrap();
    assert_eq!(group_of(pid), pid as i32);
}

#[tokio::test]
async fn any_other_client_keeps_stdio_as_its_channel() {
    let mut p = ClientProcess::start(sleeper(), false).expect("starts");
    assert!(p.take_stdio().is_some());
    let pid = p.pid().unwrap();
    p.kill();
    // Reaped first: on Unix a killed child unwaited-for still answers `kill -0`.
    let _ = p.wait().await;
    assert!(gone(pid).await);
    assert!(!p.is_alive());
}

#[tokio::test]
async fn wait_returns_when_the_client_exits() {
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "exit 3"]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", "exit 3"]);
        c
    };
    c.env("X", "1");
    let p = ClientProcess::start(c, true).unwrap();
    let status = tokio::time::timeout(Duration::from_secs(10), p.wait())
        .await
        .expect("it exits")
        .unwrap();
    assert_eq!(status.code(), Some(3));
}
