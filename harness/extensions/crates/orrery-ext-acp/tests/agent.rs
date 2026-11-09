//! An ACP agent as a provider, against the scripted fixture agent
//! (`examples/fixture_agent.rs`): no model, no network.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use orrery_ext_acp::{AgentProvider, AgentSpec};
use orrery_ext_api::{
    BrokerError, BrokerFacade, BrokerResult, CheckAction, CheckVerdict, ReadChunk, ReadRequest,
    SpawnOutput, SpawnRequest, WriteRequest,
};
use orrery_proto::{Message, MessageRole};
use orrery_provider::{ModelEvent, ModelRequest, Provider, ProviderError, StopReason};
use tokio_util::sync::CancellationToken;

/// The fixture agent, beside this test: `cargo test` builds examples.
fn fixture() -> PathBuf {
    let exe = std::env::current_exe().expect("this test's path");
    exe.parent()
        .and_then(Path::parent)
        .expect("the profile dir")
        .join("examples")
        .join(format!("fixture_agent{}", std::env::consts::EXE_SUFFIX))
}

fn spec(id: &str, env: &[(&str, &str)]) -> Arc<AgentSpec> {
    Arc::new(AgentSpec {
        id: id.to_owned(),
        title: "Fixture agent".to_owned(),
        command: fixture().display().to_string(),
        args: Vec::new(),
        env: env
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    })
}

/// A broker over a folder: `cd` names it, files are read and written in it,
/// and `refuse` denies every file request.
struct Folder {
    dir: PathBuf,
    refuse: bool,
}

#[async_trait]
impl BrokerFacade for Folder {
    /// The rules this broker stands for: `cargo …` is allowed, `rm …` is
    /// refused, anything else is asked.
    async fn check(&self, action: CheckAction) -> BrokerResult<CheckVerdict> {
        Ok(match action {
            CheckAction::Spawn(line) if line.starts_with("cargo") => CheckVerdict::Allow,
            CheckAction::Spawn(line) if line.starts_with("rm") => CheckVerdict::Deny {
                reason: "a rule refuses rm".to_owned(),
            },
            _ => CheckVerdict::Ask,
        })
    }

    async fn spawn(&self, _: SpawnRequest) -> BrokerResult<SpawnOutput> {
        Ok(SpawnOutput {
            status: Some(0),
            stdout: self.dir.display().to_string().into_bytes(),
            stderr: Vec::new(),
            truncated: false,
            timed_out: false,
        })
    }

    async fn read(&self, req: ReadRequest) -> BrokerResult<ReadChunk> {
        if self.refuse {
            return Err(BrokerError::denied("no `read` grant"));
        }
        let bytes = std::fs::read(&req.path).map_err(|e| BrokerError::Io {
            message: e.to_string(),
        })?;
        Ok(ReadChunk {
            bytes,
            eof: true,
            total: None,
        })
    }

    async fn write(&self, req: WriteRequest) -> BrokerResult<()> {
        if self.refuse {
            return Err(BrokerError::denied("no `write` grant"));
        }
        std::fs::write(&req.path, &req.contents).map_err(|e| BrokerError::Io {
            message: e.to_string(),
        })
    }
}

fn provider(id: &str, env: &[(&str, &str)], dir: &Path, refuse: bool) -> AgentProvider {
    AgentProvider::new(
        spec(id, env),
        Some(Arc::new(Folder {
            dir: dir.to_path_buf(),
            refuse,
        })),
    )
}

fn request(said: &[(MessageRole, &str)]) -> ModelRequest {
    let messages: Vec<Message> = said.iter().map(|(r, t)| Message::text(*r, *t)).collect();
    ModelRequest::new("default", messages.into(), 1024)
}

async fn events(p: &AgentProvider, req: ModelRequest) -> Vec<Result<ModelEvent, ProviderError>> {
    tokio::time::timeout(
        Duration::from_secs(60),
        p.stream(req, CancellationToken::new()).collect::<Vec<_>>(),
    )
    .await
    .expect("the turn ends")
}

