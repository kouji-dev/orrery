//! The person's own actions on a session's workspace (harness decision 0051):
//! `workspace.read`, `workspace.commit` and `workspace.push` on a host
//! session, over `POST /control` and the WebSocket; `session.worktree =
//! false`; and bare `orrery` / `orrery run -p` / `--json` unchanged by any of
//! it. Fixture provider only; the node runs in a home of its own; the remote
//! is a bare repository on disk.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{FINAL_TEXT, args, base, event_types, home_with, workspace};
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

fn node(dir: &Path, home: &Path) -> Node {
    let mut args = base(dir, &["text-turn.jsonl"]);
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

/// What `POST /control` answered.
struct Answer {
    status: u16,
    /// The `x-orrery-code` header, when there is one.
    code: Option<String>,
    body: String,
}

impl Answer {
    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }
}

fn post(http: &str, body: &serde_json::Value) -> std::io::Result<Answer> {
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
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let code = head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case("x-orrery-code")
            .then(|| v.trim().to_owned())
    });
    Ok(Answer {
        status,
        code,
        body: body.to_owned(),
    })
}

fn ask(node: &Node, body: serde_json::Value) -> Answer {
    post(&node.http, &body).expect("the node answers")
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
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

/// A repository with one commit, who-is-committing set in its own config
/// (the node's home has no global one), and a bare `origin` on disk.
fn a_repo() -> (tempfile::TempDir, tempfile::TempDir) {
    let repo = tempfile::tempdir().unwrap();
    let p = repo.path();
    git(p, &["init", "-q", "-b", "main"]);
    git(p, &["config", "user.name", "T"]);
    git(p, &["config", "user.email", "t@example.com"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    std::fs::write(p.join("README.md"), "hello\n").unwrap();
    git(p, &["add", "."]);
    git(p, &["commit", "-q", "-m", "first"]);
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare", "-b", "main"]);
    git(
        p,
        &[
            "remote",
            "add",
            "origin",
            &remote.path().display().to_string(),
        ],
    );
    (repo, remote)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Read, commit and push on a host session's worktree: over HTTP and the
/// WebSocket, each refusal with its code and the fix, each action audited as
/// the person's, and none of it a turn of the agent's.
#[tokio::test(flavor = "multi_thread")]
async fn workspace_read_commit_push_on_a_host_session() {
    let (dir, home) = (workspace(), home_with(""));
    let (repo, remote) = a_repo();
    let node = node(dir.path(), home.path());
    let made = ask(
        &node,
        serde_json::json!({ "t": "sessions.new", "id": "n1", "repo": repo.path().display().to_string() }),
    );
    assert_eq!(made.status, 200, "{}", made.body);
    let made = made.json();
    let id = made["id"].as_str().unwrap().to_owned();
    let ws_dir = PathBuf::from(made["workspace"].as_str().unwrap());
    assert!(
        !same_dir(&ws_dir, repo.path()),
        "a worktree of its own by default"
    );

    // workspace.read: the file's text; outside, binary and missing refused.
    std::fs::write(ws_dir.join("notes.md"), "a note\n").unwrap();
    let read = ask(
        &node,
        serde_json::json!({ "t": "workspace.read", "id": "r1", "session": id, "path": "notes.md" }),
    );
    assert_eq!(read.status, 200, "{}", read.body);
    let file = read.json();
    assert_eq!(file["text"], "a note\n");
    assert_eq!(file["bytes"], 7);
    for (path, code, says) in [
        ("../outside.txt", "outside_workspace", "inside it"),
        ("nope.md", "not_found", "does not exist"),
    ] {
        let refused = ask(
            &node,
            serde_json::json!({ "t": "workspace.read", "id": "r2", "session": id, "path": path }),
        );
        assert_eq!(refused.status, 422, "{}", refused.body);
        assert_eq!(refused.code.as_deref(), Some(code), "{}", refused.body);
        assert!(refused.body.contains(says), "{}", refused.body);
    }
    std::fs::write(ws_dir.join("logo.png"), [0x89, b'P', b'N', b'G', 0, 0]).unwrap();
    let binary = ask(
        &node,
        serde_json::json!({ "t": "workspace.read", "id": "r3", "session": id, "path": "logo.png" }),
    );
    assert_eq!(binary.code.as_deref(), Some("binary"), "{}", binary.body);
    std::fs::remove_file(ws_dir.join("logo.png")).unwrap();
    let nobody = ask(
        &node,
        serde_json::json!({ "t": "workspace.read", "id": "r4", "session": "0192f3a0-0000-7000-8000-00000000dead", "path": "a" }),
    );
    assert_eq!(
        nobody.code.as_deref(),
        Some("no_session"),
        "{}",
        nobody.body
    );

    // workspace.commit over the WebSocket: every change, the new sha back.
    let url = format!("{}/ws", node.http.replace("http://", "ws://"));
    let client = ws::connect(
        &url,
        Hello {
            session: Some(id.clone()),
            ..Hello::default()
        },
        None,
    )
    .await
    .expect("attached");
    let (_frames, requests) = client.into_split();
    let committed = requests
        .raw(serde_json::json!({ "t": "workspace.commit", "id": "c1", "session": id, "message": "add a note" }))
        .await
        .expect("committed");
    let sha = committed["sha"].as_str().expect("a sha").to_owned();
    assert_eq!(sha, git(&ws_dir, &["rev-parse", "HEAD"]));
    assert_eq!(git(&ws_dir, &["log", "-1", "--format=%s"]), "add a note");
    assert_eq!(
        git(&ws_dir, &["rev-parse", "--abbrev-ref", "HEAD"]),
        format!("agent/{id}"),
        "on the session's branch"
    );
    let again = ask(
        &node,
        serde_json::json!({ "t": "workspace.commit", "id": "c2", "session": id, "message": "again" }),
    );
    assert_eq!(
        again.code.as_deref(),
        Some("nothing_to_commit"),
        "{}",
        again.body
    );
    let empty = ask(
        &node,
        serde_json::json!({ "t": "workspace.commit", "id": "c3", "session": id, "message": " " }),
    );
    assert_eq!(empty.code.as_deref(), Some("bad_request"), "{}", empty.body);

    // workspace.push: the session's branch reaches origin, upstream set.
    let pushed = ask(
        &node,
        serde_json::json!({ "t": "workspace.push", "id": "p1", "session": id }),
    );
    assert_eq!(pushed.status, 200, "{}", pushed.body);
    let pushed = pushed.json();
    assert_eq!(pushed["ok"], true, "{pushed}");
    assert!(pushed["output"].is_string(), "{pushed}");
    assert_eq!(
        git(remote.path(), &["rev-parse", &format!("agent/{id}")]),
        sha,
        "the branch is on the remote"
    );

    // Audited as the person's, never as a tool call; nothing ran a turn.
    let audit = std::fs::read_to_string(dir.path().join(".orrery/audit/person.jsonl"))
        .expect("the person's actions are audited");
    let rows: Vec<serde_json::Value> = audit
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(rows.iter().all(|r| r["t"] == "person.action"), "{audit}");
    let ok = |action: &str| {
        rows.iter()
            .any(|r| r["action"] == action && r["outcome"] == "ok" && r["session"] == id.as_str())
    };
    assert!(
        ok("workspace.read") && ok("workspace.commit") && ok("workspace.push"),
        "{audit}"
    );
    assert!(
        rows.iter().any(|r| r["code"] == "outside_workspace"),
        "a refusal is audited with its code: {audit}"
    );
    assert!(
        !audit.contains("add a note"),
        "the message is digested, never kept"
    );
    let row = ask(&node, serde_json::json!({ "t": "sessions.list" })).json();
    let row = row["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id.as_str())
        .cloned()
        .unwrap();
    assert_eq!(row["state"], "idle", "no turn ran: {row}");
    drop(node);
}

/// `session.worktree = false` written by hand: the session works in the
/// repository named, as it is; ending it leaves the repository alone; a
/// branch other than the one checked out is refused, naming the key.
#[test]
fn session_worktree_false_works_in_the_repository_in_place() {
    let (dir, home) = (workspace(), home_with("[session]\nworktree = false\n"));
    let (repo, _remote) = a_repo();
    let node = node(dir.path(), home.path());
    let made = ask(
        &node,
        serde_json::json!({ "t": "sessions.new", "id": "n1", "repo": repo.path().display().to_string() }),
    );
    assert_eq!(made.status, 200, "{}", made.body);
    let made = made.json();
    let id = made["id"].as_str().unwrap().to_owned();
    assert!(
        same_dir(Path::new(made["workspace"].as_str().unwrap()), repo.path()),
        "in place: {made}"
    );
    assert_eq!(made["branch"], "main", "on what is checked out: {made}");

    std::fs::write(repo.path().join("here.txt"), "in place\n").unwrap();
    let read = ask(
        &node,
        serde_json::json!({ "t": "workspace.read", "id": "r1", "session": id, "path": "here.txt" }),
    );
    assert_eq!(read.json()["text"], "in place\n");
    let committed = ask(
        &node,
        serde_json::json!({ "t": "workspace.commit", "id": "c1", "session": id, "message": "here", "paths": ["here.txt"] }),
    );
    assert_eq!(committed.status, 200, "{}", committed.body);
    assert_eq!(
        committed.json()["sha"],
        git(repo.path(), &["rev-parse", "HEAD"])
    );

    let other = ask(
        &node,
        serde_json::json!({ "t": "sessions.new", "id": "n2", "repo": repo.path().display().to_string(), "branch": "other" }),
    );
    assert_eq!(other.status, 422, "{}", other.body);
    assert!(other.body.contains("session.worktree"), "{}", other.body);

    let ended = ask(
        &node,
        serde_json::json!({ "t": "sessions.end", "id": "e1", "session": id }),
    );
    assert_eq!(ended.status, 200, "{}", ended.body);
    assert!(
        repo.path().join("here.txt").is_file(),
        "the repository stays"
    );
    assert!(
        git(repo.path(), &["branch", "--list", "agent/*"]).is_empty(),
        "no branch was made"
    );
    drop(node);
}

/// A value that is not a boolean stops the node, naming the key and the fix
/// (decision 0003: a key written by hand is checked like any other).
#[test]
fn session_worktree_wrong_value_names_the_key() {
    let (dir, bad) = (workspace(), home_with("[session]\nworktree = \"no\"\n"));
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let out = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), bad.path())
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "a usage error");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("session.worktree"), "{said}");
    assert!(said.contains("true") && said.contains("false"), "{said}");
}

/// What `text-turn.jsonl` puts on the json output: the kernel's turn events,
/// as before decision 0051 and with nothing of it.
const TURN_EVENTS: &[&str] = &[
    "RUN_STARTED",
    "TEXT_MESSAGE_START",
    "TEXT_MESSAGE_CONTENT",
    "TEXT_MESSAGE_END",
    "RUN_FINISHED",
];

/// The turn events in order, a run of content deltas counted once: how many
/// pieces the text arrives in depends on the frame tick, not on the turn.
fn turn_of(types: &[String]) -> Vec<&str> {
    let mut turn: Vec<&str> = types
        .iter()
        .map(String::as_str)
        .filter(|t| TURN_EVENTS.contains(t))
        .collect();
    turn.dedup();
    turn
}

fn no_workspace_noise(stdout: &str) {
    for word in [
        "workspace.read",
        "workspace.commit",
        "workspace.push",
        "person.action",
    ] {
        assert!(!stdout.contains(word), "`{word}` on the output: {stdout}");
    }
}

/// The standalone harness is unchanged: `run -p` prints the final text and
/// only it, `run -p --json` and bare `orrery --json` (the interactive loop,
/// driven by a script one line at a time) carry the same turn events.
#[test]
fn standalone_orrery_output_is_unchanged() {
    let dir = workspace();
    let home = home_with("");
    let base = base(dir.path(), &["text-turn.jsonl"]);

    let plain = common::orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "what is in here?"]),
    );
    assert_eq!(
        plain.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&plain.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&plain.stdout).trim(), FINAL_TEXT);

    let json = common::orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "what is in here?", "--json"]),
    );
    assert_eq!(
        json.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&json.stderr)
    );
    let types = event_types(&json.stdout);
    let turn = turn_of(&types);
    assert_eq!(turn, TURN_EVENTS, "{types:?}");
    no_workspace_noise(&String::from_utf8_lossy(&json.stdout));

    let mut bare = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(args(&base, &["--json"]))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    bare.stdin
        .take()
        .unwrap()
        .write_all(b"what is in here?\n")
        .unwrap();
    let out = bare.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let types = event_types(&out.stdout);
    let turn = turn_of(&types);
    assert_eq!(turn, TURN_EVENTS, "{types:?}");
    assert!(stdout.contains("three crates"), "{stdout}");
    no_workspace_noise(&stdout);
    // Not joined: nothing of Cloud's is written (platform plan 14).
    for file in ["cloud.json", "cloud-keys.json", "config-push.json"] {
        assert!(
            !home.path().join(".orrery/node").join(file).exists(),
            "a machine that never joined has no {file}"
        );
    }
}
