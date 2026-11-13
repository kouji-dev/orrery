//! Plan 35 part B (decision 0034): every sub-agent case, through the harness
//! as the binary builds it, over a scripted fixture model.
//!
//! One test per case of plan 35's table that no other test already covers;
//! `docs/reference/sub-agent-scenarios.md` maps every case to its test,
//! here or elsewhere. The model is scripted by **who asks**: a brief call
//! (the one request made without tools), a sub-agent (its system prompt ends
//! with core's exit section), or main. Each case says what that one does on
//! each pass, and may hold a pass at a gate until the test lets it go.
//!
//! Written against decision 0034: a spawn returns at once, one entry per
//! task; briefs are written in the background, retried once, then fall back
//! to the plain task; a partial spawn is `ok`.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use orrery_agents::{AgentEvent, Wake};
use orrery_ext_provider_fixture::FixtureProvider;
use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{
    AgentStatus, ContentBlock, Message, MessageRole, Outcome, RunStop, TaskKind, TaskState,
    UserInput,
};
use orrery_provider::{
    Capabilities, ModelEvent, ModelRequest, Provider, ProviderAuth, ProviderError, TokenCounter,
};
use orrery_session::TurnKind;
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

// --- the scripted model ------------------------------------------------------

/// Who a request is from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Who {
    /// A brief call: the request's last message (the task it briefs for).
    Brief(String),
    /// A sub-agent: its first message (its brief and task, or its task).
    Child(String),
    /// The main agent.
    Main,
}

impl Who {
    fn is_brief_for(&self, marker: &str) -> bool {
        matches!(self, Who::Brief(t) if t.contains(marker))
    }

    fn is_child_for(&self, marker: &str) -> bool {
        matches!(self, Who::Child(t) if t.contains(marker))
    }
}

/// One request, as the script sees it.
#[derive(Clone, Debug)]
struct Ask {
    who: Who,
    /// How many requests the same `who` made before this one.
    nth: usize,
    /// Every text and tool result the request carries, in order.
    seen: String,
    /// The text of its last message.
    last: String,
    /// Its last message is a tool result.
    after_tool: bool,
}

