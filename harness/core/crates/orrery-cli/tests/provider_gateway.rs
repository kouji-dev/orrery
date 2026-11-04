//! Decisions 0109 and 0112, end to end: the real binary, the real Anthropic
//! process, a config file, and a stub on this machine in place of the gateway.
//!
//! **Nothing here leaves the machine.** The stub answers `/v1/messages` and
//! `/v1/models`; no model runs and nothing is paid for.
//!
//! What only this test can show: the settings cross from `config.toml` with
//! their types and their case, a `"$VAR"` is read by the host although the
//! process has a cleared environment, and a key does not reach a host its
//! manifest does not name until a person has said so.

mod common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use common::{PROVIDER_KEYS, home_with, shipped, workspace};

/// One request as it arrived.
#[derive(Clone, Debug)]
struct Seen {
    line: String,
    /// Lower-cased, as HTTP header names compare.
    head: String,
    body: String,
}

const MODELS: &str = r#"{"data":[{"id":"gateway-model"}]}"#;

/// An empty turn that says `hello from the gateway`.
const TURN: &str = concat!(
    "event: message_start\n",
    r#"data: {"type":"message_start","message":{"id":"m","type":"message","role":"assistant","content":[],"model":"gateway-model","usage":{"input_tokens":1,"output_tokens":1}}}"#,
    "\n\nevent: content_block_start\n",
    r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
    "\n\nevent: content_block_delta\n",
    r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hello from the gateway"}}"#,
    "\n\nevent: content_block_stop\n",
    r#"data: {"type":"content_block_stop","index":0}"#,
    "\n\nevent: message_delta\n",
    r#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":5}}"#,
    "\n\nevent: message_stop\n",
    r#"data: {"type":"message_stop"}"#,
    "\n\n",
);

/// A stub on `ip`, recording what it is sent, forever, on a thread.
fn gateway(ip: &str) -> (SocketAddr, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind((ip, 0)).expect("bind");
    let addr = listener.local_addr().expect("addr");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for sock in listener.incoming() {
            let Ok(mut sock) = sock else { return };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match sock.read(&mut byte) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => head.push(byte[0]),
                }
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            let line = head.lines().next().unwrap_or_default().to_owned();
            let head = head.to_ascii_lowercase();
            let length: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "))
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(0);
            let mut body = vec![0u8; length];
            let _ = sock.read_exact(&mut body);
            let body = String::from_utf8_lossy(&body).into_owned();
            let (kind, answer) = if line.contains("/v1/models") {
                ("application/json", MODELS)
            } else {
                ("text/event-stream", TURN)
            };
            log.lock().expect("log").push(Seen { line, head, body });
            let reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                answer.len()
            );
            let _ = sock.write_all(reply.as_bytes());
        }
    });
    (addr, seen)
}

