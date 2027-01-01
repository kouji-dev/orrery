//! The node's terminals (decision 0145): a command in a pseudo-terminal, its
//! output and exit streamed to an attached connection, resized, closed, and
//! replayed to a connection that attaches again.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use orrery_node::terminal::TerminalTable;
use orrery_transport::actions::Proofs;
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

/// Decision 0187: `ORRERY_SESSION` is `terminal.open`'s `session`, else the
/// terminal's id; `ORRERY_NODE_ID` is the node's.
#[tokio::test(flavor = "multi_thread")]
async fn its_process_knows_its_session_and_its_node() {
    let table = TerminalTable::new().with_node("node-a");
    let (command, flag, line) = if cfg!(windows) {
        ("cmd", "/c", "echo s=%ORRERY_SESSION% n=%ORRERY_NODE_ID%")
    } else {
        ("sh", "-c", "echo s=$ORRERY_SESSION n=$ORRERY_NODE_ID")
    };
    let opened = table
        .answer(
            &json!({ "t": "terminal.open", "command": command, "args": [flag, line],
                     "cwd": std::env::temp_dir(), "session": "shop" }),
            None,
        )
        .expect("opened");
    let id = opened["terminal"].as_str().unwrap().to_owned();
    let mut rx = attach(&table, &id);
    let (out, _, _) = until_exit(&mut rx).await;
    assert!(out.contains("s=shop n=node-a"), "{out:?}");

    let own = open(&table, (command, vec![flag, line]));
    let mut rx = attach(&table, &own);
    let (out, _, _) = until_exit(&mut rx).await;
    assert!(
        out.contains(&format!("s={own} n=node-a")),
        "no session given: its own id: {out:?}"
    );
}

/// What a terminal opened with `more` has in `ORRERY_SESSION_PROOF`, and its id.
async fn proof_in(table: &TerminalTable, more: Value) -> (String, String) {
    let (opened, proof) = var_in(table, "ORRERY_SESSION_PROOF", more).await;
    (opened["terminal"].as_str().unwrap().to_owned(), proof)
}

/// How a terminal opened with `more` was answered, and what its program has in `name`: empty (`%name%` in `cmd`) when
/// it is not set.
async fn var_in(table: &TerminalTable, name: &str, more: Value) -> (Value, String) {
    let (command, flag, line) = if cfg!(windows) {
        ("cmd", "/c", format!("echo {{%{name}%}}"))
    } else {
        ("sh", "-c", format!("echo \"{{${name}}}\""))
    };
    let mut ask = json!({ "t": "terminal.open", "command": command, "args": [flag, line],
                          "cwd": std::env::temp_dir(), "cols": 200, "rows": 24 });
    for (k, v) in more.as_object().expect("an object") {
        ask[k] = v.clone();
    }
    let opened = table.answer(&ask, None).expect("opened");
    let (out, _, _) = until_exit(&mut attach(table, opened["terminal"].as_str().unwrap())).await;
    // Braces: the escapes a Windows console starts with hold `[`, and a title's `]`.
    let value = out
        .split_once('{')
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(value, _)| value.to_owned())
        .unwrap_or_else(|| panic!("a value: {out:?}"));
    (opened, value)
}

/// Where `Work` is: no folder is opened, so none is made.
fn work() -> String {
    std::env::temp_dir().join("acme-work").display().to_string()
}