/// What the model does on one pass.
#[derive(Clone, Debug)]
enum Say {
    /// Prose, and the turn ends.
    Text(String),
    /// One tool call.
    Call(&'static str, Value),
    /// Thinking and no text: what the third brief of session `01a0e974`
    /// came back as (1292 output tokens, no visible text).
    Empty,
    /// The provider refuses the request.
    Fail(&'static str),
    /// One tool call that costs a dollar.
    Spend(&'static str, Value),
}

struct Reply {
    say: Say,
    gate: Option<Arc<Semaphore>>,
}

fn say(s: Say) -> Reply {
    Reply { say: s, gate: None }
}

fn text(t: &str) -> Reply {
    say(Say::Text(t.to_owned()))
}

fn call(tool: &'static str, input: Value) -> Reply {
    say(Say::Call(tool, input))
}

impl Reply {
    /// Held until `gate` lets one through (or the pass is cancelled).
    fn at(mut self, gate: &Arc<Semaphore>) -> Self {
        self.gate = Some(Arc::clone(gate));
        self
    }
}

type Route = Box<dyn Fn(&Ask) -> Reply + Send + Sync>;

struct Script {
    route: Route,
    asks: Mutex<Vec<Ask>>,
    calls: AtomicUsize,
    shape: FixtureProvider,
}

impl Script {
    fn asks(&self) -> Vec<Ask> {
        self.asks.lock().clone()
    }

    fn asked(&self, pick: impl Fn(&Who) -> bool) -> Vec<Ask> {
        self.asks().into_iter().filter(|a| pick(&a.who)).collect()
    }
}

fn block_text(b: &ContentBlock) -> Option<String> {
    match b {
        ContentBlock::Text { text } => Some(text.clone()),
        ContentBlock::ToolResult { outcome, .. } => Some(outcome_text(outcome)),
        _ => None,
    }
}

fn message_text(m: &Message) -> String {
    m.content
        .iter()
        .filter_map(block_text)
        .collect::<Vec<_>>()
        .join("\n")
}

fn outcome_text(o: &Outcome) -> String {
    match o {
        Outcome::Ok {
            value: Some(Value::String(s)),
            ..
        } => s.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

impl Provider for Script {
    fn id(&self) -> &str {
        "fixture"
    }

    fn capabilities(&self) -> &Capabilities {
        self.shape.capabilities()
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let messages: &[Message] = &req.messages;
        let who = if req.tools.is_empty() {
            Who::Brief(messages.last().map(message_text).unwrap_or_default())
        } else if req
            .system
            .as_deref()
            .is_some_and(|s| s.contains(orrery_agents::budget::EXIT_SECTION))
        {
            Who::Child(messages.first().map(message_text).unwrap_or_default())
        } else {
            Who::Main
        };
        let last = messages.last();
        let ask = {
            let mut asks = self.asks.lock();
            let ask = Ask {
                nth: asks.iter().filter(|a| a.who == who).count(),
                who,
                seen: messages
                    .iter()
                    .map(message_text)
                    .collect::<Vec<_>>()
                    .join("\n"),
                last: last.map(message_text).unwrap_or_default(),
                after_tool: last.is_some_and(|m| {
                    m.role == MessageRole::User
                        && m.content
                            .iter()
                            .any(|b| matches!(b, ContentBlock::ToolResult { .. }))
                }),
            };
            asks.push(ask.clone());
            ask
        };
        let reply = (self.route)(&ask);
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        let items = futures_util::stream::iter(events(reply.say, n));
        match reply.gate {
            None => items.boxed(),
            Some(gate) => futures_util::stream::once(async move {
                tokio::select! {
                    p = gate.acquire() => { if let Ok(p) = p { p.forget(); } }
                    () = cancel.cancelled() => {}
                }
                items
            })
            .flatten()
            .boxed(),
        }
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        self.shape.counter()
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        self.shape.auth()
    }
}

fn events(say: Say, n: usize) -> Vec<Result<ModelEvent, ProviderError>> {
    let ev = |v: Value| Ok(serde_json::from_value::<ModelEvent>(v).expect("a model event"));
    let started = ev(json!({ "t": "started", "id": format!("msg_{n}") }));
    match say {
        Say::Text(t) => vec![
            started,
            ev(json!({ "t": "text-delta", "text": t })),
            ev(json!({ "t": "done", "stop": "end-turn" })),
        ],
        Say::Call(tool, input) => {
            let id = format!("0192f3a0-0000-7000-8000-{n:012x}");
            vec![
                started,
                ev(json!({ "t": "tool-use-start", "call": id, "name": tool })),
                ev(
                    json!({ "t": "tool-use-delta", "call": id, "json_fragment": input.to_string() }),
                ),
                ev(json!({ "t": "tool-use-end", "call": id })),
                ev(json!({ "t": "done", "stop": "tool-use" })),
            ]
        }
        Say::Empty => vec![
            started,
            ev(
                json!({ "t": "thinking-delta", "text": "The brief should say what done looks like." }),
            ),
            ev(
                json!({ "t": "usage", "usage": { "input_tokens": 900, "output_tokens": 1292, "cache_hits": 0 } }),
            ),
            ev(json!({ "t": "done", "stop": "end-turn" })),
        ],
        Say::Fail(why) => vec![Err(ProviderError::BadRequest(why.to_owned()))],
        Say::Spend(tool, input) => {
            let mut out = events(Say::Call(tool, input), n);
            out.insert(
                1,
                ev(json!({ "t": "usage", "usage": { "input_tokens": 10, "output_tokens": 10, "cache_hits": 0, "micro_usd": 1_000_000 } })),
            );
            out
        }
    }
}

// --- the harness around it ---------------------------------------------------

struct Scene {
    _dir: tempfile::TempDir,
    h: Arc<Harness>,
    script: Arc<Script>,
    wakes: tokio::sync::mpsc::UnboundedReceiver<Wake>,
}

fn scene(
    route: impl Fn(&Ask) -> Reply + Send + Sync + 'static,
    tweak: impl FnOnce(&mut ResolvedConfig),
) -> Scene {
    let dir = tempfile::tempdir().unwrap();
    let script = Arc::new(Script {
        route: Box::new(route),
        asks: Mutex::new(Vec::new()),
        calls: AtomicUsize::new(0),
        shape: common::fixture("text-turn.jsonl"),
    });
    let mut config = ResolvedConfig::fixture(dir.path(), Vec::<PathBuf>::new());
    config.state_dir = dir.path().join(".state");
    config.provider = orrery_harness::ProviderChoice::Custom(script.clone());
    tweak(&mut config);
    let h = Arc::new(Harness::build(config).expect("builds"));
    let (tx, wakes) = tokio::sync::mpsc::unbounded_channel();
    h.agents()
        .set_main_waker(Arc::new(move |w: &Wake| tx.send(w.clone()).is_ok()));
    Scene {
        _dir: dir,
        h,
        script,
        wakes,
    }
}

/// A main run, which must end within `secs`.
fn run_within(h: &Arc<Harness>, input: &str, secs: u64, why: &str) -> RunStop {
    h.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(secs),
            h.run(UserInput::text(input), CancellationToken::new()),
        )
        .await
    })
    .unwrap_or_else(|_| panic!("main's run did not end within {secs}s: {why}"))
    .expect("a stop")
}

fn run(h: &Arc<Harness>, input: &str) -> RunStop {
    run_within(h, input, 30, "it should end on its own")
}

fn completed(stop: &RunStop) -> &str {
    match stop {
        RunStop::Completed { text, .. } => text,
        other => panic!("the run did not complete: {other:?}"),
    }
}

/// Poll `ok` until it holds, or fail naming `what`.
fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ok() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "timed out waiting for: {what}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Act as the host does: each report that wakes an idle main starts its
/// next run, until every sub-agent has reported and main has answered.
/// Returns what main said in each run.
fn settle(s: &mut Scene) -> Vec<String> {
    let mut said = Vec::new();
    let started = Instant::now();
    while s.h.agents().has_background() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the sub-agents never all reported"
        );
        let wake = s.h.block_on(async {
            tokio::time::timeout(Duration::from_millis(200), s.wakes.recv()).await
        });
        if let Ok(Some(wake)) = wake {
            said.push(completed(&run(&s.h, &wake.text)).to_owned());
        }
    }
    said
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

/// The last result main's `tool` call got: whether it was `ok`, and its text.
fn result_of(h: &Harness, tool: &str) -> (bool, String) {
    main_rows(h)
        .into_iter()
        .rev()
        .find_map(|k| match k {
            TurnKind::ToolResult { r#ref, outcome, .. } if r#ref.name == tool => Some((
                matches!(outcome, Outcome::Ok { .. }),
                outcome_text(&outcome),
            )),
            _ => None,
        })
        .unwrap_or_else(|| panic!("main never got a `{tool}` result"))
}

