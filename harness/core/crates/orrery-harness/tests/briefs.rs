//! Plan 35 part A (decision 0034): a brief never blocks a spawn.
//!
//! Session `01a0e974` (2026-09-28): one `spawn_agents` call with three
//! tasks wrote the briefs one after another inside the call, and the third
//! came back empty — only thinking — so the call failed as `spawned 2 of 3`
//! and the id `sub-3` was spent. Now the call answers at once with one entry
//! per task, the briefs are written side by side in the background, an empty
//! one is asked for again, and a second empty one starts the agent from its
//! plain task, its report saying `no brief: <why>`. Every empty brief is in
//! the audit with its stop reason and token counts; and each brief is
//! written from the producer's conversation.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orrery_audit::AuditEvent;
use orrery_ext_provider_fixture::FixtureProvider;
use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{AgentStatus, ContentBlock, Message, MessageRole, RunStop, UserInput};
use orrery_session::TurnKind;
use parking_lot::Mutex;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

/// A line only the person's message holds: a brief that sees it was
/// written from the producer's conversation.
const PERSON: &str =
    "Run three sub-agents: a random colour, the time, Fibonacci in JS. (producer-line-7f3a)";
const COLOUR: &str = "Pick a random colour and report it.";
const TIME: &str = "Find the current time and report it.";
const FIB: &str = "Write Fibonacci in JavaScript and report the code.";
const STARTED: &str = "Three sub-agents are on it; their reports come back on their own.";

