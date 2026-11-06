//! The route, through a scripted `claude` replaying frames recorded in the spike
//! (`tests/fixtures`). No network and no real program, but the ignored test.
//!
//! One sandbox at a time, by [`ONE`]: the fake's script is this process's
//! environment, and the pool is the process's and holds three.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use futures_util::StreamExt;
use orrery_ext_api::def::{ProviderDef, ProviderSettings};
use orrery_ext_api::{BrokerError, BrokerFacade, BrokerResult, SpawnOutput, SpawnRequest};
use orrery_ext_provider_claude_code::{ClaudeCodeProvider, def};
use orrery_proto::{CallId, ContentBlock, Message, MessageRole, Outcome, ToolDescriptor};
use orrery_provider::{ModelEvent, ModelRequest, Provider, ProviderError, StopReason};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// The fake, beside this test: `cargo test` builds examples.
fn fake() -> PathBuf {
    let exe = std::env::current_exe().expect("this test's path");
    let debug = exe
        .parent()
        .and_then(Path::parent)
        .expect("the profile dir");
    debug
        .join("examples")
        .join(format!("fake_claude{}", std::env::consts::EXE_SUFFIX))
}

/// A broker that really runs what it is asked, like the host's: status, `cd`.
struct Running {
    cwd: PathBuf,
    env: Vec<(String, String)>,
}

#[async_trait]
impl BrokerFacade for Running {
    async fn spawn(&self, req: SpawnRequest) -> BrokerResult<SpawnOutput> {
        let out = tokio::process::Command::new(&req.program)
            .args(&req.args)
            .current_dir(&self.cwd)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .output()
            .await
            .map_err(|e| BrokerError::Io {
                message: e.to_string(),
            })?;
        Ok(SpawnOutput {
            status: out.status.code(),
            stdout: out.stdout,
            stderr: out.stderr,
            truncated: false,
            timed_out: false,
        })
    }
}

/// A broker that refuses everything.
struct Refusing;

#[async_trait]
impl BrokerFacade for Refusing {
    async fn spawn(&self, _: SpawnRequest) -> BrokerResult<SpawnOutput> {
        Err(BrokerError::denied("no `spawn` grant"))
    }
}

/// Held by a sandbox for as long as it lives.
static ONE: Mutex<()> = Mutex::new(());

/// One test's sandbox: a workspace, a log, and the fake's script in this
/// process's environment.
struct Sandbox {
    dir: tempfile::TempDir,
    provider: ClaudeCodeProvider,
    _one: MutexGuard<'static, ()>,
}

fn sandbox(turns: &str, settings: &[(&str, &str)]) -> Sandbox {
    sandbox_with(turns, settings, "in")
}

#[allow(unsafe_code)]
fn set_env(name: &str, value: &str) {
    // SAFETY: only ever under `ONE`, and nothing here reads the environment
    // on another thread but the children it spawns, after this returns.
    unsafe { std::env::set_var(name, value) };
}

fn sandbox_with(turns: &str, settings: &[(&str, &str)], status: &str) -> Sandbox {
    let one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().expect("a sandbox");
    let log = dir.path().join("log.jsonl");
    set_env("FAKE_CLAUDE_TURNS", turns);
    set_env(
        "FAKE_CLAUDE_DIR",
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .display()
            .to_string(),
    );
    set_env("FAKE_CLAUDE_LOG", &log.display().to_string());
    set_env("FAKE_CLAUDE_STATUS", status);
    set_env("ANTHROPIC_API_KEY", "must-not-reach-the-child");
    let mut table = ProviderSettings::new().with("command", fake().display().to_string());
    for (k, v) in settings {
        table = table.with(*k, *v);
    }
    let broker: Arc<dyn BrokerFacade> = Arc::new(Running {
        cwd: dir.path().to_owned(),
        env: Vec::new(),
    });
    let provider = ClaudeCodeProvider::new(&table, Some(broker)).expect("it builds");
    Sandbox {
        dir,
        provider,
        _one: one,
    }
}

impl Sandbox {
    /// This sandbox's request: its own prompt, so a process an earlier test
    /// left parked can never be taken for its next step.
    fn request(&self, messages: Vec<Message>) -> ModelRequest {
        let mut req = ModelRequest::new("sonnet", Arc::from(messages), 1234);
        let prompt = format!("THE-SYSTEM-PROMPT {}", self.dir.path().display());
        req.system = Some(Arc::from(prompt));
        req.tools = tools();
        req
    }