/// What reached main as its own input, from any source.
fn main_inputs(h: &Harness) -> Vec<String> {
    main_rows(h)
        .into_iter()
        .filter_map(|k| match k {
            TurnKind::User { input, .. } => Some(input.text),
            _ => None,
        })
        .collect()
}

/// An agent as it was spawned, and its branch — from the tree's log, so it
/// is there after the tree has ended.
fn spawned(h: &Harness, id: &str) -> Option<(orrery_proto::AgentInfo, orrery_proto::BranchId)> {
    h.agents().log().into_iter().find_map(|e| match e {
        AgentEvent::Spawned { info, branch, .. } if info.id == id => Some((info, branch)),
        _ => None,
    })
}

/// The first input of an agent's own branch: what it started from.
fn first_input(h: &Harness, id: &str) -> String {
    let (_, branch) = spawned(h, id).unwrap_or_else(|| panic!("{id} was spawned"));
    h.block_on(h.store().turns(branch))
        .unwrap()
        .into_iter()
        .find_map(|r| match r.kind {
            TurnKind::User { input, .. } => Some(input.text),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{id}'s branch has an input"))
}

/// The result an agent's own `tool` call got, from its branch.
fn result_on(h: &Harness, id: &str, tool: &str) -> Option<(bool, String)> {
    let (_, branch) = spawned(h, id)?;
    h.block_on(h.store().turns(branch))
        .ok()?
        .into_iter()
        .rev()
        .find_map(|r| match r.kind {
            TurnKind::ToolResult { r#ref, outcome, .. } if r#ref.name == tool => Some((
                matches!(outcome, Outcome::Ok { .. }),
                outcome_text(&outcome),
            )),
            _ => None,
        })
}

// --- the three tasks of session 01a0e974 ---------------------------------------

const PROMPT: &str = "Run three sub-agents: a random colour, the time, Fibonacci in JS.";
const TASKS: [&str; 3] = [
    "Pick a random colour and give its hex code.",
    "Tell the current time.",
    "Write the first 10 Fibonacci numbers in JavaScript.",
];
const MARKERS: [&str; 3] = ["colour", "time", "Fibonacci"];
const FOUND: [&str; 3] = ["Teal, #008080.", "It is 14:02.", "0 1 1 2 3 5 8 13 21 34"];
const STARTED: &str = "Started three sub-agents; they report back on their own.";
const RELAY: &str = "Here is what came back.";

fn found_for(first: &str) -> &'static str {
    MARKERS
        .iter()
        .position(|m| first.contains(m))
        .map_or("done", |i| FOUND[i])
}

