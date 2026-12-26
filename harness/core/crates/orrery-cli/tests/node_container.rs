//! A container node end to end (platform plan 07, harness decision 0046):
//! `sessions.new` on a repository whose setup fails starts a container,
//! reports the setup, seeds the first turn with the self-heal brief, runs
//! `orrery serve` inside from the mounted Linux binary and bridges it; live
//! changes reach the client; idle, the container hibernates; the next message
//! resumes it; `sessions.end` removes the container and the clone. Then the
//! same as a cloud instance runs it: a released binary (no `extensions/`
//! beside it, the node's installed ones instead) and `session.network =
//! "trusted"`, where the session reaches nothing but through its gate.
//!
//! Needs Docker and a Linux `orrery`, so it runs only when asked:
//!
//! ```text
//! ORRERY_RUNNER_DOCKER=1 ORRERY_NODE_LINUX_BIN=/path/to/linux/orrery \
//!   cargo test -p orrery-cli --test node_container
//! ```
//!
//! The image is a glibc stand-in (`tests/docker-node/`) unless
//! `ghcr.io/kouji-dev/orrery-universal:latest` is present. Everything it
//! creates carries `orrery.node.test=<run>` and is removed at the end, pass or
//! fail. Fixture provider only.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{base, home_with, workspace};
use orrery_agui::{AguiEvent, Frame};
use orrery_transport::frame::Hello;
use orrery_transport::listener::ws;

const STANDIN: &str = "orrery-node-test:standin";
const LABEL: &str = "orrery.node.test";

fn docker(args: &[&str]) -> std::process::Output {
    Command::new("docker")
        .args(args)
        .output()
        .expect("docker runs")
}

fn image() -> String {
    let universal = "ghcr.io/kouji-dev/orrery-universal:latest";
    if docker(&["image", "inspect", universal]).status.success() {
        return universal.to_owned();
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/docker-node");
    assert!(
        Command::new("docker")
            .args(["build", "-q", "-t", STANDIN, dir])
            .status()
            .unwrap()
            .success(),
        "building the stand-in image"
    );
    STANDIN.to_owned()
}

/// Remove everything this run labelled: containers, then networks.
fn clean(run: &str) {
    let filter = format!("label={LABEL}={run}");
    let ids = docker(&["ps", "-aq", "--filter", &filter]);
    for id in String::from_utf8_lossy(&ids.stdout).split_whitespace() {
        let _ = docker(&["rm", "-f", "-v", id]);
    }
    let nets = docker(&["network", "ls", "-q", "--filter", &filter]);
    for id in String::from_utf8_lossy(&nets.stdout).split_whitespace() {
        let _ = docker(&["network", "rm", id]);
    }
}

struct Node {
    child: Child,
    http: String,
    log: Arc<Mutex<String>>,
}

impl Drop for Node {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("--- the node's log ---\n{}", self.log.lock().unwrap());
        }
        let _ = post(&self.http, &serde_json::json!({ "t": "node.stop" }));
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // Only the child this test started, by its own handle.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn post(http: &str, body: &serde_json::Value) -> std::io::Result<(u16, String)> {
    let host = http.trim_start_matches("http://").to_owned();
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(&host)?;
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut answer = String::new();
    socket.read_to_string(&mut answer)?;
    let status = answer
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = answer
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    Ok((status, body))
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

fn container_running(name: &str) -> Option<bool> {
    let out = docker(&["inspect", "-f", "{{.State.Running}}", name]);
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim() == "true")
}

