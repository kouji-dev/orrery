//! Plan 27, step 6: a session closed mid-run is continued whole (decision
//! 0011 §4). The log is seeded the way a process that died mid-run leaves it:
//! a run with no end, one agent working, one idle, input still waiting, a
//! tool call cut off before its result, an extension's state.

use std::path::{Path, PathBuf};

use orrery_harness::resume::{CONTINUE_NOTE, SessionChoice};
use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{
    BranchId, CallId, ContentBlock, Grant, Outcome, RunStop, TokenBudget, Usage, UserInput,
};
use orrery_session::{CharsOverFour, EntryKind, NewTurn, TurnKind};
use tokio_util::sync::CancellationToken;

fn stream(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams")
        .join(name)
}

fn config(dir: &Path, session: SessionChoice) -> ResolvedConfig {
    let mut config = ResolvedConfig::fixture(dir, vec![stream("text-turn.jsonl")]);
    config.session = session;
    config
        .extension_params
        .insert("theme".to_owned(), serde_json::json!({}));
    config
}

fn spawned(id: &str, branch: BranchId, owner: Option<&str>) -> EntryKind {
    EntryKind::AgentSpawned {
        id: id.to_owned(),
        parent: "main".to_owned(),
        branch,
        task: format!("{id}'s task"),
        tools: vec!["*".to_owned()],
        depth: 1,
        grant: Grant::nothing(),
        budget: None,
        limits: [0, 0, 4, 32],
        owner: owner.map(str::to_owned),
        model: (id == "sub-1").then(|| "small".to_owned()),
        system_prompt: (id == "sub-1").then(|| "You are a code reviewer.".to_owned()),
        brief: (id == "sub-1").then(|| "Review src/lib.rs only; report findings.".to_owned()),
    }
}

fn status(id: &str, s: &str) -> EntryKind {
    EntryKind::AgentStatus {
        id: id.to_owned(),
        status: s.to_owned(),
        availability: "open".to_owned(),
        reason: None,
    }
}

/// Leave the store as a process that died mid-run would.
fn seed(dir: &Path, owner: Option<&str>) -> (orrery_proto::SessionId, BranchId, BranchId, CallId) {
    let first = Harness::build(config(dir, SessionChoice::New)).expect("builds");
    let store = first.store().clone();
    let (session, main) = (first.session(), first.branch());
    let call = CallId::new();
    let (sub1, sub2) = first.block_on(async {
        let lease = store.lease(main).await.unwrap();
        store
            .append(
                &lease,
                NewTurn::new(TurnKind::User {
                    by: orrery_proto::Origin::Person,
                    input: UserInput::text("split the work"),
                }),
            )
            .await
            .unwrap();
        let cut = store
            .append(
                &lease,
                NewTurn::new(TurnKind::Assistant {
                    by: orrery_proto::Origin::Main,
                    content: vec![
                        ContentBlock::Text {
                            text: "Splitting it in two.".into(),
                        },
                        ContentBlock::ToolUse {
                            call,
                            name: "builtin.read".into(),
                            input: serde_json::json!({ "path": "Cargo.toml" }),
                        },
                    ],
                    usage: Usage::default(),
                }),
            )
            .await
            .unwrap();
        drop(lease);
        let sub1 = store.branch(cut, "sub-1").await.unwrap();
        let sub2 = store.branch(cut, "sub-2").await.unwrap();
        {
            let lease = store.lease(sub1).await.unwrap();
            store
                .append(
                    &lease,
                    NewTurn::new(TurnKind::User {
                        by: orrery_proto::Origin::Person,
                        input: UserInput::text("sub-1's task"),
                    }),
                )
                .await
                .unwrap();
        }
        for kind in [
            EntryKind::RunStart {
                run: "r1".into(),
                input: "split the work".into(),
            },
            spawned("sub-1", sub1, owner),
            status("sub-1", "busy"),
            spawned("sub-2", sub2, owner),
            status("sub-2", "idle"),
            EntryKind::InboxSent {
                agent: "main".into(),
                id: 3,
                target: "queue".into(),
                text: "then update the CHANGELOG".into(),
                source: "person".into(),
            },
            EntryKind::ExtState {
                ext: "theme".into(),
                key: "current".into(),
                value: serde_json::json!("dark"),
            },
        ] {
            store.record(session, kind).await.unwrap();
        }
        (sub1, sub2)
    });
    let _ = sub2;
    drop(first);
    (session, main, sub1, call)
}