/// Main spawns `tasks` when the person asks, answers `STARTED` to the spawn
/// result, and relays every report.
fn main_spawning(a: &Ask, tasks: &[&str]) -> Reply {
    if a.after_tool {
        text(STARTED)
    } else if a.last.contains(" finished") {
        text(RELAY)
    } else {
        call("spawn_agents", json!({ "tasks": tasks }))
    }
}

// --- Spawning ------------------------------------------------------------------

/// Decision 0034 §1, the case of session `01a0e974`, end to end: three
/// tasks in one call. The call returns while no brief is written yet, one
/// started id per task; each agent is `writing its brief` until it is; then
/// each runs, reports on its own, and each report reaches main once. (The
/// briefs' side of it: `briefs.rs`.)
#[test]
fn several_tasks_in_one_call_start_at_once_and_each_reports() {
    let briefs = Arc::new(Semaphore::new(0));
    let gate = Arc::clone(&briefs);
    let mut s = scene(
        move |a| match &a.who {
            Who::Main => main_spawning(a, &TASKS),
            Who::Brief(task) => {
                text(&format!("Brief: {task}. Report the answer in one line.")).at(&gate)
            }
            Who::Child(first) => text(found_for(first)),
        },
        |_| {},
    );

    let first = run_within(
        &s.h,
        PROMPT,
        10,
        "the spawn waited for the briefs (decision 0034 §1)",
    );
    assert_eq!(completed(&first), STARTED);
    let (ok, said) = result_of(&s.h, "spawn_agents");
    assert!(ok, "{said}");
    for id in ["sub-1", "sub-2", "sub-3"] {
        assert!(
            said.contains(id),
            "one entry per task, `{id}` among them: {said}"
        );
        assert!(s.h.agents().get(id).is_some(), "{id} is in the tree");
    }
    assert!(
        said.contains("started"),
        "each entry says it started: {said}"
    );

    // All three briefs are in flight together, and until its brief is
    // written each agent says so.
    until("three briefs asked for at once", || {
        s.script.asked(|w| matches!(w, Who::Brief(_))).len() == 3
    });
    for id in ["sub-1", "sub-2", "sub-3"] {
        let state = s.h.agents().get(id).map(|a| a.status);
        assert!(
            matches!(&state, Some(AgentStatus::Busy { task }) if task == orrery_agents::BRIEFING),
            "{id} is `writing its brief`: {state:?}"
        );
    }
    assert!(
        s.script.asked(|w| matches!(w, Who::Child(_))).is_empty(),
        "no agent runs before its brief"
    );

    briefs.add_permits(3);
    let relayed = settle(&mut s);
    assert!(
        !relayed.is_empty() && relayed.iter().all(|r| r == RELAY),
        "{relayed:?}"
    );
    let inputs = main_inputs(&s.h).join("\n");
    for id in ["sub-1", "sub-2", "sub-3"] {
        let reports = inputs.matches(&format!("[{id} finished")).count();
        assert_eq!(reports, 1, "{id}'s report reached main once: {inputs}");
    }
    for found in FOUND {
        assert!(inputs.contains(found), "main read `{found}`: {inputs}");
    }
    assert!(!s.h.agents().in_run(), "the tree ended with them");
}

/// Decision 0034 §1 and §4: a task over a limit is refused, the others
/// start, and the result is `ok`, listing each — the model never has to
/// guess which ran. A refused task takes no id.
#[test]
fn a_partial_refusal_is_ok_and_lists_each_task() {
    let mut s = scene(
        move |a| match &a.who {
            Who::Main => main_spawning(a, &TASKS),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(first) => text(found_for(first)),
        },
        |c| c.tree.max_children = 2,
    );
    completed(&run(&s.h, PROMPT));
    let (ok, said) = result_of(&s.h, "spawn_agents");
    assert!(ok, "a partial spawn is a result, not a failure: {said}");
    assert!(said.contains("sub-1") && said.contains("sub-2"), "{said}");
    assert!(
        said.contains("refused") && said.contains("tree.maxChildren"),
        "the refused task says why: {said}"
    );
    assert!(
        !said.contains("sub-3") && s.h.agents().get("sub-3").is_none(),
        "an id only for a started agent: {said}"
    );
    settle(&mut s);
}

