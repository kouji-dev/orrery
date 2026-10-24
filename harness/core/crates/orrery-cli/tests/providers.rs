//! `orrery providers` and `/providers`, through the built binary
//! (decision 0003: configuration is the setup).
//!
//! Two routes to one state — the CLI and the session's flow — and the rule
//! they are held to: whatever either writes is a `config.toml` key, so a
//! **fresh process reading only that file** has the same setup, and a table a
//! person wrote by hand works the same way.
//!
//! **Nothing here leaves the machine and no key is real.** The model is the
//! fixture provider, or a shipped provider (`vllm`) pointed at a loopback stub that
//! answers `GET /v1/models` and streams one reply.

mod common;

use std::path::Path;
use std::process::Output;

use common::{args, home_with, orrery_in, workspace};

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Where to work and keep state; no provider flag, so configuration decides.
fn here(dir: &Path) -> Vec<String> {
    vec![
        "--workspace".to_owned(),
        dir.display().to_string(),
        "--state-dir".to_owned(),
        dir.join(".orrery").display().to_string(),
    ]
}

/// The binary with extra environment.
fn orrery_env(home: &Path, argv: &[String], env: &[(&str, &str)]) -> Output {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"));
    command.env("ORRERY_SHIPPED_DIR", common::shipped());
    for var in common::PROVIDER_KEYS {
        command.env_remove(var);
    }
    command
        .args(argv)
        .env("COLUMNS", "100")
        .env("NO_COLOR", "1")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(std::process::Stdio::null());
    for (k, v) in env {
        command.env(k, v);
    }
    command.output().expect("the orrery binary runs")
}

fn config(home: &Path) -> String {
    std::fs::read_to_string(home.join(".orrery/config.toml")).unwrap_or_default()
}

/// **A hand-written table is a setup.** `kind` names the provider, `apiKey`
/// names a variable, and `run -p`, `providers` and `providers status` all
/// read it — with no flow and no flag involved.
#[test]
fn a_hand_written_setup_runs_and_is_reported() {
    let dir = workspace();
    let stream = common::stream("text-turn.jsonl");
    let home = home_with(&format!(
        "[providers]\ndefault = \"recorded\"\n\n\
         [providers.recorded]\nkind = \"fixture\"\npath = '{}'\nmodel = \"replay\"\n\
         apiKey = \"$ORRERY_TEST_RECORDED_KEY\"\n",
        stream.display()
    ));

    // A turn goes to it.
    let run = orrery_in(home.path(), &args(&here(dir.path()), &["run", "-p", "hi"]));
    assert!(run.status.success(), "{}", said(&run));
    assert!(
        said(&run).contains(common::FINAL_TAIL),
        "the turn went to the hand-written setup: {}",
        said(&run)
    );

    // `--provider` names a setup as readily as a provider.
    let flagged = orrery_in(
        home.path(),
        &args(
            &here(dir.path()),
            &["--provider", "recorded:replay", "run", "-p", "hi"],
        ),
    );
    assert!(flagged.status.success(), "{}", said(&flagged));
    assert!(
        said(&flagged).contains(common::FINAL_TAIL),
        "{}",
        said(&flagged)
    );

    // The list names it, its kind and that it is in use.
    let listed = orrery_in(
        home.path(),
        &args(&here(dir.path()), &["providers", "--json"]),
    );
    assert!(listed.status.success(), "{}", said(&listed));
    let rows = common::jsonl(&listed.stdout);
    let row = rows
        .iter()
        .find(|r| r["name"] == "recorded")
        .unwrap_or_else(|| panic!("the setup is listed: {rows:?}"));
    assert_eq!(row["kind"], "fixture", "{row}");
    assert_eq!(row["in_use"], true, "{row}");
    assert_eq!(row["models"], 1, "{row}");

    // Status says where the key comes from, and never what it is.
    let unset = orrery_in(
        home.path(),
        &args(
            &here(dir.path()),
            &["providers", "status", "recorded", "--json"],
        ),
    );
    assert_eq!(
        unset.status.code(),
        Some(5),
        "a key the table names and this shell lacks is missing: {}",
        said(&unset)
    );
    let state = common::jsonl(&unset.stdout);
    assert_eq!(state[0]["kind"], "fixture", "{state:?}");
    assert_eq!(
        state[0]["key"], "$ORRERY_TEST_RECORDED_KEY (not set)",
        "{state:?}"
    );
    let set = orrery_env(
        home.path(),
        &args(
            &here(dir.path()),
            &["providers", "status", "recorded", "--json"],
        ),
        &[("ORRERY_TEST_RECORDED_KEY", "a-made-up-key")],
    );
    let state = common::jsonl(&set.stdout);
    assert_eq!(state[0]["key"], "$ORRERY_TEST_RECORDED_KEY", "{state:?}");
    assert!(
        !String::from_utf8_lossy(&set.stdout).contains("a-made-up-key"),
        "a key is never printed"
    );
}

