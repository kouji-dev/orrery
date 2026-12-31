//! Plan 53 wave 3 (decisions 0146 §5, 0151), on the real binary in a home of
//! its own: `orrery node --stdio` starts a node when none runs, `orrery node
//! notify` sets a terminal's state, `orrery node asking` names the tool of a
//! permission without a word (decision 0216), and `orrery machine add|list|remove`
//! writes `config-ade.toml`. No SSH connection is made: the check is skipped
//! with `--no-check`, or pointed at a port nothing listens on.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use common::{home_with, workspace};
use serde_json::{Value, json};

fn sandboxed<'a>(cmd: &'a mut Command, home: &Path) -> &'a mut Command {
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env_remove("ORRERY_HOME")
        .env_remove("ORRERY_TERMINAL")
        .env_remove("ORRERY_ENDPOINT")
        .env_remove("ORRERY_TOKEN")
        .env_remove("ORRERY_NODE_TOKEN")
}

fn orrery(dir: &Path, home: &Path, args: &[&str]) -> Output {
    sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Stops the node the test started, however the test ends.
struct Down<'a>(&'a Path, &'a Path);

impl Drop for Down<'_> {
    fn drop(&mut self) {
        let _ = orrery(self.0, self.1, &["node", "down"]);
    }
}

/// The next line from `lines` that `matches`, within 30 s.
fn next(lines: &mpsc::Receiver<Value>, matches: impl Fn(&Value) -> bool) -> Value {
    loop {
        let line = lines
            .recv_timeout(Duration::from_secs(30))
            .expect("a line in time");
        if matches(&line) {
            return line;
        }
    }
}

fn reply(lines: &mpsc::Receiver<Value>, id: &str) -> Value {
    next(lines, |m| m["t"] == "reply" && m["reqId"] == id)
}

