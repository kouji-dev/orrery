//! Plan 32 part D (decision 0027): the session's tasks, through the harness
//! as the binary builds it. A process task is a real process started through
//! the broker: it outlives a cancelled run, `tasks.stop` and the session
//! ending kill its whole tree, and a continued session reports one that was
//! running as `lost`. Agents are tasks too: Esc on an attached one cancels
//! it and what it started, and stopping the main thread leaves its
//! sub-agents listed, `stopped`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::offer::{Caller, SpawnRequest};
use orrery_harness::resume::SessionChoice;
use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{RunStop, TaskKind, TaskState, UserInput};
use orrery_session::EntryKind;
use tokio_util::sync::CancellationToken;

fn stream(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams")
        .join(name)
}

/// A harness whose model never finishes: a run stays busy until stopped.
fn busy(dir: &Path, session: SessionChoice) -> Arc<Harness> {
    let mut config = ResolvedConfig::fixture(dir, vec![stream("never-ends.jsonl")]);
    config.session = session;
    config.state_dir = dir.join(".state");
    // A shell command is asked by default (decision 0132); these tests are about the process, not the ask.
    config.consent = orrery_policy::ConsentMode::Always;
    Arc::new(Harness::build(config).expect("builds"))
}

/// A command that says `tick` about once a second until it is killed, from
/// a child of the shell: killing only the shell would leave it ticking.
fn ticking() -> &'static str {
    if cfg!(windows) {
        "for /L %i in (1,1,600) do @(echo tick & ping -n 2 127.0.0.1 > nul)"
    } else {
        "while true; do echo tick; sleep 1; done"
    }
}

fn call(h: &Harness, tool: &str, input: serde_json::Value) -> Result<serde_json::Value, String> {
    h.block_on(h.offers().call_tool(&Caller::Person, tool, input))
        .map_err(|e| e.to_string())
}