    fn log(&self) -> Vec<Value> {
        std::fs::read_to_string(self.dir.path().join("log.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    fn starts(&self) -> usize {
        self.log()
            .iter()
            .filter(|e| e.get("start").is_some())
            .count()
    }

    fn input(&self) -> Vec<Value> {
        self.log()
            .into_iter()
            .filter_map(|mut e| e.get_mut("stdin").map(Value::take))
            .collect()
    }

    async fn call(&self, req: ModelRequest) -> (Vec<ModelEvent>, Option<ProviderError>) {
        let mut stream = self.provider.stream(req, CancellationToken::new());
        let mut events = Vec::new();
        while let Some(item) = stream.next().await {
            match item {
                Ok(event) => events.push(event),
                Err(e) => return (events, Some(e)),
            }
        }
        (events, None)
    }
}

fn user(text: &str) -> Message {
    Message::text(MessageRole::User, text)
}

fn tools() -> Arc<[ToolDescriptor]> {
    Arc::from(vec![ToolDescriptor {
        name: "echo".to_owned(),
        description: "Echo a value.".to_owned(),
        input_schema: json!({"type":"object","properties":{"value":{"type":"number"}}}),
        atomic: false,
    }])
}

/// A request for a test with no sandbox: no process to be mistaken for.
fn request(messages: Vec<Message>) -> ModelRequest {
    let mut req = ModelRequest::new("sonnet", Arc::from(messages), 1234);
    req.tools = tools();
    req
}

fn text_of(events: &[ModelEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn stop_of(events: &[ModelEvent]) -> Option<StopReason> {
    events.iter().find_map(|e| match e {
        ModelEvent::Done { stop } => Some(*stop),
        _ => None,
    })
}

fn calls_of(events: &[ModelEvent]) -> Vec<(CallId, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::ToolUseStart { call, name } => Some((*call, name.clone())),
            _ => None,
        })
        .collect()
}

/// The assistant message Orrery's loop would keep for this response, and the
/// user message holding each call's result.
fn after_tools(events: &[ModelEvent], results: &[&str]) -> Vec<Message> {
    let mut content = Vec::new();
    let said = text_of(events);
    if !said.is_empty() {
        content.push(ContentBlock::Text { text: said });
    }
    let calls = calls_of(events);
    for (call, name) in &calls {
        content.push(ContentBlock::ToolUse {
            call: *call,
            name: name.clone(),
            input: json!({"value":1}),
        });
    }
    vec![
        Message {
            role: MessageRole::Assistant,
            content,
        },
        Message {
            role: MessageRole::User,
            content: calls
                .iter()
                .zip(results)
                .map(|((call, _), text)| ContentBlock::ToolResult {
                    call: *call,
                    outcome: Outcome::Ok {
                        value: Some(json!(text)),
                        surface: None,
                    },
                })
                .collect(),
        },
    ]
}

#[tokio::test]
async fn a_text_turn_streams_and_ends() {
    let s = sandbox("text", &[]);
    let (events, error) = s.call(s.request(vec![user("go")])).await;
    assert_eq!(error, None);
    assert_eq!(stop_of(&events), Some(StopReason::EndTurn));
    assert!(text_of(&events).contains("hello from mock"), "{events:?}");
    assert!(matches!(events[0], ModelEvent::Started { .. }));
}

#[tokio::test]
async fn the_child_gets_the_flags_the_environment_and_the_workspace() {
    let s = sandbox("text", &[("reasoning", "high")]);
    let _ = s.call(s.request(vec![user("go")])).await;
    let log = s.log();
    let start = log
        .iter()
        .find(|e| e.get("start").is_some())
        .expect("it started");
    let args: Vec<&str> = start["start"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    assert!(args.contains(&"mcp__orrery__echo"), "{args:?}");
    let env = start["env"].to_string();
    assert!(env.contains("CLAUDE_CODE_ENTRYPOINT"), "{env}");
    assert!(env.contains("orrery"), "{env}");
    assert!(
        !env.contains("ANTHROPIC_API_KEY"),
        "the key stayed behind: {env}"
    );
    assert!(!env.contains("ANTHROPIC_BASE_URL"), "no relay: {env}");
    let settings = start["settings"].as_str().unwrap();
    assert!(settings.contains("max_tokens"), "{settings}");
    assert!(settings.contains("high"), "{settings}");
    let cwd = start["cwd"].as_str().unwrap().to_lowercase();
    let home = s
        .dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_lowercase();
    assert!(cwd.contains(&home), "{cwd} is the workspace");
}

#[tokio::test]
async fn a_tool_is_held_then_answered_by_the_next_stream() {
    let s = sandbox("tool,text", &[]);
    let (first, error) = s.call(s.request(vec![user("go")])).await;
    assert_eq!(error, None);
    assert_eq!(stop_of(&first), Some(StopReason::ToolUse));
    let calls = calls_of(&first);
    assert_eq!(calls[0].1, "echo", "the wire's name went back");
    assert!(
        !s.input()
            .iter()
            .any(|f| f["response"]["response"]["mcp_response"]["result"]["content"].is_array()),
        "held until a result exists"
    );

    let mut next = vec![user("go")];
    next.extend(after_tools(&first, &["REAL-RESULT"]));
    let (second, error) = s.call(s.request(next)).await;
    assert_eq!(error, None);
    assert_eq!(stop_of(&second), Some(StopReason::EndTurn));
    assert_eq!(s.starts(), 1, "one process: no replay");
    let input = s
        .input()
        .iter()
        .map(ToString::to_string)
        .collect::<String>();
    assert!(input.contains("REAL-RESULT"), "{input}");
}

#[tokio::test]
async fn two_tools_are_answered_in_order() {
    let s = sandbox("two_tools,text", &[]);
    let (first, error) = s.call(s.request(vec![user("go")])).await;
    assert_eq!(error, None);
    assert_eq!(calls_of(&first).len(), 2);

    let mut next = vec![user("go")];
    next.extend(after_tools(&first, &["RESULT-A", "RESULT-B"]));
    let (second, error) = s.call(s.request(next)).await;
    assert_eq!(error, None);
    assert_eq!(stop_of(&second), Some(StopReason::EndTurn));
    assert_eq!(s.starts(), 1);
    let input = s
        .input()
        .iter()
        .map(ToString::to_string)
        .collect::<String>();
    let (a, b) = (
        input.find("RESULT-A").unwrap(),
        input.find("RESULT-B").unwrap(),
    );
    assert!(a < b, "{input}");
}

#[tokio::test]
async fn a_next_user_message_continues_the_live_process() {
    let s = sandbox("text,text", &[]);
    let (first, _) = s.call(s.request(vec![user("one")])).await;
    let answer = Message::text(MessageRole::Assistant, text_of(&first));
    let (second, error) = s
        .call(s.request(vec![user("one"), answer, user("two")]))
        .await;
    assert_eq!(error, None);
    assert_eq!(stop_of(&second), Some(StopReason::EndTurn));
    assert_eq!(s.starts(), 1);
}

#[tokio::test]
async fn an_edited_history_replays_in_a_fresh_process_without_thinking() {
    let s = sandbox("text,text", &[]);
    let _ = s.call(s.request(vec![user("one")])).await;
    let thought = Message {
        role: MessageRole::Assistant,
        content: vec![
            ContentBlock::Thinking {
                text: "THE-THOUGHT".to_owned(),
            },
            ContentBlock::Text {
                text: "not what it said".to_owned(),
            },
        ],
    };
    let (second, error) = s
        .call(s.request(vec![user("EDITED"), thought, user("two")]))
        .await;
    assert_eq!(error, None);
    assert_eq!(stop_of(&second), Some(StopReason::EndTurn));
    assert_eq!(s.starts(), 2, "a fresh process");
    let input = s.input();
    let replayed = input
        .iter()
        .find(|f| f["shouldQuery"] == false)
        .expect("a replayed frame");
    assert!(replayed.to_string().contains("EDITED"));
    assert!(!input.iter().any(|f| f.to_string().contains("THE-THOUGHT")));
}

#[tokio::test]
async fn a_changed_model_is_a_replay() {
    let s = sandbox("text,text", &[]);
    let (first, _) = s.call(s.request(vec![user("one")])).await;
    let answer = Message::text(MessageRole::Assistant, text_of(&first));
    let mut req = s.request(vec![user("one"), answer, user("two")]);
    req.model = "opus".to_owned();
    let (_, error) = s.call(req).await;
    assert_eq!(error, None);
    assert_eq!(s.starts(), 2);
}

#[tokio::test]
async fn errors_classify_with_no_retry() {
    for (fixture, check) in [
        ("error_429", "rate"),
        ("error_529", "529"),
        ("error_401", "login"),
    ] {
        let s = sandbox(fixture, &[]);
        let (_, error) = s.call(s.request(vec![user("go")])).await;
        let error = error.expect("it failed");
        assert!(error.to_string().contains(check), "{fixture}: {error}");
        assert_eq!(s.starts(), 1, "{fixture}: no retry");
    }
}

#[tokio::test]
async fn overage_fails_the_turn_with_the_fix_unless_allowed() {
    {
        let s = sandbox("overage", &[]);
        let (_, error) = s.call(s.request(vec![user("go")])).await;
        let error = error.expect("the guard stopped it").to_string();
        assert!(error.contains("usage credits"), "{error}");
        assert!(
            error.contains("orrery config set providers.claude-code.allowUsageCredits true"),
            "{error}"
        );
    }

    let s = sandbox("overage", &[("allow_usage_credits", "true")]);
    let (events, error) = s.call(s.request(vec![user("go")])).await;
    assert_eq!(error, None);
    assert_eq!(stop_of(&events), Some(StopReason::EndTurn));
}

#[tokio::test]
async fn overage_on_a_held_tool_stops_before_answering() {
    let s = sandbox("overage_tool,text", &[]);
    let (first, _) = s.call(s.request(vec![user("go")])).await;
    assert_eq!(stop_of(&first), Some(StopReason::ToolUse));
    // The signal follows `message_stop`.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let mut next = vec![user("go")];
    next.extend(after_tools(&first, &["MUST-NOT-ARRIVE"]));
    let (_, error) = s.call(s.request(next)).await;
    assert!(
        error
            .expect("the guard")
            .to_string()
            .contains("usage credits")
    );
    assert!(
        !s.input()
            .iter()
            .any(|f| f.to_string().contains("MUST-NOT-ARRIVE")),
        "no further model call"
    );
}

#[tokio::test]
async fn a_frame_it_has_no_use_for_is_ignored() {
    let s = sandbox("unknown_frame", &[]);
    let (events, error) = s.call(s.request(vec![user("go")])).await;
    assert_eq!(error, None);
    assert_eq!(stop_of(&events), Some(StopReason::EndTurn));
}

#[tokio::test]
async fn what_it_cannot_read_fails_naming_the_version() {
    for (fixture, says) in [("unknown_event", "brand_new"), ("garbage", "not JSON")] {
        let s = sandbox(fixture, &[]);
        let (_, error) = s.call(s.request(vec![user("go")])).await;
        let error = error.expect("it failed").to_string();
        assert!(error.contains("2.1.318"), "{fixture}: {error}");
        assert!(error.contains(says), "{fixture}: {error}");
    }
}

/// The key this shell may hold reads as logged in only where the live process
/// would not have it: the status runs on the live process's environment.
#[tokio::test]
async fn a_key_in_the_host_environment_is_not_a_login() {
    let s = sandbox_with("text", &[], "key-only");
    assert_eq!(
        std::env::var("ANTHROPIC_API_KEY").as_deref(),
        Ok("must-not-reach-the-child")
    );
    let e = s.provider.models().await.unwrap_err();
    assert_eq!(
        e,
        ProviderError::Auth("not logged in · run claude auth login".to_owned())
    );
}

#[test]
fn the_login_is_declared_as_a_command() {
    assert_eq!(def().login_command.as_deref(), Some("claude auth login"));
    assert!(
        def()
            .login_warning
            .as_deref()
            .is_some_and(|w| w.contains("Anthropic"))
    );
}

#[tokio::test]
async fn cancel_ends_the_process() {
    let s = sandbox("hang", &[]);
    let cancel = CancellationToken::new();
    let mut stream = s
        .provider
        .stream(s.request(vec![user("go")]), cancel.clone());
    let first = stream.next().await.expect("it began");
    assert!(matches!(first, Ok(ModelEvent::Started { .. })), "{first:?}");
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    cancel.cancel();
    drop(stream);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let ticks = s.log().len();
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert_eq!(s.log().len(), ticks, "the process stopped ticking");
}

#[tokio::test]
async fn logged_out_says_the_command_and_starts_nothing() {
    let s = sandbox_with("text", &[], "out");
    let (_, error) = s.call(s.request(vec![user("go")])).await;
    let error = error.expect("refused").to_string();
    assert!(error.contains("claude auth login"), "{error}");
    assert_eq!(s.starts(), 0);
}

#[tokio::test]
async fn missing_says_how_to_install() {
    let table = ProviderSettings::new().with("command", "/no/such/claude");
    let broker: Arc<dyn BrokerFacade> = Arc::new(Refusing);
    let provider = ClaudeCodeProvider::new(&table, Some(broker)).unwrap();
    let error = provider.models().await.unwrap_err().to_string();
    assert!(error.contains("Claude Code not found"), "{error}");
    let mut stream = provider.stream(request(vec![user("go")]), CancellationToken::new());
    let error = stream.next().await.unwrap().unwrap_err().to_string();
    assert!(error.contains("code.claude.com"), "{error}");
}

#[tokio::test]
async fn a_denied_grant_stops_the_route() {
    let table = ProviderSettings::new().with("command", fake().display().to_string());
    let broker: Arc<dyn BrokerFacade> = Arc::new(Refusing);
    let provider = ClaudeCodeProvider::new(&table, Some(broker)).unwrap();
    let mut stream = provider.stream(request(vec![user("go")]), CancellationToken::new());
    let error = stream.next().await.unwrap().unwrap_err().to_string();
    assert!(error.contains("may not start"), "{error}");
    assert!(error.contains("permissions"), "{error}");
}

#[tokio::test]
async fn models_come_from_initialize_with_no_model_call() {
    let s = sandbox("text", &[]);
    let models = s.provider.models().await.unwrap().unwrap();
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        ids,
        ["sonnet", "opus", "haiku"],
        "aliases, `default` left out"
    );
    assert_eq!(models[0].label.as_deref(), Some("Sonnet"));
    assert!(
        !s.log()
            .iter()
            .any(|e| e.to_string().contains("message_start"))
    );
}

#[tokio::test]
async fn logged_out_models_are_the_groups_own_line() {
    let s = sandbox_with("text", &[], "out");
    let e = s.provider.models().await.unwrap_err();
    assert_eq!(
        e,
        ProviderError::Auth("not logged in · run claude auth login".to_owned())
    );
}

#[test]
fn the_definition_asks_for_no_key_and_is_not_a_login() {
    let d: ProviderDef = def();
    assert!(d.auth.is_none(), "the host would offer its key form");
    assert!(d.oauth.is_none());
    assert!(d.settings.iter().any(|s| s.key == "command"));
    assert!(d.settings.iter().any(|s| s.key == "allowUsageCredits"));
    assert_eq!(d.windows.window("sonnet"), Some(200_000));
}

#[test]
fn the_manifest_declares_spawn_and_nothing_else_it_could_hold() {
    let toml = orrery_ext_provider_claude_code::MANIFEST;
    assert!(toml.contains("spawn = [\"claude\"]"));
    assert!(
        !toml.lines().any(|l| l.starts_with("creds")),
        "no credential"
    );
    assert!(
        !toml.lines().any(|l| l.starts_with("net")),
        "no network of its own"
    );
    assert!(
        !toml.contains("hidden = true"),
        "on the list, so /extensions can install it (decision 0121)"
    );
}

/// The real `claude`, against a local mock, on a dummy key. Point
/// `ORRERY_TEST_CLAUDE` at the program. Env from nothing, proxies dead: nothing
/// leaves this machine, and the shell's key never reaches it.
#[tokio::test]
#[ignore = "runs the real claude against a local mock; needs ORRERY_TEST_CLAUDE"]
#[allow(clippy::await_holding_lock)] // one thread: nothing else can want it meanwhile
async fn the_real_program_against_a_mock() {
    let program = std::env::var("ORRERY_TEST_CLAUDE").expect("ORRERY_TEST_CLAUDE");
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let home = tempfile::tempdir().unwrap();
    let mock = mock_server();
    set_env("FAKE_CLAUDE_REAL", &program);
    set_env("FAKE_CLAUDE_MOCK", &mock);
    set_env("FAKE_CLAUDE_HOME", &home.path().display().to_string());
    let table = ProviderSettings::new().with("command", fake().display().to_string());
    let broker: Arc<dyn BrokerFacade> = Arc::new(Running {
        cwd: home.path().to_owned(),
        env: Vec::new(),
    });
    let provider = ClaudeCodeProvider::new(&table, Some(broker)).unwrap();
    let mut stream = provider.stream(request(vec![user("go")]), CancellationToken::new());
    let mut said = String::new();
    while let Some(item) = stream.next().await {
        if let ModelEvent::TextDelta { text } = item.expect("no failure") {
            said.push_str(&text);
        }
    }
    assert!(said.contains("hello from mock"), "{said}");
}

/// A Messages API of one answer, on loopback.
fn mock_server() -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        const SSE: &str = concat!(
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_mock\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"mock\",\"content\":[],\"stop_reason\":null,\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n",
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"hello from mock\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
            "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":1}}\n\n",
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
        );
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buffer = vec![0u8; 256 * 1024];
            let _ = stream.read(&mut buffer);
            let head = String::from_utf8_lossy(&buffer);
            let reply = if head.starts_with("POST /v1/messages") {
                format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{SSE}",
                    SSE.len()
                )
            } else {
                "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                    .to_owned()
            };
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    url
}