/// `[tree] maxAgents` counts the whole run, main included: past it a task
/// is refused naming the key, the rest start.
#[test]
fn max_agents_counts_the_whole_run() {
    let mut s = scene(
        move |a| match &a.who {
            Who::Main => main_spawning(a, &TASKS),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(first) => text(found_for(first)),
        },
        |c| c.tree.max_agents = 3,
    );
    completed(&run(&s.h, PROMPT));
    let (ok, said) = result_of(&s.h, "spawn_agents");
    assert!(ok, "{said}");
    assert!(said.contains("sub-1") && said.contains("sub-2"), "{said}");
    assert!(
        said.contains("tree.maxAgents"),
        "the third is refused naming the key: {said}"
    );
    assert!(s.h.agents().get("sub-3").is_none());
    settle(&mut s);
}

/// `[tree] maxConcurrent`: the agents past it wait for a slot — none is
/// refused, none runs before a slot frees, and all of them report.
#[test]
fn max_concurrent_queues_the_rest() {
    let slots = Arc::new(Semaphore::new(0));
    let gate = Arc::clone(&slots);
    let mut s = scene(
        move |a| match &a.who {
            Who::Main => main_spawning(a, &TASKS),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(first) => text(found_for(first)).at(&gate),
        },
        |c| c.tree.max_concurrent = 1,
    );
    completed(&run(&s.h, PROMPT));
    let children = |s: &Scene| s.script.asked(|w| matches!(w, Who::Child(_))).len();
    until("one agent runs", || children(&s) == 1);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(children(&s), 1, "the others wait for the slot");
    slots.add_permits(1);
    until("the next one runs when the slot frees", || {
        children(&s) == 2
    });
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(children(&s), 2);
    slots.add_permits(2);
    settle(&mut s);
    assert_eq!(children(&s), 3, "all three ran, one at a time");
    let inputs = main_inputs(&s.h).join("\n");
    assert!(FOUND.iter().all(|f| inputs.contains(f)), "{inputs}");
}

const OUTER: &str = "Survey the crates, with a helper for the tests.";
const INNER: &str = "Count the test files.";
const INNER_FOUND: &str = "41 test files.";
const OUTER_FOUND: &str = "32 crates; the helper counted 41 test files.";

/// Nested: a sub-agent spawns its own. The inner agent is its child, one
/// level deeper; the outer one's run stays open until the inner one
/// reports, and it reports once, for its whole subtree.
#[test]
fn a_sub_agent_spawns_its_own_and_reports_for_its_subtree() {
    let mut s = scene(
        |a| match &a.who {
            Who::Main => main_spawning(a, &[OUTER]),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(first) if first.contains("Count the test") => text(INNER_FOUND),
            Who::Child(_) if a.seen.contains(INNER_FOUND) => text(OUTER_FOUND),
            Who::Child(_) if a.after_tool => text("Waiting for the helper."),
            Who::Child(_) => call("spawn_agents", json!({ "tasks": [INNER] })),
        },
        |_| {},
    );
    completed(&run(&s.h, "Survey the crates in a sub-agent."));
    settle(&mut s);
    let (inner, _) = spawned(&s.h, "sub-2").expect("the inner agent");
    assert_eq!((inner.parent.as_deref(), inner.depth), (Some("sub-1"), 2));
    let inputs = main_inputs(&s.h).join("\n");
    assert!(inputs.contains(OUTER_FOUND), "{inputs}");
    assert_eq!(
        inputs.matches("[sub-1 finished").count(),
        1,
        "the outer agent reports once, for both: {inputs}"
    );
    assert!(
        !inputs.contains("[sub-2 finished"),
        "the inner report went to its producer, not main: {inputs}"
    );
}

/// Past `[extensions.subagents] max_depth` (default 2) a spawn is refused
/// naming the key; the config value is a cap, so the run stops (decision
/// 0010 §6) and every agent in it ends.
fn too_deep() -> Scene {
    scene(
        |a| match &a.who {
            Who::Main => main_spawning(a, &["Level one: spawn a helper."]),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(_) if a.after_tool => text("Waiting."),
            Who::Child(first) if first.contains("Level one") => call(
                "spawn_agents",
                json!({ "tasks": ["Level two: spawn a helper."] }),
            ),
            Who::Child(_) => call(
                "spawn_agents",
                json!({ "tasks": ["Level three: never runs."] }),
            ),
        },
        |_| {},
    )
}

