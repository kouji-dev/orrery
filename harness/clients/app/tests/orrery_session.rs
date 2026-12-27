//! Orrery's own agent in a tab (`session.rs`), against a node: it opens in the folder the tab names, and no session is
//! left on the node that no tab shows. The node is a small WebSocket listener, so a test says what it answers and when;
//! the calls go through the shell's own channel, as the screen makes them.

use std::{
    sync::{
        Arc, Mutex, Once,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use futures_util::{SinkExt as _, StreamExt as _};
use nsh_core::{Points, Size};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use orrery_app::{
    bundles,
    host::Core,
    session::{self, Waits},
};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio_tungstenite::tungstenite::Message;

const FOLDER: &str = "C:/p/shop";

/// What the fake node does differently from one that works.
#[derive(Default)]
struct Ways {
    /// It is from before `folder`: it starts the session elsewhere and its answer names no folder.
    older: bool,
    /// `sessions.new` is refused with this.
    refuses_new: Option<&'static str>,
    /// Attaching to a session it holds is refused with this.
    refuses_attach: Option<&'static str>,
    /// Attaching to a session it holds is never answered.
    silent_attach: bool,
    /// `sessions.end` is refused with this.
    refuses_end: Option<&'static str>,
    /// `sessions.new` waits for [`Node::go`].
    slow_new: bool,
    /// `sessions.end` waits for [`Node::go`].
    slow_end: bool,
}

struct Node {
    url: String,
    ways: Ways,
    /// Every `Hello` (`t`: `hello`) and request, in order.
    heard: Mutex<Vec<Value>>,
    /// The sessions it holds.
    live: Mutex<Vec<String>>,
    /// Those it ended.
    ended: Mutex<Vec<String>>,
    gate: Semaphore,
    /// It hangs: it takes connections and answers none.
    hangs: AtomicBool,
    listening: Mutex<Option<tokio::task::AbortHandle>>,
}

impl Node {
    async fn start(ways: Ways) -> Arc<Self> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let node = Arc::new(Self {
            url: format!("ws://{}/ws", listener.local_addr().unwrap()),
            ways,
            heard: Mutex::default(),
            live: Mutex::default(),
            ended: Mutex::default(),
            gate: Semaphore::new(0),
            hangs: AtomicBool::new(false),
            listening: Mutex::default(),
        });
        let me = Arc::clone(&node);
        let task = tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                tokio::spawn(Arc::clone(&me).client(tcp));
            }
        });
        *node.listening.lock().unwrap() = Some(task.abort_handle());
        node
    }

    /// One connection, as `serve_channel` serves it: the `Hello`, its ack, then a reply to each request in order.
    async fn client(self: Arc<Self>, tcp: tokio::net::TcpStream) {
        if self.hangs.load(Ordering::SeqCst) {
            return std::future::pending().await;
        }
        let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let mut attached = false;
        while let Some(Ok(message)) = ws.next().await {
            let Message::Text(text) = message else {
                continue;
            };
            let mut asked: Value = serde_json::from_str(&text).unwrap();
            let answer = if attached {
                self.heard.lock().unwrap().push(asked.clone());
                let mut reply = match self.reply(&asked).await {
                    Ok(value) => json!({ "ok": true, "value": value }),
                    Err(why) => json!({ "ok": false, "error": why }),
                };
                reply["t"] = json!("reply");
                reply["reqId"] = asked["id"].clone();
                reply
            } else {
                attached = true;
                asked["t"] = json!("hello");
                self.heard.lock().unwrap().push(asked.clone());
                if self.ways.silent_attach && asked["session"].is_string() {
                    return std::future::pending().await;
                }
                self.ack(asked["session"].as_str())
            };
            if ws.send(Message::Text(answer.to_string())).await.is_err() {
                return;
            }
        }
    }

    fn ack(&self, session: Option<&str>) -> Value {
        let mut ack = json!({ "format": "json", "protocol": "1.0" });
        let mut live = self.live.lock().unwrap();
        match session {
            None => {}
            Some("new") => {
                live.push("made-here".into());
                ack["session"] = json!("made-here");
            }
            Some(id) => match self.ways.refuses_attach {
                Some(why) => ack["refused"] = json!(why),
                None if live.iter().any(|l| l == id) => ack["session"] = json!(id),
                None => ack["refused"] = json!(format!("this node has no session `{id}`")),
            },
        }
        ack
    }

    async fn reply(&self, asked: &Value) -> Result<Value, String> {
        match asked["t"].as_str() {
            Some("sessions.new") => {
                if let Some(why) = self.ways.refuses_new {
                    return Err(why.into());
                }
                if self.ways.slow_new {
                    self.gate.acquire().await.unwrap().forget();
                }
                let id = asked["session"].as_str().unwrap_or("made-here").to_owned();
                self.live.lock().unwrap().push(id.clone());
                let mut made = json!({ "id": id, "workspace": "C:/Users/me/.orrery" });
                if !self.ways.older {
                    made["folder"] = asked["folder"].clone();
                }
                Ok(made)
            }
            Some("sessions.end") => {
                if let Some(why) = self.ways.refuses_end {
                    return Err(why.into());
                }
                let id = asked["session"].as_str().unwrap_or_default().to_owned();
                // As the node: one still being built is not there yet.
                if !self.live.lock().unwrap().contains(&id) {
                    return Err(format!("this node has no session `{id}`"));
                }
                if self.ways.slow_end {
                    self.gate.acquire().await.unwrap().forget();
                }
                self.live.lock().unwrap().retain(|l| *l != id);
                self.ended.lock().unwrap().push(id.clone());
                Ok(json!({ "ended": id }))
            }
            Some("sessions.list") => {
                let live = self.live();
                let list: Vec<Value> = live.iter().map(|id| json!({ "id": id })).collect();
                Ok(json!({ "sessions": list }))
            }
            _ => Ok(Value::Null),
        }
    }

    /// Writes this node as the one running, in `<home>/node/node.json`.
    fn record(&self) {
        let dir = std::path::PathBuf::from(std::env::var_os("ORRERY_HOME").unwrap()).join("node");
        std::fs::create_dir_all(&dir).unwrap();
        let http = self.url.replace("ws://", "http://").replace("/ws", "");
        std::fs::write(dir.join("node.json"), json!({ "http": http }).to_string()).unwrap();
    }

    /// Lets the one request that waits go on.
    fn go(&self) {
        self.gate.add_permits(1);
    }

    fn live(&self) -> Vec<String> {
        self.live.lock().unwrap().clone()
    }

    /// The requests (`hello` too) of kind `t`, in order.
    fn heard(&self, t: &str) -> Vec<Value> {
        let heard = self.heard.lock().unwrap();
        heard.iter().filter(|h| h["t"] == t).cloned().collect()
    }

    /// The sessions a client tried to attach to.
    fn attached_to(&self) -> Vec<Value> {
        let named = |h: Value| Some(h["session"].clone()).filter(|s| !s.is_null());
        self.heard("hello").into_iter().filter_map(named).collect()
    }
}

