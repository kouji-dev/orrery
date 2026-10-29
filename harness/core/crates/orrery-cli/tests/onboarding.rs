//! Setting a model up from inside a session: `/providers`, then a turn, then
//! `/model`, driven the way a script drives bare `orrery` — one line of stdin
//! at a time, answering each question the flow puts up.
//!
//! **Nothing here leaves the machine.** The model is a loopback stub that
//! answers `GET /v1/models` and streams one reply to `POST /v1/chat/completions`.

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use common::{args, home_with, orrery_in, quiet, workspace};

/// With nothing set up, a prompt to a script's session is not sent anywhere:
/// the session opens anyway and the answer says how to set something up.
#[test]
fn a_session_opens_with_nothing_set_up() {
    let dir = workspace();
    let home = home_with("");
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(quiet(dir.path()))
        .arg("--json")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"/help\n")
        .expect("a line");
    let out = child.wait_with_output().expect("it exits");
    assert!(
        out.status.success(),
        "no model is not a refusal to open: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("/model") && said.contains("/providers"),
        "{said}"
    );
    assert!(
        !said.contains("/login"),
        "`/providers` is the one entry point (decision 0003): {said}"
    );

    // `run -p` still refuses: a one-shot with nowhere to send it is a usage
    // error, not a session.
    let run = orrery_in(home.path(), &args(&quiet(dir.path()), &["run", "-p", "hi"]));
    assert_eq!(run.status.code(), Some(2));
}


mod live {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;

    const MODELS: &str = r#"{"data":[{"id":"small"},{"id":"big"}]}"#;
    const REPLY: &str = "data: {\"id\":\"c1\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hello from the stub\"},\"finish_reason\":null}]}\n\n\
         data: {\"id\":\"c1\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n";