/// `providers add` writes the keys a person would; `providers remove` takes
/// them out. The file is the whole of the state.
#[test]
fn add_writes_config_keys_and_remove_takes_them_back() {
    let dir = workspace();
    let home = home_with("");
    let add = orrery_in(
        home.path(),
        &args(
            &here(dir.path()),
            &[
                "providers",
                "add",
                "fixture",
                "--name",
                "second",
                "--api-key",
                "$ORRERY_TEST_SECOND_KEY",
                "--model",
                "m-1",
                "--use",
                "--no-verify",
            ],
        ),
    );
    assert!(add.status.success(), "{}", said(&add));
    let saved = config(home.path());
    assert!(saved.contains("[providers.second]"), "{saved}");
    assert!(saved.contains("kind = \"fixture\""), "{saved}");
    assert!(
        saved.contains("apiKey = \"$ORRERY_TEST_SECOND_KEY\""),
        "the variable's name, as typed: {saved}"
    );
    assert!(saved.contains("model = \"m-1\""), "{saved}");
    assert!(saved.contains("default = \"second\""), "{saved}");
    assert!(
        !home.path().join(".orrery/credentials").exists(),
        "a key goes to the configuration, not the credential file"
    );

    // A fresh process reads the same state from the file alone.
    let status = orrery_in(
        home.path(),
        &args(
            &here(dir.path()),
            &["providers", "status", "second", "--json"],
        ),
    );
    let state = common::jsonl(&status.stdout);
    assert_eq!(state[0]["name"], "second", "{state:?}");
    assert_eq!(state[0]["kind"], "fixture", "{state:?}");

    let gone = orrery_in(
        home.path(),
        &args(&here(dir.path()), &["providers", "remove", "second"]),
    );
    assert!(gone.status.success(), "{}", said(&gone));
    let saved = config(home.path());
    assert!(!saved.contains("[providers.second]"), "{saved}");
    assert!(!saved.contains("default = \"second\""), "{saved}");

    let again = orrery_in(
        home.path(),
        &args(&here(dir.path()), &["providers", "remove", "second"]),
    );
    assert_eq!(again.status.code(), Some(2), "{}", said(&again));
}

/// A kind this build lacks is refused, and the refusal lists what it has.
#[test]
fn add_refuses_a_kind_nothing_answers_to() {
    let dir = workspace();
    let home = home_with("");
    let out = orrery_in(
        home.path(),
        &args(
            &here(dir.path()),
            &["providers", "add", "not-a-provider-anywhere"],
        ),
    );
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(
        said(&out).contains("not-a-provider-anywhere"),
        "{}",
        said(&out)
    );
    assert!(config(home.path()).is_empty(), "nothing was written");
}

/// `orrery auth` is gone (decision 0003), with no alias.
#[test]
fn the_auth_verb_is_gone() {
    let dir = workspace();
    let home = home_with("");
    let out = orrery_in(home.path(), &args(&here(dir.path()), &["auth", "status"]));
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(
        said(&out).contains("unrecognized subcommand"),
        "{}",
        said(&out)
    );
}


mod live {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::process::{Command, Stdio};

    const MODELS: &str = r#"{"data":[{"id":"small"},{"id":"big"}]}"#;
    const REPLY: &str = "data: {\"id\":\"c1\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hello from the stub\"},\"finish_reason\":null}]}\n\n\
         data: {\"id\":\"c1\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n";

    /// A loopback OpenAI-compatible server. Returns its base URL.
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

    /// What a pending surface asks, looking inside a titled step.
    struct Asked {
        id: String,
        title: Option<String>,
        kind: String,
        prompt: String,
        fields: Vec<String>,
        choices: Vec<String>,
    }

    fn inner(value: &serde_json::Value) -> Option<&serde_json::Value> {
        match value["t"].as_str()? {
            "question" | "form" => Some(value),
            "stack" => value["children"]
                .as_array()?
                .iter()
                .find_map(|c| inner(&c["kind"])),
            _ => None,
        }
    }