#[test]
fn stdio_starts_a_node_and_notify_sets_a_terminals_state() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let status = orrery(dir.path(), home.path(), &["node", "status", "--json"]);
    let status: Value = serde_json::from_slice(&status.stdout).expect("status is JSON");
    assert_eq!(status["running"], false, "no node yet: {status}");

    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .arg("--workspace")
        .arg(dir.path())
        .args(["node", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the orrery binary runs");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                let _ = tx.send(v);
            }
        }
    });
    let mut send = |v: Value| {
        writeln!(stdin, "{v}").unwrap();
        stdin.flush().unwrap();
    };
    send(json!({ "format": "json", "protocol": "1.0", "client": "test" }));
    let ack = next(&lines, |m| {
        m.get("protocol").is_some() || m.get("refused").is_some()
    });
    assert!(ack.get("refused").is_none(), "{ack}");

    let (cmd, args) = if cfg!(windows) {
        ("cmd", json!(["/c", "ping -n 60 127.0.0.1 >NUL"]))
    } else {
        ("sh", json!(["-c", "sleep 60"]))
    };
    send(
        json!({ "t": "terminal.open", "id": "o1", "command": cmd, "args": args,
                 "cwd": dir.path(), "state": "hooks" }),
    );
    let opened = reply(&lines, "o1");
    let id = opened["value"]["terminal"]
        .as_str()
        .expect("an id")
        .to_owned();

    let notify = |args: &[&str]| {
        orrery(
            dir.path(),
            home.path(),
            &[&["node", "notify"], args].concat(),
        )
    };
    let ok = notify(&["--terminal", &id, "--state", "working"]);
    assert!(ok.status.success(), "{}", said(&ok));
    assert!(ok.stdout.is_empty(), "a hook's notify prints nothing");
    send(json!({ "t": "terminal.list", "id": "l1" }));
    let list = reply(&lines, "l1");
    assert_eq!(list["value"]["terminals"][0]["state"], "working", "{list}");

    // A hook's JSON on a stdin that then stays open: its words are kept, and the state does not wait.
    for (state, hook) in [
        ("working", r#"{"prompt":"Rework refunds"}"#),
        ("done", r#"{"last_assistant_message":"Fixed"}"#),
        ("needs-you", ""),
        ("done", ""),
    ] {
        let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
            .arg("--workspace")
            .arg(dir.path())
            .args(["node", "notify", "--stdin", "--terminal", &id])
            .args(["--state", state])
            .stdin(Stdio::piped())
            .spawn()
            .expect("the orrery binary runs");
        let mut held = child.stdin.take().unwrap();
        held.write_all(hook.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
        drop(held);
    }
    send(json!({ "t": "terminal.said", "id": "s1", "terminal": id }));
    assert_eq!(
        reply(&lines, "s1")["value"],
        json!({ "prompt": "Rework refunds", "answer": "Fixed" })
    );

    // The tool a permission is asked for: its hook's name, in the launcher's list or not (decision 0216).
    for (n, tool, kind) in [(1, "Bash", "permission"), (2, "ExitPlanMode", "question")] {
        let hook = json!({ "hook_event_name": "PermissionRequest", "tool_name": tool });
        asking(
            dir.path(),
            home.path(),
            &["--terminal", &id],
            &hook.to_string(),
        );
        let asked = [
            "--state",
            "needs-you",
            "--ask",
            "permission",
            "--text",
            "Allow?",
        ];
        assert!(
            notify(&[&["--terminal", &id], &asked[..]].concat())
                .status
                .success()
        );
        let l = format!("asked{n}");
        send(json!({ "t": "terminal.list", "id": l }));
        let ask = reply(&lines, &l)["value"]["terminals"][0]["ask"].clone();
        assert_eq!(
            (&ask["id"], &ask["kind"]),
            (&json!(n), &json!(kind)),
            "{ask}"
        );
        assert_eq!(ask["tool"].as_str(), (kind == "permission").then_some(tool));
        assert!(
            notify(&["--terminal", &id, "--state", "done"])
                .status
                .success()
        );
    }

    asking(
        dir.path(),
        home.path(),
        &["--terminal", "t-99"],
        "{not json",
    );

    // Outside a node's terminal (no ORRERY_TERMINAL), it does nothing.
    let outside = notify(&["--state", "done"]);
    assert!(
        outside.status.success() && outside.stdout.is_empty(),
        "{}",
        said(&outside)
    );
    let unknown = notify(&["--terminal", "t-99", "--state", "done"]);
    assert_eq!(
        unknown.status.code(),
        Some(1),
        "never 2, which a hook reads as block"
    );
    assert!(
        said(&unknown).contains("terminal.list"),
        "{}",
        said(&unknown)
    );

    send(json!({ "t": "terminal.close", "id": "c1", "terminal": id }));
    reply(&lines, "c1");
    drop(stdin); // EOF: `node --stdio` ends with its input
    let _ = child.wait();
}

/// Runs `orrery node asking` for `terminal` with `hook` on its stdin: not a word, and exit 0.
fn asking(dir: &Path, home: &Path, terminal: &[&str], hook: &str) {
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .arg("--workspace")
        .arg(dir)
        .args(["node", "asking", "--tools", "Bash,Edit"])
        .args(terminal)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    // Outside a terminal it leaves without reading.
    let _ = child.stdin.take().unwrap().write_all(hook.as_bytes());
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        (out.status.code(), said(&out).as_str()),
        (Some(0), ""),
        "{terminal:?} {hook}"
    );
}

/// Decision 0216: with no node to tell, a permission's hook still decides nothing. With one: the test above.
#[test]
fn asking_prints_nothing_and_exits_zero() {
    let (dir, home) = (workspace(), home_with(""));
    for terminal in [&[][..], &["--terminal", ""], &["--terminal", "t-99"]] {
        for hook in [r#"{"tool_name":"Bash"}"#, "{not json", ""] {
            asking(dir.path(), home.path(), terminal, hook);
        }
    }
}

#[test]
fn machines_are_added_listed_and_removed_in_config_ade() {
    let (dir, home) = (workspace(), home_with(""));
    let file = home.path().join(".orrery").join("config-ade.toml");

    let empty = orrery(dir.path(), home.path(), &["machine", "list", "--json"]);
    assert_eq!(String::from_utf8_lossy(&empty.stdout).trim(), "[]");

    let added = orrery(
        dir.path(),
        home.path(),
        &["machine", "add", "box", "me@box", "--no-check"],
    );
    assert!(added.status.success(), "{}", said(&added));
    let text = std::fs::read_to_string(&file).expect("written");
    assert!(
        text.contains("[machines.box]") && text.contains("ssh = \"me@box\""),
        "{text}"
    );

    // The file alone is the setup (decision 0003): a hand-written machine lists too.
    std::fs::write(
        &file,
        format!("{text}\n[machines.lab]\nssh = \"ssh://me@lab:2222\"\n"),
    )
    .unwrap();
    let list = orrery(dir.path(), home.path(), &["machine", "list", "--json"]);
    let rows: Value = serde_json::from_slice(&list.stdout).expect("JSON");
    assert_eq!(
        rows,
        json!([{ "name": "box", "ssh": "me@box" }, { "name": "lab", "ssh": "ssh://me@lab:2222" }])
    );

    let removed = orrery(dir.path(), home.path(), &["machine", "remove", "box"]);
    assert!(removed.status.success(), "{}", said(&removed));
    let again = orrery(dir.path(), home.path(), &["machine", "remove", "box"]);
    assert!(!again.status.success());
    assert!(
        said(&again).contains("orrery machine list"),
        "{}",
        said(&again)
    );

    let bad = orrery(
        dir.path(),
        home.path(),
        &["machine", "add", "a.b", "me@box", "--no-check"],
    );
    assert!(
        !bad.status.success() && said(&bad).contains("not a machine name"),
        "{}",
        said(&bad)
    );

    // Nothing listens on port 1: ssh fails (or is missing), and the fix is said.
    let unreachable = orrery(
        dir.path(),
        home.path(),
        &["machine", "add", "far", "ssh://nobody@127.0.0.1:1"],
    );
    assert!(!unreachable.status.success());
    let words = said(&unreachable);
    assert!(words.contains("ssh"), "{words}");
    assert!(
        words.contains("--no-check"),
        "the way round is named: {words}"
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        !text.contains("far"),
        "nothing written on a failed check: {text}"
    );
}

/// Copy `from` (a staged extension's folder) into `to`.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

/// `view.call` (decision 0151) reaches the `lsp` extension's real process:
/// the node starts it, the process reads the file through the node as its
/// `[requires] read` allows, and answers. No language server is installed for
/// a `.txt` file, so its answer is that, which only the process can say.
#[test]
fn view_call_reaches_the_lsp_process() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    // The shipped `lsp` as staged: its Editor view rides in the package
    // (decision 0149), so the call names that surface.
    let lsp = home.path().join(".orrery").join("extensions").join("lsp");
    copy_dir(&common::shipped().join("lsp"), &lsp);
    let manifest = std::fs::read_to_string(lsp.join("orrery.toml")).unwrap();
    assert!(
        manifest.contains("calls = [\"diagnostics\", \"hover\""),
        "{manifest}"
    );
    assert!(
        manifest.contains("[surface.editor]"),
        "the Editor ships in lsp: {manifest}"
    );
    assert!(
        lsp.join("views").join("panel.tsx").is_file(),
        "its view is staged with it"
    );
    std::fs::write(dir.path().join("notes.txt"), "hello\n").unwrap();

    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .arg("--workspace")
        .arg(dir.path())
        .args(["node", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the orrery binary runs");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                let _ = tx.send(v);
            }
        }
    });
    let mut send = |v: Value| {
        writeln!(stdin, "{v}").unwrap();
        stdin.flush().unwrap();
    };
    send(json!({ "format": "json", "protocol": "1.0", "client": "test" }));
    next(&lines, |m| {
        m.get("protocol").is_some() || m.get("refused").is_some()
    });
    // A terminal in the folder makes it a workspace of the node.
    let (cmd, args) = if cfg!(windows) {
        ("cmd", json!(["/c", "ping -n 60 127.0.0.1 >NUL"]))
    } else {
        ("sh", json!(["-c", "sleep 60"]))
    };
    send(
        json!({ "t": "terminal.open", "id": "o1", "command": cmd, "args": args, "cwd": dir.path() }),
    );
    let id = reply(&lines, "o1")["value"]["terminal"]
        .as_str()
        .unwrap()
        .to_owned();

    let call = |id: &str, method: &str, path: &Path| {
        json!({ "t": "view.call", "id": id, "ext": "lsp", "surface": "editor",
                "method": method, "params": { "path": path } })
    };
    send(call("v1", "diagnostics", &dir.path().join("notes.txt")));
    let answered = reply(&lines, "v1");
    let error = answered["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("no language server is configured"),
        "the lsp process read the file and answered: {answered}"
    );

    // Every tool of lsp is one of its calls now; a method it does not list is still refused.
    send(call("v2", "rename", &dir.path().join("notes.txt")));
    let refused = reply(&lines, "v2");
    assert!(
        refused["refused"]["fix"]
            .as_str()
            .unwrap_or_default()
            .contains("[provides] calls"),
        "rename is not one of its calls: {refused}"
    );

    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), "x").unwrap();
    send(call(
        "v3",
        "diagnostics",
        &outside.path().join("secret.txt"),
    ));
    let denied = reply(&lines, "v3");
    assert!(
        !denied["error"]
            .as_str()
            .unwrap_or_default()
            .contains("no language server"),
        "a file outside every workspace never reaches the server: {denied}"
    );

    send(json!({ "t": "terminal.close", "id": "c1", "terminal": id }));
    reply(&lines, "c1");
    drop(stdin); // EOF: `node --stdio` ends with its input
    let _ = child.wait();
}