/// The shell in small: makes each call a test asks for (`go`) and tells its answer (`orrery.done`).
const SHELL: &str = r#"import { host } from "nsh";
import { Text } from "@getorrery/app/ui";
export default function Panel() {
  host.on("go", (m: any) => {
    const done = (ok: boolean, v: unknown) => host.post("orrery.done", { n: m.n, ok, v });
    host.call(m.name, m.data).then((v: unknown) => done(true, v ?? null), (e: any) => done(false, String(e?.message ?? e)));
  });
  return <Text>ready</Text>;
}
"#;

struct App {
    ui: Headless,
    done: Arc<Mutex<Vec<Value>>>,
    asked: u64,
    node: Arc<Node>,
    _dir: tempfile::TempDir,
    _core: Core,
    _rt: tokio::runtime::Runtime,
}

static HOME: Once = Once::new();

fn app(ways: Ways) -> App {
    app_waiting(ways, Waits::default())
}

fn app_waiting(ways: Ways, waits: Waits) -> App {
    app_on(ways, waits, false)
}

/// `recorded`: the app is given no `--node` and finds the one recorded. One test only: they share the home.
fn app_on(ways: Ways, waits: Waits, recorded: bool) -> App {
    HOME.call_once(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        // SAFETY: inside `call_once`, before any test of this binary starts a thread that reads it.
        unsafe { std::env::set_var("ORRERY_HOME", &dir) };
    });
    let rt = tokio::runtime::Runtime::new().unwrap();
    let node = rt.block_on(Node::start(ways));
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("panel.tsx"), SHELL).unwrap();
    if recorded {
        node.record();
    }
    let given = (!recorded).then(|| node.url.clone());
    let core = Core::new(rt.handle().clone(), dir.path().to_path_buf());
    session::serve_with(&core, given, None, waits);
    let done: Arc<Mutex<Vec<Value>>> = Arc::default();
    let told = Arc::clone(&done);
    core.shell.handle("orrery.done", move |call| {
        told.lock().unwrap().push(call.data().clone());
    });
    let bundle = bundles::view(dir.path(), "panel.tsx")
        .expect("the shell compiles")
        .with_policy(bundles::policy(r#"{ "host": ["orrery.*"] }"#));
    let mut config = EngineConfig::new(bundle);
    config.host = (*core.shell).clone();
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(320.0), Points(160.0));
    let mut ui = Headless::start(config).expect("the shell starts");
    ui.wait_for("text:ready").unwrap();
    App {
        ui,
        done,
        asked: 0,
        node,
        _dir: dir,
        _core: core,
        _rt: rt,
    }
}