#[test]
fn nesting_past_max_depth_is_refused_naming_the_key() {
    let s = too_deep();
    completed(&run(&s.h, "Go deep."));
    until("the tree stops", || !s.h.agents().in_run());
    let refused = result_on(&s.h, "sub-2", "spawn_agents");
    assert!(
        refused
            .as_ref()
            .is_some_and(|(ok, why)| !ok && why.contains("extensions.subagents.max_depth")),
        "the refusal names the key: {refused:?}"
    );
    assert!(
        s.script.asked(|w| w.is_child_for("Level three")).is_empty(),
        "nothing past the limit ran"
    );
    assert!(
        s.h.agents().get("sub-3").is_none(),
        "no id for a refused spawn"
    );
    for id in ["sub-1", "sub-2"] {
        assert!(
            matches!(
                s.h.agents().get(id).map(|a| a.status),
                None | Some(AgentStatus::Stopped { .. } | AgentStatus::Idle)
            ),
            "{id} ended with the run"
        );
    }
}

/// Found by this suite: the stop above happens while main is idle — its
/// run ended at the spawn (decision 0032) — so nobody is told. Both agents
/// end `cancelled`, no report wakes main, and the key is named nowhere main
/// reads. Decision 0030 §1 says every agent API ends in an outcome its
/// producer receives.
#[test]
fn a_cap_that_stops_the_tree_while_main_is_idle_tells_main() {
    let mut s = too_deep();
    completed(&run(&s.h, "Go deep."));
    until("the tree stops", || !s.h.agents().in_run());
    let wake =
        s.h.block_on(async { tokio::time::timeout(Duration::from_secs(5), s.wakes.recv()).await });
    let told = matches!(&wake, Ok(Some(w)) if w.text.contains("extensions.subagents.max_depth"))
        || main_inputs(&s.h)
            .iter()
            .any(|i| i.contains("extensions.subagents.max_depth"));
    assert!(told, "main hears why its agents stopped: {wake:?}");
}

// --- Briefs --------------------------------------------------------------------

const REMEMBER: &str = "Our palette is Solarized; the accent is #268bd2.";
const NOTED: &str = "Noted: Solarized, accent #268bd2.";

/// Decision 0034 §3 (0026 §1): the brief is written from the producer's
/// conversation — what the person said in an earlier run, and what main
/// answered, reach the brief request.
#[test]
fn the_brief_is_written_from_the_producers_conversation() {
    let mut s = scene(
        |a| match &a.who {
            Who::Main if a.last.contains("Solarized") => text(NOTED),
            Who::Main => main_spawning(a, &[TASKS[0]]),
            Who::Brief(_) => text("Pick a colour that fits Solarized; report its hex."),
            Who::Child(_) => text(FOUND[0]),
        },
        |_| {},
    );
    assert_eq!(completed(&run(&s.h, REMEMBER)), NOTED);
    completed(&run(&s.h, "Pick a colour for the button in a sub-agent."));
    until("the brief is asked for", || {
        !s.script.asked(|w| w.is_brief_for("colour")).is_empty()
    });
    let brief = s.script.asked(|w| w.is_brief_for("colour")).remove(0);
    assert!(
        brief.seen.contains(REMEMBER),
        "the person's earlier line reaches the brief: {}",
        brief.seen
    );
    assert!(
        brief.seen.contains(NOTED),
        "main's own answer reaches the brief: {}",
        brief.seen
    );
    assert!(
        brief.seen.contains("Pick a colour for the button"),
        "and the request that spawned: {}",
        brief.seen
    );
    settle(&mut s);
    assert!(
        first_input(&s.h, "sub-1").contains("fits Solarized"),
        "the agent starts from the brief"
    );
}