    fn pending(event: &serde_json::Value) -> Option<Asked> {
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
            Some(Asked {
                id,
                title: value["kind"]["title"].as_str().map(str::to_owned),
                kind: asked["t"].as_str()?.to_owned(),
                prompt: asked["prompt"].as_str().unwrap_or_default().to_owned(),
                fields: asked["fields"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|f| f["name"].as_str().map(str::to_owned))
                    .collect(),
                choices: asked["choices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c["value"].as_str().map(str::to_owned))
                    .collect(),
            })
        })
    }

    /// `/providers` → a new OpenAI-compatible endpoint, answered the way a
    /// script answers the json client; then a fresh `run -p` reading only
    /// `config.toml` reaches it.
    #[test]
    fn the_flow_saves_a_setup_a_fresh_process_can_use() {
        let base_url = stub();
        let dir = workspace();
        let home = home_with("");
        let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
            .env("ORRERY_SHIPPED_DIR", common::shipped())
            .args(here(dir.path()))
            .arg("--json")
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("ProgramData", home.path().join("ProgramData"))
            .env("ORRERY_TEST_STUB_KEY", "a-made-up-key")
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
        let mut titles: Vec<String> = Vec::new();
        let mut listed = Vec::new();
        for line in stdout.lines() {
            let Ok(line) = line else { break };
            let event: serde_json::Value = serde_json::from_str(&line).expect("JSONL");
            if let Some(asked) = pending(&event) {
                titles.extend(asked.title.clone());
                let reply = match (asked.kind.as_str(), asked.prompt.as_str()) {
                    ("question", "Providers") => {
                        listed.clone_from(&asked.choices);
                        serde_json::json!({ "choice": "new:openai-compat" })
                    }
                    ("question", p) if p.starts_with("Which") => {
                        serde_json::json!({ "choice": "small" })
                    }
                    ("form", _) if asked.fields == ["name"] => {
                        serde_json::json!({ "name": "local" })
                    }
                    ("form", _) if asked.fields == ["baseUrl"] => {
                        serde_json::json!({ "baseUrl": base_url })
                    }
                    ("form", _) if asked.fields == ["apiKey"] => {
                        serde_json::json!({ "apiKey": "$ORRERY_TEST_STUB_KEY" })
                    }
                    other => panic!("an unexpected question: {other:?} {:?}", asked.fields),
                };
                say(&answer(&asked.id, reply));
            }
            assert_ne!(event["type"], "RUN_ERROR", "{event}");
            if event["type"] == "RUN_FINISHED" {
                break;
            }
        }
        drop(stdin);
        let _ = child.wait();

        assert!(
            listed.iter().any(|c| c == "new:openai-compat"),
            "the list offers the kind: {listed:?}"
        );
        assert!(
            titles
                .iter()
                .all(|t| t.starts_with("Set up ") && t.contains(" · step ")),
            "every step says where it stands: {titles:?}"
        );
        assert!(
            titles.last().is_some_and(|t| {
                let (at, of) = t.rsplit_once(" of ").expect("step N of M");
                at.ends_with(of)
            }),
            "the model is the last step: {titles:?}"
        );

        let saved = config(home.path());
        let name = if saved.contains("[providers.local]") {
            "local"
        } else {
            "openai-compat"
        };
        assert!(saved.contains(&format!("[providers.{name}]")), "{saved}");
        assert!(saved.contains(&base_url), "the endpoint is a key: {saved}");
        assert!(saved.contains(&format!("default = \"{name}\"")), "{saved}");
        assert!(saved.contains("model = \"small\""), "{saved}");
        assert!(
            !saved.contains("a-made-up-key"),
            "a `$VAR` answer is written as the name, never the value: {saved}"
        );
        assert!(
            !dir.path().join(".orrery/config.toml").exists(),
            "the workspace layer is somebody's repository, and is not touched"
        );
        assert!(
            !home.path().join(".orrery/config-writes.json").exists(),
            "a machine that never joined keeps no write journal (decision 0055)"
        );

        // Configuration is the setup: a fresh process, no flags, the file alone.
        let run = orrery_env(
            home.path(),
            &args(&here(dir.path()), &["run", "-p", "hi"]),
            &[("ORRERY_TEST_STUB_KEY", "a-made-up-key")],
        );
        assert!(run.status.success(), "{}", said(&run));
        assert!(said(&run).contains("hello from the stub"), "{}", said(&run));
    }

    /// The CLI mirror: `providers add` checks the endpoint, saves, and the
    /// next process runs on it. An endpoint nobody answers at saves nothing.
    #[test]
    fn add_checks_then_saves_and_the_next_run_uses_it() {
        let base_url = stub();
        let dir = workspace();
        let home = home_with("");

        let refused = orrery_in(
            home.path(),
            &args(
                &here(dir.path()),
                &[
                    "providers",
                    "add",
                    "openai-compat",
                    "--name",
                    "nowhere",
                    "--base-url",
                    "http://127.0.0.1:9/v1",
                    "--model",
                    "m",
                ],
            ),
        );
        assert!(!refused.status.success(), "{}", said(&refused));
        assert!(
            said(&refused).contains("nothing was saved"),
            "{}",
            said(&refused)
        );
        assert!(
            !config(home.path()).contains("nowhere"),
            "{}",
            config(home.path())
        );

        let add = orrery_in(
            home.path(),
            &args(
                &here(dir.path()),
                &[
                    "providers",
                    "add",
                    "openai-compat",
                    "--name",
                    "local",
                    "--base-url",
                    &base_url,
                    "--model",
                    "big",
                    "--use",
                ],
            ),
        );
        assert!(add.status.success(), "{}", said(&add));

        let listed = orrery_in(home.path(), &args(&here(dir.path()), &["providers"]));
        let row = String::from_utf8_lossy(&listed.stdout)
            .lines()
            .find(|l| l.starts_with("local"))
            .map(str::to_owned)
            .unwrap_or_default();
        assert!(
            row.contains("openai-compat") && row.contains("in use"),
            "{row}"
        );

        let run = orrery_in(home.path(), &args(&here(dir.path()), &["run", "-p", "hi"]));
        assert!(run.status.success(), "{}", said(&run));
        assert!(said(&run).contains("hello from the stub"), "{}", said(&run));
    }

    /// A key typed into `providers add` lands in `config.toml`, is reported
    /// by the next process, and `remove` takes it back. No request is made:
    /// `--no-verify`, and the key is made up.
    #[test]
    fn a_gemini_key_lives_in_the_config_and_goes_with_remove() {
        const KEY: &str = "not-a-real-key-orrery-providers";
        let dir = workspace();
        let home = home_with("");

        let before = orrery_in(
            home.path(),
            &args(&here(dir.path()), &["providers", "status", "gemini"]),
        );
        assert_eq!(before.status.code(), Some(5), "{}", said(&before));

        let add = orrery_in(
            home.path(),
            &args(
                &here(dir.path()),
                &[
                    "providers",
                    "add",
                    "gemini",
                    "--api-key",
                    KEY,
                    "--no-verify",
                ],
            ),
        );
        assert!(add.status.success(), "{}", said(&add));
        assert!(config(home.path()).contains(&format!("apiKey = \"{KEY}\"")));
        assert!(!home.path().join(".orrery/credentials").exists());

        let after = orrery_in(
            home.path(),
            &args(
                &here(dir.path()),
                &["providers", "status", "gemini", "--json"],
            ),
        );
        assert_eq!(after.status.code(), Some(0), "{}", said(&after));
        let state = common::jsonl(&after.stdout);
        assert_eq!(state[0]["state"], "ready", "{state:?}");
        assert_eq!(state[0]["key"], "in config.toml", "{state:?}");
        assert!(!said(&after).contains(KEY), "never the key itself");

        let explained = orrery_in(
            home.path(),
            &args(
                &here(dir.path()),
                &["config", "explain", "providers.gemini.apiKey"],
            ),
        );
        assert!(!said(&explained).contains(KEY), "{}", said(&explained));

        let gone = orrery_in(
            home.path(),
            &args(&here(dir.path()), &["providers", "remove", "gemini"]),
        );
        assert!(gone.status.success(), "{}", said(&gone));
        let last = orrery_in(
            home.path(),
            &args(&here(dir.path()), &["providers", "status", "gemini"]),
        );
        assert_eq!(last.status.code(), Some(5), "{}", said(&last));
    }

    /// A variable the provider declares is a key, with nothing written.
    #[test]
    fn the_environment_alone_satisfies_the_gemini_status() {
        let dir = workspace();
        let home = home_with("");
        let argv = args(&here(dir.path()), &["providers", "status", "gemini"]);
        let without = orrery_in(home.path(), &argv);
        assert_eq!(without.status.code(), Some(5), "{}", said(&without));
        let with = orrery_env(
            home.path(),
            &argv,
            &[("GEMINI_API_KEY", "not-a-real-key-from-the-environment")],
        );
        assert_eq!(with.status.code(), Some(0), "{}", said(&with));
        assert!(said(&with).contains("GEMINI_API_KEY"), "{}", said(&with));
        assert!(
            config(home.path()).is_empty(),
            "reading a variable writes nothing"
        );
    }
}
