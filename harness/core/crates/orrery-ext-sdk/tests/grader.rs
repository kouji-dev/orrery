//! Graders served from a process (plan 39 P8): the host's `RpcGrader` grades
//! over an in-memory pipe, and the guest's grader reads the case's transcript
//! (`session/read`) and asks the judge (`judge/complete`), both answered by
//! the host's `BrokerBridge` from the host's own store and provider.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use futures_util::StreamExt as _;
use orrery_ext_api::def::{GraderCtx, GraderDef};
use orrery_ext_api::testing::MockBroker;
use orrery_ext_api::wire;
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_grader::{CaseRef, EvalOutcome, GradeError, GradeInput, Grader, Score};
use orrery_host_rpc::{BrokerBridge, Gradings, grader_defs};
use orrery_jsonrpc::{Framing, Peer};
use orrery_proto::{
    BranchId, ContentBlock, ExtId, Message, MessageRole, Outcome, Seq, SessionId, SessionRef,
    TokenBudget, TurnId, Usage,
};
use orrery_provider::{
    AuthCtx, AuthMethod, AuthState, Capabilities, HeuristicCounter, ModelEvent, ModelRequest,
    Provider, ProviderAuth, ProviderError, TokenCounter,
};
use orrery_session::{
    BranchLease, BranchOutcome, CharsOverFour, CompactResult, Materialised, NewTurn, SessionError,
    SessionHandle, SessionStore, SessionSummary, StoredEvent, TurnRow,
};
use serde_json::Value;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "judging"
version = "0.1.0"

[provides]
graders = ["reads-and-judges", "stalls"]
"#;

/// Says so when dropped: the guest's grading stopped.
struct Stopped(Arc<Notify>);

impl Drop for Stopped {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

/// Reads the transcript, asks the judge about it, and passes on its word.
/// With `stall`, it waits on the judge holding a [`Stopped`].
struct ReadsAndJudges {
    ctx: GraderCtx,
    stall: Option<Arc<Notify>>,
}

#[async_trait]
impl Grader for ReadsAndJudges {
    fn id(&self) -> &str {
        if self.stall.is_some() {
            "stalls"
        } else {
            "reads-and-judges"
        }
    }

    async fn grade(&self, input: GradeInput) -> Result<Score, GradeError> {
        let _stopped = self.stall.clone().map(Stopped);
        let failed = |detail: String| GradeError::Failed {
            grader: self.id().to_owned(),
            detail,
        };
        let store = self.ctx.store().ok_or_else(|| failed("no store".into()))?;
        let view = store
            .materialise(
                input.transcript.branch,
                TokenBudget {
                    max: 1000,
                    reserve: 0,
                },
                &CharsOverFour,
            )
            .await
            .map_err(|e| failed(e.to_string()))?;
        let (judge, model) = self.ctx.judge().ok_or_else(|| failed("no judge".into()))?;
        let prompt = format!("{} messages", view.messages.len());
        let request = ModelRequest::new(
            model,
            Arc::from(vec![Message::text(MessageRole::User, prompt)]),
            64,
        );
        let mut stream = judge.stream(request, CancellationToken::new());
        let (mut text, mut cost) = (String::new(), Usage::default());
        while let Some(event) = stream.next().await {
            match event.map_err(|e| failed(e.to_string()))? {
                ModelEvent::TextDelta { text: chunk } => text.push_str(&chunk),
                ModelEvent::Usage { usage } => cost += usage,
                _ => {}
            }
        }
        Ok(Score::new(
            if text == "pass" {
                EvalOutcome::Pass
            } else {
                EvalOutcome::Fail
            },
            text,
        )
        .with_judge_cost(cost))
    }
}

struct Judging {
    stopped: Arc<Notify>,
}

#[async_trait]
impl NativeExtension for Judging {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn graders(&self) -> Vec<GraderDef> {
        let stopped = self.stopped.clone();
        vec![
            GraderDef::new(
                "reads-and-judges",
                "reads, then asks",
                Arc::new(|ctx: &GraderCtx| {
                    Some(Arc::new(ReadsAndJudges {
                        ctx: ctx.clone(),
                        stall: None,
                    }) as Arc<dyn Grader>)
                }),
            ),
            GraderDef::new(
                "stalls",
                "waits on the judge",
                Arc::new(move |ctx: &GraderCtx| {
                    Some(Arc::new(ReadsAndJudges {
                        ctx: ctx.clone(),
                        stall: Some(stopped.clone()),
                    }) as Arc<dyn Grader>)
                }),
            ),
        ]
    }