/// Brings back what it is asked for (decision 0014 §7).
struct Keeper;

#[async_trait::async_trait]
impl orrery_ext_api::lifecycle::AgentLifecycle for Keeper {
    async fn on_resume(&self, resumed: &orrery_ext_api::lifecycle::Resumed) -> Vec<String> {
        resumed.agents.iter().map(|a| a.id.clone()).collect()
    }
}

/// Decision 0014 §7, the default: a continued session restores the lineage
/// as a record, respawns nothing, and tells the creator which agents were
/// interrupted, so the model re-delegates.
#[test]
fn a_continued_run_respawns_nothing_and_names_what_was_interrupted() {
    let dir = tempfile::tempdir().unwrap();
    let (session, main, sub1, _call) = seed(dir.path(), Some("subagents"));
    let again = Harness::build(config(dir.path(), SessionChoice::Continue)).expect("resumes");
    assert_eq!(again.session(), session);
    let store = again.store().clone();
    let stop = again
        .block_on(again.run(
            UserInput::text("Continue where you left off."),
            CancellationToken::new(),
        ))
        .unwrap();
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");

    let child = again.block_on(store.turns(sub1)).unwrap();
    assert!(
        !child.iter().any(
            |r| matches!(&r.kind, TurnKind::User { input, .. } if input.text.contains(CONTINUE_NOTE))
        ),
        "nobody asked for it back: it is not re-run"
    );
    let sub1_now = again.agents().get("sub-1").map(|a| a.status);
    assert!(
        sub1_now.is_none() || matches!(sub1_now, Some(orrery_proto::AgentStatus::Stopped { .. })),
        "restored as a record, stopped: {sub1_now:?}"
    );
    let text = again
        .block_on(store.materialise(
            main,
            TokenBudget {
                max: 1_000_000,
                reserve: 0,
            },
            &CharsOverFour,
        ))
        .unwrap()
        .messages
        .iter()
        .flat_map(|m| m.content.iter())
        .filter_map(|b| match b {
            ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("sub-1 (created by main)"),
        "the creator is told: {text}"
    );
    assert!(text.contains("delegate again"), "{text}");
    assert!(!text.contains("[sub-1 finished"), "it did not run: {text}");
}

/// Decision 0014 §7: an extension that asks for its agents back gets them,
/// carrying on from where they were cut off.
#[test]
fn a_run_cut_off_mid_way_continues_whole_when_its_extension_asks() {
    let dir = tempfile::tempdir().unwrap();
    let (session, main, sub1, call) = seed(dir.path(), Some("keeper"));

    let again = Harness::build(config(dir.path(), SessionChoice::Continue)).expect("resumes");
    orrery_ext_api::offer::ExtCtx::new(again.offers().clone(), "keeper", serde_json::json!({}))
        .lifecycle(std::sync::Arc::new(Keeper))
        .unwrap()
        .keep();
    assert_eq!(again.session(), session, "the same session, not a new one");
    assert!(again.resumed());
    assert_eq!(again.interrupted().as_deref(), Some("split the work"));
    assert_eq!(again.repaired(), 1, "the cut tool call is closed");
    assert_eq!(
        again
            .offers()
            .state_read(&orrery_ext_api::offer::Caller::Person, "theme", "current")
            .unwrap(),
        serde_json::json!("dark"),
        "extension state comes back"
    );

    let store = again.store().clone();
    let rows = again.block_on(store.turns(main)).unwrap();
    let closed = rows.iter().find_map(|r| match &r.kind {
        TurnKind::ToolResult {
            call: c, outcome, ..
        } if *c == call => Some(outcome.clone()),
        _ => None,
    });
    match closed {
        Some(Outcome::Failed { code, message }) => {
            assert_eq!(code, "interrupted");
            assert!(message.contains("not re-run"), "{message}");
        }
        other => panic!("the cut call is answered as interrupted: {other:?}"),
    }

    let stop = again
        .block_on(again.run(
            UserInput::text("Continue where you left off."),
            CancellationToken::new(),
        ))
        .unwrap();
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");

    let child = again.block_on(store.turns(sub1)).unwrap();
    assert!(
        child.iter().any(
            |r| matches!(&r.kind, TurnKind::User { input, .. } if input.text.contains(CONTINUE_NOTE))
        ),
        "the working agent was told it was resumed"
    );
    let text = again
        .block_on(store.materialise(
            main,
            TokenBudget {
                max: 1_000_000,
                reserve: 0,
            },
            &CharsOverFour,
        ))
        .unwrap()
        .messages
        .iter()
        .flat_map(|m| m.content.iter())
        .filter_map(|b| match b {
            ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("[sub-1 finished"), "it reported back: {text}");
    assert!(
        text.contains("then update the CHANGELOG"),
        "waiting input was delivered: {text}"
    );

    let agents = again.agents().list();
    let sub2 = agents.iter().find(|a| a.id == "sub-2");
    assert!(
        sub2.is_none() || !again.agents().is_busy("sub-2"),
        "an idle agent stays idle"
    );

    // The continued run left its own record.
    let log = again.block_on(store.entries(session, None)).unwrap();
    assert!(
        log.iter()
            .any(|e| matches!(&e.kind, EntryKind::SessionStart { resumed: true, .. }))
    );
    assert!(
        log.iter()
            .any(|e| matches!(&e.kind, EntryKind::RunStop { stop, .. } if stop == "completed"))
    );
}

#[test]
fn a_session_open_in_a_live_process_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let first = Harness::build(config(dir.path(), SessionChoice::New)).expect("builds");
    let session = first.session();
    let store = first.store().clone();
    // A live process that is not this one holds it.
    let mut child = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "ping -n 30 127.0.0.1 > NUL"])
            .spawn()
            .unwrap()
    } else {
        std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap()
    };
    first.block_on(store.release(session)).unwrap();
    first
        .block_on(store.claim(
            session,
            orrery_session::Holder {
                pid: child.id(),
                kind: "serve".into(),
                endpoint: None,
            },
        ))
        .unwrap();
    drop(first);
    let err = Harness::build(config(
        dir.path(),
        SessionChoice::Resume(session.to_string()[..8].to_owned()),
    ))
    .expect_err("refused while another process has it");
    let text = err.to_string();
    assert!(text.contains(&format!("pid {}", child.id())), "{text}");
    child.kill().unwrap();
    let _ = child.wait();
}