/// Decision 0034 §2, a failed brief *call*: empty, then the provider
/// refuses the retry — the agent is not lost. It starts from its plain
/// task, and its report says `no brief: <why>`. (Empty twice, and the audit
/// record: `briefs.rs`.)
#[test]
fn a_brief_call_that_fails_on_the_retry_falls_back_to_the_plain_task() {
    let mut s = scene(
        |a| match &a.who {
            Who::Main => main_spawning(a, &TASKS),
            Who::Brief(task) if task.contains("Fibonacci") && a.nth == 0 => say(Say::Empty),
            Who::Brief(task) if task.contains("Fibonacci") => {
                say(Say::Fail("the request was malformed"))
            }
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(first) => text(found_for(first)),
        },
        |_| {},
    );
    completed(&run(&s.h, PROMPT));
    let (ok, said) = result_of(&s.h, "spawn_agents");
    assert!(ok && said.contains("sub-3"), "every task started: {said}");
    settle(&mut s);
    assert_eq!(
        s.script.asked(|w| w.is_brief_for("Fibonacci")).len(),
        2,
        "retried once, not more"
    );
    let fib = ["sub-1", "sub-2", "sub-3"]
        .into_iter()
        .find(|id| first_input(&s.h, id).contains("Fibonacci"))
        .expect("the Fibonacci agent ran");
    assert_eq!(
        first_input(&s.h, fib).trim(),
        TASKS[2],
        "it starts from its plain task"
    );
    let inputs = main_inputs(&s.h).join("\n");
    let report = inputs
        .split("\n[")
        .find(|r| r.contains(&format!("{fib} finished")))
        .unwrap_or_else(|| panic!("{fib} reported: {inputs}"));
    assert!(
        report.contains("no brief"),
        "its report says it had no brief, and why: {report}"
    );
    assert!(inputs.contains(FOUND[2]), "and what it found: {inputs}");
}

// --- Reports -------------------------------------------------------------------

/// An explicit `wait_for` from the model: main waits for both, the wait
/// returns each report, and neither is delivered again — no wake, no queued
/// input after the run.
#[test]
fn wait_for_from_the_model_hands_each_report_over_once() {
    let children = Arc::new(Semaphore::new(0));
    let (gate, release) = (Arc::clone(&children), Arc::clone(&children));
    let mut s = scene(
        move |a| match &a.who {
            Who::Main if a.after_tool && a.last.contains("sub-2") && a.last.contains("started") => {
                // Let the children go once main is on its way into the wait.
                let release = Arc::clone(&release);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    release.add_permits(2);
                });
                call("wait_for", json!({ "agents": ["sub-1", "sub-2"] }))
            }
            Who::Main if a.after_tool => text("Both are back: teal, and 14:02."),
            Who::Main => call("spawn_agents", json!({ "tasks": [TASKS[0], TASKS[1]] })),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(first) => text(found_for(first)).at(&gate),
        },
        |_| {},
    );
    let stop = run(&s.h, "I need the colour and the time before I go on.");
    assert_eq!(completed(&stop), "Both are back: teal, and 14:02.");
    let (ok, waited) = result_of(&s.h, "wait_for");
    assert!(
        ok && waited.contains(FOUND[0]) && waited.contains(FOUND[1]),
        "{waited}"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        s.wakes.try_recv().is_err(),
        "nothing wakes main after the wait handed the reports over"
    );
    assert!(!s.h.agents().has_background());
    let inputs = main_inputs(&s.h).join("\n");
    assert!(
        !inputs.contains(" finished"),
        "no report reached main again as input: {inputs}"
    );
    let mains = s.script.asked(|w| *w == Who::Main);
    let last = mains.last().expect("main asked");
    assert_eq!(
        last.seen.matches(FOUND[0]).count(),
        1,
        "main read each report once: {}",
        last.seen
    );
}

// --- Talking -------------------------------------------------------------------