    /// A loopback OpenAI-compatible server: the model list, and one reply to
    /// every completion. Returns its base URL.
    fn stub() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let Ok(mut sock) = sock else { return };
                std::thread::spawn(move || {
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") {
                        match sock.read(&mut byte) {
                            Ok(0) | Err(_) => return,
                            Ok(_) => head.push(byte[0]),
                        }
                    }
                    let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
                    let length = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|n| n.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    let mut body = vec![0u8; length];
                    let _ = sock.read_exact(&mut body);
                    let (kind, body) = if head.starts_with("get") {
                        ("application/json", MODELS)
                    } else {
                        ("text/event-stream", REPLY)
                    };
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(reply.as_bytes());
                });
            }
        });
        format!("http://{addr}/v1")
    }

    /// The question or form a surface kind asks, looking inside a titled
    /// step (a `stack`).
    fn inner(kind: &serde_json::Value) -> Option<&serde_json::Value> {
        match kind["t"].as_str()? {
            "question" | "form" => Some(kind),
            "stack" => kind["children"]
                .as_array()?
                .iter()
                .find_map(|c| inner(&c["kind"])),
            _ => None,
        }
    }

    /// The pending question or form in a `STATE_DELTA`, as (id, kind, prompt
    /// — or, for a form, its field names).
    fn pending(event: &serde_json::Value) -> Option<(String, String, String)> {
        if event["type"] != "STATE_DELTA" {
            return None;
        }
        event["delta"].as_array()?.iter().find_map(|op| {
            let value = &op["value"];
            if value["status"] != "pending" {
                return None;
            }
            let id = op["path"].as_str()?.strip_prefix("/surfaces/")?.to_owned();
            let asked = inner(&value["kind"])?;
            let kind = asked["t"].as_str()?.to_owned();
            let prompt = match asked["prompt"].as_str() {
                Some(prompt) => prompt.to_owned(),
                None => asked["fields"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|f| f["name"].as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            };
            Some((id, kind, prompt))
        })
    }

    /// `/providers` → a new OpenAI-compatible endpoint → its steps → one of
    /// the models it lists; then a turn goes to it; then `/model` shows it in
    /// use. The choice is in the user layer afterwards, and nowhere else.
    #[test]
    fn providers_then_a_turn_then_model_and_the_choice_is_saved() {
        let base_url = stub();
        let dir = workspace();
        let home = home_with("");
        let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
            .env("ORRERY_SHIPPED_DIR", common::shipped())
            .args(quiet(dir.path()))
            .arg("--json")
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("ProgramData", home.path().join("ProgramData"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the binary runs");
        let mut stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        let mut say = |line: &str| {
            stdin.write_all(line.as_bytes()).expect("a line");
            stdin.write_all(b"\n").expect("a newline");
            stdin.flush().expect("flushed");
        };
        let answer = |id: &str, value: serde_json::Value| {
            serde_json::json!({ "intent": { "surface": id, "value": value } }).to_string()
        };

        say("/providers");
        let mut runs = 0;
        let mut text = String::new();
        // Which model the session switched to, as the host said it: the
        // `orrery.session` surface's payload.
        let mut switched: Vec<String> = Vec::new();
        let mut model_list = None;
        let mut lines = stdout.lines();
        while let Some(Ok(line)) = lines.next() {
            let event: serde_json::Value = serde_json::from_str(&line).expect("JSONL");
            if event["type"] == "STATE_DELTA" {
                for op in event["delta"].as_array().into_iter().flatten() {
                    let kind = &op["value"]["kind"];
                    if kind["t"] == "custom" && kind["kind"] == "orrery.session" {
                        switched.push(
                            kind["payload"]["model"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned(),
                        );
                    }
                }
            }
            if let Some((id, kind, prompt)) = pending(&event) {
                match (kind.as_str(), prompt.as_str()) {
                    ("question", "Providers") => {
                        say(&answer(
                            &id,
                            serde_json::json!({ "choice": "new:openai-compat" }),
                        ));
                    }
                    ("form", "name") => say(&answer(&id, serde_json::json!({ "name": "stub" }))),
                    ("form", "baseUrl") => {
                        say(&answer(&id, serde_json::json!({ "baseUrl": base_url })))
                    }
                    ("form", "apiKey") => {
                        say(&answer(&id, serde_json::json!({ "apiKey": "unused" })))
                    }
                    ("question", "Which model?") => {
                        model_list = Some(event.clone());
                        let name = switched
                            .first()
                            .and_then(|s| s.split(" · ").next())
                            .unwrap_or_default()
                            .to_owned();
                        say(&answer(
                            &id,
                            serde_json::json!({ "choice": format!("{name} big") }),
                        ));
                    }
                    ("question", p) if p.starts_with("Which ") => {
                        say(&answer(&id, serde_json::json!({ "choice": "small" })));
                    }
                    other => panic!("an unexpected question: {other:?}"),
                }
            }
            if event["type"] == "TEXT_MESSAGE_CONTENT" {
                text.push_str(event["delta"].as_str().unwrap_or_default());
            }
            assert_ne!(event["type"], "RUN_ERROR", "{event}");
            if event["type"] == "RUN_FINISHED" {
                runs += 1;
                match runs {
                    1 => say("say hello"),
                    2 => say("/model"),
                    _ => break,
                }
            }
        }
        drop(stdin);
        let _ = child.wait();

        // `openai-compat` may be set up several times, and then the setup is
        // named: whichever it is, the session names it the same way.
        let name = switched
            .first()
            .and_then(|s| s.split(" · ").next())
            .unwrap_or_default()
            .to_owned();
        assert!(
            name == "stub" || name == "openai-compat",
            "the setup ended on a model: {switched:?}"
        );
        assert_eq!(
            switched.first().map(String::as_str),
            Some(format!("{name} · small").as_str()),
            "the setup ended on a model: {switched:?}"
        );
        assert_eq!(
            switched.last().map(String::as_str),
            Some(format!("{name} · big").as_str()),
            "and `/model` switched to another: {switched:?}"
        );
        assert!(
            text.contains("hello from the stub"),
            "the turn went to it: {text}"
        );
        let listed = model_list.expect("`/model` put up the list").to_string();
        assert!(
            listed.contains(&format!("{name} · small — in use"))
                && listed.contains(&format!("{name} · big")),
            "one list, the one in use marked: {listed}"
        );

        let saved = std::fs::read_to_string(home.path().join(".orrery/config.toml"))
            .expect("the user layer was written");
        assert!(saved.contains(&format!("default = \"{name}\"")), "{saved}");
        assert!(
            saved.contains("model = \"big\""),
            "the last choice wins: {saved}"
        );
        assert!(
            saved.contains(&base_url),
            "and the endpoint is kept: {saved}"
        );
        assert!(
            !dir.path().join(".orrery/config.toml").exists(),
            "the workspace layer is somebody's repository, and is not touched"
        );
    }

    /// `/model` → `vllm · + add a model…` → the id: saved to the provider's
    /// `models`, switched to, and said to be a model the server does not list
    /// yet — the interactive twin of `orrery models add --use`.
    #[test]
    fn model_adds_a_model_by_id_and_saves_it() {
        let base_url = stub();
        let dir = workspace();
        let home = home_with(&format!(
            "[providers]\ndefault = \"vllm\"\n\n[providers.vllm]\nmodel = \"small\"\nbaseUrl = \"{base_url}\"\n"
        ));
        let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
            .env("ORRERY_SHIPPED_DIR", common::shipped())
            .args(quiet(dir.path()))
            .arg("--json")
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("ProgramData", home.path().join("ProgramData"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the binary runs");
        let mut stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        let mut say = |line: &str| {
            stdin.write_all(line.as_bytes()).expect("a line");
            stdin.write_all(b"\n").expect("a newline");
            stdin.flush().expect("flushed");
        };
        let answer = |id: &str, value: serde_json::Value| {
            serde_json::json!({ "intent": { "surface": id, "value": value } }).to_string()
        };

        say("/model");
        let mut offered = None;
        let mut warned = false;
        let mut switched = Vec::new();
        for line in stdout.lines() {
            let Ok(line) = line else { break };
            let event: serde_json::Value = serde_json::from_str(&line).expect("JSONL");
            if event["type"] == "STATE_DELTA" {
                for op in event["delta"].as_array().into_iter().flatten() {
                    let kind = &op["value"]["kind"];
                    if kind["t"] == "custom" && kind["kind"] == "orrery.session" {
                        switched.push(
                            kind["payload"]["model"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned(),
                        );
                    }
                    if kind["t"] == "text"
                        && kind["value"]
                            .as_str()
                            .is_some_and(|v| v.contains("does not list `huge-1`"))
                    {
                        warned = true;
                    }
                }
            }
            if let Some((id, kind, prompt)) = pending(&event) {
                match (kind.as_str(), prompt.as_str()) {
                    ("question", "Which model?") => {
                        offered = Some(event.to_string());
                        say(&answer(
                            &id,
                            serde_json::json!({ "choice": "\u{0}add vllm" }),
                        ));
                    }
                    ("question", p) if p.starts_with("Model id to add to vllm") => {
                        say(&answer(&id, serde_json::json!({ "text": "huge-1" })));
                    }
                    other => panic!("an unexpected question: {other:?}"),
                }
            }
            assert_ne!(event["type"], "RUN_ERROR", "{event}");
            if event["type"] == "RUN_FINISHED" {
                break;
            }
        }
        drop(stdin);
        let _ = child.wait();

        let offered = offered.expect("`/model` put up the list");
        assert!(offered.contains("vllm · + add a model…"), "{offered}");
        assert_eq!(
            switched,
            ["vllm · huge-1"],
            "it switched to the added model"
        );
        assert!(warned, "and said the server does not list it yet");
        let saved = std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
        assert!(saved.contains("models = [\"huge-1\"]"), "{saved}");
        assert!(saved.contains("model = \"huge-1\""), "{saved}");
    }
}