/// Wait until `id` is in `state`.
fn until(h: &Harness, id: &str, state: TaskState) {
    h.block_on(async {
        for _ in 0..500 {
            if h.tasks().get(id).map(|t| t.state) == Some(state) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{id} never became {state:?}: {:?}", h.tasks().get(id));
    });
}

/// The log's size once it has something in it.
fn log_len(path: &str) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// A killed process tree stops writing: its log does not grow any more.
fn assert_gone(log: &str) {
    std::thread::sleep(Duration::from_millis(500));
    let before = log_len(log);
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(
        log_len(log),
        before,
        "the tree still writes to {log}: it was not killed"
    );
}

fn started(h: &Harness, port: Option<u16>) -> orrery_proto::TaskInfo {
    let mut input = serde_json::json!({ "command": ticking() });
    if let Some(port) = port {
        input["port"] = port.into();
    }
    let said = call(h, "tasks.start", input).expect("started");
    assert!(
        said.as_str().is_some_and(|s| s.starts_with("started t")),
        "{said}"
    );
    let task = h
        .tasks()
        .list()
        .into_iter()
        .rev()
        .find(|t| t.kind == TaskKind::Process)
        .expect("a task");
    let log = task.log.clone().expect("a log");
    h.block_on(async {
        for _ in 0..500 {
            if std::fs::read_to_string(&log).is_ok_and(|l| l.contains("tick")) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("nothing reached {log}");
    });
    task
}

fn entries(h: &Harness) -> Vec<EntryKind> {
    h.block_on(async {
        h.recorder().flush().await;
        h.store().entries(h.session(), None).await
    })
    .unwrap()
    .into_iter()
    .map(|e| e.kind)
    .collect()
}

/// A process task belongs to the session: cancelling the run it was started
/// in does not stop it, and it is no hold — the run ends at once. The
/// session ending kills its tree, recorded `killed`.
#[test]
fn a_process_survives_a_cancelled_run_and_dies_with_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let h = busy(dir.path(), SessionChoice::New);
    let cancel = CancellationToken::new();
    let run = {
        let (h, cancel) = (Arc::clone(&h), cancel.clone());
        h.handle()
            .spawn(async move { h.run(UserInput::text("start the dev server"), cancel).await })
    };
    let task = started(&h, Some(5173));
    assert_eq!(
        (task.state, task.port, task.attached),
        (TaskState::Running, Some(5173), false)
    );
    assert!(task.pid.is_some(), "{task:?}");
    assert_eq!(h.tasks().running_background(), 1, "the status line's count");

    cancel.cancel();
    let stop = h.block_on(run).unwrap().expect("a stop");
    assert!(matches!(stop, RunStop::Cancelled { .. }), "{stop:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        h.tasks().get(&task.id).unwrap().state,
        TaskState::Running,
        "the run's cancel does not reach it"
    );
    let listed = call(&h, "tasks.list", serde_json::json!({})).unwrap();
    assert!(
        listed.as_str().is_some_and(|l| l.contains(&task.id)
            && l.contains("running")
            && l.contains("port 5173")),
        "{listed}"
    );

    h.block_on(h.end_tasks(Duration::from_secs(5)));
    assert_eq!(h.tasks().get(&task.id).unwrap().state, TaskState::Killed);
    assert_gone(task.log.as_deref().unwrap());
    let log = entries(&h);
    assert!(log.iter().any(|e| matches!(e, EntryKind::TaskStarted { id, kind, port: Some(5173), .. } if *id == task.id && kind == "process")));
    assert!(log.iter().any(|e| matches!(e, EntryKind::TaskStatus { id, state, .. } if *id == task.id && state == "killed")));
}

/// `tasks.stop` kills the tree and keeps the row, `stopped`; a second stop
/// says it is not running, and an unknown id names the ones there are. A
/// quit (`Harness::close`) kills what is left.
#[test]
fn tasks_stop_kills_the_tree_and_keeps_the_row() {
    let dir = tempfile::tempdir().unwrap();
    let h = busy(dir.path(), SessionChoice::New);
    let first = started(&h, None);
    let second = started(&h, None);
    let said = call(&h, "tasks.stop", serde_json::json!({ "id": first.id })).unwrap();
    assert!(
        said.as_str()
            .is_some_and(|s| s.starts_with(&format!("stopped {}", first.id))),
        "{said}"
    );
    assert_eq!(h.tasks().get(&first.id).unwrap().state, TaskState::Stopped);
    assert_gone(first.log.as_deref().unwrap());
    let again = call(&h, "tasks.stop", serde_json::json!({ "id": first.id })).unwrap_err();
    assert!(again.contains("not running"), "{again}");
    let unknown = call(&h, "tasks.stop", serde_json::json!({ "id": "t99" })).unwrap_err();
    assert!(unknown.contains(&first.id), "{unknown}");

    h.close();
    assert_eq!(
        h.tasks().get(&second.id).unwrap().state,
        TaskState::Killed,
        "a quit kills what is left"
    );
    h.block_on(h.tasks().settle(Duration::from_secs(5)));
    assert_gone(second.log.as_deref().unwrap());
    assert_eq!(h.tasks().list().len(), 2, "both stay listed");
}

/// A process that was running when the session last went away — a crash:
/// nothing recorded its end — is `lost` in the continued session, recorded
/// so, and never restarted.
#[test]
fn a_process_running_at_a_crash_is_lost_on_resume() {
    let dir = tempfile::tempdir().unwrap();
    let first = busy(dir.path(), SessionChoice::New);
    let session = first.session();
    let task = started(&first, Some(3000));
    first.block_on(first.recorder().flush());
    // No close, no end: the process dies with its job when the harness goes.
    drop(first);

    let again = busy(dir.path(), SessionChoice::Resume(session.to_string()));
    let back = again.tasks().get(&task.id).expect("listed again");
    assert_eq!(back.state, TaskState::Lost, "{back:?}");
    assert_eq!(back.port, Some(3000));
    assert_eq!(again.tasks().running_background(), 0, "nothing restarted");
    let log = entries(&again);
    assert!(log.iter().any(|e| matches!(e, EntryKind::TaskStatus { id, state, .. } if *id == task.id && state == "lost")));
    // A new one does not reuse its id.
    let next = started(&again, None);
    assert_ne!(next.id, task.id);
    again.close();
}

/// Esc on an attached task (decision 0027 §2): the agent the main thread
/// waits on is cancelled with the agent it started, both stay listed,
/// `stopped`, and the attached one is not counted as background.
#[test]
fn esc_on_an_attached_task_stops_it_and_what_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let h = busy(dir.path(), SessionChoice::New);
    let facade = h.offers().agents().expect("core's agent facade");
    let (reviewer, helper) = h.block_on(async {
        let reviewer = facade
            .spawn(
                "main",
                SpawnRequest {
                    task: "review the diff".into(),
                    name: Some("code-reviewer".into()),
                    attached: true,
                    ..SpawnRequest::default()
                },
            )
            .await
            .expect("spawned");
        let helper = facade
            .spawn(
                &reviewer,
                SpawnRequest {
                    task: "read the tests".into(),
                    ..SpawnRequest::default()
                },
            )
            .await
            .expect("spawned");
        (reviewer, helper)
    });
    let of = |agent: &str| {
        h.tasks()
            .list()
            .into_iter()
            .find(|t| t.agent.as_deref() == Some(agent))
            .expect("a task")
    };
    let (r, s) = (of(&reviewer), of(&helper));
    assert!(r.attached && !s.attached, "{r:?} {s:?}");
    assert_eq!(
        h.tasks().running_background(),
        1,
        "only the helper is background"
    );

    assert!(h.cancel_attached(), "an attached task was going");
    until(&h, &r.id, TaskState::Stopped);
    until(&h, &s.id, TaskState::Stopped);
    let joined = h.block_on(facade.join(&reviewer));
    assert!(
        joined.is_ok_and(|j| j.contains("cancelled")),
        "the wait ends, saying so"
    );
    assert_eq!(h.tasks().list().len(), 2, "kept in the session");
}

