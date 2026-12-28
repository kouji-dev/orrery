//! `sessions.new` on a host node (harness decision 0046): a session on a
//! repository gets a worktree on `agent/<session>`, runs its first prompt,
//! streams `orrery.session.changes` as files change, reports its state in
//! `sessions.list`, and `sessions.end` removes the worktree. Fixture provider
//! only; the node runs in a home of its own.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{base, home_with, workspace};
use orrery_transport::frame::Hello;
use orrery_transport::listener::ws;

fn sandboxed<'a>(cmd: &'a mut Command, home: &Path) -> &'a mut Command {
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped());
    cmd.env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env_remove("ORRERY_ENDPOINT")
        .env_remove("ORRERY_NODE_TOKEN")
}

struct Node {
    child: Child,
    http: String,
}

impl Drop for Node {
    fn drop(&mut self) {
        let _ = post(&self.http, &serde_json::json!({ "t": "node.stop" }));
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        // Only the child this test started, by its own handle.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn node(dir: &Path, home: &Path, streams: &[&str]) -> Node {
    node_with(dir, home, streams, &[])
}

/// [`node`], with more global flags.
fn node_with(dir: &Path, home: &Path, streams: &[&str], flags: &[&str]) -> Node {
    node_started_in(dir, dir, home, streams, flags)
}

/// [`node_with`], started from `here`, a folder inside `dir`.
fn node_started_in(here: &Path, dir: &Path, home: &Path, streams: &[&str], flags: &[&str]) -> Node {
    let mut args = common::args(&base(dir, streams), flags);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .args(&args)
        .current_dir(here)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let (mut pipe, mut http) = (String::new(), String::new());
    out.read_line(&mut pipe).unwrap();
    out.read_line(&mut http).unwrap();
    let mut err = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = err.read_to_string(&mut sink);
    });
    Node {
        child,
        http: http.trim().to_owned(),
    }
}

/// `POST /control`, and the body of its answer: `(status, body)`.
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

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn a_repo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(repo.path().join("README.md"), "hello\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-q", "-m", "first"]);
    repo
}

async fn next_custom(client: &mut ws::WsClient, name: &str, within: Duration) -> serde_json::Value {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let frame = tokio::time::timeout_at(deadline, client.next_frame())
            .await
            .unwrap_or_else(|_| panic!("no `{name}` within {within:?}"))
            .expect("the connection stays open");
        if let orrery_agui::AguiEvent::Custom { name: n, value } = frame.event
            && n == name
        {
            return value;
        }
    }
}

/// Platform plan 10: a session on a repository says, in its banner, the
/// repository named and its own branch, not the node's `--workspace`.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_on_a_repo_names_the_repo_and_its_branch_in_its_banner() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let (status, body) = post(
        &node.http,
        &serde_json::json!({
            "t": "sessions.new",
            "id": "r1",
            "repo": repo.path().display().to_string(),
        }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
    let made: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    let id = made["id"].as_str().expect("an id").to_owned();
    let url = format!("{}/ws", node.http.replace("http://", "ws://"));
    let mut client = ws::connect(
        &url,
        Hello {
            session: Some(id.clone()),
            ..Hello::default()
        },
        None,
    )
    .await
    .expect("attached");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let banner = loop {
        let frame = tokio::time::timeout_at(deadline, client.next_frame())
            .await
            .expect("the screen within 20 s")
            .expect("the connection stays open");
        if let orrery_agui::AguiEvent::StateSnapshot { snapshot } = frame.event
            && let Some(nodes) = snapshot["ui"]["nodes"].as_object()
            && let Some(b) = nodes.values().find(|n| n["type"] == "banner")
        {
            break b.clone();
        }
    };
    assert_eq!(
        banner["workspace"],
        repo.path().display().to_string(),
        "{banner}"
    );
    assert_eq!(banner["branch"], format!("agent/{id}"), "{banner}");
    drop(node);
}

