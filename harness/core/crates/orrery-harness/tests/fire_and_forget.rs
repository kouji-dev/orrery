//! Plan 34 part B (decision 0032 §1): sub-agents are fire-and-forget.
//!
//! Session `01a0e919` (2026-09-28): "in a sub-agent, get the top 3
//! directories". Main spawned one sub-agent and called `wait_for` at once;
//! the person's "hello" was read only when the wait ended. Now: the spawn
//! returns, main's run ends without waiting, the person talks to main while
//! the sub-agent works, and the sub-agent's report starts main's next run —
//! or, when main is busy, joins the run in flight.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use orrery_agents::{AgentEvent, Wake};
use orrery_ext_provider_fixture::FixtureProvider;
use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{AgentStatus, ContentBlock, Message, MessageRole, RunStop, UserInput};
use orrery_session::TurnKind;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

const FOUND: &str = "Top 3: AppData (41 GB), .cargo (12 GB), scoop (6 GB).";
const STARTED: &str = "I started sub-1 on it; it reports back when done.";
const HELLO: &str = "Hello! sub-1 is still measuring.";
const ANSWER: &str = "sub-1 is done: AppData, then .cargo, then scoop.";
const BUSY: &str = "Still thinking about the layout.";

fn stream(dir: &Path, name: &str, lines: &[String]) -> FixtureProvider {
    let path = dir.join(name);
    std::fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
    FixtureProvider::load(&path).unwrap()
}