/// Plan 31, step 2 (decision 0021): the spawn records the agent's own system
/// prompt and model, so an extension that restores it gets them back — and an
/// agent spawned without one comes back without one.
#[test]
fn a_restored_agent_gets_its_system_prompt_back() {
    let dir = tempfile::tempdir().unwrap();
    let (session, main, _, _) = seed(dir.path(), Some("keeper"));
    let again = Harness::build(config(dir.path(), SessionChoice::Continue)).expect("resumes");
    let store = again.store().clone();
    let plan = again
        .block_on(orrery_harness::resume::plan(&store, session, main))
        .expect("a plan");
    let sub1 = plan.agents.iter().find(|a| a.id == "sub-1").expect("sub-1");
    assert_eq!(
        sub1.system_prompt.as_deref(),
        Some("You are a code reviewer.")
    );
    assert_eq!(sub1.model.as_deref(), Some("small"));
    let sub2 = plan.agents.iter().find(|a| a.id == "sub-2").expect("sub-2");
    assert_eq!(sub2.system_prompt, None);
}

/// Plan 32 B·3 (decision 0026): `agent.spawned` records the brief an agent
/// started from, and a restore puts it back; one spawned without a brief
/// comes back without one.
#[test]
fn a_restored_agent_gets_its_brief_back() {
    let dir = tempfile::tempdir().unwrap();
    let (session, main, _, _) = seed(dir.path(), Some("keeper"));
    let again = Harness::build(config(dir.path(), SessionChoice::Continue)).expect("resumes");
    let store = again.store().clone();
    let plan = again
        .block_on(orrery_harness::resume::plan(&store, session, main))
        .expect("a plan");
    let sub1 = plan.agents.iter().find(|a| a.id == "sub-1").expect("sub-1");
    assert_eq!(
        sub1.brief.as_deref(),
        Some("Review src/lib.rs only; report findings.")
    );
    let sub2 = plan.agents.iter().find(|a| a.id == "sub-2").expect("sub-2");
    assert_eq!(sub2.brief, None);
}

