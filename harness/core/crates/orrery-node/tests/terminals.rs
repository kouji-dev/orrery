//! The node's terminals (decision 0145): a command in a pseudo-terminal, its
//! output and exit streamed to an attached connection, resized, closed, and
//! replayed to a connection that attaches again.

use std::time::Duration;

use base64::Engine as _;
use orrery_node::terminal::TerminalTable;
use orrery_transport::node::{PUSH_DEPTH, Push, Terminals};
use serde_json::{Value, json};
use tokio::sync::mpsc;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// A command that prints `hi` and ends.
fn echo_hi() -> (&'static str, Vec<&'static str>) {
    if cfg!(windows) {
        ("cmd", vec!["/c", "echo hi"])
    } else {
        ("sh", vec!["-c", "echo hi"])
    }
}

/// A command that runs until it is stopped.
fn long() -> (&'static str, Vec<&'static str>) {
    if cfg!(windows) {
        ("cmd", vec!["/c", "ping -n 60 127.0.0.1 >NUL"])
    } else {
        ("sh", vec!["-c", "sleep 60"])
    }
}

fn open(table: &TerminalTable, (command, args): (&str, Vec<&str>)) -> String {
    let cwd = std::env::temp_dir();
    let answer = table
        .answer(
            &json!({ "t": "terminal.open", "id": "r1", "command": command, "args": args,
                     "cwd": cwd, "cols": 80, "rows": 24, "name": "test" }),
            None,
        )
        .expect("opened");
    answer["terminal"].as_str().expect("an id").to_owned()
}

fn attach(table: &TerminalTable, id: &str) -> mpsc::Receiver<Value> {
    let (push, rx): (Push, _) = mpsc::channel(PUSH_DEPTH);
    let answer = table
        .answer(
            &json!({ "t": "terminal.attach", "terminal": id }),
            Some(push),
        )
        .expect("attached");
    assert_eq!(answer["terminal"], id);
    rx
}

