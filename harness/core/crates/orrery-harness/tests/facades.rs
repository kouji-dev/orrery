//! Plan 40 W3.3: the host facades an extension calls, over a real kernel,
//! store and agent tree. The model is the fixture provider: no network.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::{Rig, TestHost, fixture, registry};
use orrery_ext_api::offer::ExtRegistry;
use orrery_ext_api::wire::{
    CallAt, Fallback, ModelCallParams, ModelRef, NotifyLevel, RunSendParams, SessionAppendParams, SessionReadParams,
    Shown, TimerSetParams, UiHideParams, UiNotifyParams, UiShowParams, UiStatusParams,
};
use orrery_harness::facades::{FacadeDeps, Ports, RunPort, TimerHost, UiPort};
use orrery_kernel::{Inbox, Kernel, KernelConfig};
use orrery_proto::{BranchId, InputSource, Message, SendResult, SendTarget, TurnId, UserInput};
use parking_lot::Mutex;

const EXT: &str = "notes";

struct Setup {
    rig: Rig,
    offers: Arc<ExtRegistry>,
    ports: Arc<Ports>,
    provider_id: String,
}

async fn setup(tune: impl FnOnce(&mut FacadeDeps)) -> Setup {
    let rig = Rig::open().await;
    let provider: Arc<dyn orrery_provider::Provider> = Arc::new(fixture("text-turn.jsonl"));
    let kernel = Arc::new(Kernel::new(
        rig.store.clone(),
        provider.clone(),
        Arc::new(registry(TestHost::echoing())),
        KernelConfig { model: "main-model".into(), ..KernelConfig::default() },
    ));
    let agents = orrery_agents::Agents::new(kernel.clone(), rig.store.clone(), orrery_agents::AgentLimits::default());
    let recorder =
        orrery_harness::resume::Recorder::spawn(rig.store.clone(), rig.session, &tokio::runtime::Handle::current());
    let offers = ExtRegistry::new();
    offers.set_config(EXT, serde_json::json!({ "model": "fixture:cheap" }));
    let mut deps = FacadeDeps {
        kernel,
        provider: provider.clone(),
        store: rig.store.clone(),
        agents,
        conversation: Arc::new(parking_lot::RwLock::new((rig.session, rig.branch))),
        recorder,
        hides: Arc::new(orrery_tools::Hides::new()),
        limits: orrery_config::Limits::default(),
        max_usd: BTreeMap::new(),
        role_models: BTreeMap::new(),
        named_models: BTreeMap::new(),
        audit: orrery_audit::null(),
        window_of: None,
        placements: orrery_config::Placements::default(),
        policy: None,
    };
    tune(&mut deps);
    let ports = orrery_harness::facades::install(&offers, deps);
    Setup { rig, offers, ports, provider_id: provider.id().to_owned() }
}

fn ask(text: &str) -> ModelCallParams {
    ModelCallParams::new(vec![Message::text(orrery_proto::MessageRole::User, text)])
}

#[tokio::test]
async fn a_model_call_answers_with_the_callers_model() {
    let s = setup(|_| {}).await;
    let reply = s.offers.model_facade().unwrap().complete(EXT, None, ask("hi")).await.unwrap();
    assert_eq!(reply.model, format!("{}:main-model", s.provider_id));
    assert!(reply.fell_back.is_none());
    assert!(!reply.events.is_empty(), "the fixture's events come back collected");
}

#[tokio::test]
async fn a_model_the_manifest_does_not_name_falls_back_or_fails() {
    let s = setup(|_| {}).await;
    let facade = s.offers.model_facade().unwrap();
    let mut params = ask("hi");
    params.model = ModelRef::Named("other:big".into());
    let reply = facade.complete(EXT, None, params.clone()).await.unwrap();
    assert_eq!(reply.model, format!("{}:main-model", s.provider_id));
    assert!(reply.fell_back.unwrap().contains("[requires] model"));

    params.fallback = Fallback::Fail;
    let refused = facade.complete(EXT, None, params).await.unwrap_err();
    assert!(refused.contains("[requires] model"), "{refused}");
}