impl App {
    /// Makes the call `orrery.session.<what>` and answers its number, for [`App::answer`].
    fn call(&mut self, what: &str, data: Value) -> u64 {
        self.asked += 1;
        let go = json!({ "n": self.asked, "name": format!("orrery.session.{what}"), "data": data });
        self.ui.send_host_event("go", go).unwrap();
        self.asked
    }

    fn open(&mut self) -> u64 {
        self.call(
            "open",
            json!({ "key": "t1", "session": "new", "folder": FOLDER }),
        )
    }

    fn answered(&self, n: u64) -> Option<Result<Value, String>> {
        let done = self.done.lock().unwrap();
        let d = done.iter().find(|d| d["n"] == n)?;
        Some(if d["ok"] == true {
            Ok(d["v"].clone())
        } else {
            Err(d["v"].as_str().unwrap_or_default().to_owned())
        })
    }

    fn answer(&mut self, n: u64) -> Result<Value, String> {
        self.until("the call is answered", |a| a.answered(n).is_some());
        self.answered(n).unwrap()
    }

    fn until(&mut self, what: &str, ok: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ok(self) {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for: {what}; the node heard {:#?}",
                self.node.heard.lock().unwrap()
            );
            self.ui.wait(Duration::from_millis(20)).unwrap();
        }
    }

    /// Lets everything run a while: for what must not happen.
    fn settle(&mut self) {
        self.ui.wait(Duration::from_millis(400)).unwrap();
    }

    /// The tab holds no session: what it sends is refused.
    fn holds_nothing(&mut self) {
        let n = self.call(
            "send",
            json!({ "key": "t1", "request": { "t": "turn.submit", "input": { "text": "hi" } } }),
        );
        let why = self.answer(n).unwrap_err();
        assert!(why.contains("no session"), "{why}");
    }
}

#[test]
fn a_tab_opens_in_the_folder_under_the_id_the_app_picked() {
    let mut app = app(Ways::default());
    let n = app.open();
    let ack = app.answer(n).unwrap();
    let new = app.node.heard("sessions.new");
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!(new[0]["folder"], FOLDER);
    let id = new[0]["session"].as_str().expect("the app picks the id");
    id.parse::<orrery_proto::SessionId>().expect("a session id");
    assert_eq!(ack["session"], id);
    assert_eq!(app.node.attached_to(), [json!(id)], "attached to that one");
    assert_eq!(app.node.live(), [id], "and no other was started");
}