fn stream(dir: &Path, name: &str, lines: &[String]) -> FixtureProvider {
    let path = dir.join(name);
    std::fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
    FixtureProvider::load(&path).unwrap()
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

/// What Gemini sent for the third brief of `01a0e974`: thinking, 1292
/// output tokens, no text.
fn only_thinking(dir: &Path) -> FixtureProvider {
    stream(
        dir,
        "only-thinking.jsonl",
        &[
            r#"{"t":"started","id":"msg"}"#.to_owned(),
            r#"{"t":"thinking-delta","text":"**Drafting the brief** I should write the task, what it owns..."}"#.to_owned(),
            r#"{"t":"usage","usage":{"input_tokens":678,"output_tokens":1292,"cache_hits":0}}"#.to_owned(),
            r#"{"t":"done","stop":"end-turn"}"#.to_owned(),
        ],
    )
}

fn spawn_call(dir: &Path) -> FixtureProvider {
    let call = "0192f3a0-0000-7000-8000-00000000a035";
    let input = serde_json::json!({ "tasks": [COLOUR, TIME, FIB] }).to_string();
    let fragment = serde_json::to_string(&input).unwrap();
    stream(
        dir,
        "spawn.jsonl",
        &[
            r#"{"t":"started","id":"msg"}"#.to_owned(),
            format!(r#"{{"t":"tool-use-start","call":"{call}","name":"spawn_agents"}}"#),
            format!(r#"{{"t":"tool-use-delta","call":"{call}","json_fragment":{fragment}}}"#),
            format!(r#"{{"t":"tool-use-end","call":"{call}"}}"#),
            r#"{"t":"done","stop":"tool-use"}"#.to_owned(),
        ],
    )
}

fn texts(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .flat_map(|m| m.content.iter())
        .filter_map(|b| match b {
            ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn first_user(messages: &[Message]) -> String {
    messages
        .iter()
        .find(|m| m.role == MessageRole::User)
        .map(|m| texts(std::slice::from_ref(m)).join("\n"))
        .unwrap_or_default()
}

/// How the brief calls go, by task.
#[derive(Clone, Copy)]
enum Script {
    /// Every brief is written.
    Written,
    /// The time's first brief is empty, its second is written; Fibonacci's
    /// are empty both times.
    OneRetryOneFallback,
    /// No brief ever comes back: main's run ends (decision 0032) and the
    /// session is left with its agents still being briefed.
    Hangs,
}

/// Answers by who asks: main (its first message is the person's), a brief
/// (the one call without tools), or a sub-agent.
struct Replay {
    script: Script,
    spawn: FixtureProvider,
    started: FixtureProvider,
    relay: FixtureProvider,
    empty: FixtureProvider,
    child: FixtureProvider,
    dir: PathBuf,
    /// Released when main reads its spawn's result: no brief is answered
    /// before, so a spawn that waited for its briefs would never return.
    spawned: Arc<Semaphore>,
    /// Every brief request: its task line, and the text of its messages.
    briefs: Mutex<Vec<(String, Vec<String>)>>,
    /// The spawn result main read.
    result: Mutex<Option<String>>,
    /// Every main request's text, joined.
    main_saw: Mutex<Vec<String>>,
    /// The three first briefs meet here: written one after another, they
    /// never would, and `sequential` says so.
    side_by_side: Arc<tokio::sync::Barrier>,
    sequential: Arc<std::sync::atomic::AtomicBool>,
}

impl Replay {
    fn brief_for(&self, task: &str, attempt: usize) -> FixtureProvider {
        let empty = match self.script {
            Script::Written => false,
            Script::OneRetryOneFallback => (task == TIME && attempt == 1) || task == FIB,
            Script::Hangs => false,
        };
        if empty {
            return self.empty.clone();
        }
        let name = format!("brief-{}-{attempt}.jsonl", task.len());
        text(
            &self.dir,
            &name,
            &format!("Brief for: {task} Report in one line."),
        )
    }
}

type Events = futures_util::stream::BoxStream<
    'static,
    Result<orrery_provider::ModelEvent, orrery_provider::ProviderError>,
>;

impl orrery_provider::Provider for Replay {
    fn id(&self) -> &str {
        "fixture"
    }

    fn capabilities(&self) -> &orrery_provider::Capabilities {
        self.started.capabilities()
    }

    fn stream(&self, req: orrery_provider::ModelRequest, cancel: CancellationToken) -> Events {
        use futures_util::StreamExt as _;
        let seen = texts(&req.messages);
        if req.tools.is_empty() {
            let asked = seen.last().cloned().unwrap_or_default();
            let task = [COLOUR, TIME, FIB]
                .into_iter()
                .find(|t| asked.ends_with(t))
                .unwrap_or_default();
            let attempt = {
                let mut briefs = self.briefs.lock();
                briefs.push((task.to_owned(), seen));
                briefs.iter().filter(|(t, _)| t == task).count()
            };
            let inner = match self.script {
                Script::Hangs => futures_util::stream::pending().boxed(),
                _ => self.brief_for(task, attempt).stream(req, cancel),
            };
            let (gate, barrier, sequential) = (
                Arc::clone(&self.spawned),
                Arc::clone(&self.side_by_side),
                Arc::clone(&self.sequential),
            );
            // Held until main has the spawn's answer, and a first brief until
            // all three are asked for.
            return futures_util::stream::once(async move {
                let _ = gate.acquire().await;
                if attempt == 1
                    && tokio::time::timeout(Duration::from_secs(5), barrier.wait())
                        .await
                        .is_err()
                {
                    sequential.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                inner
            })
            .flatten()
            .boxed();
        }
        if first_user(&req.messages) != PERSON {
            return self.child.stream(req, cancel);
        }
        self.main_saw.lock().push(seen.join("\n"));
        let result = req
            .messages
            .iter()
            .flat_map(|m| m.content.iter())
            .find_map(|b| match b {
                ContentBlock::ToolResult { outcome, .. } => Some(format!("{outcome:?}")),
                _ => None,
            });
        match result {
            None => self.spawn.stream(req, cancel),
            Some(result) => {
                if self.result.lock().replace(result).is_none() {
                    self.spawned.add_permits(64);
                }
                if seen.iter().any(|t| t.contains(" finished")) {
                    self.relay.stream(req, cancel)
                } else {
                    self.started.stream(req, cancel)
                }
            }
        }
    }

    fn counter(&self) -> Arc<dyn orrery_provider::TokenCounter> {
        self.started.counter()
    }

    fn auth(&self) -> Arc<dyn orrery_provider::ProviderAuth> {
        self.started.auth()
    }
}

struct Setup {
    _dir: tempfile::TempDir,
    h: Arc<Harness>,
    provider: Arc<Replay>,
    audit: Arc<orrery_audit::MemorySink>,
}

fn setup(script: Script) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let (h, provider, audit) = build(
        dir.path(),
        script,
        orrery_harness::resume::SessionChoice::New,
    );
    Setup {
        _dir: dir,
        h,
        provider,
        audit,
    }
}

fn build(
    d: &Path,
    script: Script,
    session: orrery_harness::resume::SessionChoice,
) -> (Arc<Harness>, Arc<Replay>, Arc<orrery_audit::MemorySink>) {
    let provider = Arc::new(Replay {
        script,
        spawn: spawn_call(d),
        started: text(d, "started.jsonl", STARTED),
        relay: text(d, "relay.jsonl", "Here is what they found."),
        empty: only_thinking(d),
        child: text(d, "child.jsonl", "Done: red."),
        dir: d.to_owned(),
        spawned: Arc::new(Semaphore::new(0)),
        briefs: Mutex::new(Vec::new()),
        result: Mutex::new(None),
        main_saw: Mutex::new(Vec::new()),
        side_by_side: Arc::new(tokio::sync::Barrier::new(3)),
        sequential: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    });
    let audit = orrery_audit::memory();
    let mut config = ResolvedConfig::fixture(d, Vec::<PathBuf>::new());
    config.state_dir = d.join(".state");
    config.provider = orrery_harness::ProviderChoice::Custom(provider.clone());
    config.audit = audit.clone();
    config.session = session;
    let h = Arc::new(Harness::build(config).expect("builds"));
    // Reports wait for main's next run: this test reads them there.
    h.agents()
        .set_main_waker(Arc::new(|_: &orrery_agents::Wake| false));
    (h, provider, audit)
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

/// Every sub-agent's run ended.
fn all_done(h: &Harness, ids: &[&str]) {
    let started = std::time::Instant::now();
    while !ids.iter().all(|id| {
        matches!(
            h.agents().get(id).map(|a| a.status),
            Some(AgentStatus::Idle | AgentStatus::Parked | AgentStatus::Stopped { .. })
        )
    }) {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{ids:?} never finished: {:?}",
            h.agents().list()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The first input on an agent's own branch: what it started from.
fn first_input(h: &Harness, id: &str) -> String {
    let branch = orrery_agents::branch_of(h.agents(), id).expect("a branch");
    let rows = h.block_on(h.store().turns(branch)).unwrap();
    rows.into_iter()
        .find_map(|r| match r.kind {
            TurnKind::User { input, .. } => Some(input.text),
            _ => None,
        })
        .unwrap_or_default()
}

/// Decision 0034 §1, §3: the spawn answers before any brief is written —
/// one `started` entry per task, ids for the three — the briefs are then
/// written side by side, each from the producer's conversation, and every
/// agent starts from its own.
#[test]
fn three_tasks_start_at_once_and_their_briefs_are_written_from_the_conversation() {
    let s = setup(Script::Written);
    let stop = run(&s.h, PERSON);
    assert!(
        matches!(&stop, RunStop::Completed { text, .. } if text == STARTED),
        "{stop:?}"
    );
    let result = s
        .provider
        .result
        .lock()
        .clone()
        .expect("main read the spawn's result");
    for (n, id) in ["sub-1", "sub-2", "sub-3"].iter().enumerate() {
        assert!(
            result.contains(&format!("{}. started {id}", n + 1)),
            "{result}"
        );
    }
    assert!(result.contains("Ok"), "a result, not a failure: {result}");
    all_done(&s.h, &["sub-1", "sub-2", "sub-3"]);

    let briefs = s.provider.briefs.lock().clone();
    assert_eq!(briefs.len(), 3, "one brief per task: {briefs:?}");
    assert!(
        !s.provider
            .sequential
            .load(std::sync::atomic::Ordering::SeqCst),
        "the three briefs were written side by side"
    );
    for (task, seen) in &briefs {
        assert!(
            seen.iter().any(|t| t == PERSON),
            "the brief for {task:?} sees the producer's words: {seen:?}"
        );
    }
    for (id, task) in [("sub-1", COLOUR), ("sub-2", TIME), ("sub-3", FIB)] {
        let brief = orrery_agents::brief_of(s.h.agents(), id).expect("a brief");
        assert_eq!(brief, format!("Brief for: {task} Report in one line."));
        assert_eq!(
            first_input(&s.h, id),
            format!("{brief}\n\n## Your task\n\n{task}")
        );
    }
}

/// Decision 0034 §2: an empty brief is asked for once more; empty twice, the
/// agent starts from its plain task and its report says `no brief: <why>`.
/// No id is lost, the call is `ok`, and every empty brief is in the audit
/// with the provider's stop reason and how much of its output was thinking.
#[test]
fn an_empty_brief_is_retried_then_the_agent_starts_from_its_task() {
    let s = setup(Script::OneRetryOneFallback);
    let stop = run(&s.h, PERSON);
    assert!(matches!(&stop, RunStop::Completed { .. }), "{stop:?}");
    let result = s
        .provider
        .result
        .lock()
        .clone()
        .expect("main read the spawn's result");
    assert!(
        result.contains("1. started sub-1")
            && result.contains("2. started sub-2")
            && result.contains("3. started sub-3"),
        "{result}"
    );
    assert!(
        !result.contains("of 3") && !result.contains("empty brief"),
        "no brief fails a spawn: {result}"
    );
    all_done(&s.h, &["sub-1", "sub-2", "sub-3"]);

    let asked = |task: &str| {
        s.provider
            .briefs
            .lock()
            .iter()
            .filter(|(t, _)| t == task)
            .count()
    };
    assert_eq!(
        (asked(COLOUR), asked(TIME), asked(FIB)),
        (1, 2, 2),
        "retried once, never more"
    );

    // Empty once: the second brief is the one it starts from.
    assert_eq!(
        orrery_agents::brief_of(s.h.agents(), "sub-2").as_deref(),
        Some(format!("Brief for: {TIME} Report in one line.").as_str())
    );
    // Empty twice: its plain task, as a fresh start.
    assert_eq!(orrery_agents::brief_of(s.h.agents(), "sub-3"), None);
    assert_eq!(first_input(&s.h, "sub-3"), FIB);

    // Its report, read by main's next run, says why it had no brief; the
    // others' do not.
    let next = run(&s.h, "and?");
    assert!(matches!(&next, RunStop::Completed { .. }), "{next:?}");
    let saw = s
        .provider
        .main_saw
        .lock()
        .last()
        .cloned()
        .unwrap_or_default();
    let report = |id: &str| {
        saw.split(&format!("[{id} finished"))
            .nth(1)
            .map(|r| r.split("\n[sub-").next().unwrap_or(r).to_owned())
    };
    // Queued for that run while main was idle: each is said as joining it,
    // when it began, so a host draws its headline there.
    for id in ["sub-1", "sub-2", "sub-3"] {
        let joined = s.h.agents().log().into_iter().any(|e| {
            matches!(e, orrery_agents::AgentEvent::Reported { from, to, woke: false, .. } if from == id && to == orrery_agents::MAIN)
        });
        assert!(joined, "{id}'s report is told as joining main's run");
    }
    let third = report("sub-3").expect("sub-3's report reached main");
    assert!(
        third.contains("no brief: the model wrote an empty brief (stop: end-turn)"),
        "{third}"
    );
    for id in ["sub-1", "sub-2"] {
        let r = report(id).unwrap_or_else(|| panic!("{id}'s report reached main: {saw}"));
        assert!(!r.contains("no brief"), "{r}");
    }

    // Three empty briefs, each recorded: what the provider said.
    let records: Vec<AuditEvent> = s
        .audit
        .records()
        .into_iter()
        .map(|r| r.event)
        .filter(|e| matches!(e, AuditEvent::Brief { .. }))
        .collect();
    let mut seen: Vec<(String, u32)> = records
        .into_iter()
        .map(|e| match e {
            AuditEvent::Brief {
                agent,
                attempt,
                result,
                stop,
                output_tokens,
                thinking_tokens,
                thinking_chars,
                ..
            } => {
                assert_eq!(result, "empty");
                assert_eq!(stop.as_deref(), Some("end-turn"));
                assert_eq!(output_tokens, 1292);
                assert_eq!(
                    thinking_tokens, 1292,
                    "no visible text: all of it was thinking"
                );
                assert!(thinking_chars > 0, "the thinking it exposed");
                (agent, attempt)
            }
            _ => unreachable!(),
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        [
            ("sub-2".to_owned(), 1),
            ("sub-3".to_owned(), 1),
            ("sub-3".to_owned(), 2)
        ]
    );
}

/// Decision 0028 with 0034 §1 and 0032: an agent is recorded as soon as it
/// is in the tree, so a session left while briefs are still being written
/// keeps its agents — main's run having ended, as it does once the spawn
/// answers. Continued, each starts from its task — nothing on its branch
/// says what to do yet — and main is not re-run.
#[test]
fn a_session_left_while_briefs_are_written_keeps_its_agents() {
    let dir = tempfile::tempdir().unwrap();
    let (h, provider, _) = build(
        dir.path(),
        Script::Hangs,
        orrery_harness::resume::SessionChoice::New,
    );
    let session = h.session();
    let going = {
        let h = Arc::clone(&h);
        h.handle().spawn({
            let h = Arc::clone(&h);
            async move {
                h.run(UserInput::text(PERSON), CancellationToken::new())
                    .await
            }
        })
    };
    let started = std::time::Instant::now();
    while provider.briefs.lock().len() < 3 {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the briefs were never asked for"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    for id in ["sub-1", "sub-2", "sub-3"] {
        let status = h.agents().get(id).map(|a| a.status);
        assert!(
            matches!(&status, Some(AgentStatus::Busy { task }) if task == orrery_agents::BRIEFING),
            "{id}: {status:?}"
        );
    }
    let stop = h.block_on(going).unwrap().expect("a stop");
    assert!(
        matches!(stop, RunStop::Completed { .. }),
        "main's run ended: {stop:?}"
    );
    assert!(h.close(), "its agents were going");
    h.block_on(h.recorder().flush());
    drop(h);

    let (again, _, _) = build(
        dir.path(),
        Script::Written,
        orrery_harness::resume::SessionChoice::Continue,
    );
    assert_eq!(again.session(), session);
    assert_eq!(again.interrupted(), None, "main had finished");
    let plan = again
        .block_on(orrery_harness::resume::plan(
            again.store(),
            session,
            again.branch(),
        ))
        .unwrap();
    assert!(plan.outlived, "its agents outlived main's run");
    for (id, task) in [("sub-1", COLOUR), ("sub-2", TIME), ("sub-3", FIB)] {
        let agent = plan
            .agents
            .iter()
            .find(|a| a.id == id)
            .unwrap_or_else(|| panic!("{id} is in the plan: {:?}", plan.agents));
        assert_eq!(
            agent.pending.first().map(String::as_str),
            Some(task),
            "{id} starts from its task: {agent:?}"
        );
        assert_eq!(agent.brief, None);
    }
}