    async fn call(&self, tool: &str, _: Value, _: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: ExtId::new("judging").unwrap(),
            tool: tool.to_owned(),
        })
    }
}

/// The host's store, faked: two messages on one branch, and it only reads.
struct Transcripts {
    branch: BranchId,
}

#[async_trait]
impl SessionStore for Transcripts {
    async fn create(&self, _: &str, _: &str) -> Result<SessionId, SessionError> {
        unreachable!("a grader only reads")
    }
    async fn open(&self, _: SessionId) -> Result<SessionHandle, SessionError> {
        unreachable!("a grader only reads")
    }
    async fn list_sessions(&self) -> Result<Vec<SessionSummary>, SessionError> {
        unreachable!("a grader only reads")
    }
    async fn delete(&self, _: SessionId) -> Result<(), SessionError> {
        unreachable!("a grader only reads")
    }
    async fn lease(&self, _: BranchId) -> Result<BranchLease, SessionError> {
        unreachable!("a grader only reads")
    }
    async fn append(&self, _: &BranchLease, _: NewTurn) -> Result<TurnId, SessionError> {
        unreachable!("a grader only reads")
    }
    async fn branch(&self, _: TurnId, _: &str) -> Result<BranchId, SessionError> {
        unreachable!("a grader only reads")
    }
    async fn close_branch(&self, _: BranchLease, _: BranchOutcome) -> Result<(), SessionError> {
        unreachable!("a grader only reads")
    }
    async fn materialise(
        &self,
        branch: BranchId,
        _: TokenBudget,
        _: &dyn orrery_session::TokenCounter,
    ) -> Result<Materialised, SessionError> {
        assert_eq!(branch, self.branch);
        Ok(Materialised {
            messages: vec![
                Message::text(MessageRole::User, "fix it"),
                Message::text(MessageRole::Assistant, "fixed"),
            ],
            tokens_estimated: 4,
            elided: Vec::new(),
            watermark: None,
        })
    }
    async fn compact(
        &self,
        _: &BranchLease,
        _: Seq,
        _: NewTurn,
    ) -> Result<CompactResult, SessionError> {
        unreachable!("a grader only reads")
    }
    async fn turns(&self, _: BranchId) -> Result<Vec<TurnRow>, SessionError> {
        unreachable!("a grader only reads")
    }
    async fn events_since(
        &self,
        _: SessionId,
        _: Option<Seq>,
    ) -> Result<Vec<StoredEvent>, SessionError> {
        unreachable!("a grader only reads")
    }
}

/// The host's judge, faked: records what it was asked, answers `pass`; with
/// `hang`, says it started and waits for its cancel, then says it stopped.
#[derive(Default)]
struct Judge {
    asked: Mutex<Vec<(String, String)>>,
    hang: bool,
    started: Arc<Notify>,
    stopped: Arc<Notify>,
}

impl Provider for Judge {
    fn id(&self) -> &str {
        "fake-judge"
    }

    fn capabilities(&self) -> &Capabilities {
        const CAPS: Capabilities = Capabilities {
            tools: false,
            images: false,
            cache: false,
            max_context: 8192,
            max_output: 64,
        };
        &CAPS
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let prompt = req
            .messages
            .iter()
            .flat_map(|m| &m.content)
            .filter_map(|b| match b {
                ContentBlock::Text { text } => Some(text.clone()),
                _ => None,
            })
            .collect::<String>();
        self.asked.lock().unwrap().push((req.model, prompt));
        if self.hang {
            let (started, stopped) = (self.started.clone(), self.stopped.clone());
            return futures_util::stream::once(async move {
                started.notify_one();
                cancel.cancelled().await;
                stopped.notify_one();
                Err(ProviderError::Connection("cancelled".into()))
            })
            .boxed();
        }
        futures_util::stream::iter(vec![
            Ok(ModelEvent::TextDelta {
                text: "pass".into(),
            }),
            Ok(ModelEvent::Usage {
                usage: Usage {
                    input_tokens: 7,
                    ..Usage::default()
                },
            }),
        ])
        .boxed()
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        Arc::new(HeuristicCounter::default())
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        Arc::new(NoAuth)
    }
}

