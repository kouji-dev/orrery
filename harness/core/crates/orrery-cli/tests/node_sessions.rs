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
    let mut args = base(dir, streams);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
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