#[test]
fn a_tab_with_no_folder_opens_as_before() {
    let mut app = app(Ways::default());
    let n = app.call("open", json!({ "key": "t1" }));
    assert_eq!(app.answer(n).unwrap()["session"], "made-here");
    assert_eq!(app.node.attached_to(), [json!("new")]);
    assert!(app.node.heard("sessions.new").is_empty());
}

#[test]
fn an_older_nodes_session_is_ended_and_the_tab_says_how_to_restart() {
    let mut app = app(Ways {
        older: true,
        ..Ways::default()
    });
    let n = app.open();
    let why = app.answer(n).unwrap_err();
    // The command's own title in the palette (`heal-lines.ts` `waitLine`).
    assert!(why.contains("Restart service"), "{why}");
    app.until("its session is ended", |a| a.node.live().is_empty());
    assert_eq!(app.node.heard("sessions.end").len(), 1);
    assert!(app.node.attached_to().is_empty(), "never attached");
    app.holds_nothing();
}

#[test]
fn a_refused_folder_is_said_in_the_nodes_words() {
    const WHY: &str = "`C:/p/shop` does not exist: pick another directory";
    let mut app = app(Ways {
        refuses_new: Some(WHY),
        ..Ways::default()
    });
    let n = app.open();
    let why = app.answer(n).unwrap_err();
    assert!(why.contains(WHY), "{why}");
    assert!(app.node.attached_to().is_empty(), "never attached");
    app.holds_nothing();
}

/// The node knows no session while it builds it, so an end sent at once is refused: the app ends it once it is there.
#[test]
fn a_tab_closed_while_it_opens_leaves_no_session() {
    for close in [json!({ "key": "t1", "end": true }), json!({ "key": "t1" })] {
        let mut app = app(Ways {
            slow_new: true,
            ..Ways::default()
        });
        let opening = app.open();
        app.until("the node starts it", |a| {
            !a.node.heard("sessions.new").is_empty()
        });
        let closing = app.call("close", close.clone());
        app.settle();
        if close["end"] == true {
            assert!(
                app.answered(closing).is_none(),
                "answered before it was over"
            );
        }
        app.node.go();
        let _ = app.answer(opening);
        app.answer(closing).unwrap();
        app.until("its session is ended", |a| {
            a.node.live().is_empty() && !a.node.heard("sessions.end").is_empty()
        });
        app.settle();
        assert!(app.node.live().is_empty(), "{close}: {:?}", app.node.live());
        app.holds_nothing();
    }
}

#[test]
fn a_session_that_cannot_be_attached_to_is_ended() {
    const WHY: &str = "no client here can answer a consent prompt";
    let mut app = app(Ways {
        refuses_attach: Some(WHY),
        ..Ways::default()
    });
    let n = app.open();
    let why = app.answer(n).unwrap_err();
    assert!(why.contains(WHY), "{why}");
    app.until("its session is ended", |a| {
        a.node.live().is_empty() && !a.node.heard("sessions.end").is_empty()
    });
    app.holds_nothing();
}

#[test]
fn close_with_end_answers_once_the_session_is_over() {
    let mut app = app(Ways {
        slow_end: true,
        ..Ways::default()
    });
    let n = app.open();
    let id = app.answer(n).unwrap()["session"].clone();
    let closing = app.call("close", json!({ "key": "t1", "end": true }));
    app.until("the node ends it", |a| {
        !a.node.heard("sessions.end").is_empty()
    });
    assert_eq!(app.node.heard("sessions.end")[0]["session"], id);
    app.settle();
    assert!(
        app.answered(closing).is_none(),
        "answered before it was over"
    );
    app.node.go();
    app.answer(closing).unwrap();
    assert!(app.node.live().is_empty());
    app.holds_nothing();
}