fn wait_for(what: &str, within: Duration, mut ok: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ok() {
        assert!(started.elapsed() < within, "never: {what}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Every frame a WebSocket client sees, kept for the test to look through.
fn watch(
    url: String,
    id: String,
    since: Option<u64>,
) -> (Arc<Mutex<Vec<Frame>>>, tokio::task::JoinHandle<()>) {
    let frames = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&frames);
    let task = tokio::spawn(async move {
        let mut client = ws::connect(
            &url,
            Hello {
                session: Some(id),
                since,
                ..Hello::default()
            },
            None,
        )
        .await
        .expect("attached");
        while let Some(frame) = client.next_frame().await {
            kept.lock().unwrap().push(frame);
        }
    });
    (frames, task)
}

fn customs(frames: &Arc<Mutex<Vec<Frame>>>, name: &str) -> Vec<serde_json::Value> {
    frames
        .lock()
        .unwrap()
        .iter()
        .filter_map(|f| match &f.event {
            AguiEvent::Custom { name: n, value } if n == name => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn phases(frames: &Arc<Mutex<Vec<Frame>>>) -> Vec<String> {
    customs(frames, "orrery.session.setup")
        .iter()
        .filter_map(|v| v["phase"].as_str().map(str::to_owned))
        .collect()
}

fn finished(frames: &Arc<Mutex<Vec<Frame>>>) -> usize {
    frames
        .lock()
        .unwrap()
        .iter()
        .filter(|f| matches!(f.event, AguiEvent::RunFinished { .. }))
        .count()
}

async fn until(what: &str, within: Duration, mut ok: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ok() {
        assert!(started.elapsed() < within, "never: {what}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn node_container_session_end_to_end() {
    if std::env::var("ORRERY_RUNNER_DOCKER").as_deref() != Ok("1") {
        eprintln!("skipped: set ORRERY_RUNNER_DOCKER=1 (and ORRERY_NODE_LINUX_BIN) to run it");
        return;
    }
    let Some(bin) = std::env::var_os("ORRERY_NODE_LINUX_BIN").map(PathBuf::from) else {
        eprintln!("skipped: ORRERY_NODE_LINUX_BIN names no Linux `orrery`");
        return;
    };
    let run = format!("run-{}", std::process::id());
    let image = image();
    let outcome = {
        let (run, image) = (run.clone(), image.clone());
        tokio::spawn(async move {
            body(&run, &image, &bin, false).await;
            body(&run, &image, &bin, true).await;
        })
        .await
    };
    clean(&run);
    if image == STANDIN {
        let _ = docker(&["image", "rm", "-f", STANDIN]);
    }
    let _ = docker(&[
        "image",
        "prune",
        "-f",
        "--filter",
        "label=orrery.node.test=standin",
    ]);
    if let Err(e) = outcome {
        std::panic::resume_unwind(e.into_panic());
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let to = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

/// `sh -c` in the container: whether it succeeded, and what it said.
fn inside(name: &str, line: &str) -> (bool, String) {
    let out = docker(&["exec", name, "bash", "-c", line]);
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[allow(clippy::too_many_lines)]
async fn body(run: &str, image: &str, bin: &Path, instance: bool) {
    let dir = workspace();
    let roots = tempfile::tempdir().unwrap();
    let toml_path = |p: &Path| p.display().to_string().replace('\\', "/");
    let shipped_beside = bin.parent().unwrap().join("extensions");
    let alone = tempfile::tempdir().unwrap();
    let (bin, network) = if instance {
        let copy = alone.path().join("orrery");
        std::fs::copy(bin, &copy).unwrap();
        (copy, "trusted")
    } else {
        (bin.to_path_buf(), "open")
    };
    let home = home_with(&format!(
        "[node]\nsessions = \"container\"\norrery_binary = \"{}\"\nimage = \"{image}\"\nworkspaces = \"{}\"\n[session]\nnetwork = \"{network}\"\n",
        toml_path(&bin),
        toml_path(roots.path()),
    ));
    if instance {
        copy_dir(&shipped_beside, &home.path().join(".orrery/extensions"));
    }
    // A repository whose own setup fails: the self-heal turn's case.
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(repo.path().join("README.md"), "hello\n").unwrap();
    std::fs::create_dir_all(repo.path().join(".orrery")).unwrap();
    std::fs::write(
        repo.path().join(".orrery/environment.toml"),
        "detect = false\n\n[[install]]\ncmd = \"echo installing; echo 'frobnicate: command not found' >&2; exit 3\"\n",
    )
    .unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-q", "-m", "first"]);

    // The node, in the foreground.
    let mut args = base(
        dir.path(),
        &[
            "text-turn.jsonl",
            "text-turn.jsonl",
            "text-turn.jsonl",
            "text-turn.jsonl",
        ],
    );
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(&args)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .env("ORRERY_NODE_LABEL", format!("{LABEL}={run}"))
        .env("ORRERY_NODE_IDLE_SECS", "3")
        .env_remove("ORRERY_ENDPOINT")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let log = Arc::new(Mutex::new(String::new()));
    {
        let log = Arc::clone(&log);
        let mut err = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                log.lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        });
    }
    let (mut pipe, mut http) = (String::new(), String::new());
    out.read_line(&mut pipe).unwrap();
    out.read_line(&mut http).unwrap();
    let node = Node {
        child,
        http: http.trim().to_owned(),
        log,
    };
    assert!(
        node.http.starts_with("http://"),
        "the node started: {}",
        node.log.lock().unwrap()
    );

    // A container node holds no session until asked.
    let (_, listed) = post(&node.http, &serde_json::json!({ "t": "sessions.list" })).unwrap();
    assert!(listed.contains("\"sessions\":[]"), "{listed}");

    let (status, made) = post(
        &node.http,
        &serde_json::json!({ "t": "sessions.new", "id": "r1", "repo": repo.path().display().to_string(), "prompt": "hello" }),
    )
    .unwrap();
    assert_eq!(status, 200, "{made}");
    let made: serde_json::Value = serde_json::from_str(&made).unwrap();
    let id = made["id"].as_str().unwrap().to_owned();
    assert_eq!(made["branch"], format!("agent/{id}"));
    let ws_dir = PathBuf::from(made["workspace"].as_str().unwrap());
    assert!(
        ws_dir.join("README.md").is_file(),
        "a clone of its own: {made}"
    );
    let url = format!("{}/ws", node.http.replace("http://", "ws://"));

    let (frames, task) = watch(url.clone(), id.clone(), None);
    let name = format!("orrery-{id}");
    until("the container is ready", Duration::from_secs(240), || {
        let p = phases(&frames);
        assert!(
            !p.iter().any(|p| p == "failed"),
            "it failed: {:?} / {}",
            customs(&frames, "orrery.session.setup"),
            node.log.lock().unwrap()
        );
        p.iter().any(|p| p == "ready")
    })
    .await;
    let setup = customs(&frames, "orrery.session.setup");
    let report = setup
        .iter()
        .find(|v| v["phase"] == "setup")
        .expect("the setup report");
    assert_eq!(report["report"]["ok"], false, "{report}");
    assert!(
        setup.iter().any(|v| v["phase"] == "install"
            && v["line"].as_str().is_some_and(|l| l.contains("frobnicate"))),
        "the install's output streams: {setup:?}"
    );
    let heal = setup
        .iter()
        .find(|v| v["phase"] == "self-heal")
        .expect("a self-heal brief");
    let brief = heal["brief"].as_str().unwrap();
    assert!(brief.contains("frobnicate: command not found"), "{brief}");
    assert!(brief.contains(".orrery/environment.toml"), "{brief}");
    assert_eq!(container_running(&name), Some(true));
    let gate = format!("{name}-orrery-egress");
    assert_eq!(container_running(&gate), instance.then_some(true));
    if instance {
        for direct in ["1.1.1.1/443", "169.254.169.254/80", "github.com/443"] {
            let (reached, _) = inside(&name, &format!("timeout 5 bash -c '</dev/tcp/{direct}'"));
            assert!(!reached, "{direct} is reached around the gate");
        }
        let (_, said) = inside(
            &name,
            "exec 3<>/dev/tcp/orrery-egress/3128; printf 'CONNECT evil.example:443 HTTP/1.1\\r\\n\\r\\n' >&3; head -n 1 <&3",
        );
        assert!(said.contains("403"), "{said}");
        let log = docker(&["logs", &gate]);
        let log = String::from_utf8_lossy(&log.stdout).into_owned();
        assert!(log.contains("refused evil.example"), "{log}");
    }

    // The brief's turn (and the prompt, steered into it or after it) ran in
    // the container and reached this client through the node.
    until("a turn finishes", Duration::from_secs(60), || {
        finished(&frames) >= 1
    })
    .await;

    // Live changes, from the node's watch of the session's clone.
    std::fs::write(ws_dir.join("README.md"), "hello\nfrom the host\n").unwrap();
    until("a change event", Duration::from_secs(20), || {
        customs(&frames, "orrery.session.changes").iter().any(|v| {
            v["files"]
                .as_array()
                .is_some_and(|f| f.iter().any(|f| f["path"] == "README.md"))
        })
    })
    .await;

    // Nobody attached and nothing running: it hibernates.
    task.abort();
    let last = frames.lock().unwrap().last().map(|f| f.seq);
    tokio::task::spawn_blocking({
        let name = name.clone();
        move || {
            wait_for("hibernated", Duration::from_secs(60), || {
                container_running(&name) == Some(false)
            })
        }
    })
    .await
    .unwrap();
    let (_, listed) = post(&node.http, &serde_json::json!({ "t": "sessions.list" })).unwrap();
    assert!(
        listed.contains(&id),
        "still listed while hibernated: {listed}"
    );

    // The next message resumes it.
    let (frames, task) = watch(url.clone(), id.clone(), last);
    let before = finished(&frames);
    let (status, answer) = post(
        &node.http,
        &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": id, "input": { "text": "again" } }),
    )
    .unwrap();
    assert_eq!(status, 200, "{answer}");
    assert!(answer.contains("queued"), "{answer}");
    until("resumed and answered", Duration::from_secs(120), || {
        phases(&frames).iter().any(|p| p == "resumed") && finished(&frames) > before
    })
    .await;
    assert_eq!(container_running(&name), Some(true));
    task.abort();

    // Ending it removes the container and the clone.
    let (status, ended) = post(
        &node.http,
        &serde_json::json!({ "t": "sessions.end", "id": "e1", "session": id }),
    )
    .unwrap();
    assert_eq!(status, 200, "{ended}");
    assert_eq!(container_running(&name), None, "the container is gone");
    assert_eq!(container_running(&gate), None, "its gate too");
    assert!(!ws_dir.exists(), "the clone is gone");
    drop(node);
}