#[tokio::test]
async fn a_config_model_is_the_extensions_own_setting() {
    let s = setup(|_| {}).await;
    let mut params = ask("hi");
    params.model = ModelRef::Config("model".into());
    let reply = s.offers.model_facade().unwrap().complete(EXT, None, params).await.unwrap();
    assert_eq!(reply.model, "fixture:cheap");
}

#[tokio::test]
async fn model_calls_are_capped_per_turn() {
    let s = setup(|d| d.limits.model_calls = 1).await;
    let facade = s.offers.model_facade().unwrap();
    let at = CallAt::new(s.rig.session, s.rig.branch, "main").in_turn(TurnId::new());
    facade.complete(EXT, Some(&at), ask("one")).await.unwrap();
    let refused = facade.complete(EXT, Some(&at), ask("two")).await.unwrap_err();
    assert!(refused.contains("limits.modelCalls"), "{refused}");
    // A new turn counts again.
    let next = CallAt::new(s.rig.session, s.rig.branch, "main").in_turn(TurnId::new());
    facade.complete(EXT, Some(&next), ask("three")).await.unwrap();
}

#[tokio::test]
async fn spend_with_no_run_paying_stops_at_max_usd() {
    let s = setup(|d| {
        d.max_usd.insert(EXT.into(), 0);
    })
    .await;
    let refused = s.offers.model_facade().unwrap().complete(EXT, None, ask("hi")).await.unwrap_err();
    assert!(refused.contains(&format!("extensions.{EXT}.maxUsd")), "{refused}");
}

#[tokio::test]
async fn an_appended_message_is_what_the_model_reads_next() {
    let s = setup(|_| {}).await;
    let session = s.offers.session_facade().unwrap();
    let entry = session.append(EXT, SessionAppendParams::new("branch is main")).await.unwrap();
    assert!(!entry.is_empty());
    assert!(s.rig.materialised().await.contains("[ext:notes] branch is main"));

    let read = SessionReadParams { grade: None, branch: s.rig.branch, after: None, limit: None };
    let page = session.read(EXT, read).await.unwrap();
    assert_eq!(page.messages.len(), 1);
    assert!(page.next.is_none());
}

#[tokio::test]
async fn reading_a_branch_that_is_not_its_own_is_refused() {
    let s = setup(|_| {}).await;
    let read = SessionReadParams { grade: None, branch: BranchId::new(), after: None, limit: None };
    let refused = s.offers.session_facade().unwrap().read(EXT, read).await.unwrap_err();
    assert!(refused.contains("neither"), "{refused}");
}

#[tokio::test]
async fn session_info_names_the_model_and_its_window() {
    let s = setup(|d| d.window_of = Some(Arc::new(|_| Some(32_000)))).await;
    let info = s.offers.session_facade().unwrap().info(EXT).await.unwrap();
    assert_eq!(info.model, format!("{}:main-model", s.provider_id));
    assert_eq!(info.window, 32_000);
    assert_eq!(info.branch, s.rig.branch);
}

#[tokio::test]
async fn a_hidden_tool_leaves_the_visible_set_until_shown() {
    let s = setup(|_| {}).await;
    let tools = s.offers.tools_facade().unwrap();
    let visible = tools.hide(EXT, vec!["builtin.*".into()]).await.unwrap();
    assert!(!visible.iter().any(|t| t == "builtin.read"), "{visible:?}");
    let visible = tools.show(EXT, vec!["builtin.*".into()]).await.unwrap();
    assert!(visible.iter().any(|t| t == "builtin.read"), "{visible:?}");
}

/// A run port whose run is never going: every send starts one.
#[derive(Default)]
struct Idle {
    started: Mutex<Vec<(String, InputSource)>>,
}

impl RunPort for Idle {
    fn send(&self, _: UserInput, _: InputSource, _: SendTarget) -> bool {
        false
    }
    fn inbox(&self) -> Option<Arc<Inbox>> {
        None
    }
    fn start(&self, input: UserInput, source: InputSource, _: &Shown) -> Result<(), String> {
        self.started.lock().push((input.text, source));
        Ok(())
    }
}