/// Steering: main tells a working sub-agent something with `send_message`
/// (`steer`); the sub-agent reads it at its next step and its report
/// follows it.
#[test]
fn a_steer_reaches_a_working_sub_agent_at_its_next_step() {
    let child = Arc::new(Semaphore::new(0));
    let (gate, release) = (Arc::clone(&child), Arc::clone(&child));
    // The steer waits for the child's first pass, so it lands on a working agent.
    let working = Arc::new(Semaphore::new(0));
    let is_working = Arc::clone(&working);
    let mut s = scene(
        move |a| match &a.who {
            Who::Main if a.after_tool && a.last.contains("started") => call(
                "send_message",
                json!({ "to": "sub-1", "message": "Use vitest, not jest.", "mode": "steer" }),
            )
            .at(&working),
            Who::Main if a.after_tool => {
                release.add_permits(1);
                text(STARTED)
            }
            Who::Main if a.last.contains(" finished") => text(RELAY),
            Who::Main => call(
                "spawn_agents",
                json!({ "tasks": ["Set up the test runner."] }),
            ),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(_) if a.seen.contains("vitest") && a.nth > 0 => text("Set up vitest."),
            Who::Child(_) => {
                is_working.add_permits(1);
                text("Looking at package.json.").at(&gate)
            }
        },
        |_| {},
    );
    completed(&run(&s.h, "Set up tests in a sub-agent."));
    let (ok, sent) = result_of(&s.h, "send_message");
    assert!(ok, "{sent}");
    settle(&mut s);
    let child_asks = s.script.asked(|w| matches!(w, Who::Child(_)));
    assert!(
        child_asks.len() >= 2,
        "the steer gave it a next step: {child_asks:?}"
    );
    assert!(
        child_asks
            .last()
            .is_some_and(|a| a.seen.contains("Use vitest, not jest."))
    );
    assert!(
        main_inputs(&s.h).join("\n").contains("Set up vitest."),
        "its report follows the steer"
    );
}

// --- Leftovers -----------------------------------------------------------------

/// A command that says `tick` about once a second until it is killed.
fn ticking() -> &'static str {
    if cfg!(windows) {
        "for /L %i in (1,1,600) do @(echo tick & ping -n 2 127.0.0.1 > nul)"
    } else {
        "while true; do echo tick; sleep 1; done"
    }
}

/// Decision 0032 §5: a process a sub-agent started and left running is in
/// its report — its id and its log — so the producer can read or stop it;
/// it keeps running until someone does, and the session ending kills it.
#[test]
fn a_process_left_running_is_in_the_report() {
    let mut s = scene(
        |a| match &a.who {
            Who::Main => main_spawning(a, &["Start the file watcher."]),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(_) if a.last.contains("started t") => call(
                "agent_done",
                json!({ "summary": "The watcher is running." }),
            ),
            Who::Child(_) if a.after_tool => text("Done."),
            Who::Child(_) => call("tasks.start", json!({ "command": ticking() })),
        },
        // The default floor asks before a process starts, and nobody answers here.
        |c| c.consent = orrery_policy::ConsentMode::Always,
    );
    completed(&run(&s.h, "Start the watcher in a sub-agent."));
    settle(&mut s);
    let task =
        s.h.tasks()
            .list()
            .into_iter()
            .find(|t| t.kind == TaskKind::Process)
            .expect("the sub-agent started a process");
    assert_eq!(
        task.state,
        TaskState::Running,
        "it keeps running after the agent ended"
    );
    let inputs = main_inputs(&s.h).join("\n");
    assert!(inputs.contains("The watcher is running."), "{inputs}");
    assert!(
        inputs.contains("still running"),
        "the report lists what runs on: {inputs}"
    );
    assert!(inputs.contains(&task.id), "by its id: {inputs}");
    if let Some(log) = &task.log {
        assert!(inputs.contains(log.as_str()), "and its log: {inputs}");
    }
    s.h.close();
    until("the process dies with the session", || {
        s.h.tasks()
            .get(&task.id)
            .is_some_and(|t| t.state != TaskState::Running)
    });
}

/// A sub-agent stopped by its money cap is not woken by a message: woken, it
/// would start over on a whole new budget, again and again.
#[test]
fn an_agent_that_spent_its_budget_is_not_woken_again() {
    let s = scene(
        |a| match &a.who {
            Who::Main if a.after_tool => text(STARTED),
            Who::Main => call(
                "spawn_agents",
                json!({ "tasks": ["Spend it."], "max_usd": 0.5 }),
            ),
            Who::Brief(task) => text(&format!("Brief: {task}")),
            Who::Child(_) => say(Say::Spend("list_agents", json!({}))),
        },
        |_| {},
    );
    completed(&run(&s.h, "Go."));
    until("the agent stops on its cap", || {
        s.h.agents()
            .get("sub-1")
            .is_some_and(|a| !matches!(a.status, orrery_proto::AgentStatus::Busy { .. }))
    });
    let sent = s.h.agents().send(
        "main",
        "sub-1",
        "Try again.",
        orrery_proto::MessageMode::Queue,
    );
    assert!(
        matches!(&sent, Err(orrery_agents::MessageError::Rejected(why)) if why.contains("spent its budget")),
        "{sent:?}"
    );
}
