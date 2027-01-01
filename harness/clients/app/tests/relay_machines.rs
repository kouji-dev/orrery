//! Machines through the relay (decision 0161, plan 57 S3), on the host: a fake
//! harness answers `machines --json` and bridges `node --stdio --machine <id>`
//! to a fake node, as the SSH tests fake `ssh`. Node.js runs the fake.
//!
//! One test: the machine list and `ORRERY_HARNESS_BIN` are global to the process.

use std::time::{Duration, Instant};

use orrery_app::{
    host::Core,
    machines::{self, Ssh},
};
use serde_json::{Value, json};

const FAKE: &str = r#"
import { readFileSync } from "node:fs";
import { createInterface } from "node:readline";
const args = process.argv.slice(2);
const signedIn = readFileSync(process.env.FAKE_RELAY_STATE, "utf8").trim() === "in";
if (args[0] === "machines" && args[1] === "--json") {
  if (!signedIn) {
    console.error("not signed in to a relay: run `orrery login <relay>`");
    process.exit(1);
  }
  console.log(JSON.stringify({ relay: "relay.example.dev", machines: [
    { id: "m-laptop", name: "laptop", presence: "online", os: "windows", active_sessions: 0, this: true },
    { id: "m-devbox", name: "devbox", presence: "online", os: "linux", active_sessions: 1 },
    { id: "m-gpu", name: "gpu-box", presence: "offline", os: "linux", active_sessions: 0 },
  ] }));
} else if (args[0] === "node" && args[1] === "--stdio" && args[2] === "--machine") {
  const id = args[3];
  let hello = false;
  createInterface({ input: process.stdin }).on("line", (line) => {
    if (!line.trim()) return;
    const msg = JSON.parse(line);
    if (!hello) {
      hello = true;
      process.stdout.write(JSON.stringify({ format: "json", protocol: "1.0" }) + "\n");
      return;
    }
    const value = msg.t === "terminal.list"
      ? { terminals: [{ terminal: "t-01", name: `codex on ${id}`, command: "codex", cwd: "/srv/api", state: "running" }] }
      : {};
    process.stdout.write(JSON.stringify({ t: "reply", reqId: msg.id, ok: true, value }) + "\n");
  });
} else {
  console.error(`fake harness: unexpected ${args.join(" ")}`);
  process.exit(2);
}
"#;

/// `ssh` that always fails as ssh does (exit 255).
fn failing_ssh() -> Ssh {
    if cfg!(windows) {
        Ssh {
            program: "cmd".into(),
            pre: vec!["/c".into(), "exit /b 255 & rem".into()],
        }
    } else {
        Ssh {
            program: "sh".into(),
            pre: vec!["-c".into(), "exit 255".into(), "ssh".into()],
        }
    }
}

/// The fake harness in `dir`, a launcher for it, and the file that says
/// whether it is signed in.
fn fake_harness(dir: &std::path::Path) -> std::path::PathBuf {
    std::fs::write(dir.join("fake.mjs"), FAKE).unwrap();
    let state = dir.join("state");
    std::fs::write(&state, "out").unwrap();
    let bin = if cfg!(windows) {
        let bin = dir.join("orrery.cmd");
        std::fs::write(&bin, "@node \"%~dp0fake.mjs\" %*\r\n").unwrap();
        bin
    } else {
        let bin = dir.join("orrery");
        std::fs::write(
            &bin,
            "#!/bin/sh\nexec node \"$(dirname \"$0\")/fake.mjs\" \"$@\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        bin
    };
    // SAFETY: set before the runtime starts any thread that reads them; this binary has one test.
    unsafe {
        std::env::set_var("ORRERY_HARNESS_BIN", &bin);
        std::env::set_var("FAKE_RELAY_STATE", &state);
    }
    state
}

fn rows(core: &Core) -> Vec<Value> {
    machines::list(core).as_array().cloned().unwrap_or_default()
}

fn row<'a>(rows: &'a [Value], name: &str, unused: bool) -> Option<&'a Value> {
    rows.iter()
        .find(|r| r["name"] == name && r["unused"] == unused)
}

fn until(what: &str, ok: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !ok() {
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn relayed_machines_are_listed_but_this_one_dialled_through_the_bridge_and_shadow_ssh_entries() {
    let dir = tempfile::tempdir().unwrap();
    let state = fake_harness(dir.path());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
    let ssh = failing_ssh();
    let configured = vec![("devbox".to_owned(), "me@devbox.example".to_owned())];

    // Not signed in: the SSH machines only, and no error.
    rt.block_on(machines::refresh(&core, &ssh, configured));
    let now = rows(&core);
    assert_eq!(now.len(), 2, "{now:?}");
    let devbox = row(&now, "devbox", false).unwrap();
    assert_eq!(devbox["how"], "ssh");
    assert_eq!(devbox["detail"], "me@devbox.example");
    assert!(now.iter().all(|r| r["how"] != "relay"), "{now:?}");

    // Signed in: the relay's machines but this one; devbox goes through the relay, its SSH entry unused.
    std::fs::write(&state, "in").unwrap();
    rt.block_on(machines::refresh(&core, &ssh, Vec::new()));
    let now = rows(&core);
    assert!(
        row(&now, "laptop", false).is_none(),
        "this machine listed: {now:?}"
    );
    let relayed = row(&now, "devbox", false).unwrap();
    assert_eq!(relayed["how"], "relay");
    assert_eq!(relayed["detail"], "relay.example.dev");
    assert_eq!(relayed["ssh"], Value::Null);
    // What tells it from another machine of the relay that takes its name.
    assert_eq!(relayed["id"], "m-devbox");
    let unused = row(&now, "devbox", true).unwrap();
    assert_eq!(unused["how"], "ssh");
    assert_eq!(unused["detail"], "me@devbox.example");
    let gpu = row(&now, "gpu-box", false).unwrap();
    assert_eq!(
        (gpu["how"].as_str(), gpu["state"].as_str()),
        (Some("relay"), Some("offline"))
    );

    // The online one connects over the bridge, by its id; its terminals answer as an SSH node's do.
    until("devbox connected", || machines::node("devbox").is_some());
    let node = machines::node("devbox").unwrap();
    let listed = rt
        .block_on(node.request(json!({ "t": "terminal.list" })))
        .unwrap();
    assert_eq!(listed["terminals"][0]["name"], "codex on m-devbox");
    assert!(
        machines::node("gpu-box").is_none(),
        "an offline machine was dialled"
    );

    // Signed out again: the relayed rows go, devbox is SSH's again.
    std::fs::write(&state, "out").unwrap();
    rt.block_on(machines::refresh(&core, &ssh, Vec::new()));
    let now = rows(&core);
    assert!(
        now.iter()
            .all(|r| r["how"] != "relay" && r["unused"] != true),
        "{now:?}"
    );
    assert_eq!(row(&now, "devbox", false).unwrap()["how"], "ssh");
}