// ── Decision 0028: quitting is not cancelling ──────────────────────────────

/// A harness whose model never finishes: whatever runs stays busy until it
/// is stopped.
fn busy(dir: &Path, session: SessionChoice) -> std::sync::Arc<Harness> {
    let mut config = ResolvedConfig::fixture(dir, vec![stream("never-ends.jsonl")]);
    config.session = session;
    std::sync::Arc::new(Harness::build(config).expect("builds"))
}

/// The main run, going in the background, with one agent working in it.
fn working(
    h: &std::sync::Arc<Harness>,
    cancel: &CancellationToken,
) -> tokio::task::JoinHandle<RunStop> {
    let run = {
        let (cancel, harness) = (cancel.clone(), std::sync::Arc::clone(h));
        h.handle().spawn(async move {
            harness
                .run(UserInput::text("split the work"), cancel)
                .await
                .expect("the run ends on a stop")
        })
    };
    let ctx =
        orrery_ext_api::offer::ExtCtx::new(h.offers().clone(), "keeper", serde_json::json!({}));
    h.block_on(async {
        for _ in 0..300 {
            if !h.agents().list().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        ctx.agents_handle()
            .get()
            .expect("a tree")
            .spawn(
                "main",
                orrery_ext_api::offer::SpawnRequest {
                    task: "sub-1's task".into(),
                    ..orrery_ext_api::offer::SpawnRequest::default()
                },
            )
            .await
            .expect("spawned");
    });
    run
}

fn stops(h: &Harness) -> Vec<String> {
    h.block_on(h.store().entries(h.session(), None))
        .unwrap()
        .into_iter()
        .filter_map(|e| match e.kind {
            EntryKind::RunStop { stop, .. } => Some(stop),
            _ => None,
        })
        .collect()
}

/// Quit mid-run (Ctrl+D, `/quit`, `serve` stopping): the run ends `closed`,
/// once, and a continued session carries it on with its agent as it was when
/// the person left — not as the close left it.
#[test]
fn a_closed_run_is_continued_with_its_agents_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let first = busy(dir.path(), SessionChoice::New);
    let session = first.session();
    let run = working(&first, &CancellationToken::new());
    assert!(first.close(), "a run was going");
    let stop = first.block_on(run).unwrap();
    assert!(matches!(stop, RunStop::Closed { .. }), "{stop:?}");
    first.block_on(first.recorder().flush());
    assert_eq!(stops(&first), ["closed"], "one stop, and it is `closed`");
    drop(first);

    let again = busy(dir.path(), SessionChoice::Continue);
    assert_eq!(again.session(), session);
    assert_eq!(
        again.interrupted().as_deref(),
        Some("split the work"),
        "cut off, so continued"
    );
    let plan = again
        .block_on(orrery_harness::resume::plan(
            again.store(),
            session,
            again.branch(),
        ))
        .unwrap();
    let agent = plan.agents.first().expect("the agent is in the plan");
    assert_eq!(
        agent.status, "busy",
        "as it was when the person left: {agent:?}"
    );
    assert!(
        !plan.main_pending.iter().any(|p| p.contains("finished")),
        "its report of being stopped by the close is not input: {:?}",
        plan.main_pending
    );
}