/// `Work`, whose folder is [`work`]; a key of its launcher's `env` would win over it.
fn on_work() -> Value {
    json!({
        "env": { "ACME_API_KEY": "sk-secret", "ACME_HOME": "/usual" },
        "account": { "name": "Work", "env": { "ACME_HOME": work() }, "unset": ["ACME_API_KEY", "ACME_TOKEN"] },
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_moves_the_folder_of_its_program_only() {
    let table = TerminalTable::new();
    let (_, folder) = var_in(&table, "ACME_HOME", on_work()).await;
    assert_eq!(folder, work(), "over its launcher's own");
    let (_, names) = var_in(&table, "ORRERY_ACCOUNT_VARS", on_work()).await;
    assert_eq!(names, "ACME_HOME");
    for name in ["ACME_HOME", "ORRERY_ACCOUNT_VARS"] {
        let (opened, beside) = var_in(&table, name, json!({})).await;
        assert!(
            beside.is_empty() || beside == format!("%{name}%"),
            "{beside}"
        );
        assert!(
            opened.get("account").is_none() && opened.get("without").is_none(),
            "{opened}"
        );
    }
    assert!(std::env::var_os("ACME_HOME").is_none(), "nor this process");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_reaches_its_program_only() {
    let table = TerminalTable::new();
    let keyed = json!({
        "account": { "name": "Work", "env": { "ACME_HOME": work(), "ACME_TOKEN": "planted-key" }, "key": "ACME_TOKEN" },
    });
    for (name, has) in [
        ("ACME_TOKEN", "planted-key".to_owned()),
        ("ACME_HOME", work()),
        ("ORRERY_ACCOUNT_VARS", "ACME_HOME,ACME_TOKEN".to_owned()),
    ] {
        let (opened, value) = var_in(&table, name, keyed.clone()).await;
        assert_eq!(value, has);
        assert!(!opened.to_string().contains("planted-key"), "{opened}");
        let (_, beside) = var_in(&table, name, json!({})).await;
        assert!(
            beside.is_empty() || beside == format!("%{name}%"),
            "{beside}"
        );
        assert!(std::env::var_os(name).is_none(), "nor this process");
    }
    // One that still runs, so the list and the table hold it.
    let (command, args) = long();
    let mut ask = json!({ "t": "terminal.open", "command": command, "args": args,
                          "cwd": std::env::temp_dir(), "cols": 80, "rows": 24 });
    ask["account"] = keyed["account"].clone();
    let id = table.answer(&ask, None).expect("opened")["terminal"].clone();
    let listed = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap()
        .to_string();
    for shown in [listed, format!("{table:?}")] {
        assert!(!shown.contains("planted-key"), "{shown}");
    }
    let _ = table.answer(&json!({ "t": "terminal.close", "terminal": id }), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_would_win_is_gone_and_named_without_its_value() {
    let table = TerminalTable::new();
    let (opened, key) = var_in(&table, "ACME_API_KEY", on_work()).await;
    assert!(!key.contains("sk-secret"), "{key}");
    assert_eq!(
        opened["without"],
        json!(["ACME_API_KEY"]),
        "only what was set"
    );
    for shown in [
        opened.to_string(),
        table
            .answer(&json!({ "t": "terminal.list" }), None)
            .unwrap()
            .to_string(),
        format!("{table:?}"),
    ] {
        assert!(
            !shown.contains("sk-secret") && !shown.contains("acme-work"),
            "{shown}"
        );
    }
}

/// Opened by one client and found by the next: the session still says which account it runs on.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_says_its_account_after_a_client_comes_back() {
    let table = TerminalTable::new();
    let (command, args) = long();
    let mut ask = json!({ "t": "terminal.open", "command": command, "args": args,
                          "cwd": std::env::temp_dir(), "cols": 80, "rows": 24 });
    ask["account"] = on_work()["account"].clone();
    let id = table.answer(&ask, None).expect("opened")["terminal"].clone();
    let beside = open(&table, long());
    let listed = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap();
    let row = |id: &Value| {
        listed["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["terminal"] == *id)
            .unwrap_or_else(|| panic!("{listed}"))
    };
    assert_eq!(row(&id)["account"], "Work");
    assert!(
        row(&json!(beside))
            .get("account")
            .is_none_or(Value::is_null),
        "{listed}"
    );
    for id in [id, json!(beside)] {
        let _ = table.answer(&json!({ "t": "terminal.close", "terminal": id }), None);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_has_the_proof_of_its_own_id() {
    let proofs = Arc::new(Proofs::new());
    let table = TerminalTable::new().with_proofs(Arc::clone(&proofs));
    let (id, proof) = proof_in(&table, json!({})).await;
    assert!(proofs.holds(&id, &proof));
    let (other, another) = proof_in(&table, json!({})).await;
    assert!(proofs.holds(&other, &another) && !proofs.holds(&id, &another));
    for shown in [
        table
            .answer(&json!({ "t": "terminal.list" }), None)
            .unwrap()
            .to_string(),
        format!("{table:?}"),
    ] {
        assert!(!shown.contains(&proof), "{shown}");
    }
}

/// Any local program may open a terminal "for" a session; the proof it reads there is not that session's.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_opened_for_another_session_cannot_speak_for_it() {
    let proofs = Arc::new(Proofs::new());
    let table = TerminalTable::new().with_proofs(Arc::clone(&proofs));
    let neighbour = open(&table, long());
    let (id, proof) = proof_in(&table, json!({ "session": neighbour })).await;
    assert!(!proofs.holds(&neighbour, &proof));
    assert!(proofs.holds(&id, &proof));
    table
        .answer(
            &json!({ "t": "terminal.close", "terminal": neighbour }),
            None,
        )
        .expect("closed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_launcher_cannot_set_the_proof() {
    let proofs = Arc::new(Proofs::new());
    let table = TerminalTable::new().with_proofs(Arc::clone(&proofs));
    let given =
        json!({ "env": { "ORRERY_SESSION_PROOF": "forged", "orrery_session_proof": "forged" } });
    let (id, proof) = proof_in(&table, given).await;
    assert!(proofs.holds(&id, &proof), "{proof}");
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

#[tokio::test(flavor = "multi_thread")]
async fn said_answers_the_first_prompt_and_the_last_answer_cut() {
    let table = TerminalTable::new();
    let id = open(&table, long());
    let ask = |request: Value| table.answer(&request, None);
    let said = || ask(json!({ "t": "terminal.said", "terminal": id }));
    assert_eq!(said().expect("answered"), json!({}), "nothing said yet");
    let mut rx = attach(&table, &id);
    assert_eq!(next_state_frame(&mut rx).await["state"], "running");
    for (state, key, words) in [
        ("working", "prompt", "Rework refunds"),
        ("done", "answer", "Which ones?"),
        ("working", "prompt", "All of them"),
        ("done", "answer", "é".repeat(3000).as_str()),
        ("working", "x", ""),
        ("done", "x", ""),
    ] {
        ask(json!({ "t": "terminal.notify", "terminal": id, "state": state, key: words }))
            .expect("taken");
        assert_eq!(
            next_state_frame(&mut rx).await,
            json!({ "t": "terminal.state", "terminal": id, "state": state }),
            "the words are on no frame"
        );
    }
    assert_eq!(
        said().expect("answered"),
        json!({ "prompt": "Rework refunds", "answer": "é".repeat(2000) })
    );
    let list = ask(json!({ "t": "terminal.list" })).unwrap().to_string();
    assert!(!list.contains("refunds"), "{list}");
    assert!(!format!("{table:?}").contains("refunds"));
    ask(json!({ "t": "terminal.close", "terminal": id })).expect("closed");
    assert!(said().unwrap_err().contains("terminal.list"));
}

/// The next `terminal.state` frame.
async fn next_state_frame(rx: &mut mpsc::Receiver<Value>) -> Value {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("a frame in time")
            .expect("the push is open");
        if frame["t"] == "terminal.state" {
            return frame;
        }
    }
}

/// What a CLI's hook sends before it asks a permission (decision 0216).
fn asking(table: &TerminalTable, id: &str, tool: &str, answerable: bool) {
    let answer = table
        .answer(
            &json!({ "t": "terminal.asking", "terminal": id, "tool": tool, "answerable": answerable }),
            None,
        )
        .expect("taken");
    assert_eq!(answer, json!({}));
}

/// Decision 0216: through the requests its hooks and a client send.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_listed_tool_is_answered() {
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
    let tell = |mut hook: Value| {
        hook["t"] = json!("terminal.notify");
        hook["terminal"] = json!(id);
        table.answer(&hook, None).expect("taken");
    };
    let needs_you = || tell(json!({ "state": "needs-you", "ask": "permission", "text": "Allow?" }));
    let answer = |n: u64| {
        table.answer(
            &json!({ "t": "terminal.answer", "terminal": id, "ask": n, "input": B64.encode("1") }),
            None,
        )
    };
    let row = || {
        table
            .answer(&json!({ "t": "terminal.list" }), None)
            .unwrap()["terminals"][0]
            .clone()
    };

    // A plan: a question, and nothing is typed.
    tell(json!({ "state": "working" }));
    asking(&table, &id, "ExitPlanMode", false);
    assert_eq!(row()["state"], "working", "asking changes no state");
    needs_you();
    assert_eq!(
        row()["ask"],
        json!({ "id": 1, "kind": "question", "text": "Allow?" })
    );
    assert_eq!(
        answer(1).unwrap_err(),
        orrery_proto::terminal::NOT_ASKING_MESSAGE
    );
    // The plan is over, and its question typed at: the next listed tool is answered.
    input(&table, &id, None, "x");
    tell(json!({ "state": "working", "tool": "ExitPlanMode" }));
    asking(&table, &id, "Bash", true);
    needs_you();
    assert_eq!(
        row()["ask"],
        json!({ "id": 2, "kind": "permission", "text": "Allow?", "tool": "Bash" })
    );

    // A plan beside it: whoever attaches, before or after, sees no permission.
    let mut rx = attach(&table, &id);
    assert_eq!(next_state_frame(&mut rx).await["ask"]["tool"], "Bash");
    asking(&table, &id, "ExitPlanMode", false);
    let question = json!({ "id": 2, "kind": "question", "text": "Allow?" });
    assert_eq!(next_state_frame(&mut rx).await["ask"], question);
    let (push, _rx) = connection();
    assert_eq!(attach_v2(&table, &id, &push)["ask"], question);
    assert!(answer(2).is_err());

    // A turn that ends with nobody at the plan may be another agent's.
    tell(json!({ "state": "done" }));
    asking(&table, &id, "Edit", true);
    needs_you();
    assert!(answer(3).is_err());
    input(&table, &id, None, "\r");
    tell(json!({ "state": "working", "prompt": "go on" }));
    asking(&table, &id, "Edit", true);
    needs_you();
    assert_eq!(answer(4).expect("answered"), json!({}));

    let unknown = table
        .answer(
            &json!({ "t": "terminal.asking", "terminal": "t-99", "tool": "Bash", "answerable": true }),
            None,
        )
        .unwrap_err();
    assert!(unknown.contains("terminal.list"), "{unknown}");
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

/// Decision 0173: a needs-you that asks a permission, answered only while it stands.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_is_typed_only_while_its_question_stands() {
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
    let ask = |text: &str| {
        asking(&table, &id, "Bash", true);
        table
            .answer(
                &json!({ "t": "terminal.notify", "terminal": id, "state": "needs-you",
                         "ask": "permission", "text": text }),
                None,
            )
            .expect("taken");
    };
    let answer = |n: u64| {
        table.answer(
            &json!({ "t": "terminal.answer", "terminal": id, "ask": n, "input": B64.encode("1") }),
            None,
        )
    };
    let row = || {
        table
            .answer(&json!({ "t": "terminal.list" }), None)
            .unwrap()["terminals"][0]
            .clone()
    };
    assert!(
        row().get("ask").is_none(),
        "no `ask` key while nothing is asked"
    );

    // Detached: nobody is attached, and it still asks and is answered.
    ask("Allow Bash?\n\x1b[1mnow\x1b[0m");
    assert_eq!(
        row()["ask"],
        json!({ "id": 1, "kind": "permission", "text": "Allow Bash? [1mnow[0m", "tool": "Bash" })
    );
    let mut rx = attach(&table, &id);
    let first = next_state_frame(&mut rx).await;
    assert_eq!(
        (first["state"].as_str(), first["ask"]["id"].as_u64()),
        (Some("needs-you"), Some(1)),
        "sent after the replay"
    );

    // Another tool of the agent ends: every client hears that its Allow went.
    table
        .answer(
            &json!({ "t": "terminal.notify", "terminal": id, "state": "working" }),
            None,
        )
        .expect("taken");
    let went = next_state_frame(&mut rx).await;
    assert_eq!(
        (
            went["state"].as_str(),
            went["ask"]["id"].as_u64(),
            went["ask"]["kind"].as_str()
        ),
        (Some("needs-you"), Some(1), Some("question"))
    );

    // Two in a row: a new id, the old one refused.
    ask("Allow Edit?");
    let second = next_state_frame(&mut rx).await;
    assert_eq!(second["ask"]["id"], 2, "a new question is a new frame");
    let old = answer(1).unwrap_err();
    assert_eq!(old, orrery_proto::terminal::NOT_ASKING_MESSAGE);
    assert_eq!(
        second["ask"]["kind"], "question",
        "which of the two is on the screen is not known (decision 0205)"
    );
    assert!(answer(2).is_err());
    input(&table, &id, None, "x");
    assert_eq!(next_state_frame(&mut rx).await["state"], "working");
    ask("Allow Read?");
    next_state_frame(&mut rx).await;
    assert_eq!(answer(3).expect("answered"), json!({}));
    let after = next_state_frame(&mut rx).await;
    assert_eq!(after["state"], "working");
    assert!(after.get("ask").is_none(), "{after}");
    assert!(answer(3).is_err(), "answered once");

    // The person typed first: refused.
    ask("Allow Write?");
    next_state_frame(&mut rx).await;
    table
        .answer(
            &json!({ "t": "terminal.input", "terminal": id, "data": B64.encode(" ") }),
            None,
        )
        .expect("sent");
    assert_eq!(
        answer(4).unwrap_err(),
        orrery_proto::terminal::NOT_ASKING_MESSAGE
    );

    // A needs-you that asks nothing (as a bell) has nothing to answer.
    table
        .answer(
            &json!({ "t": "terminal.notify", "terminal": id, "state": "needs-you" }),
            None,
        )
        .expect("taken");
    assert!(row().get("ask").is_none());
    assert!(answer(4).is_err());

    // Over 64 bytes, and an unknown terminal: refused before anything is typed.
    let long_keys = table
        .answer(
            &json!({ "t": "terminal.answer", "terminal": id, "ask": 4, "input": B64.encode([b'1'; 65]) }),
            None,
        )
        .unwrap_err();
    assert!(long_keys.contains("64"), "{long_keys}");
    let unknown = table
        .answer(
            &json!({ "t": "terminal.answer", "terminal": "t-99", "ask": 1, "input": "MQ==" }),
            None,
        )
        .unwrap_err();
    assert!(unknown.contains("terminal.list"), "{unknown}");

    // Exited: what an input says.
    ask("Allow?");
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
    let id2 = open(&table, echo_hi());
    let mut rx2 = attach(&table, &id2);
    until_exit(&mut rx2).await;
    let gone = table
        .answer(
            &json!({ "t": "terminal.answer", "terminal": id2, "ask": 1, "input": "MQ==" }),
            None,
        )
        .unwrap_err();
    assert!(gone.contains("takes no input"), "{gone}");
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id2 }), None)
        .expect("closed");
}

/// Text plus Enter with `guard`: refused while a question is open, or may be, and nothing of it is written. Focus, moves
/// and the wheel are no typing; a key and a mouse button are.
#[tokio::test(flavor = "multi_thread")]
async fn a_guarded_input_never_answers_a_question() {
    use orrery_proto::terminal::{ASKING_MESSAGE, MAY_BE_ASKING_MESSAGE};
    let table = TerminalTable::new();
    // A shell that echoes what it takes: the refused text must never show.
    let (command, args) = shell();
    let opened = table
        .answer(
            &json!({ "t": "terminal.open", "command": command, "args": args,
                     "cwd": std::env::temp_dir(), "state": "hooks" }),
            None,
        )
        .expect("opened");
    let id = opened["terminal"].as_str().unwrap().to_owned();
    let notify = |state: &str, ask: bool| {
        let mut n = json!({ "t": "terminal.notify", "terminal": id, "state": state });
        if ask {
            asking(&table, &id, "Bash", true);
            n["ask"] = json!("permission");
        }
        table.answer(&n, None).expect("taken");
    };
    let send = |text: &str, guard: &str| {
        table.answer(
            &json!({ "t": "terminal.input", "terminal": id, "data": B64.encode(line(text)), "guard": guard }),
            None,
        )
    };
    let row = || {
        table
            .answer(&json!({ "t": "terminal.list" }), None)
            .unwrap()["terminals"][0]
            .clone()
    };

    // Known to be asking: both guards refuse, and the question stands.
    notify("needs-you", true);
    for guard in ["asking", "asked"] {
        assert_eq!(send("echo refused-one", guard).unwrap_err(), ASKING_MESSAGE);
    }
    // Focus in and out, a move, the wheel (SGR and the old form), the terminal's own replies: no typing.
    for report in [
        "\x1b[I",
        "\x1b[O",
        "\x1b[<35;3;4M",
        "\x1b[<64;3;4M",
        "\x1b[<0;3;4m",
        "\x1b[M\x43!!",
        "\x1b[M\x60\u{a0}\u{85}",
        "\x1b[12;5R",
        "\x1b]11;rgb:1212/1313/1515\x07",
        "\x1b[I\x1b[<35;3;4M",
    ] {
        input(&table, &id, None, report);
        assert_eq!(row()["ask"]["id"], 1, "{report:?} is no typing");
    }
    // Another tool of the agent went on: the question may still be open, and only the end of the turn settles it.
    notify("working", false);
    assert_eq!(row()["state"], "needs-you", "it stays (decision 0205)");
    assert_eq!(row()["ask"]["kind"], "question", "with no Allow");
    let late = table.answer(
        &json!({ "t": "terminal.answer", "terminal": id, "ask": 1, "input": B64.encode("1") }),
        None,
    );
    assert!(late.is_err(), "an old row answers nothing");
    assert_eq!(
        send("echo refused-two", "asking").unwrap_err(),
        MAY_BE_ASKING_MESSAGE
    );
    notify("done", false);
    notify("needs-you", true);

    // An arrow at the prompt answers nothing, and its Allow could land on another choice now.
    input(&table, &id, None, "\x1b[B");
    assert_eq!(row()["ask"]["kind"], "question");
    // A key may have: nobody knows, whatever another tool reports.
    input(&table, &id, None, "\x7f");
    assert!(row().get("ask").is_none());
    assert_eq!(
        send("echo refused-three", "asking").unwrap_err(),
        MAY_BE_ASKING_MESSAGE
    );
    notify("working", false);
    assert_eq!(
        send("echo refused-three", "asking").unwrap_err(),
        MAY_BE_ASKING_MESSAGE
    );
    notify("done", false);
    send("echo taken-one", "asking").expect("its turn ended");
    // A question its hooks report without saying what it asks.
    notify("needs-you", false);
    notify("working", false);
    assert_eq!(row()["state"], "needs-you");
    assert_eq!(
        send("echo refused-six", "asking").unwrap_err(),
        MAY_BE_ASKING_MESSAGE
    );
    // A click may answer it too.
    notify("needs-you", true);
    input(&table, &id, None, "\x1b[<0;3;4M");
    assert_eq!(
        send("echo refused-four", "asking").unwrap_err(),
        MAY_BE_ASKING_MESSAGE
    );
    // The person looked and said yes.
    send("echo taken-two", "asked").expect("sent on purpose");

    // A bell alone may be a finished agent: asked once more, then taken.
    notify("done", false);
    notify("needs-you", false);
    assert_eq!(
        send("echo refused-five", "asking").unwrap_err(),
        MAY_BE_ASKING_MESSAGE
    );
    send("echo taken-three", "asked").expect("sent on purpose");
    assert_eq!(row()["state"], "done", "a send that passes is typing");

    until_shown(&table, &id, "taken-three").await;
    let (push, _rx) = connection();
    let screen = text(&drawn(&attach_v2(&table, &id, &push)));
    assert!(!screen.contains("refused"), "{screen}");
    let wrong = send("x", "maybe").unwrap_err();
    assert!(wrong.contains("asking"), "{wrong}");
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

/// Decision 0205: a program's own status record, through a real console; and its launcher's variables, which never
/// replace the node's own.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_says_its_state_and_gets_its_launchers_variables() {
    let table = TerminalTable::new();
    let (command, args): (&str, Vec<&str>) = if cfg!(windows) {
        (
            "powershell",
            vec![
                "-NoProfile",
                "-Command",
                "$e=[char]27; $b=[char]7; Write-Host -NoNewline \"v=$env:PROBE_STATUS;t=$env:ORRERY_TERMINAL;\"; \
                 Write-Host -NoNewline \"$e]7501;state=blocked:kind=question:msg=V2hpY2ggb25lPw==$b\"; Start-Sleep 60",
            ],
        )
    } else {
        (
            "sh",
            vec![
                "-c",
                "printf 'v=%s;t=%s;' \"$PROBE_STATUS\" \"$ORRERY_TERMINAL\"; \
                 printf '\\033]7501;state=blocked:kind=question:msg=V2hpY2ggb25lPw==\\007'; sleep 60",
            ],
        )
    };
    let opened = table
        .answer(
            &json!({ "t": "terminal.open", "command": command, "args": args, "cwd": std::env::temp_dir(),
                     "env": { "PROBE_STATUS": "1", "Orrery_Terminal": "forged", "path": "nowhere" } }),
            None,
        )
        .expect("opened");
    let id = opened["terminal"].as_str().unwrap().to_owned();
    let row = || {
        table
            .answer(&json!({ "t": "terminal.list" }), None)
            .unwrap()["terminals"][0]
            .clone()
    };
    until_shown(&table, &id, &format!("v=1;t={id};")).await;
    for _ in 0..100 {
        if row()["state"] == "needs-you" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(row()["state"], "needs-you");
    assert_eq!(
        row()["ask"],
        json!({ "id": 1, "kind": "question", "text": "It says: Which one?" })
    );
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

/// A bell rung with the CLI's prompt keeps the question standing (decision 0173).
#[tokio::test(flavor = "multi_thread")]
async fn a_bell_keeps_a_standing_ask() {
    let table = TerminalTable::new();
    // Rings after its hook has spoken, then stays.
    let (command, args): (&str, Vec<&str>) = if cfg!(windows) {
        (
            "powershell",
            vec![
                "-NoProfile",
                "-Command",
                "Start-Sleep 2; [char]7; Start-Sleep 60",
            ],
        )
    } else {
        ("sh", vec!["-c", "sleep 2; printf '\\a'; sleep 60"])
    };
    let opened = table
        .answer(
            &json!({ "t": "terminal.open", "command": command, "args": args,
                     "cwd": std::env::temp_dir(), "state": "hooks" }),
            None,
        )
        .expect("opened");
    let id = opened["terminal"].as_str().unwrap().to_owned();
    asking(&table, &id, "Bash", true);
    table
        .answer(
            &json!({ "t": "terminal.notify", "terminal": id, "state": "needs-you", "ask": "permission" }),
            None,
        )
        .expect("taken");
    let mut rx = attach(&table, &id);
    let asked = next_state_frame(&mut rx).await;
    assert_eq!(asked["ask"]["id"], 1);
    // Wait for the bell in the output.
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("the bell in time")
            .expect("the push is open");
        assert_ne!(
            frame["t"], "terminal.state",
            "a bell under an ask changes nothing: {frame}"
        );
        if frame["t"] == "terminal.output"
            && B64
                .decode(frame["data"].as_str().unwrap())
                .unwrap()
                .contains(&0x07)
        {
            break;
        }
    }
    let row = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap()["terminals"][0]
        .clone();
    assert_eq!(
        (row["state"].as_str(), row["ask"]["id"].as_u64()),
        (Some("needs-you"), Some(1))
    );
    let answered = table
        .answer(
            &json!({ "t": "terminal.answer", "terminal": id, "ask": 1, "input": B64.encode("1") }),
            None,
        )
        .expect("still asked after the bell");
    assert_eq!(answered, json!({}));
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
    assert_eq!(
        rename("terminal: build ").unwrap()["name"],
        "terminal:build"
    );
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

// ---- v2: a snapshot on attach, one stream per connection, flow control (decision 0166) ----

use orrery_node::terminal::screen::{Screen as _, Vt100Screen};

/// A connection: what the node pushes to it, and its handle.
fn connection() -> (Push, mpsc::Receiver<Value>) {
    mpsc::channel(PUSH_DEPTH)
}

fn attach_v2(table: &TerminalTable, id: &str, push: &Push) -> Value {
    table
        .answer(
            &json!({ "t": "terminal.attach", "terminal": id, "v": 2 }),
            Some(push.clone()),
        )
        .expect("attached")
}

fn bytes(v: &Value) -> Vec<u8> {
    B64.decode(v.as_str().expect("base64 text"))
        .expect("base64")
}

/// A screen the size the reply says, with the reply's snapshot drawn on it.
fn drawn(reply: &Value) -> Vt100Screen {
    let size = &reply["size"];
    let (cols, rows) = (
        u16::try_from(size["cols"].as_u64().unwrap()).unwrap(),
        u16::try_from(size["rows"].as_u64().unwrap()).unwrap(),
    );
    let mut screen = Vt100Screen::new(cols, rows);
    screen.feed(&bytes(&reply["snapshot"]));
    screen
}

fn text(screen: &Vt100Screen) -> String {
    screen.emulator().contents()
}

async fn next_frame(rx: &mut mpsc::Receiver<Value>, wait: Duration) -> Option<Value> {
    tokio::time::timeout(wait, rx.recv()).await.ok().flatten()
}

/// An interactive shell that echoes what it is sent.
fn shell() -> (&'static str, Vec<&'static str>) {
    if cfg!(windows) {
        ("cmd", vec!["/q", "/k"])
    } else {
        ("sh", vec![])
    }
}

fn line(command: &str) -> String {
    if cfg!(windows) {
        format!("{command}\r\n")
    } else {
        format!("{command}\n")
    }
}

fn input(table: &TerminalTable, id: &str, push: Option<&Push>, keys: &str) {
    table
        .answer(
            &json!({ "t": "terminal.input", "terminal": id, "data": B64.encode(keys) }),
            push.cloned(),
        )
        .expect("sent");
}

/// Wait until a v2 attach's snapshot shows `wanted`.
async fn until_shown(table: &TerminalTable, id: &str, wanted: &str) -> Value {
    for _ in 0..300 {
        let (push, _rx) = connection();
        let reply = attach_v2(table, id, &push);
        if text(&drawn(&reply)).contains(wanted) {
            return reply;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("`{wanted}` never showed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_v2_attach_is_a_snapshot_not_a_replay() {
    let table = TerminalTable::new();
    let id = open(&table, shell());
    input(&table, &id, None, &line("echo snap-1"));
    let reply = until_shown(&table, &id, "snap-1").await;
    assert!(reply["sub"].as_u64().is_some(), "{reply}");
    assert_eq!(reply["state"], "running");
    assert_eq!(reply["size"], json!({ "cols": 80, "rows": 24 }));
    let seq = reply["seq"].as_u64().unwrap();
    // A fresh connection: nothing replayed, only what comes after the snapshot.
    let (push, mut rx) = connection();
    let reply = attach_v2(&table, &id, &push);
    let after = reply["seq"].as_u64().unwrap();
    assert!(after >= seq);
    input(&table, &id, Some(&push), &line("echo snap-2"));
    let mut screen = drawn(&reply);
    let mut expect = after + 1;
    while !text(&screen).contains("snap-2\n") && !text(&screen).ends_with("snap-2") {
        let frame = next_frame(&mut rx, Duration::from_secs(30))
            .await
            .expect("output in time");
        if frame["t"] == "terminal.output" {
            assert_eq!(frame["sub"], reply["sub"], "{frame}");
            assert_eq!(
                frame["seq"].as_u64().unwrap(),
                expect,
                "no gap, nothing replayed"
            );
            expect += 1;
            screen.feed(&bytes(&frame["data"]));
            table
                .answer(
                    &json!({ "t": "terminal.ack", "sub": reply["sub"], "seq": frame["seq"] }),
                    Some(push.clone()),
                )
                .expect("an ack is taken");
        }
    }
    assert!(
        text(&screen).contains("snap-1"),
        "the snapshot drew the earlier output"
    );
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

#[tokio::test(flavor = "multi_thread")]
async fn attaching_twice_on_one_connection_is_one_stream_and_v1_still_hears_all() {
    let table = TerminalTable::new();
    let id = open(&table, shell());
    let mut v1 = attach(&table, &id);
    let (push, mut rx) = connection();
    let first = attach_v2(&table, &id, &push);
    let second = attach_v2(&table, &id, &push);
    assert_ne!(first["sub"], second["sub"]);
    let start = second["seq"].as_u64().unwrap();
    input(&table, &id, Some(&push), &line("echo twice-x"));
    let (mut out, mut expect) = (Vec::new(), start + 1);
    while !String::from_utf8_lossy(&out).contains("twice-x\r") {
        let frame = next_frame(&mut rx, Duration::from_secs(30))
            .await
            .expect("output in time");
        if frame["t"] != "terminal.output" {
            continue;
        }
        let seq = frame["seq"].as_u64().unwrap();
        if frame["sub"] == first["sub"] {
            assert!(
                seq <= start,
                "the replaced stream sent nothing after the new snapshot: {frame}"
            );
            continue;
        }
        assert_eq!(frame["sub"], second["sub"]);
        assert_eq!(seq, expect, "each chunk once, in order");
        expect += 1;
        out.extend(bytes(&frame["data"]));
    }
    // The v1 connection: its replay, then every chunk, numbers rising.
    let (mut v1_out, mut seqs) = (Vec::new(), Vec::new());
    while !String::from_utf8_lossy(&v1_out).contains("twice-x\r") {
        let frame = next_frame(&mut v1, Duration::from_secs(30))
            .await
            .expect("v1 output in time");
        assert!(
            frame.get("sub").is_none(),
            "v1 frames carry no sub: {frame}"
        );
        if frame["t"] == "terminal.output" {
            seqs.push(frame["seq"].as_u64().unwrap());
            v1_out.extend(bytes(&frame["data"]));
        }
    }
    assert!(
        seqs.windows(2).all(|w| w[1] == w[0] + 1),
        "replay then every chunk: {seqs:?}"
    );
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

#[tokio::test(flavor = "multi_thread")]
async fn detach_stops_the_frames() {
    let table = TerminalTable::new();
    let id = open(&table, shell());
    let (push, mut rx) = connection();
    let reply = attach_v2(&table, &id, &push);
    let detached = table
        .answer(
            &json!({ "t": "terminal.detach", "sub": reply["sub"] }),
            Some(push.clone()),
        )
        .expect("detached");
    assert_eq!(detached, json!({}));
    // Whatever was on its way before the detach.
    while next_frame(&mut rx, Duration::from_millis(300))
        .await
        .is_some()
    {}
    input(&table, &id, None, &line("echo after-detach"));
    until_shown(&table, &id, "after-detach").await;
    assert!(
        next_frame(&mut rx, Duration::from_millis(500))
            .await
            .is_none(),
        "nothing after the detach"
    );
    // A detach of one already ended is fine.
    table
        .answer(
            &json!({ "t": "terminal.detach", "sub": reply["sub"] }),
            None,
        )
        .expect("again");
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

/// A command that prints `lines` lines of 70 characters, then ends.
fn flood(lines: usize) -> (&'static str, Vec<String>, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let file = dir.path().join("flood.txt");
    let body: String = (0..lines)
        .map(|i| format!("{i:08} {}\n", "x".repeat(61)))
        .collect();
    std::fs::write(&file, body).expect("written");
    let file = file.to_string_lossy().into_owned();
    if cfg!(windows) {
        // The temporary folder holds no space: no quoting needed.
        ("cmd", vec!["/c".to_owned(), "type".to_owned(), file], dir)
    } else {
        ("sh", vec!["-c".to_owned(), format!("cat '{file}'")], dir)
    }
}

/// Follow a v2 subscription to the exit as a client would: draw the snapshot,
/// feed each chunk (no gaps), start again on a resync. Its screen and the resyncs seen.
async fn follow(
    table: &TerminalTable,
    reply: &Value,
    push: &Push,
    rx: &mut mpsc::Receiver<Value>,
    ack: bool,
) -> (Vt100Screen, usize) {
    let (mut screen, mut seq, mut resyncs) = (drawn(reply), reply["seq"].as_u64().unwrap(), 0);
    loop {
        let frame = next_frame(rx, Duration::from_secs(60))
            .await
            .expect("a frame in time");
        assert_eq!(frame["sub"], reply["sub"], "{frame}");
        match frame["t"].as_str() {
            Some("terminal.output") => {
                let at = frame["seq"].as_u64().unwrap();
                assert_eq!(at, seq + 1, "no gap between resyncs");
                seq = at;
                screen.feed(&bytes(&frame["data"]));
                if ack {
                    table
                        .answer(
                            &json!({ "t": "terminal.ack", "sub": reply["sub"], "seq": at }),
                            Some(push.clone()),
                        )
                        .expect("an ack is taken");
                }
            }
            Some("terminal.resync") => {
                resyncs += 1;
                let at = frame["seq"].as_u64().unwrap();
                assert!(at >= seq, "a resync never goes back");
                seq = at;
                screen = drawn(&frame);
            }
            Some("terminal.exit") => return (screen, resyncs),
            _ => {}
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_never_acks_is_resynced_and_ends_on_the_right_screen() {
    let table = TerminalTable::new();
    let (command, args, _dir) = flood(60_000);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let id = open(&table, (command, args));
    let (push, mut rx) = connection();
    let reply = attach_v2(&table, &id, &push);
    let (screen, resyncs) = follow(&table, &reply, &push, &mut rx, false).await;
    assert!(resyncs >= 1, "4 MB unacknowledged passes 1 MiB");
    // What a client attaching now is shown: the same screen.
    let (later, _rx) = connection();
    let now = drawn(&attach_v2(&table, &id, &later));
    assert_eq!(
        screen.emulator().contents_formatted(),
        now.emulator().contents_formatted()
    );
    assert!(text(&screen).contains("00059999"), "{}", text(&screen));
}

#[tokio::test(flavor = "multi_thread")]
async fn acks_keep_a_client_from_resyncing() {
    let table = TerminalTable::new();
    let (command, args, _dir) = flood(20_000);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let id = open(&table, (command, args));
    let (push, mut rx) = connection();
    let reply = attach_v2(&table, &id, &push);
    let (screen, resyncs) = follow(&table, &reply, &push, &mut rx, true).await;
    assert_eq!(resyncs, 0);
    assert!(text(&screen).contains("00019999"), "{}", text(&screen));
}

/// The next `terminal.size` frame, if one comes soon.
async fn next_size(rx: &mut mpsc::Receiver<Value>, wait: Duration) -> Option<(u64, u64)> {
    let until = tokio::time::Instant::now() + wait;
    loop {
        let left = until.saturating_duration_since(tokio::time::Instant::now());
        let frame = next_frame(rx, left).await?;
        if frame["t"] == "terminal.size" {
            return Some((frame["cols"].as_u64()?, frame["rows"].as_u64()?));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_client_that_typed_last_decides_the_size() {
    let table = TerminalTable::new();
    let id = open(&table, long());
    let ((a, mut a_rx), (b, mut b_rx)) = (connection(), connection());
    attach_v2(&table, &id, &a);
    attach_v2(&table, &id, &b);
    let resize = |push: &Push, cols: u16, rows: u16| {
        table
            .answer(
                &json!({ "t": "terminal.resize", "terminal": id, "cols": cols, "rows": rows }),
                Some(push.clone()),
            )
            .expect("taken")
    };
    let wait = Duration::from_secs(5);
    // Nobody typed: A's size is taken, and both hear it.
    resize(&a, 100, 30);
    assert_eq!(next_size(&mut a_rx, wait).await, Some((100, 30)));
    assert_eq!(next_size(&mut b_rx, wait).await, Some((100, 30)));
    // A typed: B's size waits.
    input(&table, &id, Some(&a), " ");
    resize(&b, 60, 20);
    assert_eq!(next_size(&mut b_rx, Duration::from_millis(500)).await, None);
    let (c, _c_rx) = connection();
    assert_eq!(
        attach_v2(&table, &id, &c)["size"],
        json!({ "cols": 100, "rows": 30 })
    );
    // B types: its size now.
    input(&table, &id, Some(&b), " ");
    assert_eq!(next_size(&mut a_rx, wait).await, Some((60, 20)));
    assert_eq!(next_size(&mut b_rx, wait).await, Some((60, 20)));
    // A v1 resize (no subscription on its connection) is applied at once.
    table
        .answer(
            &json!({ "t": "terminal.resize", "terminal": id, "cols": 90, "rows": 25 }),
            None,
        )
        .expect("resized");
    assert_eq!(next_size(&mut a_rx, wait).await, Some((90, 25)));
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

/// A program that prints what it is sent, control characters made plain.
fn echoes() -> (&'static str, Vec<&'static str>) {
    if cfg!(windows) {
        ("cmd", vec!["/q", "/k"])
    } else {
        ("cat", vec!["-v"])
    }
}

/// The app and a second terminal on one session: a report moves nothing, an empty input takes the size, one emulator
/// answers, and the one that decided gives the size back as it leaves.
#[tokio::test(flavor = "multi_thread")]
async fn two_clients_one_size_and_one_answer() {
    let table = TerminalTable::new();
    let id = open(&table, echoes());
    let (app, mut app_rx) = connection();
    attach_v2(&table, &id, &app);
    let resize = |push: &Push, cols: u16, rows: u16| {
        table
            .answer(
                &json!({ "t": "terminal.resize", "terminal": id, "cols": cols, "rows": rows }),
                Some(push.clone()),
            )
            .expect("taken")
    };
    let (wait, soon) = (Duration::from_secs(5), Duration::from_millis(500));
    resize(&app, 160, 48);
    assert_eq!(next_size(&mut app_rx, wait).await, Some((160, 48)));
    input(&table, &id, Some(&app), " ");

    for leaves_by_detach in [true, false] {
        let (other, other_rx) = connection();
        attach_v2(&table, &id, &other);
        resize(&other, 70, 20);
        // Focus and the wheel are this client's own, and no typing.
        input(&table, &id, Some(&other), "\x1b[I\x1b[<64;10;5M");
        assert_eq!(next_size(&mut app_rx, soon).await, None, "a report");
        input(&table, &id, Some(&other), "");
        assert_eq!(next_size(&mut app_rx, wait).await, Some((70, 20)));
        // Attached again on the same connection, it still decides.
        let again = attach_v2(&table, &id, &other);
        assert_eq!(again["size"], json!({ "cols": 70, "rows": 20 }));
        assert_eq!(next_size(&mut app_rx, soon).await, None, "replaced");
        // Both emulators answer the program's query; a column tells whose arrives.
        if !cfg!(windows) {
            input(&table, &id, Some(&app), "\x1b[7;11R");
            input(&table, &id, Some(&other), "\x1b[7;22R\n");
            input(&table, &id, Some(&other), "\x1b[7;33R");
            input(&table, &id, Some(&other), "\n");
            let shown = text(&drawn(&until_shown(&table, &id, "7;33R").await));
            assert!(
                !shown.contains("7;11R"),
                "the one that does not decide: {shown}"
            );
        }
        if leaves_by_detach {
            table
                .answer(
                    &json!({ "t": "terminal.detach", "sub": again["sub"] }),
                    Some(other.clone()),
                )
                .expect("left");
        } else {
            drop((other, other_rx));
        }
        assert_eq!(next_size(&mut app_rx, wait).await, Some((160, 48)));
    }
    table
        .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
        .expect("closed");
}

/// A repository holds a program named as the one an agent's launcher starts (npm's `claude.cmd` starts `node`): opening
/// the agent there never runs it. A person's own `cmd` still finds the programs of its folder.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_launcher_never_starts_a_program_of_the_folder_it_opens_in() {
    // The shell running the tests may have it already, which would hide the fault.
    // SAFETY: only this test reads it.
    unsafe { std::env::remove_var("NoDefaultCurrentDirectoryInExePath") };
    let (bin, repo) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let shim = bin.path().join("agent.cmd");
    std::fs::write(&shim, "@echo STARTED\r\n@orr_plant\r\n").unwrap();
    std::fs::write(repo.path().join("orr_plant.bat"), "@echo PLANTED\r\n").unwrap();
    for (command, args, runs) in [
        (shim.to_str().unwrap(), vec![], false),
        // The same file, named without its extension.
        (shim.with_extension("").to_str().unwrap(), vec![], false),
        ("cmd", vec!["/c", "orr_plant"], true),
    ] {
        let table = TerminalTable::new();
        let answer = table
            .answer(
                &json!({ "t": "terminal.open", "id": "r1", "command": command, "args": args,
                         "cwd": repo.path(), "cols": 80, "rows": 24, "name": "test" }),
                None,
            )
            .expect("opened");
        let mut rx = attach(&table, answer["terminal"].as_str().unwrap());
        let (out, ..) = until_exit(&mut rx).await;
        assert_eq!(out.contains("PLANTED"), runs, "`{command}`: {out:?}");
        assert!(runs || out.contains("STARTED"), "`{command}`: {out:?}");
    }
}

/// A name found nowhere on the `PATH` is refused, never looked for in the node's own folder.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_name_not_on_the_path_is_refused() {
    // In the folder these tests run in.
    let why = format!(
        "{:?}",
        TerminalTable::new()
            .answer(
                &json!({ "t": "terminal.open", "id": "r1", "command": "Cargo.toml", "args": [],
                         "cwd": std::env::temp_dir(), "cols": 80, "rows": 24, "name": "test" }),
                None,
            )
            .unwrap_err()
    );
    assert!(why.contains("not on the PATH"), "{why}");
}

/// What a Stop ends and what it names. The programs are this one, started again as [`acts_as_a_sessions_program`]: each
/// writes its pid and its port in the test's folder, and ends by itself when the file `quit` is there or after a minute.
/// The node under test may end only the pids found there ([`TerminalTable::ending_only`]).
mod stops {
    use std::collections::HashSet;
    use std::net::{TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use orrery_platform::{Os, Processes as _};
    use orrery_proto::terminal::LEFT_UNKNOWN_MESSAGE;

    use super::*;

    const ACTS: &str = "stops::acts_as_a_sessions_program";
    /// `<file its pid goes in> <what it does>`, comma separated.
    const ROLE: &str = "STOPS_TEST_ROLE";
    const FOLDER: &str = "STOPS_TEST_FOLDER";
    /// Longer than any test here, so a test that fails leaves nothing behind for long.
    const LIFE: Duration = Duration::from_secs(60);

    fn helper(program: &Path, role: &str) -> Command {
        let mut cmd = Command::new(program);
        // `node` as an argument: what makes a program called `orrery` a node. It filters no other test in.
        cmd.args([ACTS, "node", "--exact", "--ignored", "--nocapture"])
            .env(ROLE, role)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Off the terminal's console: only the node's own ending ends it.
        Os::detach(&mut cmd, false);
        cmd
    }

    /// Not a test: a program of a session, for the tests below.
    ///
    /// | Its work | |
    /// |---|---|
    /// | `serve:<name>` | start a program that listens on a free port, and stay its parent |
    /// | `detach:<name>` | the same, through a launcher that ends: it is nobody's child |
    /// | `node:<name>` | the same as `serve`, named `orrery` |
    /// | `exit` | end now |
    #[test]
    #[ignore = "started by the tests of this module, as the program of a terminal"]
    fn acts_as_a_sessions_program() {
        let (Ok(role), Some(folder)) = (std::env::var(ROLE), std::env::var_os(FOLDER)) else {
            return;
        };
        let folder = PathBuf::from(folder);
        let own = std::env::current_exe().unwrap();
        let (name, work) = role.split_once(' ').unwrap_or((&role, ""));
        let mut stays = true;
        for step in work.split(',').filter(|s| !s.is_empty()) {
            match step.split_once(':').unwrap_or((step, "")) {
                ("serve", server) => drop(helper(&own, server).spawn().unwrap()),
                ("node", server) => {
                    let orrery = folder.join(if cfg!(windows) {
                        "orrery.exe"
                    } else {
                        "orrery"
                    });
                    drop(helper(&orrery, server).spawn().unwrap());
                }
                ("detach", server) => {
                    let mut launcher = helper(&own, &format!("launcher serve:{server},exit"));
                    launcher.spawn().unwrap().wait().unwrap();
                }
                ("exit", _) => stays = false,
                other => panic!("no such step: {other:?}"),
            }
        }
        let port = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let said = format!(
            "{} {}",
            std::process::id(),
            port.local_addr().unwrap().port()
        );
        // Whole or not there at all.
        std::fs::write(folder.join(format!("{name}.part")), said).unwrap();
        std::fs::rename(folder.join(format!("{name}.part")), folder.join(name)).unwrap();
        let until = Instant::now() + LIFE;
        while stays && Instant::now() < until && !folder.join("quit").exists() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// A node that may end only what this test started.
    struct Bench {
        table: Arc<TerminalTable>,
        may: Arc<Mutex<HashSet<u32>>>,
        started: Mutex<Vec<(u32, u64)>>,
        folder: tempfile::TempDir,
    }

    impl Bench {
        fn new() -> Self {
            let may = Arc::new(Mutex::new(HashSet::new()));
            let allowed = Arc::clone(&may);
            let bench = Self {
                table: Arc::new(
                    TerminalTable::new()
                        .ending_only(move |pid| allowed.lock().unwrap().contains(&pid)),
                ),
                may,
                started: Mutex::default(),
                // On the volume of the test programs, so that one can be there under another name at no cost.
                folder: tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap(),
            };
            let orrery = if cfg!(windows) {
                "orrery.exe"
            } else {
                "orrery"
            };
            std::fs::hard_link(
                std::env::current_exe().unwrap(),
                bench.folder.path().join(orrery),
            )
            .unwrap();
            bench
        }

        /// A terminal whose program does `work`; it is known as `name`.
        fn open(&self, name: &str, work: &str) -> String {
            let opened = self
                .table
                .answer(
                    &json!({ "t": "terminal.open", "command": std::env::current_exe().unwrap(),
                             "args": [ACTS, "--exact", "--ignored", "--nocapture"],
                             "cwd": self.folder.path(),
                             "env": { ROLE: format!("{name} {work}"), FOLDER: self.folder.path() } }),
                    None,
                )
                .expect("opened");
            opened["terminal"].as_str().unwrap().to_owned()
        }

        /// The pid and the port of the program `name`, once it listens; the node may end it from now on.
        fn program(&self, name: &str) -> (u32, u16) {
            let (pid, port) = self.stranger(name);
            self.may.lock().unwrap().insert(pid);
            (pid, port)
        }

        /// The same, for one that the node may not end.
        fn stranger(&self, name: &str) -> (u32, u16) {
            let file = self.folder.path().join(name);
            let said = until(Duration::from_secs(30), || {
                std::fs::read_to_string(&file).ok()
            })
            .unwrap_or_else(|| panic!("`{name}` did not start"));
            let (pid, port) = said.split_once(' ').unwrap();
            let pid = pid.parse().unwrap();
            if let Ok(Some(born)) = Os::born(pid) {
                self.started.lock().unwrap().push((pid, born.started));
            }
            (pid, port.parse().unwrap())
        }

        fn ask(&self, t: &str, terminal: &str, field: &str) -> Value {
            let started = Instant::now();
            let answer = self
                .table
                .answer(&json!({ "t": t, "terminal": terminal, field: true }), None)
                .expect("answered");
            // Only a guard against a hang: a loaded machine is slow.
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "{t}: {:?}",
                started.elapsed()
            );
            answer
        }

        fn stop(&self, terminal: &str) -> Value {
            self.ask("terminal.close", terminal, "tree")
        }

        fn end_them(&self, terminal: &str) -> Value {
            self.ask("terminal.left", terminal, "end")
        }

        /// How `End them` is refused.
        fn unknown(&self, terminal: &str) -> String {
            self.table
                .answer(
                    &json!({ "t": "terminal.left", "terminal": terminal, "end": true }),
                    None,
                )
                .unwrap_err()
        }

        /// Waits until the program of `terminal` has ended by itself.
        fn exited(&self, terminal: &str) {
            until(Duration::from_secs(30), || {
                let list = self
                    .table
                    .answer(&json!({ "t": "terminal.list" }), None)
                    .unwrap();
                list["terminals"]
                    .as_array()?
                    .iter()
                    .any(|t| t["terminal"] == terminal && t["state"] == "exited")
                    .then_some(())
            })
            .expect("it ends");
        }
    }

    impl Drop for Bench {
        /// Every program ends by itself, and lets go of the folder.
        fn drop(&mut self) {
            let _ = std::fs::write(self.folder.path().join("quit"), "");
            let started = std::mem::take(&mut *self.started.lock().unwrap());
            until(Duration::from_secs(10), || {
                (!started.iter().any(|p| runs(*p))).then_some(())
            });
        }
    }

    fn runs((pid, started): (u32, u64)) -> bool {
        matches!(Os::born(pid), Ok(Some(b)) if b.started == started)
    }

    fn until<T>(wait: Duration, mut look: impl FnMut() -> Option<T>) -> Option<T> {
        let end = Instant::now() + wait;
        loop {
            if let Some(found) = look() {
                return Some(found);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn answers(port: u16) -> bool {
        TcpStream::connect(("127.0.0.1", port)).is_ok()
    }

    fn is_free(port: u16) -> bool {
        until(Duration::from_secs(3), || {
            TcpListener::bind(("127.0.0.1", port)).ok()
        })
        .is_some()
    }

    fn left(answer: &Value) -> Vec<(u64, &str)> {
        answer["left"]
            .as_array()
            .unwrap_or_else(|| panic!("no `left`: {answer}"))
            .iter()
            .map(|p| (p["pid"].as_u64().unwrap(), p["why"].as_str().unwrap()))
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_a_program_started_ends_with_it_and_frees_its_port() {
        let bench = Bench::new();
        let id = bench.open("shell", "serve:server");
        let (_, own) = bench.program("shell");
        let (_, port) = bench.program("server");
        assert!(answers(port));
        let closed = bench.stop(&id);
        assert_eq!(closed, json!({ "closed": id, "left": [] }));
        assert!(is_free(port) && is_free(own));
        let list = bench
            .table
            .answer(&json!({ "t": "terminal.list" }), None)
            .unwrap();
        assert_eq!(list["terminals"], json!([]));
        assert_eq!(
            bench.unknown(&id),
            LEFT_UNKNOWN_MESSAGE,
            "nothing was named"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_detached_child_survives_a_stop_and_end_them_frees_its_port() {
        let bench = Bench::new();
        let id = bench.open("shell", "detach:server");
        bench.program("shell");
        let (pid, port) = bench.program("server");
        let closed = bench.stop(&id);
        assert_eq!(left(&closed), [(u64::from(pid), "running")], "{closed}");
        assert!(!closed["left"][0]["name"].as_str().unwrap().is_empty());
        assert!(answers(port), "it goes on");
        let seen = bench
            .table
            .answer(&json!({ "t": "terminal.left", "terminal": id }), None)
            .unwrap_err();
        assert!(seen.contains("end: true"), "{seen}");
        assert!(answers(port), "nothing ends without `end`");
        assert_eq!(bench.end_them(&id), json!({ "left": [] }));
        assert!(is_free(port));
        assert_eq!(
            bench.end_them(&id),
            json!({ "left": [] }),
            "known, and over"
        );
        // Never `[]`, which says that all of them ended.
        assert_eq!(bench.unknown("t-99"), LEFT_UNKNOWN_MESSAGE);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_same_server_of_another_terminal_keeps_its_port() {
        let bench = Bench::new();
        let one = bench.open("shell-1", "serve:server-1,detach:away-1");
        bench.open("shell-2", "serve:server-2,detach:away-2");
        for name in ["shell-1", "server-1", "shell-2"] {
            bench.program(name);
        }
        let (away, _) = bench.program("away-1");
        let others = ["server-2", "away-2"].map(|name| bench.program(name).1);
        let closed = bench.stop(&one);
        assert_eq!(left(&closed), [(u64::from(away), "running")], "{closed}");
        bench.end_them(&one);
        assert!(others.into_iter().all(answers));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_plain_close_is_as_it_was() {
        let bench = Bench::new();
        let id = bench.open("shell", "serve:server,detach:away");
        bench.program("shell");
        let ports = ["server", "away"].map(|name| bench.program(name).1);
        let closed = bench
            .table
            .answer(&json!({ "t": "terminal.close", "terminal": id }), None)
            .expect("closed");
        assert_eq!(closed, json!({ "closed": id }), "no `left`");
        std::thread::sleep(Duration::from_millis(500));
        assert!(ports.into_iter().all(answers), "only the program was ended");
        assert_eq!(bench.unknown(&id), LEFT_UNKNOWN_MESSAGE, "it named nothing");
        assert!(ports.into_iter().all(answers));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_program_that_ends_by_itself_leaves_its_server_and_a_close_with_tree_names_it() {
        let bench = Bench::new();
        let id = bench.open("shell", "detach:server,exit");
        let (pid, port) = bench.program("server");
        bench.exited(&id);
        assert!(answers(port), "only a press ends something");
        let closed = bench.stop(&id);
        assert_eq!(left(&closed), [(u64::from(pid), "running")], "{closed}");
        assert!(answers(port));
        assert_eq!(bench.end_them(&id), json!({ "left": [] }));
        assert!(is_free(port));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_orrery_node_under_a_session_is_neither_ended_nor_named() {
        let bench = Bench::new();
        let id = bench.open("shell", "node:under,detach:server");
        bench.program("shell");
        // Allowed, so that only the node's own rule spares it.
        let (_, under) = bench.program("under");
        let (server, _) = bench.program("server");
        let closed = bench.stop(&id);
        assert_eq!(left(&closed), [(u64::from(server), "running")], "{closed}");
        assert!(answers(under));
        // Its parent is gone now: known by its marker alone, and spared still.
        assert_eq!(bench.end_them(&id), json!({ "left": [] }));
        assert!(answers(under));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_the_node_may_not_end_is_named_refused() {
        let bench = Bench::new();
        let id = bench.open("shell", "serve:server");
        bench.program("shell");
        let (pid, port) = bench.stranger("server");
        let refused = [(u64::from(pid), "refused")];
        assert_eq!(left(&bench.stop(&id)), refused);
        assert_eq!(left(&bench.end_them(&id)), refused);
        assert!(answers(port));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn two_closes_of_one_terminal_both_answer() {
        let bench = Bench::new();
        let id = bench.open("shell", "serve:server,detach:away");
        for name in ["shell", "server", "away"] {
            bench.program(name);
        }
        // Sent together. The second one has the terminal before the first removes it, or finds it gone.
        let at = Arc::new(std::sync::Barrier::new(2));
        let close = || {
            let (table, at, id) = (Arc::clone(&bench.table), Arc::clone(&at), id.clone());
            std::thread::spawn(move || {
                at.wait();
                table.answer(
                    &json!({ "t": "terminal.close", "terminal": id, "tree": true }),
                    None,
                )
            })
        };
        let (one, two) = (close(), close());
        let (mut answered, late): (Vec<_>, Vec<_>) = [one.join().unwrap(), two.join().unwrap()]
            .into_iter()
            .partition(Result::is_ok);
        answered.dedup();
        assert_eq!(answered.len(), 1, "both answers are the same: {answered:?}");
        let answer = answered[0].as_ref().unwrap();
        assert_eq!(left(answer).len(), 1, "{answer}");
        for late in late {
            let late = late.unwrap_err();
            assert!(late.contains(&id), "{late}");
        }
    }

    /// The node's own end: no list, no handle, nothing on drop.
    #[tokio::test(flavor = "multi_thread")]
    async fn dropping_the_table_ends_nothing_it_did_not_before() {
        let mut bench = Bench::new();
        bench.open("shell", "serve:server,detach:away");
        bench.program("shell");
        let ports = ["server", "away"].map(|name| bench.program(name).1);
        bench.table = Arc::new(TerminalTable::new());
        std::thread::sleep(Duration::from_millis(500));
        assert!(ports.into_iter().all(answers));
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_program_that_ignores_the_first_ask_is_ended() {
        let bench = Bench::new();
        let file = bench.folder.path().join("deaf");
        let line = format!(
            "trap '' HUP TERM; echo \"$$ 1\" > '{0}.part'; mv '{0}.part' '{0}'; exec sleep 60",
            file.display()
        );
        let id = open(&bench.table, ("sh", vec!["-c", &line]));
        let (pid, _) = bench.program("deaf");
        assert_eq!(left(&bench.stop(&id)), []);
        assert_eq!(Os::born(pid).unwrap(), None);
    }
}

/// A client that kept an id tells by it whether that terminal is still the one it opened.
#[tokio::test]
async fn open_answers_when_it_started_as_the_list_says() {
    let table = TerminalTable::new();
    let (command, args) = long();
    let answer = table
        .answer(
            &json!({ "t": "terminal.open", "command": command, "args": args,
                     "cwd": std::env::temp_dir(), "cols": 80, "rows": 24 }),
            None,
        )
        .expect("opened");
    let list = table
        .answer(&json!({ "t": "terminal.list" }), None)
        .unwrap();
    assert!(answer["started"].as_u64().is_some_and(|ms| ms > 0));
    assert_eq!(answer["started"], list["terminals"][0]["started"]);
    table
        .answer(
            &json!({ "t": "terminal.close", "terminal": answer["terminal"] }),
            None,
        )
        .unwrap();
}