#[tokio::test]
async fn sends_start_runs_up_to_the_cap_until_the_person_speaks() {
    let s = setup(|d| d.limits.extension_runs = 1).await;
    let run = s.offers.run_facade().unwrap();
    let unwired = run.send(EXT, RunSendParams::new(UserInput::text("go"))).await.unwrap_err();
    assert!(unwired.contains("set_run"), "{unwired}");

    let idle = Arc::new(Idle::default());
    s.ports.set_run(idle.clone());
    assert_eq!(run.send(EXT, RunSendParams::new(UserInput::text("go"))).await.unwrap(), SendResult::Started);
    assert_eq!(idle.started.lock()[0].1, InputSource::Extension { id: EXT.into() });
    let capped = run.send(EXT, RunSendParams::new(UserInput::text("again"))).await.unwrap_err();
    assert!(capped.contains("limits.extensionRuns"), "{capped}");
    s.ports.person_input();
    assert_eq!(run.send(EXT, RunSendParams::new(UserInput::text("again"))).await.unwrap(), SendResult::Started);
    assert_eq!(run.status(EXT).await.unwrap().state, "idle");
}

#[tokio::test]
async fn sending_to_an_agent_it_did_not_spawn_is_refused() {
    let s = setup(|_| {}).await;
    let mut params = RunSendParams::new(UserInput::text("hi"));
    params.to = Some("sub-1".into());
    let refused = s.offers.run_facade().unwrap().send(EXT, params).await.unwrap_err();
    assert!(refused.contains("not one of its agents"), "{refused}");
}

/// What a client was asked to draw.
#[derive(Default)]
struct Screen {
    drawn: Mutex<Vec<String>>,
}

impl UiPort for Screen {
    fn notify(&self, ext: &str, level: NotifyLevel, text: &str) {
        self.drawn.lock().push(format!("toast {ext} {level:?} {text}"));
    }
    fn status(&self, ext: &str, key: &str, text: Option<&str>) {
        self.drawn.lock().push(format!("status {ext}/{key} {text:?}"));
    }
    fn shown(&self, ext: &str, text: &str, _: &Shown) {
        self.drawn.lock().push(format!("shown {ext} {text}"));
    }
    fn event(&self, event: orrery_proto::Event) {
        let word = match event {
            orrery_proto::Event::ExtSegmentStarted { .. } => "segment started",
            orrery_proto::Event::ExtSegmentSettled { .. } => "segment settled",
            _ => "other",
        };
        self.drawn.lock().push(word.to_owned());
    }
}

#[tokio::test]
async fn the_ui_draws_toasts_status_and_a_model_calls_segment() {
    let s = setup(|_| {}).await;
    let screen = Arc::new(Screen::default());
    s.ports.set_ui(screen.clone());
    let ui = s.offers.ui_facade().unwrap();
    ui.notify(EXT, UiNotifyParams { level: NotifyLevel::Warn, text: "low disk".into() }).await.unwrap();
    ui.status(EXT, UiStatusParams { key: "sync".into(), text: Some("3 behind".into()) }).await.unwrap();
    s.offers.model_facade().unwrap().complete(EXT, None, ask("hi")).await.unwrap();
    let drawn = screen.drawn.lock().clone();
    assert_eq!(drawn[0], "toast notes Warn low disk");
    assert_eq!(drawn[1], "status notes/sync Some(\"3 behind\")");
    assert_eq!(&drawn[2..], ["segment started", "segment settled"]);
}

/// Timers a test can count.
#[derive(Default)]
struct Clock {
    set: Mutex<Vec<(String, u64, String)>>,
}

#[async_trait::async_trait]
impl TimerHost for Clock {
    async fn set(&self, ext: &str, after_ms: u64, tag: String) -> Result<u64, String> {
        let mut set = self.set.lock();
        set.push((ext.to_owned(), after_ms, tag));
        Ok(set.len() as u64)
    }
    async fn cancel(&self, _: &str, timer: u64) -> Result<bool, String> {
        Ok(timer as usize <= self.set.lock().len())
    }
}

