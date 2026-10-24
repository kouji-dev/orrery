//! Every process the harness starts ends with it (Windows): the harness holds
//! one job that all its children inherit, so a child is never orphaned — never
//! left running on its own, top-level in the task manager — even when the
//! harness is killed outright rather than asked to stop.
//!
//! A tool's shell had its own job already; a client, an MCP server or a
//! language server did not, and a killed harness left them running.

#![cfg(windows)]

mod common;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{base, home_with};
use sysinfo::{Pid, ProcessesToUpdate, System};

const ALLOWS_SPAWN: &str = "[permissions]
allow = [\"tool(*)\", \"read(./**)\", \"write(./**)\", \"spawn(*)\"]
";

/// A first pass that runs a command which would outlive any test.
fn lingering(dir: &std::path::Path) -> String {
    let path = dir.join("linger.jsonl");
    let call = "0192f3a0-0000-7000-8000-00000000c0de";
    let input = serde_json::json!({ "command": "ping -n 600 127.0.0.1" }).to_string();
    let lines = [
        serde_json::json!({ "t": "started", "id": "m1" }),
        serde_json::json!({ "t": "tool-use-start", "call": call, "name": "bash" }),
        serde_json::json!({ "t": "tool-use-delta", "call": call, "json_fragment": input }),
        serde_json::json!({ "t": "tool-use-end", "call": call }),
        serde_json::json!({ "t": "done", "stop": "tool-use" }),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&path, text).unwrap();
    path.display().to_string()
}

/// The `PING.EXE` started under `root`, when there is one yet.
fn ping_under(sys: &System, root: Pid) -> Option<Pid> {
    sys.processes().iter().find_map(|(pid, p)| {
        let named = p.name().to_string_lossy().eq_ignore_ascii_case("PING.EXE");
        let mut up = p.parent();
        let mut depth = 0;
        while let Some(parent) = up {
            if parent == root {
                return named.then_some(*pid);
            }
            depth += 1;
            if depth > 4 {
                break;
            }
            up = sys.process(parent).and_then(sysinfo::Process::parent);
        }
        None
    })
}

#[test]
fn a_child_dies_with_the_harness_even_when_it_is_killed() {
    let home = home_with(ALLOWS_SPAWN);
    let dir = common::workspace();
    let stream = lingering(dir.path());
    let mut args = base(dir.path(), &[&stream, "text-turn.jsonl"]);
    args.extend(["run".to_owned(), "-p".to_owned(), "go".to_owned()]);
    let mut orrery = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(&args)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("orrery starts");
    let root = Pid::from_u32(orrery.id());

    let mut sys = System::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    let ping = loop {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        if let Some(pid) = ping_under(&sys, root) {
            break pid;
        }
        assert!(
            Instant::now() < deadline,
            "the command never started under orrery"
        );
        std::thread::sleep(Duration::from_millis(200));
    };

    // Killed outright, as a crash or a closed window would: no clean-up runs.
    orrery.kill().expect("orrery is ours to kill");
    let _ = orrery.wait();

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        if sys.process(ping).is_none() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the child outlived the harness: {ping}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The case the process-wide job exists for: a child with no job of its own —
/// here the renderer `--ui` starts — used to be orphaned when the harness was
/// killed.
#[test]
fn a_client_dies_with_the_harness_even_when_it_is_killed() {
    if !std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("skipped: no node on PATH");
        return;
    }
    // A client is a node package (decision 0037); it starts `ping` and never
    // leaves, so `ping` is a grandchild of orrery with no job of its own.
    let home = home_with(ALLOWS_SPAWN);
    let pkg = home.path().join(".orrery/extensions/linger");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        "[extension]
api = \"orrery-ext/1\"
name = \"linger\"
version = \"0.1.0\"
runtime = \"node\"

[[provides.clients]]
id = \"linger\"
role = \"human\"
entry = \"linger.mjs\"
draws = [\"layout\", \"banner\", \"thread\", \"message\", \"dock\", \"input\", \"footer\", \"status\", \"fullscreen\", \"overlay\", \"consent\", \"trust\", \"toast\", \"retry\", \"update\", \"exit\", \"notify\", \"mode\"]

[grants]
client = [\"draw\"]
",
    )
    .unwrap();
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/client-pkg/linger.mjs"),
        pkg.join("linger.mjs"),
    )
    .unwrap();
    let dir = common::workspace();
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend(["--ui".to_owned(), "linger".to_owned()]);
    let mut orrery = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(&args)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("orrery starts");
    let root = Pid::from_u32(orrery.id());

    let mut sys = System::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    let ping = loop {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        if let Some(pid) = ping_under(&sys, root) {
            break pid;
        }
        assert!(
            Instant::now() < deadline,
            "the client never started under orrery"
        );
        std::thread::sleep(Duration::from_millis(200));
    };

    orrery.kill().expect("orrery is ours to kill");
    let _ = orrery.wait();

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        if sys.process(ping).is_none() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the client outlived the harness: {ping}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}