struct NoAuth;

#[async_trait]
impl ProviderAuth for NoAuth {
    fn methods(&self) -> &[AuthMethod] {
        &[]
    }
    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }
    async fn login(&self, _: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }
    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }
    async fn logout(&self) -> Result<(), ProviderError> {
        Ok(())
    }
}

/// The guest's graders as the host builds them, over `store` and `judge`,
/// with the guest serving them on the other end of a pipe.
async fn start(guest: Judging, store: Arc<Transcripts>, judge: Arc<Judge>) -> Vec<Arc<dyn Grader>> {
    let gradings = Gradings::new();
    let broker = Arc::new(MockBroker::new(Vec::new()));
    let bridge = BrokerBridge::new(ExtId::new("judging").unwrap(), broker.clone())
        .with_gradings(gradings.clone());
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    let host = Peer::spawn(ar, aw, Framing::ContentLength, Arc::new(bridge));
    tokio::spawn(orrery_ext_sdk::serve_on(Arc::new(guest), br, bw, None));

    let loaded = host
        .call(
            wire::LOAD,
            serde_json::json!({ "config": {} }),
            &CancellationToken::new(),
        )
        .await
        .expect("it loads");
    let loaded: wire::LoadReply = serde_json::from_value(loaded).unwrap();
    let ids: Vec<_> = loaded.graders.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(
        ids,
        ["reads-and-judges", "stalls"],
        "ext/load lists the graders"
    );

    let ctx = GraderCtx::new(broker)
        .with_store(Some(store as Arc<dyn SessionStore>))
        .with_judge(Some((judge as Arc<dyn Provider>, "judge-model".to_owned())));
    grader_defs(Arc::new(host), gradings, &loaded.graders)
        .iter()
        .map(|def| (def.build)(&ctx).expect("a process grader always builds"))
        .collect()
}

fn case(branch: BranchId) -> GradeInput {
    let transcript = SessionRef {
        session: SessionId::new(),
        branch,
        turn: None,
    };
    GradeInput::new("/work", transcript, CaseRef::new("suite", "case-1"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grader_reads_the_transcript_and_asks_the_hosts_judge() {
    let branch = BranchId::new();
    let judge = Arc::new(Judge::default());
    let graders = start(
        Judging {
            stopped: Arc::default(),
        },
        Arc::new(Transcripts { branch }),
        judge.clone(),
    )
    .await;

    let score = tokio::time::timeout(Duration::from_secs(5), graders[0].grade(case(branch)))
        .await
        .expect("it ends")
        .expect("it grades");

    assert_eq!(score.outcome, EvalOutcome::Pass);
    assert_eq!(
        score.judge_cost.map(|u| u.input_tokens),
        Some(7),
        "the judge's usage came back"
    );
    assert_eq!(
        *judge.asked.lock().unwrap(),
        vec![("judge-model".to_owned(), "2 messages".to_owned())],
        "the host's store fed the grader, and the host's judge ran on the host's model"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_a_grade_cancels_it_in_the_guest_and_on_the_host() {
    let branch = BranchId::new();
    let judge = Arc::new(Judge {
        hang: true,
        ..Judge::default()
    });
    let guest_stopped = Arc::new(Notify::new());
    let graders = start(
        Judging {
            stopped: guest_stopped.clone(),
        },
        Arc::new(Transcripts { branch }),
        judge.clone(),
    )
    .await;

    let grading = tokio::spawn({
        let grader = graders[1].clone();
        async move { grader.grade(case(branch)).await }
    });
    tokio::time::timeout(Duration::from_secs(5), judge.started.notified())
        .await
        .expect("the judge call reached the host");
    grading.abort();

    tokio::time::timeout(Duration::from_secs(5), guest_stopped.notified())
        .await
        .expect("the guest saw the cancel and dropped the grading");
    tokio::time::timeout(Duration::from_secs(5), judge.stopped.notified())
        .await
        .expect("the host's judge call was cancelled");
}