fn text(events: &[Result<ModelEvent, ProviderError>]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            Ok(ModelEvent::TextDelta { text }) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_streams_the_answer_and_its_own_steps_then_keeps_the_process() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-turn", &[], dir.path(), false);
    let first = events(&p, request(&[(MessageRole::User, "use a tool")])).await;
    assert!(
        text(&first).contains("fixture agent heard: use a tool (prompt 1)"),
        "{first:?}"
    );
    assert!(
        first
            .iter()
            .any(|e| matches!(e, Ok(ModelEvent::ThinkingDelta { .. })))
    );
    let rows: Vec<&str> = first
        .iter()
        .filter_map(|e| match e {
            Ok(ModelEvent::AgentCall { title, .. }) => Some(title.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(rows, ["Read README.md", "Edit notes.md"]);
    let done: Vec<&str> = first
        .iter()
        .filter_map(|e| match e {
            Ok(ModelEvent::AgentCallDone {
                ok: true, output, ..
            }) => Some(output.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(done, ["# Fixture", "edited notes.md"]);
    assert!(matches!(
        first.last(),
        Some(Ok(ModelEvent::Done {
            stop: StopReason::EndTurn
        }))
    ));

    // The next turn carries the whole thread; only the new input is sent, to
    // the same process: it counts its second prompt.
    let second = events(
        &p,
        request(&[
            (MessageRole::User, "use a tool"),
            (MessageRole::Assistant, &text(&first)),
            (MessageRole::User, "and again"),
        ]),
    )
    .await;
    assert!(
        text(&second).contains("heard: and again (prompt 2)"),
        "{second:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_process_is_told_the_conversation_so_far() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-fresh", &[], dir.path(), false);
    let said = events(
        &p,
        request(&[
            (MessageRole::User, "earlier"),
            (MessageRole::Assistant, "an answer from before"),
            (MessageRole::User, "now"),
        ]),
    )
    .await;
    assert!(text(&said).contains("heard: now (prompt 1)"), "{said:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn esc_sends_session_cancel_and_the_process_stays() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-cancel", &[], dir.path(), false);
    let cancel = CancellationToken::new();
    let mut stream = p.stream(request(&[(MessageRole::User, "go slow")]), cancel.clone());
    // The answer starts, then Esc.
    loop {
        match tokio::time::timeout(Duration::from_secs(60), stream.next()).await {
            Ok(Some(Ok(ModelEvent::TextDelta { .. }))) => break,
            Ok(Some(_)) => {}
            other => panic!("no answer before Esc: {other:?}"),
        }
    }
    cancel.cancel();
    drop(stream);
    // The kernel keeps what was said; the next turn reaches the same process.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let next = events(
        &p,
        request(&[
            (MessageRole::User, "go slow"),
            (MessageRole::Assistant, "fixture agent heard"),
            (MessageRole::User, "after"),
        ]),
    )
    .await;
    assert!(text(&next).contains("heard: after (prompt 2)"), "{next:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_it_needs_says_how() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-auth", &[("FIXTURE_AGENT_AUTH", "1")], dir.path(), false);
    let said = events(&p, request(&[(MessageRole::User, "hi")])).await;
    match said.last() {
        Some(Err(ProviderError::Auth(why))) => {
            assert!(why.contains("sign in") && why.contains("--login"), "{why}");
        }
        other => panic!("not a sign-in error: {other:?}"),
    }
}

/// An agent that fails a prompt may already have acted on it: the turn is not
/// tried again, since each try would act again and be charged again.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_prompt_is_not_retried() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-fail", &[], dir.path(), false);
    let said = events(&p, request(&[(MessageRole::User, "fail")])).await;
    assert!(text(&said).contains("heard: fail"), "{said:?}");
    match said.last() {
        Some(Err(e)) => assert!(!e.is_retryable(), "{e:?}"),
        other => panic!("not a failure: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_program_names_the_fix() {
    let p = AgentProvider::new(
        Arc::new(AgentSpec {
            id: "fx-missing".into(),
            title: "Missing".into(),
            command: "no-such-acp-agent-anywhere".into(),
            args: Vec::new(),
            env: Default::default(),
        }),
        None,
    );
    let said = events(&p, request(&[(MessageRole::User, "hi")])).await;
    match said.last() {
        Some(Err(ProviderError::Auth(why))) => {
            assert!(why.contains("orrery install acp:fx-missing"), "{why}");
        }
        other => panic!("not the fix: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn file_requests_go_through_the_broker() {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::write(
        dir.path().join("README.md"),
        "hello from the folder\nsecond",
    )
    .expect("a file");
    let p = provider("fx-files", &[], dir.path(), false);
    let said = events(
        &p,
        request(&[(MessageRole::User, "read README.md then write out.txt")]),
    )
    .await;
    let said = text(&said);
    assert!(
        said.contains("first line: hello from the folder."),
        "{said}"
    );
    assert!(said.contains("wrote it."), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out.txt")).expect("written"),
        "written by the fixture agent\n"
    );

    // A broker that refuses: the agent is told, and nothing is written.
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-files-refused", &[], dir.path(), true);
    let said = text(&events(&p, request(&[(MessageRole::User, "write out.txt")])).await);
    assert!(said.contains("could not write."), "{said}");
    assert!(!dir.path().join("out.txt").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn its_commands_run_through_the_broker() {
    // `terminal/create` is a brokered spawn: this broker answers every spawn
    // with its folder, so that is what the agent hears back.
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-terminal", &[], dir.path(), false);
    let said = text(&events(&p, request(&[(MessageRole::User, "run cargo --version")])).await);
    let shown = dir.path().display().to_string();
    assert!(said.contains(&format!("exit 0: {shown}.")), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rules_answer_its_permission_requests_first() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-rules", &[], dir.path(), false);
    let said = text(
        &events(
            &p,
            request(&[(MessageRole::User, "ask permission cargo test")]),
        )
        .await,
    );
    assert!(
        said.contains("permission: yes."),
        "an allow rule allows it once: {said}"
    );
    let p = provider("fx-rules-deny", &[], dir.path(), false);
    let said = text(
        &events(
            &p,
            request(&[(MessageRole::User, "ask permission rm -rf target")]),
        )
        .await,
    );
    assert!(
        said.contains("permission: no."),
        "a deny rule refuses it once: {said}"
    );
    // A command the rules leave to the person: nobody is here to answer.
    let p = provider("fx-rules-ask", &[], dir.path(), false);
    let said = text(&events(&p, request(&[(MessageRole::User, "ask permission make")])).await);
    assert!(said.contains("permission: cancelled."), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_nobody_to_ask_a_permission_request_is_cancelled() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-permission", &[], dir.path(), false);
    let said = text(&events(&p, request(&[(MessageRole::User, "ask permission")])).await);
    assert!(said.contains("permission: cancelled."), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reported_cost_is_spend() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-cost", &[], dir.path(), false);
    let said = events(&p, request(&[(MessageRole::User, "cost")])).await;
    assert!(
        said.iter().any(
            |e| matches!(e, Ok(ModelEvent::Usage { usage }) if usage.micro_usd == Some(10_000))
        ),
        "{said:?}"
    );
}

fn with_model(model: &str, said: &[(MessageRole, &str)]) -> ModelRequest {
    let mut req = request(said);
    req.model = model.to_owned();
    req
}

#[tokio::test(flavor = "multi_thread")]
async fn the_model_picker_lists_the_agents_models() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-models", &[], dir.path(), false);
    let listed = tokio::time::timeout(Duration::from_secs(60), p.models())
        .await
        .expect("it answers")
        .expect("a list")
        .expect("some models");
    let ids: Vec<&str> = listed.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["default", "fixture-small", "fixture-large"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_picked_in_orrery_is_the_agents_model() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-pick", &[], dir.path(), false);
    let first = events(
        &p,
        with_model("fixture-large", &[(MessageRole::User, "hi")]),
    )
    .await;
    assert!(text(&first).contains("[model fixture-large]"), "{first:?}");
    // Switched back on the same process for the next turn.
    let next = events(
        &p,
        with_model(
            "fixture-small",
            &[
                (MessageRole::User, "hi"),
                (MessageRole::Assistant, &text(&first)),
                (MessageRole::User, "again"),
            ],
        ),
    )
    .await;
    assert!(
        text(&next).contains("(prompt 2) [model fixture-small]"),
        "{next:?}"
    );

    let unknown = events(&p, with_model("gpt-9", &[(MessageRole::User, "hi")])).await;
    match unknown.last() {
        Some(Err(ProviderError::BadRequest(why))) => {
            assert!(
                why.contains("no model `gpt-9`") && why.contains("fixture-large"),
                "{why}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn its_commands_reach_orrery_and_run_as_typed() {
    let dir = tempfile::tempdir().expect("a folder");
    let p = provider("fx-commands", &[], dir.path(), false);
    let first = events(&p, request(&[(MessageRole::User, "hi")])).await;
    let offered: Vec<String> = first
        .iter()
        .filter_map(|e| match e {
            Ok(ModelEvent::AgentCommands { commands }) => {
                Some(commands.iter().map(|c| c.name.clone()).collect::<Vec<_>>())
            }
            _ => None,
        })
        .flatten()
        .collect();
    assert!(offered.contains(&"review".to_owned()), "{first:?}");
    let ran = events(
        &p,
        request(&[
            (MessageRole::User, "hi"),
            (MessageRole::Assistant, &text(&first)),
            (MessageRole::User, "/review the diff"),
        ]),
    )
    .await;
    assert!(text(&ran).contains("review ran on the diff"), "{ran:?}");
}