fn tool_call(dir: &Path, name: &str, tool: &str, input: &serde_json::Value) -> FixtureProvider {
    let call = "0192f3a0-0000-7000-8000-00000000f001";
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    stream(
        dir,
        name,
        &[
            r#"{"t":"started","id":"msg"}"#.to_owned(),
            format!(r#"{{"t":"tool-use-start","call":"{call}","name":"{tool}"}}"#),
            format!(r#"{{"t":"tool-use-delta","call":"{call}","json_fragment":{fragment}}}"#),
            format!(r#"{{"t":"tool-use-end","call":"{call}"}}"#),
            r#"{"t":"done","stop":"tool-use"}"#.to_owned(),
        ],
    )
}

fn text(dir: &Path, name: &str, text: &str) -> FixtureProvider {
    stream(
        dir,
        name,
        &[
            r#"{"t":"started","id":"msg"}"#.to_owned(),
            format!(
                r#"{{"t":"text-delta","text":{}}}"#,
                serde_json::to_string(text).unwrap()
            ),
            r#"{"t":"done","stop":"end-turn"}"#.to_owned(),
        ],
    )
}

fn texts(messages: &[Message]) -> String {
    let mut out = String::new();
    for m in messages {
        for b in &m.content {
            if let ContentBlock::Text { text } = b {
                out.push_str(text);
                out.push('\n');
            }
        }
    }
    out
}

fn last_user(messages: &[Message]) -> String {
    messages
        .iter()
        .rev()
        .find(|m| {
            m.role == MessageRole::User
                && m.content
                    .iter()
                    .any(|b| matches!(b, ContentBlock::Text { .. }))
        })
        .map(|m| texts(std::slice::from_ref(m)))
        .unwrap_or_default()
}

/// Answers by who asks. The sub-agent's pass waits at `child_gate`; main's
/// pass after its spawn result waits at `main_gate` when one is given.
struct Replay {
    spawn: FixtureProvider,
    started: FixtureProvider,
    busy: FixtureProvider,
    hello: FixtureProvider,
    answer: FixtureProvider,
    brief: FixtureProvider,
    child: FixtureProvider,
    child_gate: Arc<Semaphore>,
    main_gate: Option<Arc<Semaphore>>,
    /// Every main request's text, in order.
    main_saw: parking_lot::Mutex<Vec<String>>,
}

impl orrery_provider::Provider for Replay {
    fn id(&self) -> &str {
        "fixture"
    }

    fn capabilities(&self) -> &orrery_provider::Capabilities {
        self.answer.capabilities()
    }

    fn stream(
        &self,
        req: orrery_provider::ModelRequest,
        cancel: CancellationToken,
    ) -> futures_util::stream::BoxStream<
        'static,
        Result<orrery_provider::ModelEvent, orrery_provider::ProviderError>,
    > {
        let seen = texts(&req.messages);
        // The brief is the one call made without tools.
        if req.tools.is_empty() {
            return self.brief.stream(req, cancel);
        }
        if seen.contains("## Your task") {
            let inner = self.child.stream(req, cancel);
            return gated(Arc::clone(&self.child_gate), inner);
        }
        self.main_saw.lock().push(seen.clone());
        if seen.contains("[sub-1 finished") {
            return self.answer.stream(req, cancel);
        }
        if last_user(&req.messages).trim() == "hello" {
            return self.hello.stream(req, cancel);
        }
        let results = req
            .messages
            .iter()
            .flat_map(|m| m.content.iter())
            .filter(|b| matches!(b, ContentBlock::ToolResult { .. }))
            .count();
        match (results, &self.main_gate) {
            (0, _) => self.spawn.stream(req, cancel),
            (_, None) => self.started.stream(req, cancel),
            (_, Some(gate)) => {
                let inner = self.busy.stream(req, cancel);
                gated(Arc::clone(gate), inner)
            }
        }
    }

    fn counter(&self) -> Arc<dyn orrery_provider::TokenCounter> {
        self.answer.counter()
    }

    fn auth(&self) -> Arc<dyn orrery_provider::ProviderAuth> {
        self.answer.auth()
    }
}

type Events = futures_util::stream::BoxStream<
    'static,
    Result<orrery_provider::ModelEvent, orrery_provider::ProviderError>,
>;

/// `inner`, once `gate` lets one through.
fn gated(gate: Arc<Semaphore>, inner: Events) -> Events {
    futures_util::stream::once(async move {
        if let Ok(permit) = gate.acquire().await {
            permit.forget();
        }
        inner
    })
    .flatten()
    .boxed()
}

struct Setup {
    _dir: tempfile::TempDir,
    h: Arc<Harness>,
    provider: Arc<Replay>,
    wakes: tokio::sync::mpsc::UnboundedReceiver<Wake>,
}

fn setup(main_gated: bool) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let provider = Arc::new(Replay {
        spawn: tool_call(
            d,
            "spawn.jsonl",
            "spawn_agents",
            &serde_json::json!({ "tasks": ["Find the top 3 directories here."] }),
        ),
        started: text(d, "started.jsonl", STARTED),
        busy: text(d, "busy.jsonl", BUSY),
        hello: text(d, "hello.jsonl", HELLO),
        answer: text(d, "answer.jsonl", ANSWER),
        brief: text(
            d,
            "brief.jsonl",
            "Find the top 3 directories here. Read only. Report names and sizes.",
        ),
        child: text(d, "child.jsonl", FOUND),
        child_gate: Arc::new(Semaphore::new(0)),
        main_gate: main_gated.then(|| Arc::new(Semaphore::new(0))),
        main_saw: parking_lot::Mutex::new(Vec::new()),
    });
    let mut config = ResolvedConfig::fixture(d, Vec::<PathBuf>::new());
    config.state_dir = d.join(".state");
    config.provider = orrery_harness::ProviderChoice::Custom(provider.clone());
    let h = Arc::new(Harness::build(config).expect("builds"));
    let (tx, wakes) = tokio::sync::mpsc::unbounded_channel();
    h.agents()
        .set_main_waker(Arc::new(move |w: &Wake| tx.send(w.clone()).is_ok()));
    Setup {
        _dir: dir,
        h,
        provider,
        wakes,
    }
}

fn run(h: &Arc<Harness>, input: &str) -> RunStop {
    h.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(30),
            h.run(UserInput::text(input), CancellationToken::new()),
        )
        .await
    })
    .expect("the run ends")
    .expect("a stop")
}

fn status(h: &Harness, id: &str) -> Option<AgentStatus> {
    h.agents().get(id).map(|a| a.status)
}

fn main_rows(h: &Harness) -> Vec<TurnKind> {
    h.block_on(async {
        let root = h.store().open(h.session()).await.unwrap().root;
        h.store().turns(root).await
    })
    .unwrap()
    .into_iter()
    .map(|r| r.kind)
    .collect()
}