/// Esc: the person chose to stop. The run ends `cancelled`, and a continued
/// session does not start it again.
#[test]
fn a_cancelled_run_is_not_continued() {
    let dir = tempfile::tempdir().unwrap();
    let first = busy(dir.path(), SessionChoice::New);
    let cancel = CancellationToken::new();
    let run = working(&first, &cancel);
    cancel.cancel();
    let stop = first.block_on(run).unwrap();
    assert!(matches!(stop, RunStop::Cancelled { .. }), "{stop:?}");
    first.block_on(first.recorder().flush());
    assert_eq!(stops(&first), ["cancelled"]);
    assert!(!first.close(), "nothing left to close");
    drop(first);

    let again = busy(dir.path(), SessionChoice::Continue);
    assert!(again.resumed());
    assert_eq!(
        again.interrupted(),
        None,
        "a stop somebody chose stays stopped"
    );
}

/// An attached task a person started (`/code-reviewer …`) opens a run of
/// its own: it is recorded like any run — `run.start`, then `closed` on a
/// quit — so `--continue` sees it.
#[test]
fn an_attached_tasks_run_is_recorded_and_a_quit_continues_it() {
    let dir = tempfile::tempdir().unwrap();
    let first = busy(dir.path(), SessionChoice::New);
    let session = first.session();
    let facade = first.offers().agents().expect("core's agent facade");
    let id = first
        .block_on(facade.spawn(
            "main",
            orrery_ext_api::offer::SpawnRequest {
                task: "review the diff".into(),
                name: Some("code-reviewer".into()),
                attached: true,
                ..orrery_ext_api::offer::SpawnRequest::default()
            },
        ))
        .expect("spawned");
    // Quit once the agent has started working: its first turn is written.
    // A session with no turn is not one `--continue` picks (0028 §3).
    first.block_on(async {
        for _ in 0..500 {
            let listed = first.store().list_sessions().await.unwrap();
            if listed.iter().any(|s| s.session == session && s.turns > 0) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the agent never wrote its first turn");
    });
    assert!(first.close(), "the attached task's run was going");
    first.block_on(first.recorder().flush());
    let log = first
        .block_on(first.store().entries(session, None))
        .unwrap();
    assert!(
        log.iter().any(|e| matches!(&e.kind, EntryKind::RunStart { run, input }
            if run.starts_with(orrery_harness::resume::ATTACHED_RUN) && input == "review the diff")),
        "run.start recorded"
    );
    assert_eq!(stops(&first), ["closed"]);
    drop(first);

    let again = busy(dir.path(), SessionChoice::Continue);
    assert_eq!(again.session(), session, "continue picked it");
    assert_eq!(again.interrupted().as_deref(), Some("review the diff"));
    let plan = again
        .block_on(orrery_harness::resume::plan(
            again.store(),
            session,
            again.branch(),
        ))
        .unwrap();
    assert!(plan.agents.iter().any(|a| a.id == id), "{:?}", plan.agents);
}

/// An attached task that finishes ends its run `completed`.
#[test]
fn an_attached_task_that_finishes_ends_its_run_completed() {
    let dir = tempfile::tempdir().unwrap();
    let h = Harness::build(config(dir.path(), SessionChoice::New)).expect("builds");
    let facade = h.offers().agents().expect("core's agent facade");
    h.block_on(async {
        let id = facade
            .spawn(
                "main",
                orrery_ext_api::offer::SpawnRequest {
                    task: "review the diff".into(),
                    attached: true,
                    ..orrery_ext_api::offer::SpawnRequest::default()
                },
            )
            .await
            .expect("spawned");
        facade.join(&id).await.expect("its result");
        h.recorder().flush().await;
    });
    assert_eq!(stops(&h), ["completed"]);
    assert!(!h.close(), "nothing left to close");
}

/// `--continue` skips a session with nothing in it: a bare `orrery` makes one
/// at once. `--resume <id>` still opens it by name.
#[test]
fn continue_skips_an_empty_session_and_resume_still_opens_it() {
    let dir = tempfile::tempdir().unwrap();
    let (session, _, _, _) = seed(dir.path(), None);
    let empty = Harness::build(config(dir.path(), SessionChoice::New)).expect("builds");
    let empty_id = empty.session();
    drop(empty);
    let again = Harness::build(config(dir.path(), SessionChoice::Continue)).expect("resumes");
    assert_eq!(
        again.session(),
        session,
        "the one with turns, not the newest"
    );
    drop(again);
    let named = Harness::build(config(
        dir.path(),
        SessionChoice::Resume(empty_id.to_string()),
    ))
    .expect("opens by name");
    assert_eq!(named.session(), empty_id);
}

/// A run that started but wrote no turn yet — a quit right after
/// `/code-reviewer …` — still makes its session the one `--continue` picks
/// (decision 0028 §3): only a session where nothing ran is skipped.
#[test]
fn continue_picks_a_session_whose_run_started_before_any_turn() {
    let dir = tempfile::tempdir().unwrap();
    let (older, _, _, _) = seed(dir.path(), None);
    let started = Harness::build(config(dir.path(), SessionChoice::New)).expect("builds");
    let started_id = started.session();
    let store = started.store().clone();
    started.block_on(async {
        store
            .record(
                started_id,
                orrery_session::EntryKind::RunStart {
                    run: "r1".into(),
                    input: "/code-reviewer check it".into(),
                },
            )
            .await
            .unwrap();
    });
    drop(started);
    let again = Harness::build(config(dir.path(), SessionChoice::Continue)).expect("resumes");
    assert_ne!(again.session(), older, "not the older session with turns");
    assert_eq!(again.session(), started_id, "the one whose run started");
    assert_eq!(
        again.interrupted().as_deref(),
        Some("/code-reviewer check it"),
        "and its run is continued"
    );
}

// ── Decision 0032 with 0028: agents that outlive main's run ────────────────

/// Main answers at once — once `main_gate` lets it — and reads a report
/// when one comes. The sub-agent hangs in the first process and answers in
/// the second.
struct Outlive {
    child_hangs: bool,
    main_gate: std::sync::Arc<tokio::sync::Semaphore>,
    main: orrery_ext_provider_fixture::FixtureProvider,
    read: orrery_ext_provider_fixture::FixtureProvider,
    child: orrery_ext_provider_fixture::FixtureProvider,
}

fn said(dir: &Path, name: &str, text: &str) -> orrery_ext_provider_fixture::FixtureProvider {
    let path = dir.join(name);
    std::fs::write(
        &path,
        format!(
            "{}\n{}\n{}\n",
            r#"{"t":"started","id":"msg"}"#,
            serde_json::json!({ "t": "text-delta", "text": text }),
            r#"{"t":"done","stop":"end-turn"}"#
        ),
    )
    .unwrap();
    orrery_ext_provider_fixture::FixtureProvider::load(&path).unwrap()
}

impl orrery_provider::Provider for Outlive {
    fn id(&self) -> &str {
        "fixture"
    }

    fn capabilities(&self) -> &orrery_provider::Capabilities {
        self.main.capabilities()
    }

    fn stream(
        &self,
        req: orrery_provider::ModelRequest,
        cancel: CancellationToken,
    ) -> futures_util::stream::BoxStream<
        'static,
        Result<orrery_provider::ModelEvent, orrery_provider::ProviderError>,
    > {
        use futures_util::StreamExt as _;
        let seen: String = req
            .messages
            .iter()
            .flat_map(|m| m.content.iter())
            .filter_map(|b| match b {
                ContentBlock::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        if req.tools.is_empty() || !seen.contains("split the work") {
            if self.child_hangs {
                return futures_util::stream::pending().boxed();
            }
            return self.child.stream(req, cancel);
        }
        if seen.contains("[sub-1 finished") {
            return self.read.stream(req, cancel);
        }
        let (gate, inner) = (
            std::sync::Arc::clone(&self.main_gate),
            self.main.stream(req, cancel),
        );
        futures_util::stream::once(async move {
            let _ = gate.acquire().await;
            inner
        })
        .flatten()
        .boxed()
    }

    fn counter(&self) -> std::sync::Arc<dyn orrery_provider::TokenCounter> {
        self.main.counter()
    }

    fn auth(&self) -> std::sync::Arc<dyn orrery_provider::ProviderAuth> {
        self.main.auth()
    }
}

fn outlive(
    dir: &Path,
    session: SessionChoice,
    child_hangs: bool,
) -> (
    std::sync::Arc<Harness>,
    std::sync::Arc<tokio::sync::Semaphore>,
) {
    let gate = std::sync::Arc::new(tokio::sync::Semaphore::new(0));
    let provider = std::sync::Arc::new(Outlive {
        child_hangs,
        main_gate: std::sync::Arc::clone(&gate),
        main: said(dir, "main.jsonl", "sub-1 is on it; it reports back."),
        read: said(dir, "read.jsonl", "sub-1 reported: all found."),
        child: said(dir, "child.jsonl", "Found it all."),
    });
    let mut config = ResolvedConfig::fixture(dir, Vec::<PathBuf>::new());
    config.provider = orrery_harness::ProviderChoice::Custom(provider);
    config.session = session;
    (
        std::sync::Arc::new(Harness::build(config).expect("builds")),
        gate,
    )
}

/// Main's run ended while its sub-agent worked on (decision 0032), then the
/// person quit. The quit records the tree `closed` — a second stop of the
/// run, after its `completed` — and `--continue` carries the agent on with
/// main idle: main is not re-run, and the agent's report starts main's next
/// run, as it would have.
/// Main's run, ended, with `sub-1` (owned by `keeper`) still working.
fn left_working(dir: &Path) -> std::sync::Arc<Harness> {
    let (first, gate) = outlive(dir, SessionChoice::New, true);
    let run = {
        let h = std::sync::Arc::clone(&first);
        first.handle().spawn(async move {
            h.run(UserInput::text("split the work"), CancellationToken::new())
                .await
                .expect("a stop")
        })
    };
    let ctx =
        orrery_ext_api::offer::ExtCtx::new(first.offers().clone(), "keeper", serde_json::json!({}));
    first.block_on(async {
        for _ in 0..300 {
            if !first.agents().list().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        ctx.agents_handle()
            .get()
            .expect("a tree")
            .spawn(
                "main",
                orrery_ext_api::offer::SpawnRequest {
                    task: "sub-1's task".into(),
                    ..orrery_ext_api::offer::SpawnRequest::default()
                },
            )
            .await
            .expect("spawned");
    });
    gate.add_permits(8);
    let stop = first.block_on(run).unwrap();
    assert!(
        matches!(stop, RunStop::Completed { .. }),
        "main's run ended: {stop:?}"
    );
    assert!(
        first.agents().is_busy("sub-1"),
        "and its agent works on: {:?}",
        first.agents().list()
    );
    first
}

#[test]
fn agents_that_outlived_mains_run_are_continued_and_report_to_main() {
    let dir = tempfile::tempdir().unwrap();
    let first = left_working(dir.path());
    let session = first.session();
    assert!(first.close(), "a tree was going");
    first.block_on(first.recorder().flush());
    assert_eq!(
        stops(&first),
        ["completed", "closed"],
        "main's end, then the tree's"
    );
    drop(first);

    let (again, gate) = outlive(dir.path(), SessionChoice::Continue, false);
    gate.add_permits(8);
    orrery_ext_api::offer::ExtCtx::new(again.offers().clone(), "keeper", serde_json::json!({}))
        .lifecycle(std::sync::Arc::new(Keeper))
        .unwrap()
        .keep();
    assert_eq!(again.session(), session);
    assert_eq!(
        again.interrupted(),
        None,
        "main had finished: it is not re-run"
    );
    let (wakes_tx, mut wakes) = tokio::sync::mpsc::unbounded_channel();
    again
        .agents()
        .set_main_waker(std::sync::Arc::new(move |w: &orrery_agents::Wake| {
            wakes_tx.send(w.clone()).is_ok()
        }));
    assert!(
        again.block_on(again.continue_agents(|_| false)),
        "its agents are put back"
    );
    assert!(!again.block_on(again.continue_agents(|_| false)), "once");

    // The report reaches idle main: the host starts main's next run with it.
    let wake = again
        .block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(20), wakes.recv()).await
        })
        .expect("the agent reported")
        .expect("a wake");
    assert_eq!(wake.from, "sub-1");
    let stop = again
        .block_on(again.run(UserInput::text(wake.text), CancellationToken::new()))
        .unwrap();
    assert!(
        matches!(&stop, RunStop::Completed { text, .. } if text.contains("sub-1 reported")),
        "{stop:?}"
    );

    let store = again.store().clone();
    let branch = again
        .block_on(store.entries(session, None))
        .unwrap()
        .into_iter()
        .find_map(|e| match e.kind {
            EntryKind::AgentSpawned { id, branch, .. } if id == "sub-1" => Some(branch),
            _ => None,
        })
        .expect("sub-1 was recorded");
    let child = again.block_on(store.turns(branch)).unwrap();
    assert!(
        child.iter().any(
            |r| matches!(&r.kind, TurnKind::User { input, .. } if input.text.contains(CONTINUE_NOTE))
        ),
        "the agent was told it was resumed"
    );
}

/// A quit with main idle and nothing working records nothing to continue.
#[test]
fn a_quit_with_nothing_working_closes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (first, gate) = outlive(dir.path(), SessionChoice::New, true);
    gate.add_permits(8);
    let stop = first
        .block_on(first.run(UserInput::text("split the work"), CancellationToken::new()))
        .unwrap();
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    assert!(!first.close(), "nothing was going");
    first.block_on(first.recorder().flush());
    assert_eq!(stops(&first), ["completed"]);
    drop(first);
    let (again, _) = outlive(dir.path(), SessionChoice::Continue, false);
    assert_eq!(again.interrupted(), None);
    assert!(
        !again.block_on(again.continue_agents(|_| true)),
        "nothing to continue"
    );
}

/// The same, killed rather than quit (`run -p` killed while it waited for
/// its agents): no quit wrote the tree's end, and the log ends with the
/// agent working — cut off all the same.
#[test]
fn agents_left_working_by_a_crash_are_continued() {
    let dir = tempfile::tempdir().unwrap();
    let first = left_working(dir.path());
    first.block_on(first.recorder().flush());
    assert_eq!(stops(&first), ["completed"], "no quit ran");
    drop(first);
    let (again, gate) = outlive(dir.path(), SessionChoice::Continue, false);
    gate.add_permits(8);
    assert_eq!(again.interrupted(), None);
    let plan = again
        .block_on(orrery_harness::resume::plan(
            again.store(),
            again.session(),
            again.branch(),
        ))
        .unwrap();
    assert!(plan.outlived);
    assert_eq!(
        plan.agents
            .iter()
            .map(|a| (a.id.as_str(), a.status.as_str()))
            .collect::<Vec<_>>(),
        [("sub-1", "busy")]
    );
}