#[tokio::test]
async fn timers_go_to_the_supervisor() {
    let s = setup(|_| {}).await;
    let timers = s.offers.timer_facade().unwrap();
    let unwired = timers.set(EXT, TimerSetParams::new(10, "t")).await.unwrap_err();
    assert!(unwired.contains("set_timers"), "{unwired}");
    let clock = Arc::new(Clock::default());
    s.ports.set_timers(clock.clone());
    let id = timers.set(EXT, TimerSetParams::new(10, "t")).await.unwrap();
    assert_eq!(clock.set.lock()[0], (EXT.to_owned(), 10, "t".to_owned()));
    assert!(timers.cancel(EXT, id).await.unwrap());
}

/// Every event a client was sent, whole.
#[derive(Default)]
struct Events(Mutex<Vec<orrery_proto::Event>>);

impl UiPort for Events {
    fn notify(&self, _: &str, _: NotifyLevel, _: &str) {}
    fn status(&self, _: &str, _: &str, _: Option<&str>) {}
    fn shown(&self, _: &str, _: &str, _: &Shown) {}
    fn event(&self, event: orrery_proto::Event) {
        self.0.lock().push(event);
    }
}

#[tokio::test]
async fn a_streamed_model_call_hands_each_event_over_and_its_segment_names_the_call() {
    let s = setup(|_| {}).await;
    let events = Arc::new(Events::default());
    s.ports.set_ui(events.clone());
    let call = orrery_proto::CallId::new();
    let at = CallAt::new(s.rig.session, s.rig.branch, "main").in_turn(TurnId::new()).in_call(call);
    let got = Mutex::new(Vec::new());
    let mut params = ask("hi");
    params.effort = Some("low".into());
    let reply = s
        .offers
        .model_facade()
        .unwrap()
        .complete_streaming(EXT, Some(&at), params, &|e| got.lock().push(e))
        .await
        .unwrap();
    assert!(reply.events.is_empty(), "streamed, the reply carries none");
    assert!(!got.lock().is_empty(), "each event was handed over as it came");
    let sent = events.0.lock().clone();
    let started = match &sent[0] {
        orrery_proto::Event::ExtSegmentStarted { seq, parent_call, parent_turn, .. } => {
            assert_eq!(*parent_call, Some(call), "parented to the tool call");
            assert!(parent_turn.is_none());
            *seq
        }
        other => panic!("{other:?}"),
    };
    match &sent[1] {
        orrery_proto::Event::ExtSegmentSettled { seq, .. } => assert!(seq.0 > started.0, "in order"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_send_records_how_it_is_shown() {
    let s = setup(|_| {}).await;
    s.ports.set_run(Arc::new(Idle::default()));
    let mut params = RunSendParams::new(UserInput::text("go"));
    params.shown = Shown::Lead("goal".into());
    s.offers.run_facade().unwrap().send(EXT, params).await.unwrap();
    for _ in 0..200 {
        let log = s.rig.store.entries(s.rig.session, None).await.unwrap();
        if let Some(shown) = log.into_iter().find_map(|e| match e.kind {
            orrery_session::EntryKind::ExtSend { ext, text, shown } if ext == EXT && text == "go" => Some(shown),
            _ => None,
        }) {
            assert_eq!(shown, serde_json::to_value(Shown::Lead("goal".into())).unwrap());
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("no `ext.send` entry was written");
}

/// What a client was asked to place, in order.
#[derive(Default)]
struct Board(Mutex<Vec<String>>);

impl UiPort for Board {
    fn notify(&self, _: &str, _: NotifyLevel, _: &str) {}
    fn status(&self, _: &str, _: &str, _: Option<&str>) {}
    fn shown(&self, _: &str, _: &str, _: &Shown) {}
    fn event(&self, _: orrery_proto::Event) {}
    fn place(&self, placed: orrery_proto::Placed, _: orrery_proto::Surface) {
        self.0.lock().push(format!("place {} {} {} {:?}", placed.owner, placed.id, placed.placement, placed.state));
    }
    fn unplace(&self, owner: &str, id: &str) {
        self.0.lock().push(format!("unplace {owner} {id}"));
    }
}

fn text(value: &str) -> orrery_proto::Surface {
    orrery_proto::Surface::new(orrery_proto::SurfaceKind::Text { value: value.into(), style: None })
}

fn show(id: &str, placement: orrery_proto::Placement) -> UiShowParams {
    UiShowParams { id: id.into(), placement, surface: text("3 green"), fallback: None, title: None }
}

fn deny(text: &str) -> Arc<orrery_policy::PolicyEngine> {
    let dir = tempfile::tempdir().unwrap();
    let rules = orrery_policy::PolicyBuilder::new(dir.path())
        .layer_toml(text, "config.toml", orrery_proto::Layer::User, false)
        .unwrap()
        .build()
        .unwrap();
    Arc::new(orrery_policy::PolicyEngine::new(rules))
}

/// Decision 0088: an extension's `ui.show` reaches the client as its own,
/// and its `ui.hide` takes away only what it placed.
#[tokio::test]
async fn an_extension_places_and_hides_its_own() {
    let s = setup(|_| {}).await;
    let board = Arc::new(Board::default());
    s.ports.set_ui(board.clone());
    let ui = s.offers.ui_facade().unwrap();
    ui.show(EXT, show("ci", orrery_proto::Placement::PaneRight)).await.unwrap();
    ui.hide(EXT, UiHideParams { id: "ci".into() }).await.unwrap();
    assert_eq!(*board.0.lock(), ["place ext:notes ci pane.right Live", "unplace ext:notes ci"]);
}

/// Each refusal names what was wrong and what to do.
#[tokio::test]
async fn reserved_ids_bad_fallbacks_and_denied_placements_are_refused() {
    let s = setup(|d| d.policy = Some(deny("[permissions.\"ext:notes\"]
deny = [\"ui(band)\"]
"))).await;
    let board = Arc::new(Board::default());
    s.ports.set_ui(board.clone());
    let ui = s.offers.ui_facade().unwrap();

    let refused = ui.show(EXT, show("consent", orrery_proto::Placement::Band)).await.unwrap_err();
    assert!(refused.contains("host's alone") && refused.contains("another id"), "{refused}");

    let mut params = show("ci", orrery_proto::Placement::PaneRight);
    params.fallback = Some(
        serde_json::from_value(serde_json::json!({"kind": {"t": "custom", "kind": "ci.graph", "payload": {}}})).unwrap(),
    );
    let refused = ui.show(EXT, params).await.unwrap_err();
    assert!(refused.contains("`ci.graph`") && refused.contains("not a core element"), "{refused}");

    let refused = ui.show(EXT, show("ci", orrery_proto::Placement::Band)).await.unwrap_err();
    assert!(refused.contains("`ui(band)`") && refused.contains("/permissions"), "{refused}");

    // The agent is not that extension: its band is allowed.
    s.ports.show("agent", show("plan", orrery_proto::Placement::Band)).unwrap();
    assert_eq!(*board.0.lock(), ["place agent plan band Live"], "nothing refused was drawn");
}

/// `[ui.placements."<id>"]` moves a surface whoever placed it, and a
/// placement made before any client is drawn when one arrives.
#[tokio::test]
async fn config_moves_a_placement_and_early_ones_wait_for_the_client() {
    let s = setup(|d| {
        d.placements.placed.insert("ci".into(), orrery_proto::Placement::PaneLeft);
    })
    .await;
    s.ports.show("agent", show("ci", orrery_proto::Placement::Band)).unwrap();
    let board = Arc::new(Board::default());
    s.ports.set_ui(board.clone());
    assert_eq!(*board.0.lock(), ["place agent ci pane.left Live"]);
}

/// Decision 0088 §4: runtime placements are session content: written to
/// the log, and a resumed session gets them back as they were left.
#[tokio::test]
async fn a_resumed_session_gets_its_placements_back() {
    let s = setup(|_| {}).await;
    s.ports.show("agent", show("plan", orrery_proto::Placement::Band)).unwrap();
    s.ports.show("ext:notes", show("ci", orrery_proto::Placement::PaneRight)).unwrap();
    s.ports.show("agent", show("plan", orrery_proto::Placement::PaneLeft)).unwrap();
    s.ports.hide("ext:notes", "ci");
    for _ in 0..200 {
        let log = s.rig.store.entries(s.rig.session, None).await.unwrap();
        if log.iter().any(|e| matches!(e.kind, orrery_session::EntryKind::UiUnplaced { .. })) {
            let plan = orrery_harness::resume::plan(&s.rig.store, s.rig.session, s.rig.branch).await.unwrap();
            let kept: Vec<_> = plan.placements.iter().map(|(p, _)| (p.owner.as_str(), p.id.as_str(), p.placement)).collect();
            assert_eq!(kept, [("agent", "plan", orrery_proto::Placement::PaneLeft)]);
            let board = Arc::new(Board::default());
            s.ports.restore(plan.placements);
            s.ports.set_ui(board.clone());
            assert_eq!(board.0.lock().len(), 1, "drawn again once a client is there");
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("no `ui.unplaced` entry was written");
}

/// A move saved as config since (`/ui move`) wins over the log on resume.
#[tokio::test]
async fn a_saved_move_wins_over_the_log_on_resume() {
    let s = setup(|d| {
        d.placements.placed.insert("flaky".into(), orrery_proto::Placement::Band);
    })
    .await;
    s.ports.restore(vec![(
        orrery_proto::Placed {
            id: "flaky".into(),
            placement: orrery_proto::Placement::PaneRight,
            owner: "agent".into(),
            title: None,
            state: orrery_proto::PlacedState::Live,
            fallback: None,
        },
        text("chart"),
    )]);
    let board = Arc::new(Board::default());
    s.ports.set_ui(board.clone());
    assert_eq!(*board.0.lock(), ["place agent flaky band Live"]);
}

/// Decision 0088 §5: a manifest's default placement is drawn loading before
/// its extension is up; one a resumed session restored is left alone.
#[tokio::test]
async fn default_placements_are_drawn_loading() {
    let s = setup(|_| {}).await;
    s.ports.restore(vec![(
        orrery_proto::Placed {
            id: "kept".into(),
            placement: orrery_proto::Placement::Band,
            owner: "ext:ci-watch".into(),
            title: None,
            state: orrery_proto::PlacedState::Live,
            fallback: None,
        },
        text("3 green"),
    )]);
    let decl = |id: &str| orrery_ext_api::manifest::PlacementDecl {
        id: id.into(),
        placement: orrery_proto::Placement::PaneRight,
        title: "CI".into(),
    };
    s.ports.loading(vec![("ci-watch".into(), decl("kept")), ("ci-watch".into(), decl("ci"))]);
    let board = Arc::new(Board::default());
    s.ports.set_ui(board.clone());
    assert_eq!(
        *board.0.lock(),
        ["place ext:ci-watch kept band Live", "place ext:ci-watch ci pane.right Loading"]
    );
}

/// What a client heard about extensions' lives, in order.
#[derive(Default)]
struct Lives(Mutex<Vec<String>>);

impl UiPort for Lives {
    fn notify(&self, _: &str, _: NotifyLevel, _: &str) {}
    fn status(&self, _: &str, _: &str, _: Option<&str>) {}
    fn shown(&self, _: &str, _: &str, _: &Shown) {}
    fn event(&self, _: orrery_proto::Event) {}
    fn place(&self, _: orrery_proto::Placed, _: orrery_proto::Surface) {}
    fn unplace(&self, _: &str, _: &str) {}
    fn ext_state(&self, ext: &str, state: orrery_proto::PlacedState) {
        self.0.lock().push(format!("state {ext} {state:?}"));
    }
    fn ext_removed(&self, ext: &str) {
        self.0.lock().push(format!("removed {ext}"));
    }
}

/// Decision 0089 §2, with a broadcast channel standing in for the process
/// host: a crash marks `stopped`, a restart `live`, an unload removes; an
/// event before the session's ports exist marks nothing, and the follower
/// ends with its host.
#[tokio::test]
async fn a_hosts_life_events_reach_what_its_extension_placed() {
    let s = setup(|_| {}).await;
    let lives = Arc::new(Lives::default());
    s.ports.set_ui(lives.clone());
    let screen = orrery_harness::facades::Screen::default();
    let (host, events) = tokio::sync::broadcast::channel(8);
    let follower = tokio::spawn(orrery_harness::facades::follow_life(events, screen.clone()));
    let ext = orrery_proto::ExtId::new("ci-watch").unwrap();

    host.send(orrery_host::LifeEvent::Crashed { ext: ext.clone(), why: "early".into() }).unwrap();
    tokio::task::yield_now().await;
    screen.set(Arc::downgrade(&s.ports)).unwrap();
    host.send(orrery_host::LifeEvent::Crashed { ext: ext.clone(), why: "exit 1".into() }).unwrap();
    host.send(orrery_host::LifeEvent::Restarted { ext: ext.clone() }).unwrap();
    host.send(orrery_host::LifeEvent::Unloaded { ext }).unwrap();
    drop(host);
    tokio::time::timeout(std::time::Duration::from_secs(5), follower).await.expect("it ends with its host").unwrap();
    assert_eq!(*lives.0.lock(), ["state ci-watch Stopped", "state ci-watch Live", "removed ci-watch"]);
}

/// Plan 41 W2.3: the agent's `ui.show` goes through the one placement path,
/// owner `agent`; a refusal comes back as the tool's error, with its fix.
#[tokio::test]
async fn the_agents_ui_tools_place_as_agent_and_refusals_say_the_fix() {
    use orrery_tools::UiTools;
    let s = setup(|_| {}).await;
    let board = Arc::new(Board::default());
    s.ports.set_ui(board.clone());
    let screen = orrery_harness::facades::Screen::default();
    let ui = orrery_harness::core_tools::AgentUi(screen.clone());
    let ctx = orrery_tools::CallCtx::new(
        orrery_proto::CallId::new(),
        orrery_proto::Subject::Agent,
        orrery_proto::AgentScope {
            agent: "main".into(),
            branch: s.rig.branch,
            tools: vec!["*".into()],
            grant: orrery_proto::Grant::nothing(),
        },
        orrery_tools::ToolBudget::new(1_000, 1 << 16),
    );
    let request = |id: &str| orrery_tools::ShowRequest {
        id: id.into(),
        placement: orrery_proto::Placement::Band,
        surface: text("3 green"),
        fallback: None,
        title: None,
    };
    let early = ui.show(&ctx, request("plan")).unwrap_err();
    assert!(early.contains("again once it is open"), "{early}");
    screen.set(Arc::downgrade(&s.ports)).unwrap();
    ui.show(&ctx, request("plan")).unwrap();
    let refused = ui.show(&ctx, request("input")).unwrap_err();
    assert!(refused.contains("another id"), "{refused}");
    ui.hide(&ctx, "plan".into()).unwrap();
    assert_eq!(*board.0.lock(), ["place agent plan band Live", "unplace agent plan"]);
}

/// Decision 0088: `session/read`'s last page ends with what is placed, as
/// its text form; a hidden one is not read.
#[tokio::test]
async fn session_read_ends_with_the_placed_surfaces_text() {
    let s = setup(|_| {}).await;
    s.ports.show("agent", show("plan", orrery_proto::Placement::Band)).unwrap();
    s.ports.show("agent", show("quiet", orrery_proto::Placement::Hidden)).unwrap();
    let session = s.offers.session_facade().unwrap();
    for _ in 0..200 {
        let read = SessionReadParams { grade: None, branch: s.rig.branch, after: None, limit: None };
        let page = session.read(EXT, read).await.unwrap();
        if let Some(last) = page.messages.last() {
            let body = serde_json::to_string(last).unwrap();
            assert!(body.contains("[placed plan · band · agent]") && body.contains("3 green"), "{body}");
            assert!(!body.contains("quiet"), "hidden is not read: {body}");
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("the placement never reached `session/read`");
}