#[test]
fn close_without_end_leaves_the_session_running() {
    let mut app = app(Ways::default());
    let n = app.open();
    app.answer(n).unwrap();
    let n = app.call("close", json!({ "key": "t1" }));
    app.answer(n).unwrap();
    app.settle();
    assert!(app.node.heard("sessions.end").is_empty());
    assert_eq!(app.node.live().len(), 1);
    app.holds_nothing();
}

#[test]
fn an_end_the_node_refuses_is_said_and_the_tab_is_let_go() {
    const WHY: &str = "its command did not stop";
    let mut app = app(Ways {
        refuses_end: Some(WHY),
        ..Ways::default()
    });
    let n = app.open();
    app.answer(n).unwrap();
    let n = app.call("close", json!({ "key": "t1", "end": true }));
    let why = app.answer(n).unwrap_err();
    assert!(why.contains(WHY), "{why}");
    app.holds_nothing();
}

#[test]
fn a_session_that_starts_after_the_wait_is_ended() {
    let ways = Ways {
        slow_new: true,
        ..Ways::default()
    };
    let waits = Waits {
        answer: Duration::from_millis(100),
        again: Duration::from_millis(50),
        give_up: Duration::from_secs(10),
    };
    let mut app = app_waiting(ways, waits);
    let n = app.open();
    let why = app.answer(n).unwrap_err();
    assert!(why.contains("did not answer"), "{why}");
    app.until("an end is tried while the node still builds it", |a| {
        !a.node.heard("sessions.end").is_empty()
    });
    assert!(app.node.ended.lock().unwrap().is_empty());
    app.node.go();
    app.until("it is ended once it is there", |a| {
        !a.node.ended.lock().unwrap().is_empty()
    });
    assert!(app.node.live().is_empty());
    app.holds_nothing();
}

#[test]
fn a_session_that_never_starts_is_given_up() {
    let ways = Ways {
        slow_new: true,
        ..Ways::default()
    };
    let waits = Waits {
        answer: Duration::from_millis(100),
        again: Duration::from_millis(50),
        give_up: Duration::from_millis(300),
    };
    let mut app = app_waiting(ways, waits);
    let n = app.open();
    app.answer(n).unwrap_err();
    app.settle();
    app.settle();
    let tried = app.node.heard("sessions.end").len();
    assert!(tried > 1, "tried again: {tried}");
    app.settle();
    assert_eq!(app.node.heard("sessions.end").len(), tried, "still trying");
}

/// Long enough for the fake node to answer, short enough to wait out.
fn short() -> Waits {
    Waits {
        answer: Duration::from_secs(1),
        ..Waits::default()
    }
}

#[test]
fn an_end_a_hung_node_never_answers_is_said_and_can_be_tried_again() {
    let mut app = app_waiting(Ways::default(), short());
    let n = app.open();
    app.answer(n).unwrap();
    app.node.hangs.store(true, Ordering::SeqCst);
    let end = json!({ "key": "t1", "end": true });
    let n = app.call("close", end.clone());
    let why = app.answer(n).unwrap_err();
    assert!(why.contains("did not answer"), "{why}");
    app.holds_nothing();
    app.node.hangs.store(false, Ordering::SeqCst);
    let n = app.call("close", end);
    app.answer(n).unwrap();
    assert!(app.node.live().is_empty(), "{:?}", app.node.live());
}

#[test]
fn an_attach_a_node_never_answers_is_given_up_and_its_session_ended() {
    let ways = Ways {
        silent_attach: true,
        ..Ways::default()
    };
    let mut app = app_waiting(ways, short());
    let n = app.open();
    let why = app.answer(n).unwrap_err();
    assert!(why.contains("did not answer"), "{why}");
    app.until("its session is ended", |a| {
        a.node.live().is_empty() && !a.node.heard("sessions.end").is_empty()
    });
}