/// Every output byte until the exit frame, and the exit code.
async fn until_exit(rx: &mut mpsc::Receiver<Value>) -> (String, i64, Vec<u64>) {
    let (mut out, mut seqs) = (Vec::new(), Vec::new());
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("a frame in time")
            .expect("the push is open");
        match frame["t"].as_str() {
            Some("terminal.output") => {
                seqs.push(frame["seq"].as_u64().expect("a seq"));
                out.extend(B64.decode(frame["data"].as_str().unwrap()).expect("base64"));
            }
            Some("terminal.exit") => {
                return (
                    String::from_utf8_lossy(&out).into_owned(),
                    frame["code"].as_i64().expect("a code"),
                    seqs,
                );
            }
            // Its state, after the replay and on each change (decision 0151).
            Some("terminal.state") => {}
            other => panic!("not a terminal frame: {other:?}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_streams_its_output_then_its_exit() {
    let table = TerminalTable::new();
    let id = open(&table, echo_hi());
    let mut rx = attach(&table, &id);
    let (out, code, seqs) = until_exit(&mut rx).await;
    assert!(out.contains("hi"), "{out:?}");
    assert_eq!(code, 0);
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "seq rises: {seqs:?}");
    let list = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap();
    let row = &list["terminals"][0];
    assert_eq!(row["terminal"], id.as_str());
    assert_eq!(row["name"], "test");
    assert_eq!(row["state"], "exited");
    assert_eq!(row["exit"], 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn attaching_again_replays_the_kept_output() {
    let table = TerminalTable::new();
    let id = open(&table, echo_hi());
    let mut first = attach(&table, &id);
    until_exit(&mut first).await;
    // The client went away; the terminal stayed, and so did its output.
    drop(first);
    let mut again = attach(&table, &id);
    let (out, code, _) = until_exit(&mut again).await;
    assert!(out.contains("hi"), "replayed: {out:?}");
    assert_eq!(code, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_resizes_and_closes() {
    let table = TerminalTable::new();
    let id = open(&table, long());
    let resized = table
        .answer(
            &json!({ "t": "terminal.resize", "terminal": id, "cols": 120, "rows": 40 }),
            None,
        )
        .expect("resized");
    assert_eq!(resized, json!({}));
    let list = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap();
    assert_eq!(list["terminals"][0]["state"], "running");

    let mut rx = attach(&table, &id);
    let closed = table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
    assert_eq!(closed["closed"], id.as_str());
    // Whoever is attached hears that it ended.
    until_exit(&mut rx).await;
    let list = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap();
    assert_eq!(list["terminals"], json!([]));
    let gone = table
        .answer(
            &json!({ "t": "terminal.resize", "terminal": id, "cols": 80, "rows": 24 }),
            None,
        )
        .unwrap_err();
    assert!(gone.contains("terminal.list"), "{gone}");
}

#[tokio::test(flavor = "multi_thread")]
async fn input_reaches_the_program() {
    let table = TerminalTable::new();
    let (command, args, keys) = if cfg!(windows) {
        ("cmd", vec!["/q", "/k"], "echo got-it\r\nexit\r\n")
    } else {
        ("sh", vec![], "echo got-it\nexit\n")
    };
    let id = open(&table, (command, args));
    let mut rx = attach(&table, &id);
    table
        .answer(
            &json!({ "t": "terminal.input", "terminal": id, "data": B64.encode(keys) }),
            None,
        )
        .expect("sent");
    let (out, _, _) = until_exit(&mut rx).await;
    assert!(out.contains("got-it"), "{out:?}");
}

/// The next `terminal.state` frame's state.
async fn next_state(rx: &mut mpsc::Receiver<Value>) -> String {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("a frame in time")
            .expect("the push is open");
        if frame["t"] == "terminal.state" {
            return frame["state"].as_str().expect("a state").to_owned();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn its_process_knows_its_id() {
    let table = TerminalTable::new();
    let (command, line) = if cfg!(windows) {
        ("cmd", "echo id=%ORRERY_TERMINAL%")
    } else {
        ("sh", "echo id=$ORRERY_TERMINAL")
    };
    let flag = if cfg!(windows) { "/c" } else { "-c" };
    let id = open(&table, (command, vec![flag, line]));
    let mut rx = attach(&table, &id);
    let (out, _, _) = until_exit(&mut rx).await;
    assert!(out.contains(&format!("id={id}")), "{out:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn hooks_say_what_it_is_doing_and_attached_clients_hear_it() {
    let table = TerminalTable::new();
    let (command, args) = long();
    let opened = table
        .answer(
            &json!({ "t": "terminal.open", "command": command, "args": args,
                     "cwd": std::env::temp_dir(), "state": "hooks" }),
            None,
        )
        .expect("opened");
    let id = opened["terminal"].as_str().unwrap().to_owned();
    let mut rx = attach(&table, &id);
    assert_eq!(
        next_state(&mut rx).await,
        "running",
        "sent once after the replay"
    );
    let notify = |state: &str| {
        table.answer(
            &json!({ "t": "terminal.notify", "terminal": id, "state": state }),
            None,
        )
    };
    notify("working").expect("taken");
    assert_eq!(next_state(&mut rx).await, "working");
    notify("needs-you").expect("taken");
    assert_eq!(next_state(&mut rx).await, "needs-you");
    let list = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap();
    assert_eq!(list["terminals"][0]["state"], "needs-you");
    // Typing answers it: back to what the hooks said last.
    table
        .answer(
            &json!({ "t": "terminal.input", "terminal": id, "data": B64.encode(" ") }),
            None,
        )
        .expect("sent");
    assert_eq!(next_state(&mut rx).await, "working");
    notify("done").expect("taken");
    assert_eq!(next_state(&mut rx).await, "done");
    let wrong = notify("exited").unwrap_err();
    assert!(wrong.contains("working"), "{wrong}");
    let unknown = table
        .answer(
            &json!({ "t": "terminal.notify", "terminal": "t-99", "state": "done" }),
            None,
        )
        .unwrap_err();
    assert!(unknown.contains("terminal.list"), "{unknown}");
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

/// The next `terminal.renamed` frame's name.
async fn next_name(rx: &mut mpsc::Receiver<Value>) -> String {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("a frame in time")
            .expect("the push is open");
        if frame["t"] == "terminal.renamed" {
            return frame["name"].as_str().expect("a name").to_owned();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rename_reaches_every_attached_client_and_the_listing() {
    let table = TerminalTable::new();
    let id = open(&table, long());
    // Two clients showing the same agent.
    let (mut one, mut two) = (attach(&table, &id), attach(&table, &id));
    let rename = |name: &str| {
        table.answer(
            &json!({ "t": "terminal.rename", "id": "r1", "terminal": id, "name": name }),
            None,
        )
    };
    let answer = rename("  review · shop  ").expect("renamed");
    assert_eq!(answer, json!({ "terminal": id, "name": "review · shop" }));
    assert_eq!(next_name(&mut one).await, "review · shop");
    assert_eq!(next_name(&mut two).await, "review · shop");
    let list = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap();
    assert_eq!(list["terminals"][0]["name"], "review · shop");

    for (bad, says) in [
        ("   ", "empty"),
        (&"x".repeat(81)[..], "80"),
        ("two\nlines", "one line"),
        ("terminal:sneaky", "plain terminal"),
    ] {
        let why = rename(bad).unwrap_err();
        assert!(why.contains(says), "{bad:?}: {why}");
    }
    assert!(rename(&"é".repeat(80)).is_ok(), "80 characters, not bytes");
    let unknown = table
        .answer(
            &json!({ "t": "terminal.rename", "terminal": "t-99", "name": "x" }),
            None,
        )
        .unwrap_err();
    assert!(unknown.contains("terminal.list"), "{unknown}");
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

/// A plain terminal (the desktop's Terminal dock) stays one: its name keeps `terminal:`.
#[tokio::test(flavor = "multi_thread")]
async fn a_plain_terminal_stays_plain_when_renamed() {
    let table = TerminalTable::new();
    let (command, args) = long();
    let opened = table
        .answer(
            &json!({ "t": "terminal.open", "command": command, "args": args,
                     "cwd": std::env::temp_dir(), "name": "terminal:pwsh" }),
            None,
        )
        .expect("opened");
    let id = opened["terminal"].as_str().unwrap().to_owned();
    let rename = |name: &str| {
        table.answer(
            &json!({ "t": "terminal.rename", "terminal": id, "name": name }),
            None,
        )
    };
    let agent = rename("an agent").unwrap_err();
    assert!(agent.contains("terminal:"), "{agent}");
    assert!(rename("terminal:  ").unwrap_err().contains("empty"));
    assert_eq!(rename("terminal: build ").unwrap()["name"], "terminal:build");
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

#[test]
fn mistakes_say_what_to_do() {
    let table = TerminalTable::new();
    let none = table
        .answer(
            &json!({ "t": "terminal.input", "terminal": "t-99", "data": "" }),
            None,
        )
        .unwrap_err();
    assert!(none.contains("terminal.list"), "{none}");
    let streams = table
        .answer(&json!({ "t": "terminal.attach", "terminal": "t-99" }), None)
        .unwrap_err();
    assert!(streams.contains("pipe or WebSocket"), "{streams}");
    let missing = table
        .answer(
            &json!({ "t": "terminal.open", "command": "orrery-no-such-program-x", "cwd": std::env::temp_dir() }),
            None,
        )
        .unwrap_err();
    assert!(missing.contains("PATH"), "{missing}");
    let folder = table
        .answer(
            &json!({ "t": "terminal.open", "command": "sh", "cwd": "/no/such/folder/x" }),
            None,
        )
        .unwrap_err();
    assert!(folder.contains("not a folder"), "{folder}");
}

/// Decision 0160 §8: `node.processes` on a node with no terminal answers the node as `app`, no agents.
#[test]
fn processes_answers_the_shape_with_no_terminal() {
    let table = TerminalTable::new();
    for ask in [
        json!({ "t": "node.processes", "app": null }),
        json!({ "t": "node.processes" }),
    ] {
        let v = table.answer(&ask, None).unwrap();
        assert_eq!(v["app"]["pid"], std::process::id(), "{v}");
        assert!(v["app"]["memory"].as_u64().unwrap() > 0, "{v}");
        assert!(v["app"]["cpu"].is_number(), "{v}");
        assert_eq!(v["agents"], json!([]), "{v}");
        assert!(v["extensions"].is_array(), "{v}");
    }
    let why = table
        .answer(&json!({ "t": "node.processes", "app": "me" }), None)
        .unwrap_err();
    assert!(why.contains("a process id or null"), "{why}");
}