/// The whole round: new on a repository, the prompt runs, changes stream,
/// the listing says what it is doing, end removes the worktree.
#[tokio::test(flavor = "multi_thread")]
async fn sessions_new_on_a_repo_runs_streams_changes_and_ends() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);

    let (status, body) = post(
        &node.http,
        &serde_json::json!({
            "t": "sessions.new",
            "id": "r1",
            "repo": repo.path().display().to_string(),
            "prompt": "what is in here?",
        }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
    let made: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    let id = made["id"].as_str().expect("an id").to_owned();
    assert_eq!(made["branch"], format!("agent/{id}"), "{made}");
    assert_eq!(made["repo"], repo.path().display().to_string(), "{made}");
    assert!(made.get("machine").is_some(), "{made}");
    let ws_dir = std::path::PathBuf::from(made["workspace"].as_str().expect("a workspace"));
    assert!(
        ws_dir.join("README.md").is_file(),
        "a worktree of the repo: {made}"
    );
    assert_eq!(
        git(&ws_dir, &["rev-parse", "--abbrev-ref", "HEAD"]),
        format!("agent/{id}"),
        "the worktree is on the session's branch"
    );

    // The first prompt ran; the listing says so.
    let started = Instant::now();
    loop {
        let (_, listed) = post(&node.http, &serde_json::json!({ "t": "sessions.list" })).unwrap();
        let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
        let row = listed["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id.as_str())
            .cloned()
            .expect("listed");
        assert_eq!(row["repo"]["branch"], format!("agent/{id}"), "{row}");
        if row["state"] == "done" {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "never done: {row}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // Live changes, on the wire, as the file changes.
    let url = format!("{}/ws", node.http.replace("http://", "ws://"));
    let mut client = ws::connect(
        &url,
        Hello {
            session: Some(id.clone()),
            ..Hello::default()
        },
        None,
    )
    .await
    .expect("attached");
    std::fs::write(ws_dir.join("README.md"), "hello\nworld\n").unwrap();
    std::fs::write(ws_dir.join("new.txt"), "a\nb\nc\n").unwrap();
    let mut value = next_custom(
        &mut client,
        "orrery.session.changes",
        Duration::from_secs(20),
    )
    .await;
    // The two writes may land in one flush or two; the set is whole either way.
    while value["files"].as_array().map_or(0, Vec::len) < 2 {
        value = next_custom(
            &mut client,
            "orrery.session.changes",
            Duration::from_secs(20),
        )
        .await;
    }
    let files = value["files"].as_array().unwrap();
    let readme = files
        .iter()
        .find(|f| f["path"] == "README.md")
        .expect("README.md");
    assert_eq!(readme["kind"], "modified", "{value}");
    assert_eq!(readme["add"], 1, "{value}");
    let new = files
        .iter()
        .find(|f| f["path"] == "new.txt")
        .expect("new.txt");
    assert_eq!(new["kind"], "added", "{value}");
    assert_eq!(value["totals"]["files"], 2, "{value}");

    // `sessions.end` over the WebSocket: the worktree and its branch go.
    let ended = client
        .into_split()
        .1
        .raw(serde_json::json!({ "t": "sessions.end", "id": "e1", "session": id }))
        .await
        .expect("ended");
    assert_eq!(ended["ended"], id.as_str());
    assert!(!ws_dir.exists(), "the worktree is removed");
    let branches = git(repo.path(), &["branch", "--list", &format!("agent/{id}")]);
    assert!(branches.is_empty(), "the branch is removed: {branches}");
    drop(node);
}

/// A repository that is not there is refused, saying what to name instead.
#[test]
fn sessions_new_refuses_what_is_not_a_repo() {
    let (dir, home) = (workspace(), home_with(""));
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let nowhere = dir.path().join("no-such-dir");
    let (status, body) = post(
        &node.http,
        &serde_json::json!({ "t": "sessions.new", "id": "r2", "repo": nowhere.display().to_string() }),
    )
    .unwrap();
    assert_eq!(status, 422, "{body}");
    assert!(body.contains("neither a git URL nor a directory"), "{body}");

    let plain = tempfile::tempdir().unwrap();
    let (status, body) = post(
        &node.http,
        &serde_json::json!({ "t": "sessions.new", "id": "r3", "repo": plain.path().display().to_string() }),
    )
    .unwrap();
    assert_eq!(status, 422, "{body}");
    assert!(body.contains("not a git repository"), "{body}");
}

/// The json output is the kernel's turn events and nothing else: a file the
/// turn writes in a git workspace never puts `orrery.session.changes` on it
/// (decision 0046 §2, as `orrery.ui.anim` in decision 0043 §2).
#[test]
fn run_json_never_carries_live_changes() {
    let (repo, home) = (a_repo(), home_with(""));
    let mut args = base(
        repo.path(),
        &["tool-call-write-docs.jsonl", "text-turn.jsonl"],
    );
    args.extend([
        "--json".to_owned(),
        "run".to_owned(),
        "-p".to_owned(),
        "write the notes".to_owned(),
    ]);
    let out = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        repo.path().join("docs/notes.md").is_file(),
        "the turn wrote the file"
    );
    assert!(!stdout.contains("orrery.session.changes"), "{stdout}");
}

/// Found running the stack: a permission key the cloud wrote while the node
/// ran (`permissions.shell = "ask"`, the per-action form) did not reach the
/// next session, which kept the rules the node read at start; and a node
/// with nobody attached denied the ask at once. Now a new session reads the
/// layers as they are, and its prompt is held (`waiting`, `needs_you`).
#[test]
fn a_new_session_reads_the_rules_written_since_the_node_started_and_holds_the_ask() {
    let (dir, home) = (workspace(), home_with(""));
    let repo = a_repo();
    let node = node(
        dir.path(),
        home.path(),
        &["tool-call-consent.jsonl", "text-turn.jsonl"],
    );
    // What `/node/config` merges into the user layer, after the node started.
    std::fs::write(
        home.path().join(".orrery").join("config.toml"),
        "[permissions]\nshell = \"ask\"\n",
    )
    .unwrap();
    let (status, made) = post(
        &node.http,
        &serde_json::json!({ "t": "sessions.new", "repo": repo.path().display().to_string(), "prompt": "clean" }),
    )
    .unwrap();
    assert_eq!(status, 200, "{made}");
    let id = serde_json::from_str::<serde_json::Value>(&made).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let started = Instant::now();
    loop {
        let (_, listed) = post(&node.http, &serde_json::json!({ "t": "sessions.list" })).unwrap();
        let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
        let row = listed["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id.as_str())
            .cloned();
        if let Some(row) = row
            && row["needs_you"] == true
        {
            assert_eq!(row["state"], "waiting", "{row}");
            assert_eq!(row["clients"], 0, "nobody is attached: {row}");
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the ask never opened: {listed}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// One session's row in `sessions.list`, when it is listed.
fn listed_row(node: &Node, id: &str) -> Option<serde_json::Value> {
    let (_, listed) = post(&node.http, &serde_json::json!({ "t": "sessions.list" })).ok()?;
    let listed: serde_json::Value = serde_json::from_str(&listed).ok()?;
    listed["sessions"]
        .as_array()?
        .iter()
        .find(|s| s["id"] == id)
        .cloned()
}

/// Wait until `id` is listed in `state`.
fn wait_state(node: &Node, id: &str, state: &str) -> serde_json::Value {
    let started = Instant::now();
    loop {
        let row = listed_row(node, id);
        if let Some(row) = &row
            && row["state"] == state
        {
            return row.clone();
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "`{id}` never `{state}`: {row:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A host session on a repository that ran one turn, on a fresh node: its id.
fn host_session_with_a_turn(node: &Node, repo: &Path) -> String {
    let (status, body) = post(
        &node.http,
        &serde_json::json!({
            "t": "sessions.new",
            "id": "n1",
            "repo": repo.display().to_string(),
            "prompt": "what is in here?",
        }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
    let made: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    let id = made["id"].as_str().expect("an id").to_owned();
    wait_state(node, &id, "done");
    id
}

/// Attach to `id`, and read frames until `done` says the stream holds what
/// the test waits for (or fail after `within`). Returns the client and every
/// frame seen, as JSON.
async fn attach_until(
    node: &Node,
    id: &str,
    within: Duration,
    done: impl Fn(&[serde_json::Value]) -> bool,
) -> (ws::WsClient, Vec<serde_json::Value>) {
    let url = format!("{}/ws", node.http.replace("http://", "ws://"));
    let mut client = ws::connect(
        &url,
        Hello {
            session: Some(id.to_owned()),
            ..Hello::default()
        },
        None,
    )
    .await
    .expect("attached");
    let seen = read_until(&mut client, Vec::new(), within, done).await;
    (client, seen)
}

async fn read_until(
    client: &mut ws::WsClient,
    mut seen: Vec<serde_json::Value>,
    within: Duration,
    done: impl Fn(&[serde_json::Value]) -> bool,
) -> Vec<serde_json::Value> {
    let deadline = tokio::time::Instant::now() + within;
    while !done(&seen) {
        let frame = tokio::time::timeout_at(deadline, client.next_frame())
            .await
            .unwrap_or_else(|_| panic!("not seen within {within:?}: {seen:#?}"))
            .expect("the connection stays open");
        seen.push(serde_json::to_value(&frame.event).unwrap());
    }
    seen
}

fn says(frames: &[serde_json::Value], text: &str) -> bool {
    frames.iter().any(|f| f.to_string().contains(text))
}

fn finished(frames: &[serde_json::Value]) -> usize {
    frames
        .iter()
        .filter(|f| f["type"] == "RUN_FINISHED")
        .count()
}

/// The ledger the node writes in its home.
fn host_ledger(home: &Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(home.join(".orrery/node/host-sessions.json"))
        .expect("the node wrote its host sessions down");
    serde_json::from_str(&text).expect("JSON")
}

/// Found by the upgrade drill: `orrery node down` ended the machine's host
/// sessions, and `node up` did not bring them back. Now a host session
/// survives the restart the way a container session survives idle: listed
/// `hibernated`, the first attach resumes it with its earlier turn in the
/// history, and a new turn runs.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_session_survives_node_down_and_up_hibernated() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let first = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let h1 = host_session_with_a_turn(&first, repo.path());
    let ws_dir = std::path::PathBuf::from(
        listed_row(&first, &h1).unwrap()["repo"]["workspace"]
            .as_str()
            .unwrap(),
    );

    // `orrery node down`: the node leaves cleanly.
    let down = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(["node", "down"])
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs");
    assert!(
        down.status.success(),
        "{}",
        String::from_utf8_lossy(&down.stderr)
    );
    drop(first);
    let rows = host_ledger(home.path());
    let row = rows
        .iter()
        .find(|r| r["id"] == h1.as_str())
        .expect("h1 written down");
    assert!(row["hibernated_at"].is_i64(), "hibernated at down: {row}");
    assert_eq!(row["ran"], true, "{row}");
    assert!(ws_dir.is_dir(), "its worktree stays: {}", ws_dir.display());

    // `node up` again: listed hibernated, on its repository.
    let second = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let row = wait_state(&second, &h1, "hibernated");
    assert_eq!(row["repo"]["branch"], format!("agent/{h1}"), "{row}");

    // The first attach resumes it, its earlier turn in front.
    let (mut client, seen) = attach_until(&second, &h1, Duration::from_secs(30), |f| {
        says(f, "three crates") && says(f, "\"resumed\"")
    })
    .await;
    let before = finished(&seen);
    assert!(before >= 1, "the earlier turn is in the history: {seen:#?}");
    assert_ne!(
        listed_row(&second, &h1).unwrap()["state"],
        "hibernated",
        "awake once attached"
    );

    // A new turn runs on the resumed session.
    let (status, answer) = post(
        &second.http,
        &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": h1, "input": { "text": "again" } }),
    )
    .unwrap();
    assert_eq!(status, 200, "{answer}");
    read_until(&mut client, seen, Duration::from_secs(30), |f| {
        finished(f) > before
    })
    .await;
    wait_state(&second, &h1, "done");
    // Its row is current again: awake, not hibernated.
    let rows = host_ledger(home.path());
    let row = rows
        .iter()
        .find(|r| r["id"] == h1.as_str())
        .expect("h1 kept");
    assert!(row.get("hibernated_at").is_none(), "{row}");
}

/// `orrery node run` started from `cwd` with no `--workspace` and no
/// `--state-dir`: the node's own state directory follows its cwd.
fn node_from(cwd: &Path, home: &Path, streams: &[&str]) -> Node {
    let mut args = Vec::new();
    for name in streams {
        args.push("--provider".to_owned());
        args.push(format!("fixture:{}", common::stream(name).display()));
    }
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .current_dir(cwd)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let (mut pipe, mut http) = (String::new(), String::new());
    out.read_line(&mut pipe).unwrap();
    out.read_line(&mut http).unwrap();
    let mut err = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = err.read_to_string(&mut sink);
    });
    Node {
        child,
        http: http.trim().to_owned(),
    }
}

/// `orrery node down`, and the node gone.
fn down(node: Node, home: &Path) {
    let out = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .args(["node", "down"])
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    drop(node);
}

/// Resume `id` on `node` by attaching (its history in front), run a new
/// turn on it, and wait for it to finish.
async fn resume_and_run(node: &Node, id: &str, turns_before: usize) {
    wait_state(node, id, "hibernated");
    let (mut client, seen) = attach_until(node, id, Duration::from_secs(30), |f| {
        says(f, "\"resumed\"") && finished(f) >= turns_before
    })
    .await;
    assert!(
        says(&seen, "three crates"),
        "its history is in front: {seen:#?}"
    );
    let before = finished(&seen);
    let (status, answer) = post(
        &node.http,
        &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": id, "input": { "text": "again" } }),
    )
    .unwrap();
    assert_eq!(status, 200, "{answer}");
    read_until(&mut client, seen, Duration::from_secs(30), |f| {
        finished(f) > before
    })
    .await;
    wait_state(node, id, "done");
}

/// Found in the dev ADE: a host session resumed after one restart, but the
/// resume wrote the new node's state directory (from its cwd) into the
/// session's row, so after a second `down` and an `up` from another cwd
/// the attach failed: "could not be resumed from its store (<new
/// cwd>\.orrery)". The store and the kernel id are the session's own, and
/// it resumes across any number of restarts, wherever the node starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_session_resumes_across_restarts_from_any_cwd() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let (cwd_a, cwd_b) = (workspace(), workspace());
    let first = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let h1 = host_session_with_a_turn(&first, repo.path());
    let row = |home: &Path| {
        host_ledger(home)
            .into_iter()
            .find(|r| r["id"] == h1.as_str())
            .expect("h1 written down")
    };
    let (kernel, store) = {
        let r = row(home.path());
        (r["kernel"].clone(), r["store"].clone())
    };
    assert!(
        Path::new(store.as_str().unwrap()).is_absolute(),
        "the store is absolute: {store}"
    );
    down(first, home.path());

    let streams = ["text-turn.jsonl"];
    let second = node_from(cwd_a.path(), home.path(), &streams);
    resume_and_run(&second, &h1, 1).await;
    let r = row(home.path());
    assert_eq!((&r["kernel"], &r["store"]), (&kernel, &store), "{r}");
    down(second, home.path());

    let third = node_from(cwd_b.path(), home.path(), &streams);
    resume_and_run(&third, &h1, 2).await;
    let r = row(home.path());
    assert_eq!((&r["kernel"], &r["store"]), (&kernel, &store), "{r}");
}

/// The same after a crash: no clean `down`, the ledger written on start and
/// on every run is enough. A session that never ran on no repository (the
/// node's own first one) is not brought back.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_session_survives_a_node_crash() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let mut first = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let c1 = host_session_with_a_turn(&first, repo.path());
    let fresh: Vec<String> = host_ledger(home.path())
        .iter()
        .filter(|r| r["id"] != c1.as_str())
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect();
    // Killed: only the child this test started, by its own handle.
    first.child.kill().unwrap();
    first.child.wait().unwrap();

    let second = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    wait_state(&second, &c1, "hibernated");
    for id in &fresh {
        assert!(
            listed_row(&second, id).is_none(),
            "an empty session is not brought back: {id}"
        );
    }
    let (status, answer) = post(
        &second.http,
        &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": c1, "input": { "text": "again" } }),
    )
    .unwrap();
    assert_eq!(status, 200, "a message resumes it: {answer}");
    wait_state(&second, &c1, "done");
    let (_, seen) = attach_until(&second, &c1, Duration::from_secs(30), |f| finished(f) >= 2).await;
    assert!(says(&seen, "three crates"), "{seen:#?}");
}

/// The `orrery.session.changes` values in `frames`, in order.
fn changes_values(frames: &[serde_json::Value]) -> Vec<serde_json::Value> {
    frames
        .iter()
        .filter(|f| f["type"] == "CUSTOM" && f["name"] == "orrery.session.changes")
        .map(|f| f["value"].clone())
        .collect()
}

/// The `orrery.session.setup` phases in `frames`, in order.
fn setup_phases(frames: &[serde_json::Value]) -> Vec<String> {
    frames
        .iter()
        .filter(|f| f["type"] == "CUSTOM" && f["name"] == "orrery.session.setup")
        .filter_map(|f| f["value"]["phase"].as_str().map(str::to_owned))
        .collect()
}

fn lists(value: &serde_json::Value, path: &str) -> bool {
    value["files"]
        .as_array()
        .is_some_and(|fs| fs.iter().any(|f| f["path"] == path))
}

/// Found in the running ADE: a host session resumed after a restart, its
/// worktree already holding work, published no live changes until a file
/// moved; its chat kept "resuming" forever (`resumed` with nothing after);
/// and the first-run welcome (`firstrun`) came up in the resumed
/// conversation. Now the watch starts from the worktree as it is, `ready`
/// follows `resumed`, and a resumed session gets no welcome.
#[tokio::test(flavor = "multi_thread")]
async fn a_resumed_session_reports_its_work_ends_setup_and_skips_the_welcome() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let first = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let h1 = host_session_with_a_turn(&first, repo.path());
    let ws_dir = std::path::PathBuf::from(
        listed_row(&first, &h1).unwrap()["repo"]["workspace"]
            .as_str()
            .unwrap(),
    );
    let down = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(["node", "down"])
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs");
    assert!(
        down.status.success(),
        "{}",
        String::from_utf8_lossy(&down.stderr)
    );
    drop(first);

    // Work in the worktree while no node watches it.
    std::fs::write(ws_dir.join("README.md"), "hello\nagain\n").unwrap();
    std::fs::write(ws_dir.join("left.txt"), "a\nb\n").unwrap();

    let second = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    wait_state(&second, &h1, "hibernated");
    let (_client, seen) = attach_until(&second, &h1, Duration::from_secs(30), |f| {
        setup_phases(f).iter().any(|p| p == "ready")
            && changes_values(f)
                .last()
                .is_some_and(|v| lists(v, "left.txt") && lists(v, "README.md"))
    })
    .await;
    let first_changes = changes_values(&seen).into_iter().next().unwrap();
    assert!(
        lists(&first_changes, "left.txt") && lists(&first_changes, "README.md"),
        "the first changes event holds the work already there: {first_changes}"
    );
    let phases = setup_phases(&seen);
    let resumed = phases.iter().position(|p| p == "resumed").expect("resumed");
    assert!(
        phases[resumed..].iter().any(|p| p == "ready"),
        "setup ends after `resumed`: {phases:?}"
    );
    assert!(
        !says(&seen, "\"firstrun\""),
        "a resumed conversation is not a first run: {seen:#?}"
    );
}

/// Found in the running ADE: after the person's own `workspace.commit`
/// (decision 0051), the live changes still listed the committed files: a
/// commit moves only `.git`, which no worktree event shows. Now the node
/// reads the workspace again and publishes the set without them.
#[tokio::test(flavor = "multi_thread")]
async fn the_persons_commit_empties_the_live_changes() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    git(repo.path(), &["config", "user.name", "T"]);
    git(repo.path(), &["config", "user.email", "t@example.com"]);
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let id = host_session_with_a_turn(&node, repo.path());
    let ws_dir = std::path::PathBuf::from(
        listed_row(&node, &id).unwrap()["repo"]["workspace"]
            .as_str()
            .unwrap(),
    );
    let (mut client, seen) = attach_until(&node, &id, Duration::from_secs(30), |f| {
        says(f, "three crates")
    })
    .await;
    std::fs::write(ws_dir.join("note.txt"), "one\n").unwrap();
    let seen = read_until(&mut client, seen, Duration::from_secs(20), |f| {
        changes_values(f)
            .last()
            .is_some_and(|v| lists(v, "note.txt"))
    })
    .await;

    let (status, body) = post(
        &node.http,
        &serde_json::json!({ "t": "workspace.commit", "id": "c1", "session": id, "message": "add a note" }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
    let seen = read_until(&mut client, seen, Duration::from_secs(20), |f| {
        changes_values(f)
            .last()
            .is_some_and(|v| v["totals"]["files"] == 0)
    })
    .await;
    let last = changes_values(&seen).pop().unwrap();
    assert!(!lists(&last, "note.txt"), "{last}");
    assert!(
        last["changed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["path"] == "note.txt" && c["kind"] == "clean"),
        "{last}"
    );
}

/// $1 in, $2 out, per million: `text-turn` (812 in, 11 out) costs 834 micro-USD.
const PRICED: &str = "\
[prices.fixture]
inputPerMillion = 1000000
outputPerMillion = 2000000
";

/// After a turn, the session's row carries what it cost and how full its
/// context is, read off its own frames (the footer every chat shows):
/// `cost_usd` priced, `ctx_pct` measured against the window the fixture's
/// catalog lists (812 of 200,000 rounds to 0, which is not `null`). The
/// standalone harness prints exactly what it did before.
#[test]
fn a_row_reports_cost_and_context_after_a_turn() {
    let (dir, home, repo) = (workspace(), home_with(PRICED), a_repo());
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let fresh = {
        let (status, body) = post(
            &node.http,
            &serde_json::json!({ "t": "sessions.new", "id": "n0", "repo": repo.path().display().to_string() }),
        )
        .unwrap();
        assert_eq!(status, 200, "{body}");
        serde_json::from_str::<serde_json::Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let before = listed_row(&node, &fresh).expect("listed");
    assert!(
        before["cost_usd"].is_null() && before["ctx_pct"].is_null(),
        "nothing ran, nothing is known: {before}"
    );
    assert!(
        before.get("cost_usd").is_some() && before.get("ctx_pct").is_some(),
        "the fields are always on the row: {before}"
    );

    let id = host_session_with_a_turn(&node, repo.path());
    let row = listed_row(&node, &id).expect("listed");
    assert_eq!(row["cost_usd"], 0.000_834, "{row}");
    assert_eq!(row["ctx_pct"], 0, "the fixture's window is known: {row}");
    drop(node);

    // `run -p` and `--json` are untouched by the row's new fields.
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let plain = common::orrery_in(home.path(), &common::args(&base, &["run", "-p", "hi"]));
    assert!(
        plain.status.success(),
        "{}",
        String::from_utf8_lossy(&plain.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&plain.stdout).trim(),
        common::FINAL_TEXT
    );
    let json = common::orrery_in(
        home.path(),
        &common::args(&base, &["run", "-p", "hi", "--json"]),
    );
    assert!(
        json.status.success(),
        "{}",
        String::from_utf8_lossy(&json.stderr)
    );
    let out = String::from_utf8_lossy(&json.stdout);
    assert!(
        !out.contains("cost_usd") && !out.contains("ctx_pct"),
        "{out}"
    );
    let finished = common::jsonl(&json.stdout)
        .into_iter()
        .find(|f| f["type"] == "RUN_FINISHED")
        .expect("the run finished");
    assert_eq!(finished["result"]["micro_usd"], 834, "{finished}");
}

/// A turn whose prompt was 50,000 tokens, in a model whose catalog says it
/// holds 200,000: the session's row says its context is a quarter full — the
/// footer's meter, read off the frames. `run -p` and `--json` print what they
/// did before: no meter, no limit.
#[test]
fn a_row_reports_how_full_the_context_is_against_the_models_window() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let stream = dir.path().join("big-prompt.jsonl");
    std::fs::write(
        &stream,
        "{\"t\":\"started\",\"id\":\"msg_big\"}\n\
         {\"t\":\"text-delta\",\"text\":\"Read it all.\"}\n\
         {\"t\":\"usage\",\"usage\":{\"input_tokens\":50000,\"output_tokens\":4,\"cache_hits\":0}}\n\
         {\"t\":\"done\",\"stop\":\"end-turn\"}\n",
    )
    .unwrap();
    let stream = stream.display().to_string();
    let node = node(dir.path(), home.path(), &[&stream]);
    let id = host_session_with_a_turn(&node, repo.path());
    let row = listed_row(&node, &id).expect("listed");
    assert_eq!(row["ctx_pct"], 25, "50,000 of 200,000: {row}");
    drop(node);

    let base = base(dir.path(), &[&stream]);
    let plain = common::orrery_in(home.path(), &common::args(&base, &["run", "-p", "hi"]));
    assert!(
        plain.status.success(),
        "{}",
        String::from_utf8_lossy(&plain.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&plain.stdout).trim(),
        "Read it all."
    );
    let json = common::orrery_in(
        home.path(),
        &common::args(&base, &["run", "-p", "hi", "--json"]),
    );
    assert!(
        json.status.success(),
        "{}",
        String::from_utf8_lossy(&json.stderr)
    );
    let out = String::from_utf8_lossy(&json.stdout);
    assert!(
        !out.contains("\"limit\"") && !out.contains("ctx_pct"),
        "{out}"
    );
}

/// The session's turns as its store holds them, re-encoded by `orrery
/// replay --json`: what a model pass leaves behind, read without a node.
fn stored_frames(home: &Path, kernel: &str, store: &str) -> Vec<serde_json::Value> {
    let out = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .args(["--state-dir", store, "--json", "replay", kernel])
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// How many frames carry `text`.
fn count(frames: &[serde_json::Value], text: &str) -> usize {
    frames
        .iter()
        .filter(|f| f.to_string().contains(text))
        .count()
}

/// Found in the dev ADE: the conversation gained another "Done" message
/// (a model pass) for every `/model` typed in the chat, which sent it as
/// `turn.submit` text, and it looked as if each restart added one. A command
/// sent as a message runs as the command, with no model pass; a resume runs
/// none either, and the history it replays holds each turn once, across any
/// number of restarts.
#[tokio::test(flavor = "multi_thread")]
async fn a_resume_runs_no_model_pass_and_replays_each_turn_once() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let streams = ["tool-call-write-docs.jsonl", "text-turn.jsonl"];
    let first = node(dir.path(), home.path(), &streams);
    let h1 = host_session_with_a_turn(&first, repo.path());
    let r = host_ledger(home.path())
        .into_iter()
        .find(|r| r["id"] == h1.as_str())
        .expect("h1 written down");
    let (kernel, store) = (
        r["kernel"].as_str().unwrap().to_owned(),
        r["store"].as_str().unwrap().to_owned(),
    );
    let stored = stored_frames(home.path(), &kernel, &store);
    let (runs, texts) = (finished(&stored), count(&stored, "three crates"));
    assert_eq!((runs, texts), (1, 1), "one turn, one answer: {stored:#?}");

    // A command typed as a message runs as the command: no model pass.
    let (status, answer) = post(
        &first.http,
        &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": h1, "input": { "text": "/help" } }),
    )
    .unwrap();
    assert_eq!(status, 200, "{answer}");
    let (_c, seen) = attach_until(&first, &h1, Duration::from_secs(30), |f| {
        says(f, "Type a message to talk to the model") && finished(f) >= 2
    })
    .await;
    assert_eq!(count(&seen, "three crates"), 1, "{seen:#?}");
    wait_state(&first, &h1, "done");
    let stored = stored_frames(home.path(), &kernel, &store);
    assert_eq!(
        (finished(&stored), count(&stored, "three crates")),
        (runs, texts),
        "`/help` is no model pass: {stored:#?}"
    );
    down(first, home.path());

    for _ in 0..2 {
        let node = node(dir.path(), home.path(), &streams);
        wait_state(&node, &h1, "hibernated");
        let (mut client, seen) = attach_until(&node, &h1, Duration::from_secs(30), |f| {
            setup_phases(f).iter().any(|p| p == "ready")
        })
        .await;
        // Long enough for a pass the resume started to show.
        let mut seen = seen;
        let quiet = tokio::time::Instant::now() + Duration::from_secs(2);
        while let Ok(Some(frame)) = tokio::time::timeout_at(quiet, client.next_frame()).await {
            seen.push(serde_json::to_value(&frame.event).unwrap());
        }
        assert_eq!(
            (finished(&seen), count(&seen, "three crates")),
            (runs, texts),
            "the history once, nothing run: {seen:#?}"
        );
        assert_eq!(
            listed_row(&node, &h1).unwrap()["state"],
            "done",
            "a resume runs nothing"
        );
        drop(client);
        down(node, home.path());
    }
    let after = stored_frames(home.path(), &kernel, &store);
    assert_eq!(
        (finished(&after), count(&after, "three crates")),
        (runs, texts),
        "no model pass on resume: {after:#?}"
    );
}

/// `run -p` / `--json` as before: a prompt is the model's, a line that only
/// starts with `/` (a path) included.
#[test]
fn run_json_still_sends_a_slash_led_prompt_to_the_model() {
    let (dir, home) = (workspace(), home_with(""));
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend([
        "--json".to_owned(),
        "run".to_owned(),
        "-p".to_owned(),
        "/usr/bin holds what?".to_owned(),
    ]);
    let out = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("three crates"), "{stdout}");
    assert!(stdout.contains("RUN_FINISHED"), "{stdout}");
}

/// The person's messages, in order, from `frames` (decision 0053).
fn user_messages(frames: &[serde_json::Value]) -> Vec<(String, String)> {
    frames
        .iter()
        .filter(|f| f["type"] == "CUSTOM" && f["name"] == "orrery.user.message")
        .map(|f| {
            assert_eq!(f["value"]["role"], "user", "{f}");
            (
                f["value"]["content"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                f["value"]["run_id"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

/// Each message comes before the run it opened.
fn before_its_run(frames: &[serde_json::Value]) {
    for (i, f) in frames.iter().enumerate() {
        if f["type"] == "CUSTOM" && f["name"] == "orrery.user.message" {
            let run = &f["value"]["run_id"];
            let started = frames
                .iter()
                .position(|g| g["type"] == "RUN_STARTED" && &g["runId"] == run)
                .unwrap_or_else(|| panic!("no RUN_STARTED for {run}: {frames:#?}"));
            assert!(i < started, "the message precedes its run: {frames:#?}");
        }
    }
}

/// Found by the owner beside the desktop app: a second client (Cloud web) showed
/// only the agent's answers, never what was asked, and neither did a
/// resumed session's history. Every prompt is on the stream as the
/// person's message (decision 0053): a late joiner gets the ones before it,
/// an attached client gets the next one live, and after `node down` / `up`
/// the history has each prompt once, in order, before its answer.
#[tokio::test(flavor = "multi_thread")]
async fn every_client_sees_the_persons_messages_live_in_history_and_after_a_restart() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let first = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    // Client A starts it with a prompt (`sessions.new`), and the turn runs.
    let id = host_session_with_a_turn(&first, repo.path());

    // Client B joins late: the first prompt is in what it is sent.
    let (mut b, seen) = attach_until(&first, &id, Duration::from_secs(30), |f| {
        !user_messages(f).is_empty() && finished(f) >= 1
    })
    .await;
    assert_eq!(
        user_messages(&seen)
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>(),
        ["what is in here?"]
    );

    // A sends another; B, attached, sees it come.
    let (status, answer) = post(
        &first.http,
        &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": id, "input": { "text": "and the tests?" } }),
    )
    .unwrap();
    assert_eq!(status, 200, "{answer}");
    let seen = read_until(&mut b, seen, Duration::from_secs(30), |f| {
        user_messages(f).len() >= 2 && finished(f) >= 2
    })
    .await;
    let live = user_messages(&seen);
    assert_eq!(
        live.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
        ["what is in here?", "and the tests?"]
    );
    let submitted: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        live[1].1,
        submitted["turn"].as_str().unwrap(),
        "the run the sender was told"
    );
    before_its_run(&seen);
    wait_state(&first, &id, "done");
    drop(b);

    // `node down`, `node up`: the resumed history has both, once each, in order.
    down(first, home.path());
    let second = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    wait_state(&second, &id, "hibernated");
    let (_c, history) = attach_until(&second, &id, Duration::from_secs(30), |f| {
        says(f, "\"resumed\"") && finished(f) >= 2
    })
    .await;
    let asked: Vec<String> = user_messages(&history)
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert_eq!(
        asked,
        ["what is in here?", "and the tests?"],
        "{history:#?}"
    );
    before_its_run(&history);
    // Each answer follows its prompt.
    let order: Vec<&str> = history
        .iter()
        .filter_map(|f| {
            if f["type"] == "CUSTOM" && f["name"] == "orrery.user.message" {
                Some("user")
            } else if f["type"] == "TEXT_MESSAGE_START" {
                Some("assistant")
            } else {
                None
            }
        })
        .collect();
    let mut compact = order.clone();
    compact.dedup();
    assert_eq!(
        compact,
        ["user", "assistant", "user", "assistant"],
        "{order:?}"
    );
}

/// `/providers` typed into a node session opens the provider setup there
/// (platform plan 11): a session with no provider is told to run it, so it
/// has to work where the session runs.
#[tokio::test(flavor = "multi_thread")]
async fn slash_providers_opens_the_setup_in_a_node_session() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let id = host_session_with_a_turn(&node, repo.path());
    let (status, answer) = post(
        &node.http,
        &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": id, "input": { "text": "/providers" } }),
    )
    .unwrap();
    assert_eq!(status, 200, "{answer}");
    // The command runs in the session, not as a model pass: with a provider
    // built in it lists them; this test build has none, which /providers
    // says the same way it does in bare `orrery`.
    let (_c, seen) = attach_until(&node, &id, Duration::from_secs(30), |f| {
        f.iter().any(|e| {
            let t = e.to_string();
            (e["type"] == "STATE_DELTA" && t.contains("\"pending\"") && t.contains("\"Providers\""))
                || t.contains("this build has no model providers")
        })
    })
    .await;
    assert_eq!(
        count(&seen, "three crates"),
        1,
        "no model pass for /providers: {seen:#?}"
    );
}

/// Every process start is allowed, so a shell call runs with nobody to ask.
const ALLOW_SPAWN: &str = "[permissions]\nallow = [\"spawn(*)\"]\n";

/// What `secret.txt` holds: shown in a frame only when the read was allowed.
const SECRET: &str = "the-words-only-a-read-shows";

/// A pass that calls `tool` with `input`, written into `dir`.
fn calling(dir: &Path, n: u32, tool: &str, input: &serde_json::Value) -> String {
    let path = dir.join(format!("call-{n}.jsonl"));
    let call = format!("0192f3a0-0000-7000-8000-0000000000{n:02}");
    let lines = [
        serde_json::json!({ "t": "started", "id": format!("msg_{n}") }),
        serde_json::json!({ "t": "tool-use-start", "call": call, "name": tool }),
        serde_json::json!({ "t": "tool-use-delta", "call": call, "json_fragment": input.to_string() }),
        serde_json::json!({ "t": "tool-use-end", "call": call }),
        serde_json::json!({ "t": "done", "stop": "tool-use" }),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&path, text).unwrap();
    path.display().to_string()
}

/// `sessions.new { folder }` with `prompt`: the status and the body.
fn new_in(node: &Node, folder: &Path, prompt: Option<&str>) -> (u16, String) {
    post(
        &node.http,
        &serde_json::json!({
            "t": "sessions.new",
            "id": "f1",
            "folder": folder.display().to_string(),
            "prompt": prompt,
        }),
    )
    .unwrap()
}

/// [`new_in`], started: the answer and the session's id.
fn started_in(node: &Node, folder: &Path, prompt: Option<&str>) -> (serde_json::Value, String) {
    let (status, body) = new_in(node, folder, prompt);
    assert_eq!(status, 200, "{body}");
    let made: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    let id = made["id"].as_str().expect("an id").to_owned();
    (made, id)
}

fn end(node: &Node, id: &str) {
    let (status, body) = post(
        &node.http,
        &serde_json::json!({ "t": "sessions.end", "id": "e1", "session": id }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
}

/// The banner of the last whole screen in `frames`.
fn banner(frames: &[serde_json::Value]) -> Option<serde_json::Value> {
    frames.iter().rev().find_map(|f| {
        f["snapshot"]["ui"]["nodes"]
            .as_object()?
            .values()
            .find(|n| n["type"] == "banner")
            .cloned()
    })
}

/// Whether the path in `said` is the directory `dir`, however each is spelled.
fn same(said: &serde_json::Value, dir: &Path) -> bool {
    let dir = dir.canonicalize().expect("the directory is there");
    said.as_str()
        .and_then(|s| Path::new(s).canonicalize().ok())
        .is_some_and(|s| s == dir)
}

/// Every file and directory under `dir`, with what each file holds.
fn tree(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.insert(path.clone(), Vec::new());
            found.extend(tree(&path));
        } else {
            let bytes = std::fs::read(&path).unwrap();
            found.insert(path, bytes);
        }
    }
    found
}

/// The project at `root` refuses to read `rule_path`, once it is trusted.
fn denies_reading(root: &Path, rule_path: &str) {
    std::fs::create_dir_all(root.join(".orrery")).unwrap();
    std::fs::write(
        root.join(".orrery/config.toml"),
        format!("[permissions]\ndeny = [\"read({rule_path})\"]\n"),
    )
    .unwrap();
}

/// `orrery trust grant` for `dir`, in the sandboxed home.
fn trust(home: &Path, dir: &Path) {
    let out = common::orrery_in(
        home,
        &common::args(&common::quiet(dir), &["trust", "grant"]),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A session on a folder that is no repository: the answer and the banner say
/// that folder, its tools read its files, and ending it changes nothing there.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_on_a_plain_folder_works_there_and_leaves_it_as_it_was() {
    let (dir, home) = (workspace(), home_with(""));
    let folder = tempfile::tempdir().unwrap();
    // The node's own workspace has a `Cargo.toml` too: only this one is right.
    std::fs::write(
        folder.path().join(common::TARGET),
        "[package]\nname = \"the-picked-folder\"\n",
    )
    .unwrap();
    let before = tree(folder.path());
    let node = node(
        dir.path(),
        home.path(),
        &["tool-call.jsonl", "text-turn.jsonl"],
    );

    let (made, id) = started_in(&node, folder.path(), Some("read the manifest"));
    assert!(same(&made["folder"], folder.path()), "{made}");
    assert!(
        made["repo"].is_null() && made["branch"].is_null(),
        "in place, on no branch of its own: {made}"
    );
    let (client, seen) = attach_until(&node, &id, Duration::from_secs(30), |f| {
        finished(f) >= 1 && banner(f).is_some()
    })
    .await;
    let shown = banner(&seen).unwrap();
    assert!(same(&shown["workspace"], folder.path()), "{shown}");
    assert!(says(&seen, "the-picked-folder"), "{seen:#?}");
    assert!(
        !says(&seen, "the-file-the-tool-really-read"),
        "the node's own workspace was read: {seen:#?}"
    );
    drop(client);

    end(&node, &id);
    assert!(listed_row(&node, &id).is_none(), "off the table");
    assert!(
        host_ledger(home.path())
            .iter()
            .all(|r| r["id"] != id.as_str()),
        "and forgotten: a restart does not bring it back"
    );
    assert_eq!(tree(folder.path()), before, "nothing made, nothing removed");
}

/// A folder inside a repository, as `orrery` started there (decision 0116
/// §1): the repository is the project, and file tools, the shell and `!`
/// start in the folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_on_a_subfolder_has_the_repository_as_root_and_starts_in_the_folder() {
    let (dir, home, repo) = (workspace(), home_with(ALLOW_SPAWN), a_repo());
    let inner = repo.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    let shell = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": "echo hi > shell.txt" }),
    );
    let node = node(
        dir.path(),
        home.path(),
        &["tool-call-write-docs.jsonl", &shell, "text-turn.jsonl"],
    );

    let (made, id) = started_in(&node, &inner, Some("write the notes"));
    assert!(same(&made["folder"], &inner), "{made}");
    let (_client, seen) = attach_until(&node, &id, Duration::from_secs(30), |f| {
        finished(f) >= 1 && banner(f).is_some()
    })
    .await;
    let shown = banner(&seen).unwrap();
    assert!(same(&shown["workspace"], repo.path()), "{shown}");
    assert_eq!(shown["branch"], "main", "as it is checked out: {shown}");

    // The person's own `!`, in the same place. Asked again until it ran: it is
    // refused while the turn's last work is still settling.
    let started = Instant::now();
    while !inner.join("typed.txt").is_file() && !repo.path().join("typed.txt").is_file() {
        let (status, answer) = post(
            &node.http,
            &serde_json::json!({ "t": "command", "id": orrery_proto::ReqId::new().to_string(), "session": id, "name": "!", "args": "echo hi > typed.txt" }),
        )
        .unwrap();
        assert_eq!(status, 200, "{answer}");
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "`!` wrote nothing in the repository"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    for made in ["docs/notes.md", "shell.txt", "typed.txt"] {
        assert!(inner.join(made).is_file(), "{made} is in the folder");
        assert!(!repo.path().join(made).exists(), "{made} is at the root");
    }

    end(&node, &id);
    assert!(inner.join("docs/notes.md").is_file(), "its work stays");
    assert!(
        git(repo.path(), &["branch", "--list", "agent/*"]).is_empty(),
        "no branch was made"
    );
}

/// A folder that cannot be used is refused, each with what to do, and starts
/// nothing.
#[test]
fn sessions_new_refuses_a_folder_it_cannot_use() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let count = || {
        let (_, listed) = post(&node.http, &serde_json::json!({ "t": "sessions.list" })).unwrap();
        let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
        listed["sessions"].as_array().unwrap().len()
    };
    let before = count();
    let here = repo.path().display().to_string();
    let missing = repo.path().join("no-such-dir").display().to_string();
    let file = repo.path().join("README.md").display().to_string();
    for (asked, why) in [
        (serde_json::json!({ "folder": "some/folder" }), "absolute"),
        (serde_json::json!({ "folder": missing }), "does not exist"),
        (serde_json::json!({ "folder": file }), "not a folder"),
        (
            serde_json::json!({ "folder": here, "repo": here }),
            "`repo`",
        ),
        (
            serde_json::json!({ "folder": here, "branch": "main" }),
            "`branch`",
        ),
    ] {
        let mut request = asked.clone();
        request["t"] = "sessions.new".into();
        request["id"] = "f1".into();
        let (status, body) = post(&node.http, &request).unwrap();
        assert_eq!(status, 422, "{asked}: {body}");
        assert!(
            body.contains("`folder`") && body.contains(why),
            "{asked}: {body}"
        );
    }
    assert_eq!(count(), before, "nothing was started");
}

/// Two folders with the same rules, one of them trusted: its rules hold and
/// its banner says so; the other's files change nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_folders_settings_apply_only_once_it_is_trusted() {
    let (dir, home) = (workspace(), home_with(""));
    let read = calling(
        dir.path(),
        1,
        "builtin.read",
        &serde_json::json!({ "path": "secret.txt" }),
    );
    let folder = || {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("secret.txt"), SECRET).unwrap();
        denies_reading(folder.path(), "./secret.txt");
        folder
    };
    let (trusted, untrusted) = (folder(), folder());
    trust(home.path(), trusted.path());
    let node = node(dir.path(), home.path(), &[&read, "text-turn.jsonl"]);

    for (folder, is_trusted) in [(&trusted, true), (&untrusted, false)] {
        let (_, id) = started_in(&node, folder.path(), Some("read the secret"));
        let (_client, seen) = attach_until(&node, &id, Duration::from_secs(30), |f| {
            finished(f) >= 1 && banner(f).is_some()
        })
        .await;
        let shown = banner(&seen).unwrap();
        assert_eq!(shown["trusted"], is_trusted, "{shown}");
        assert_eq!(
            says(&seen, SECRET),
            !is_trusted,
            "trusted: {is_trusted}; its deny rule holds only then: {seen:#?}"
        );
    }
}

/// A trusted folder whose settings do not resolve is refused with the file
/// and the line: going on with the node's rules would drop its `deny`.
#[test]
fn a_folder_whose_settings_do_not_resolve_is_refused_until_they_are_fixed() {
    let (dir, home) = (workspace(), home_with(""));
    let folder = tempfile::tempdir().unwrap();
    denies_reading(folder.path(), "./secret.txt");
    trust(home.path(), folder.path());
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);

    for broken in [
        "model = \"m\"\nconsent = = \n",
        "[permissions]\ndeny = [\"read(./secret.txt\"]\n",
    ] {
        std::fs::write(folder.path().join(".orrery/config.toml"), broken).unwrap();
        let (status, body) = new_in(&node, folder.path(), None);
        assert_eq!(status, 422, "{broken}: {body}");
        assert!(body.contains("config.toml:2"), "{broken}: {body}");
    }

    denies_reading(folder.path(), "./secret.txt");
    started_in(&node, folder.path(), None);

    // A session on a repository too, when the person's own file broke after
    // the node started.
    let repo = a_repo();
    let user = home.path().join(".orrery/config.toml");
    let new = || {
        post(
            &node.http,
            &serde_json::json!({ "t": "sessions.new", "id": orrery_proto::ReqId::new().to_string(), "repo": repo.path().display().to_string() }),
        )
        .unwrap()
    };
    for broken in [
        "[permissions]\ndeny = [\"read(./secret.txt\"]\n",
        "[budget]\nmaxUsd = \"3\"\n",
    ] {
        std::fs::write(&user, broken).unwrap();
        let (status, body) = new();
        assert_ne!(status, 200, "{broken}: {body}");
        assert!(body.contains("config.toml:2"), "{broken}: {body}");
    }
    std::fs::write(&user, "").unwrap();
    let (status, body) = new();
    assert_eq!(status, 200, "{body}");
}

/// A session on a profile that broke since is refused and kept: only one that
/// is gone is resumed without.
#[test]
fn a_session_whose_profile_broke_does_not_resume_without_it() {
    let profile = |write: &str| {
        format!("[profile.review]\nmodel = \"m\"\n[profile.review.permissions]\nwrite = {write}\n")
    };
    let (dir, home, repo) = (workspace(), home_with(&profile("false")), a_repo());
    let first = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let (status, body) = post(
        &first.http,
        &serde_json::json!({ "t": "sessions.new", "id": "p1", "repo": repo.path().display().to_string(), "agent": "review", "prompt": "hello" }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
    let made: serde_json::Value = serde_json::from_str(&body).unwrap();
    let id = made["id"].as_str().unwrap().to_owned();
    wait_state(&first, &id, "done");
    down(first, home.path());

    let user = home.path().join(".orrery/config.toml");
    std::fs::write(&user, profile("\"false\"")).unwrap();
    let second = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    wait_state(&second, &id, "hibernated");
    let submit = || {
        post(
            &second.http,
            &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": id, "input": { "text": "again" } }),
        )
        .unwrap()
    };
    let (status, body) = submit();
    assert_ne!(status, 200, "{body}");
    assert!(body.contains("write"), "it says what: {body}");

    std::fs::write(&user, "").unwrap();
    let (status, body) = submit();
    assert_eq!(status, 200, "gone, it resumes: {body}");
}

/// After a restart the session resumes in its folder, on its folder's
/// settings; while those do not resolve it is refused and kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_session_resumes_in_its_folder_with_its_settings() {
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let inner = repo.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    std::fs::write(inner.join("secret.txt"), SECRET).unwrap();
    denies_reading(repo.path(), "./inner/secret.txt");
    trust(home.path(), repo.path());
    let first = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let (_, id) = started_in(&first, &inner, Some("what is in here?"));
    wait_state(&first, &id, "done");
    let row = || {
        host_ledger(home.path())
            .into_iter()
            .find(|r| r["id"] == id.as_str())
            .expect("written down")
    };
    assert!(same(&row()["prepared"]["cwd"], &inner), "{}", row());
    down(first, home.path());

    // Its settings broke meanwhile: refused with the place, and still there.
    std::fs::write(repo.path().join(".orrery/config.toml"), "model = = \n").unwrap();
    let read = calling(
        dir.path(),
        1,
        "builtin.read",
        &serde_json::json!({ "path": "secret.txt" }),
    );
    let second = node(
        dir.path(),
        home.path(),
        &["tool-call-write-docs.jsonl", &read, "text-turn.jsonl"],
    );
    wait_state(&second, &id, "hibernated");
    let submit = || {
        post(
            &second.http,
            &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": id, "input": { "text": "again" } }),
        )
        .unwrap()
    };
    let (status, body) = submit();
    assert_ne!(status, 200, "{body}");
    assert!(body.contains("config.toml:1"), "{body}");
    assert_eq!(
        listed_row(&second, &id).expect("kept")["state"],
        "hibernated"
    );
    assert!(same(&row()["prepared"]["cwd"], &inner), "{}", row());

    denies_reading(repo.path(), "./inner/secret.txt");
    let (status, body) = submit();
    assert_eq!(status, 200, "fixed, it resumes: {body}");
    let (_client, seen) = attach_until(&second, &id, Duration::from_secs(30), |f| {
        finished(f) >= 2 && banner(f).is_some()
    })
    .await;
    assert!(inner.join("docs/notes.md").is_file(), "it works there");
    assert!(!says(&seen, SECRET), "its deny rule holds: {seen:#?}");
    let shown = banner(&seen).unwrap();
    assert_eq!(shown["trusted"], true, "{shown}");
    assert!(same(&shown["workspace"], repo.path()), "{shown}");
}

fn submit(node: &Node, id: &str, text: &str) {
    let (status, body) = post(
        &node.http,
        &serde_json::json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": id, "input": { "text": text } }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
}

/// A client still attached when its session ends reads on, and starts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_session_takes_no_work_from_a_client_still_attached() {
    let (dir, home) = (workspace(), home_with(ALLOW_SPAWN));
    let folder = tempfile::tempdir().unwrap();
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let (_, id) = started_in(&node, folder.path(), None);
    let (client, _) =
        attach_until(&node, &id, Duration::from_secs(30), |f| banner(f).is_some()).await;
    end(&node, &id);

    let ask = |mut request: serde_json::Value| {
        request["id"] = orrery_proto::ReqId::new().to_string().into();
        request["session"] = id.as_str().into();
        serde_json::from_value::<orrery_proto::Request>(request).expect("a request")
    };
    for request in [
        serde_json::json!({ "t": "turn.submit", "input": { "text": "more" } }),
        serde_json::json!({ "t": "run.send", "input": { "text": "more" } }),
        serde_json::json!({ "t": "command", "name": "!", "args": "echo hi > late.txt" }),
    ] {
        let why = client
            .request(&ask(request.clone()))
            .await
            .expect_err("the session is over")
            .to_string();
        assert!(why.contains("start a new one"), "{request}: {why}");
    }
    assert!(!folder.path().join("late.txt").exists());
}

/// The node's own session works where the node was started from, and still does after a restart from elsewhere.
#[tokio::test(flavor = "multi_thread")]
async fn the_nodes_own_session_resumes_in_its_cwd() {
    let (dir, home) = (workspace(), home_with(""));
    let inner = dir.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    let first = node_started_in(&inner, dir.path(), home.path(), &["text-turn.jsonl"], &[]);
    let (_, listed) = post(&first.http, &serde_json::json!({ "t": "sessions.list" })).unwrap();
    let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
    let id = listed["sessions"][0]["id"].as_str().unwrap().to_owned();
    submit(&first, &id, "hello");
    wait_state(&first, &id, "done");
    down(first, home.path());

    let second = node(
        dir.path(),
        home.path(),
        &["tool-call-write-docs.jsonl", "text-turn.jsonl"],
    );
    wait_state(&second, &id, "hibernated");
    submit(&second, &id, "write the notes");
    wait_state(&second, &id, "done");
    assert!(inner.join("docs/notes.md").is_file(), "where it started");
    assert!(!dir.path().join("docs/notes.md").exists());
}

/// A trusted folder's `[profiles] default` is `name`, declared as `body` says.
fn defaults_to(root: &Path, name: &str, body: &str) {
    std::fs::create_dir_all(root.join(".orrery")).unwrap();
    std::fs::write(
        root.join(".orrery/config.toml"),
        format!("[profiles]\ndefault = \"{name}\"\n[profile.{name}]\n{body}\n"),
    )
    .unwrap();
}

/// A folder whose default profile allows commands: not in force for a session
/// that named no profile, nor after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_resumed_session_is_held_to_the_rules_it_started_on() {
    let (dir, home) = (workspace(), home_with("consent = \"never\"\n"));
    let folder = tempfile::tempdir().unwrap();
    defaults_to(folder.path(), "loose", "permissions = { spawn = true }");
    trust(home.path(), folder.path());
    let command = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": "echo hi > ran.txt" }),
    );
    let streams = [command.as_str(), "text-turn.jsonl"];
    let first = node(dir.path(), home.path(), &streams);
    let (_, id) = started_in(&first, folder.path(), Some("run it"));
    wait_state(&first, &id, "done");
    assert!(!folder.path().join("ran.txt").exists(), "as it started");
    down(first, home.path());

    let second = node(dir.path(), home.path(), &streams);
    wait_state(&second, &id, "hibernated");
    submit(&second, &id, "run it again");
    wait_state(&second, &id, "done");
    assert!(!folder.path().join("ran.txt").exists(), "as it resumed");
}

/// The profile a session was asked for is the one its screen and commands
/// read, whatever the folder's default is.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_session_keeps_the_profile_it_was_asked_for() {
    let (dir, home) = (workspace(), home_with(""));
    let folder = tempfile::tempdir().unwrap();
    defaults_to(folder.path(), "review", "model = \"m\"");
    trust(home.path(), folder.path());
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let (status, body) = post(
        &node.http,
        &serde_json::json!({ "t": "sessions.new", "id": "f1", "folder": folder.path().display().to_string(), "agent": "default" }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
    let made: serde_json::Value = serde_json::from_str(&body).unwrap();
    let id = made["id"].as_str().unwrap();
    let (_client, seen) =
        attach_until(&node, id, Duration::from_secs(30), |f| banner(f).is_some()).await;
    let shown = banner(&seen).unwrap();
    assert_eq!(shown["harness"], "default", "{shown}");
}

/// A node in a trusted repository whose own settings name a default profile
/// and allow commands: a worktree of it, not trusted, has neither. Its
/// commands work there, and it is held to its own rules after a restart too.
#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_without_the_nodes_profile_works_on_its_own_settings() {
    let (dir, home, repo) = (workspace(), home_with("consent = \"never\"\n"), a_repo());
    defaults_to(
        repo.path(),
        "review",
        "model = \"m\"\n[permissions]\nallow = [\"spawn(*)\"]",
    );
    trust(home.path(), repo.path());
    let command = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": "echo hi > ran.txt" }),
    );
    let streams = [command.as_str(), "text-turn.jsonl"];
    let first = node(repo.path(), home.path(), &streams);
    let id = host_session_with_a_turn(&first, repo.path());
    let row = listed_row(&first, &id).unwrap();
    let ran = Path::new(row["repo"]["workspace"].as_str().unwrap()).join("ran.txt");
    assert!(!ran.exists(), "as it started");
    let (status, body) = post(
        &first.http,
        &serde_json::json!({ "t": "command", "id": orrery_proto::ReqId::new().to_string(), "session": id, "name": "profile" }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
    let (client, _) = attach_until(&first, &id, Duration::from_secs(30), |f| {
        says(f, "Profiles: ")
    })
    .await;
    drop(client);
    down(first, home.path());

    let second = node(repo.path(), home.path(), &streams);
    wait_state(&second, &id, "hibernated");
    submit(&second, &id, "run it again");
    wait_state(&second, &id, "done");
    assert!(!ran.exists(), "as it resumed");
}

/// The long command started under the process `root`, when there is one yet.
fn long_command_under(sys: &sysinfo::System, root: sysinfo::Pid) -> Option<sysinfo::Pid> {
    let name = if cfg!(windows) { "PING.EXE" } else { "sleep" };
    sys.processes().iter().find_map(|(pid, p)| {
        if !p.name().to_string_lossy().eq_ignore_ascii_case(name) {
            return None;
        }
        let mut up = p.parent();
        for _ in 0..16 {
            let parent = up?;
            if parent == root {
                return Some(*pid);
            }
            up = sys.process(parent)?.parent();
        }
        None
    })
}

/// `sessions.end` answers when the session is over: the command it ran is
/// gone, and the folder that command ran in can be removed at once, with a
/// client still attached, as a tab is when the person deletes its session.
#[tokio::test(flavor = "multi_thread")]
async fn ending_a_session_stops_its_command_and_frees_its_folder() {
    let (dir, home) = (workspace(), home_with(ALLOW_SPAWN));
    let folder = tempfile::tempdir().unwrap();
    let line = if cfg!(windows) {
        "ping -n 600 127.0.0.1"
    } else {
        "sleep 600"
    };
    let long = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": line }),
    );
    let node = node(dir.path(), home.path(), &[&long, "text-turn.jsonl"]);
    let (_, id) = started_in(&node, folder.path(), Some("wait for it"));
    let (_client, _) =
        attach_until(&node, &id, Duration::from_secs(30), |f| banner(f).is_some()).await;

    let root = sysinfo::Pid::from_u32(node.child.id());
    let mut sys = sysinfo::System::new();
    let started = Instant::now();
    let command = loop {
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        if let Some(pid) = long_command_under(&sys, root) {
            break pid;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the command never started under the node"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    };

    end(&node, &id);
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    assert!(sys.process(command).is_none(), "the command outlived it");
    let path = folder.path().to_path_buf();
    folder.close().expect("nothing holds the folder any more");
    assert!(!path.exists());
}

/// An extension installed after the node started is in the next session with
/// its settings, and without what the person did not grant.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_starts_an_extension_installed_since_on_its_own_record() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let (dir, home, repo) = (workspace(), home_with(""), a_repo());
    let none = serde_json::json!({});
    let streams = [
        calling(dir.path(), 1, "late.said", &none),
        calling(dir.path(), 2, "late.fetch", &none),
        "text-turn.jsonl".to_owned(),
    ];
    let streams: Vec<&str> = streams.iter().map(String::as_str).collect();
    let node = node(dir.path(), home.path(), &streams);

    let late = home.path().join(".orrery/extensions/late");
    std::fs::create_dir_all(&late).unwrap();
    std::fs::write(
        late.join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n\
         [extension]\nid = \"late\"\nversion = \"0.1.0\"\n\n\
         [provides]\ntools = [\"said\", \"fetch\"]\n\n\
         [requires]\nnet = [\"example.com\"]\n",
    )
    .unwrap();
    std::fs::write(
        late.join("index.mjs"),
        "import { defineExtension } from \"@getorrery/ext\";\n\
         const input = { type: \"object\", properties: {} };\n\
         export default defineExtension({ tools: {\n\
         \x20 said: { description: \"Say.\", input,\n\
         \x20   async run(_input, ctx) { return ctx.ui.text(`the word is ${ctx.config.word}`); } },\n\
         \x20 fetch: { description: \"Fetch.\", input, requires: [\"net\"],\n\
         \x20   async run(_input, ctx) { return ctx.ui.text(\"it ran with the network\"); } },\n\
         } });\n",
    )
    .unwrap();
    std::fs::write(
        home.path().join(".orrery/config.toml"),
        "[extensions.late]\nword = \"hello\"\ngranted = []\n",
    )
    .unwrap();

    let (status, body) = post(
        &node.http,
        &serde_json::json!({ "t": "sessions.new", "id": "l1", "repo": repo.path().display().to_string(), "prompt": "go" }),
    )
    .unwrap();
    assert_eq!(status, 200, "{body}");
    let made: serde_json::Value = serde_json::from_str(&body).unwrap();
    let id = made["id"].as_str().unwrap();
    let (_client, seen) =
        attach_until(&node, id, Duration::from_secs(60), |f| finished(f) >= 1).await;
    assert!(says(&seen, "the word is hello"), "{seen:#?}");
    assert!(
        says(&seen, "there is no tool called `late.fetch`"),
        "{seen:#?}"
    );
    assert!(!says(&seen, "it ran with the network"), "{seen:#?}");
}