/// A node that restarted listens on another port, and may no longer hold the session.
#[test]
fn an_end_goes_to_the_node_as_it_runs_now() {
    for holds in [true, false] {
        let mut app = app_on(Ways::default(), short(), true);
        let n = app.open();
        let id = app.answer(n).unwrap()["session"]
            .as_str()
            .unwrap()
            .to_owned();
        let now = app._rt.block_on(Node::start(Ways::default()));
        if holds {
            now.live.lock().unwrap().push(id.clone());
        }
        now.record();
        let n = app.call("close", json!({ "key": "t1", "end": true }));
        app.answer(n).unwrap();
        assert!(app.node.heard("sessions.end").is_empty(), "the old address");
        assert_eq!(now.heard("sessions.end").len(), usize::from(holds));
        assert!(now.live().is_empty());
    }
    // None is recorded any more: the session went with its node, and none is started to end it.
    let mut app = app_on(Ways::default(), short(), true);
    let n = app.open();
    app.answer(n).unwrap();
    let home = std::path::PathBuf::from(std::env::var_os("ORRERY_HOME").unwrap());
    std::fs::remove_file(home.join("node/node.json")).unwrap();
    let n = app.call("close", json!({ "key": "t1", "end": true }));
    app.answer(n).unwrap();
}

#[test]
fn a_session_is_over_when_no_node_listens_any_more() {
    let mut app = app(Ways::default());
    let n = app.open();
    app.answer(n).unwrap();
    let listening = app.node.listening.lock().unwrap().take().unwrap();
    listening.abort();
    app.settle();
    let n = app.call("close", json!({ "key": "t1", "end": true }));
    app.answer(n).unwrap();
}

#[test]
fn an_end_tried_again_is_over_once_the_node_no_longer_lists_the_session() {
    let mut app = app_waiting(Ways::default(), short());
    let n = app.open();
    app.answer(n).unwrap();
    app.node.hangs.store(true, Ordering::SeqCst);
    let end = json!({ "key": "t1", "end": true });
    let n = app.call("close", end.clone());
    app.answer(n).unwrap_err();
    // It was over after all: only the answer was lost.
    app.node.live.lock().unwrap().clear();
    app.node.hangs.store(false, Ordering::SeqCst);
    let n = app.call("close", end);
    app.answer(n).unwrap();
}

#[test]
fn a_start_still_unanswered_is_not_over() {
    let ways = Ways {
        slow_new: true,
        ..Ways::default()
    };
    let waits = Waits {
        again: Duration::from_millis(50),
        ..short()
    };
    let mut app = app_waiting(ways, waits);
    let n = app.open();
    app.answer(n).unwrap_err();
    let end = json!({ "key": "t1", "end": true });
    let n = app.call("close", end.clone());
    app.answer(n).unwrap_err();
    app.node.go();
    app.until("it is ended once it is there", |a| {
        !a.node.ended.lock().unwrap().is_empty()
    });
    app.settle();
    let n = app.call("close", end);
    app.answer(n).unwrap();
}

#[test]
fn a_start_given_up_is_over_when_the_node_does_not_list_it() {
    let ways = Ways {
        slow_new: true,
        ..Ways::default()
    };
    let waits = Waits {
        again: Duration::from_millis(50),
        give_up: Duration::from_millis(200),
        ..short()
    };
    let mut app = app_waiting(ways, waits);
    let n = app.open();
    app.answer(n).unwrap_err();
    app.settle();
    app.settle();
    let n = app.call("close", json!({ "key": "t1", "end": true }));
    app.answer(n).unwrap();
}

#[test]
fn a_failed_attach_whose_end_failed_is_not_over() {
    const WHY: &str = "its command did not stop";
    let mut app = app(Ways {
        refuses_attach: Some("no client here can answer a consent prompt"),
        refuses_end: Some(WHY),
        ..Ways::default()
    });
    let n = app.open();
    app.answer(n).unwrap_err();
    let n = app.call("close", json!({ "key": "t1", "end": true }));
    let why = app.answer(n).unwrap_err();
    assert!(why.contains(WHY), "{why}");
}