/// `orrery <args>` in a sandboxed home, with `GATEWAY_TEST_KEY` set for the host.
fn orrery(home: &Path, work: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_orrery"));
    for var in PROVIDER_KEYS {
        command.env_remove(var);
    }
    command
        .arg("--workspace")
        .arg(work)
        .args(args)
        .env("ORRERY_SHIPPED_DIR", shipped())
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env("GATEWAY_TEST_KEY", "subscription-secret")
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

fn config(base: &str) -> String {
    format!(
        "[providers]\ndefault = \"work\"\n\n\
         [providers.work]\nkind = \"anthropic\"\nmodel = \"gateway-model\"\n\
         baseUrl = \"{base}\"\napiKey = \"sk-test-key\"\n\n\
         [providers.work.headers]\n\"X-Team\" = \"infra\"\n\
         \"Ocp-Apim-Subscription-Key\" = \"$GATEWAY_TEST_KEY\"\n\n\
         [providers.work.query]\n\"api-version\" = \"2025-01-01\"\n\n\
         [providers.work.compat]\ncache_control = false\n\"anthropic-beta\" = []\n\n\
         [providers.work.options]\nservice_tier = \"standard_only\"\n"
    )
}

/// A setup on this machine asks nobody: every key in the file reaches the wire,
/// `$VAR` read by the host, the names as written, the types kept.
#[test]
fn a_gateway_setup_from_the_file_alone_reaches_the_wire() {
    let (addr, seen) = gateway("127.0.0.1");
    let home = home_with(&config(&format!("http://{addr}/anthropic")));
    let work = workspace();

    let out = orrery(home.path(), work.path(), &["run", "-p", "hi"]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("hello from the gateway"),
        "{}",
        said(&out)
    );

    let log = seen.lock().expect("log").clone();
    let turn = log
        .iter()
        .find(|s| s.line.contains("/v1/messages"))
        .unwrap_or_else(|| panic!("a turn reached the stub: {log:?}"));
    assert!(
        turn.line
            .starts_with("POST /anthropic/v1/messages?api-version=2025-01-01 "),
        "{}",
        turn.line
    );
    assert!(turn.head.contains("x-team: infra"), "{}", turn.head);
    assert!(
        turn.head
            .contains("ocp-apim-subscription-key: subscription-secret"),
        "the host read the variable: {}",
        turn.head
    );
    assert!(
        turn.head.contains("x-api-key: sk-test-key"),
        "{}",
        turn.head
    );
    assert!(
        !turn.head.contains("anthropic-beta"),
        "compat.anthropic-beta = [] sends none: {}",
        turn.head
    );
    assert!(
        !turn.body.contains("cache_control"),
        "compat.cache_control = false sends none: {}",
        turn.body
    );
    assert!(
        turn.body.contains(r#""service_tier":"standard_only""#),
        "{}",
        turn.body
    );

    // The model list carries them too, and lists what the gateway serves.
    let out = orrery(home.path(), work.path(), &["--json", "models"]);
    assert!(said(&out).contains("gateway-model"), "{}", said(&out));
    let log = seen.lock().expect("log").clone();
    let list = log
        .iter()
        .find(|s| s.line.contains("/v1/models"))
        .unwrap_or_else(|| panic!("a list reached the stub: {log:?}"));
    assert!(
        list.line.contains("limit=1000&api-version=2025-01-01"),
        "{}",
        list.line
    );
    assert!(list.head.contains("x-team: infra"), "{}", list.head);
}

/// A variable that is not set fails loudly, naming the key, before any request.
#[test]
fn a_bad_table_fails_naming_the_key_before_any_request() {
    let (addr, seen) = gateway("127.0.0.1");
    let text = config(&format!("http://{addr}/anthropic"))
        .replace("$GATEWAY_TEST_KEY", "$ORRERY_TEST_SURELY_UNSET_VAR");
    let home = home_with(&text);
    let work = workspace();
    let out = orrery(home.path(), work.path(), &["run", "-p", "hi"]);
    assert!(!out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("ORRERY_TEST_SURELY_UNSET_VAR"),
        "{}",
        said(&out)
    );
    assert!(seen.lock().expect("log").is_empty(), "nothing was sent");
}

/// A workspace may not write a literal into a table a secret lives in: it gets
/// committed. A variable's name is fine.
#[test]
fn a_literal_header_in_a_committed_file_is_refused() {
    let (addr, _seen) = gateway("127.0.0.1");
    let home = home_with(&config(&format!("http://{addr}/anthropic")));
    let work = workspace();
    let grant = orrery(
        home.path(),
        work.path(),
        &["trust", "grant", &work.path().display().to_string()],
    );
    assert!(grant.status.success(), "{}", said(&grant));
    std::fs::create_dir_all(work.path().join(".orrery")).expect("a layer");
    std::fs::write(
        work.path().join(".orrery/config.toml"),
        "[providers.work.headers]\n\"X-Key\" = \"committed-secret\"\n",
    )
    .expect("written");
    let out = orrery(home.path(), work.path(), &["run", "-p", "hi"]);
    assert!(!out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("providers.work.headers.X-Key"),
        "{}",
        said(&out)
    );
    assert!(!said(&out).contains("committed-secret"), "{}", said(&out));
}

/// Another host: the key does not go until a person says so, and the run that
/// cannot ask says how. `127.0.0.2` is this machine's stand-in for a gateway:
/// only `127.0.0.1`, `localhost` and `[::1]` count as "here".
#[test]
fn a_key_does_not_reach_another_host_until_it_is_approved() {
    let Ok(probe) = TcpListener::bind(("127.0.0.2", 0)) else {
        eprintln!("skipped: this machine cannot bind 127.0.0.2");
        return;
    };
    drop(probe);
    let (addr, seen) = gateway("127.0.0.2");
    let origin = format!("http://{addr}");
    let home = home_with(&config(&format!("{origin}/anthropic")));
    let work = workspace();

    // Nobody to ask: refused, with the command, and nothing was sent.
    let out = orrery(home.path(), work.path(), &["run", "-p", "hi"]);
    assert!(!out.status.success(), "{}", said(&out));
    let fix = format!("orrery trust endpoint {origin}");
    assert!(said(&out).contains(&fix), "{}", said(&out));
    assert!(seen.lock().expect("log").is_empty(), "the key stayed here");

    // The model list never asks: its row says the same, and it does not hang.
    let out = orrery(home.path(), work.path(), &["--json", "models"]);
    assert!(said(&out).contains(&fix), "{}", said(&out));
    assert!(seen.lock().expect("log").is_empty(), "the key stayed here");

    // The command is the answer a session would have got.
    let url = format!("{origin}/some/path");
    let out = orrery(home.path(), work.path(), &["trust", "endpoint", &url]);
    assert!(out.status.success(), "{}", said(&out));
    let out = orrery(home.path(), work.path(), &["--json", "trust", "list"]);
    let listed: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", said(&out)));
    assert_eq!(
        listed["endpoints"][0]["origin"],
        origin.as_str(),
        "{listed}"
    );
    assert_eq!(listed["endpoints"][0]["allowed"], true, "{listed}");

    let out = orrery(home.path(), work.path(), &["run", "-p", "hi"]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("hello from the gateway"),
        "{}",
        said(&out)
    );
    let log = seen.lock().expect("log").clone();
    assert!(
        log.iter()
            .any(|s| s.head.contains("x-api-key: sk-test-key")),
        "{log:?}"
    );

    // Forgotten: it is refused again.
    let out = orrery(
        home.path(),
        work.path(),
        &["trust", "forget-endpoint", &origin],
    );
    assert!(out.status.success(), "{}", said(&out));
    let before = seen.lock().expect("log").len();
    let out = orrery(home.path(), work.path(), &["run", "-p", "hi"]);
    assert!(!out.status.success(), "{}", said(&out));
    assert_eq!(seen.lock().expect("log").len(), before, "nothing more sent");
}

/// `providers add --base-url`: naming the endpoint on the command line is the
/// answer, so its own check reaches it.
#[test]
fn typing_the_endpoint_into_a_setup_is_the_answer() {
    let Ok(probe) = TcpListener::bind(("127.0.0.2", 0)) else {
        eprintln!("skipped: this machine cannot bind 127.0.0.2");
        return;
    };
    drop(probe);
    let (addr, seen) = gateway("127.0.0.2");
    let origin = format!("http://{addr}");
    let home = home_with("");
    let work = workspace();
    let out = orrery(
        home.path(),
        work.path(),
        &[
            "providers",
            "add",
            "anthropic",
            "--api-key",
            "sk-test-key",
            "--model",
            "gateway-model",
            "--base-url",
            &origin,
        ],
    );
    assert!(out.status.success(), "{}", said(&out));
    let stored = std::fs::read_to_string(home.path().join(".orrery/trust.toml")).expect("stored");
    assert!(stored.contains(&origin), "{stored}");
    let log = seen.lock().expect("log").clone();
    assert!(
        log.iter()
            .any(|s| s.head.contains("x-api-key: sk-test-key")),
        "the check reached it: {log:?}"
    );
}