/// Stopping the main thread stops every sub-agent under it (decision 0027
/// §3): they stay listed, `stopped`, never erased.
#[test]
fn stopping_the_main_thread_stops_its_sub_agents() {
    let dir = tempfile::tempdir().unwrap();
    let h = busy(dir.path(), SessionChoice::New);
    let cancel = CancellationToken::new();
    let run = {
        let (h, cancel) = (Arc::clone(&h), cancel.clone());
        h.handle()
            .spawn(async move { h.run(UserInput::text("split the work"), cancel).await })
    };
    let facade = h.offers().agents().expect("core's agent facade");
    let sub = h.block_on(async {
        for _ in 0..300 {
            if !h.agents().list().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        facade
            .spawn(
                "main",
                SpawnRequest {
                    task: "sub-1's task".into(),
                    ..SpawnRequest::default()
                },
            )
            .await
            .expect("spawned")
    });
    let task = h
        .tasks()
        .list()
        .into_iter()
        .find(|t| t.agent.as_deref() == Some(&sub))
        .expect("a task");
    assert_eq!(
        (task.kind, task.state, task.attached),
        (TaskKind::Agent, TaskState::Running, false)
    );
    cancel.cancel();
    let _ = h.block_on(run);
    until(&h, &task.id, TaskState::Stopped);
    assert!(
        entries(&h).iter().any(|e| matches!(e, EntryKind::TaskStatus { id, state, .. } if *id == task.id && state == "stopped")),
        "recorded"
    );
}

/// Main's first pass waits for the test; any pass whose conversation says
/// `KEEP BUSY` never ends; every other pass answers and ends its turn.
struct Routed {
    text: orrery_ext_provider_fixture::FixtureProvider,
    never: orrery_ext_provider_fixture::FixtureProvider,
    gate: Arc<tokio::sync::Notify>,
    first: std::sync::atomic::AtomicBool,
}

impl orrery_provider::Provider for Routed {
    fn id(&self) -> &str {
        "fixture"
    }

    fn capabilities(&self) -> &orrery_provider::Capabilities {
        self.text.capabilities()
    }

    fn stream(
        &self,
        req: orrery_provider::ModelRequest,
        cancel: CancellationToken,
    ) -> futures_util::stream::BoxStream<
        'static,
        Result<orrery_provider::ModelEvent, orrery_provider::ProviderError>,
    > {
        use futures_util::StreamExt;
        let busy = req.messages.iter().any(|m| {
            m.content
                .iter()
                .any(|b| matches!(b, orrery_proto::ContentBlock::Text { text } if text.contains("KEEP BUSY")))
        });
        if busy {
            return self.never.stream(req, cancel);
        }
        let stream = self.text.stream(req, cancel);
        if self.first.swap(false, std::sync::atomic::Ordering::SeqCst) {
            let gate = Arc::clone(&self.gate);
            return futures_util::stream::once(async move {
                gate.notified().await;
                stream
            })
            .flatten()
            .boxed();
        }
        stream
    }

    fn counter(&self) -> Arc<dyn orrery_provider::TokenCounter> {
        self.text.counter()
    }

    fn auth(&self) -> Arc<dyn orrery_provider::ProviderAuth> {
        self.text.auth()
    }
}

/// Stopping a producer's only sub-agent from `/tasks` wakes the producer:
/// main's run ended without waiting on its child (decision 0032 §1), and
/// the stop is reported to it like any end — as the input of its next run,
/// saying who stopped it.
#[test]
fn stopping_the_only_sub_agent_wakes_its_producer() {
    let dir = tempfile::tempdir().unwrap();
    let load = |n: &str| orrery_ext_provider_fixture::FixtureProvider::load(&stream(n)).unwrap();
    let gate = Arc::new(tokio::sync::Notify::new());
    let mut config = ResolvedConfig::fixture(dir.path(), vec![stream("text-turn.jsonl")]);
    config.state_dir = dir.path().join(".state");
    config.provider = orrery_harness::ProviderChoice::Custom(Arc::new(Routed {
        text: load("text-turn.jsonl"),
        never: load("never-ends.jsonl"),
        gate: Arc::clone(&gate),
        first: std::sync::atomic::AtomicBool::new(true),
    }));
    let h = Arc::new(Harness::build(config).expect("builds"));
    let (wakes_tx, mut wakes) = tokio::sync::mpsc::unbounded_channel();
    h.agents()
        .set_main_waker(Arc::new(move |w: &orrery_agents::Wake| {
            wakes_tx.send(w.clone()).is_ok()
        }));
    let run = {
        let h = Arc::clone(&h);
        h.handle().spawn(async move {
            h.run(UserInput::text("split the work"), CancellationToken::new())
                .await
        })
    };
    let facade = h.offers().agents().expect("core's agent facade");
    let sub = h.block_on(async {
        for _ in 0..300 {
            if !h.agents().list().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        facade
            .spawn(
                "main",
                SpawnRequest {
                    task: "KEEP BUSY: watch the build".into(),
                    ..SpawnRequest::default()
                },
            )
            .await
            .expect("spawned")
    });
    // The producer answers; its run ends without waiting on its child.
    gate.notify_one();
    let stop = h
        .block_on(async { tokio::time::timeout(Duration::from_secs(10), run).await })
        .expect("main's run ends while its child works")
        .unwrap()
        .expect("a stop");
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    assert!(h.agents().is_busy(&sub), "the child works on");
    let task = h
        .tasks()
        .list()
        .into_iter()
        .find(|t| t.agent.as_deref() == Some(&sub))
        .expect("a task");
    call(&h, "tasks.stop", serde_json::json!({ "id": task.id })).expect("stopped");
    let wake = h
        .block_on(async { tokio::time::timeout(Duration::from_secs(10), wakes.recv()).await })
        .expect("the stop wakes the producer")
        .expect("a wake");
    assert_eq!(wake.headline, format!("{sub} finished · cancelled"));
    assert_eq!(h.tasks().get(&task.id).unwrap().state, TaskState::Stopped);
}