/// An idle main is woken by the report: the spawn returns, main's run ends
/// with the sub-agent still at work (no implicit wait), the person talks to
/// main meanwhile, and the report starts main's next run, which answers.
#[test]
fn main_does_not_wait_and_the_report_wakes_it() {
    let mut s = setup(false);
    let first = run(&s.h, "In a sub-agent, get the top 3 directories.");
    assert!(
        matches!(&first, RunStop::Completed { text, .. } if text == STARTED),
        "{first:?}"
    );
    assert!(
        matches!(status(&s.h, "sub-1"), Some(AgentStatus::Busy { .. })),
        "main's run ended while sub-1 works: {:?}",
        status(&s.h, "sub-1")
    );
    assert!(s.h.agents().has_background());
    assert!(s.wakes.try_recv().is_err(), "nothing reported yet");

    // The person talks to main while the sub-agent works.
    let hello = run(&s.h, "hello");
    assert!(
        matches!(&hello, RunStop::Completed { text, .. } if text == HELLO),
        "{hello:?}"
    );
    assert!(matches!(
        status(&s.h, "sub-1"),
        Some(AgentStatus::Busy { .. })
    ));

    // The sub-agent finishes: its report wakes main.
    s.provider.child_gate.add_permits(1);
    let wake =
        s.h.block_on(async { tokio::time::timeout(Duration::from_secs(20), s.wakes.recv()).await })
            .expect("a report wakes main")
            .expect("a wake");
    assert_eq!(wake.from, "sub-1");
    assert_eq!(wake.headline, "sub-1 finished · completed");
    assert!(
        wake.text.starts_with("[sub-1 finished · completed]") && wake.text.contains(FOUND),
        "{}",
        wake.text
    );
    let woke = s.h.agents().log().into_iter().any(|e| {
        matches!(e, AgentEvent::Reported { ref from, ref to, woke: true, .. } if from == "sub-1" && to == "main")
    });
    assert!(woke, "recorded as waking main");

    // The host starts main's next run with it; main relays the answer.
    let relay = run(&s.h, &wake.text);
    assert!(
        matches!(&relay, RunStop::Completed { text, .. } if text == ANSWER),
        "{relay:?}"
    );
    assert!(
        !s.h.agents().has_background(),
        "every child reported and main answered"
    );
    assert!(!s.h.agents().in_run(), "the tree ended with them");

    // Main never waited, and read the report once.
    let rows = main_rows(&s.h);
    assert!(
        !rows
            .iter()
            .any(|k| matches!(k, TurnKind::ToolResult { r#ref, .. } if r#ref.name == "wait_for")),
        "no wait_for"
    );
    let reports = rows
        .iter()
        .filter(
            |k| matches!(k, TurnKind::User { input, .. } if input.text.contains("[sub-1 finished")),
        )
        .count();
    assert_eq!(reports, 1, "the report reached main once");
}

/// A busy main gets the report in its run in flight: nothing wakes it, and
/// the same run reads the report and answers.
#[test]
fn a_busy_main_gets_the_report_in_its_run() {
    let mut s = setup(true);
    let h = Arc::clone(&s.h);
    let running = {
        let h = Arc::clone(&h);
        std::thread::spawn(move || run(&h, "In a sub-agent, get the top 3 directories."))
    };
    // Main is in its second pass (held at its gate) when sub-1 finishes.
    let started = std::time::Instant::now();
    while status(&h, "sub-1").is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "sub-1 never spawned"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    s.provider.child_gate.add_permits(1);
    while !matches!(status(&h, "sub-1"), Some(AgentStatus::Idle)) {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "sub-1 never finished"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    s.provider.main_gate.as_ref().unwrap().add_permits(1);
    let stop = running.join().unwrap();
    assert!(
        matches!(&stop, RunStop::Completed { text, .. } if text == ANSWER),
        "{stop:?}"
    );
    assert!(
        s.wakes.try_recv().is_err(),
        "main was busy: nothing woke it"
    );
    let joined = h.agents().log().into_iter().any(
        |e| matches!(e, AgentEvent::Reported { ref from, woke: false, .. } if from == "sub-1"),
    );
    assert!(joined, "recorded as joining main's run");
    assert!(!h.agents().in_run(), "the tree ended with main's run");
    let saw = s.provider.main_saw.lock().clone();
    assert!(
        saw.last().is_some_and(|t| t.contains(FOUND)),
        "main read the report: {saw:?}"
    );
}
