//! The node's relay for the app's actions (decision 0188 §2): `orrery command`
//! asks the node, the node asks an app window connected to it, and hands back
//! what the window answered.
//!
//! The wire:
//!
//! - an app window, on a connection that carries frames, says it holds the
//!   actions: `{t:"actions.serve", sessions:["t-01", …]}` (the node's terminal
//!   ids its tabs show), again whenever they change; the connection closing
//!   ends it;
//! - a caller asks `{t:"actions.list"}`, `{t:"actions.show", action}` or
//!   `{t:"actions.run", action, input, session, node}`;
//! - the node pushes the ask to one window as `{t:"actions.call", call, ask, …}`
//!   (the ask's own fields, its `id` dropped);
//! - the window answers `{t:"actions.answer", call, ok, value}` or
//!   `{t:"actions.answer", call, ok:false, error}` /
//!   `{…, ok:false, refused:{why, fix}}`.
//!
//! Which window: the one whose tabs show the session named; else the one that
//! said so last. No window: refused at once. A window that does not answer in
//! time, or closes first: refused, saying what to do. The node checks nothing
//! of the action: the window does (`exposed`, the input).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use orrery_proto::view::Refused;
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::node::Push;

/// What an app window sends to hold the actions.
pub const ACTIONS_SERVE: &str = "actions.serve";
/// Every exposed action.
pub const ACTIONS_LIST: &str = "actions.list";
/// One exposed action.
pub const ACTIONS_SHOW: &str = "actions.show";
/// Run one exposed action.
pub const ACTIONS_RUN: &str = "actions.run";
/// What the node pushes to the window: one ask.
pub const ACTIONS_CALL: &str = "actions.call";
/// The window's answer to one [`ACTIONS_CALL`].
pub const ACTIONS_ANSWER: &str = "actions.answer";
/// Every request the relay answers, for `node.info`.
pub const REQUESTS: [&str; 5] = [
    ACTIONS_SERVE,
    ACTIONS_LIST,
    ACTIONS_SHOW,
    ACTIONS_RUN,
    ACTIONS_ANSWER,
];

/// How long `list` and `show` wait for the window.
pub const ASK_WAIT: Duration = Duration::from_secs(10);
/// How long `run` waits: longer than the app gives a view to load and answer (30 s), so its own refusal arrives.
pub const RUN_WAIT: Duration = Duration::from_secs(40);

/// Why a call was not carried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Refused, with the fix.
    Refused(Refused),
    /// Failed, in words that say what to do.
    Error(String),
}

/// A window that holds the actions.
struct App {
    push: Push,
    sessions: Vec<String>,
}

/// The windows holding the actions, and the calls waiting for their answer.
#[derive(Default)]
pub struct Relay {
    /// Oldest first: the last is the one that said so last.
    apps: Mutex<Vec<App>>,
    waiting: Mutex<HashMap<String, oneshot::Sender<Value>>>,
    next: AtomicU64,
}

impl std::fmt::Debug for Relay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relay")
            .field("apps", &self.apps.lock().expect("apps").len())
            .finish_non_exhaustive()
    }
}

fn no_window() -> Failure {
    Failure::Refused(Refused::new(
        "no Orrery window is open on this node, and the app's actions live in its window",
        "open Orrery (the desktop app, or `orrery --ade`), then run it again",
    ))
}

impl Relay {
    /// `actions.serve` from the connection whose frames go to `push`: it holds the actions for `sessions`. Sent
    /// again, it replaces its list and becomes the latest.
    pub fn serve(&self, push: Push, sessions: Vec<String>) {
        let mut apps = self.apps.lock().expect("apps");
        apps.retain(|a| !a.push.is_closed() && !a.push.same_channel(&push));
        apps.push(App { push, sessions });
    }

    /// How many windows hold the actions now.
    #[must_use]
    pub fn windows(&self) -> usize {
        let mut apps = self.apps.lock().expect("apps");
        apps.retain(|a| !a.push.is_closed());
        apps.len()
    }

    /// The window for `session`: the one whose tabs show it, else the latest (module docs).
    fn pick(&self, session: Option<&str>) -> Option<Push> {
        let mut apps = self.apps.lock().expect("apps");
        apps.retain(|a| !a.push.is_closed());
        session
            .and_then(|s| {
                apps.iter()
                    .rev()
                    .find(|a| a.sessions.iter().any(|x| x == s))
            })
            .or_else(|| apps.last())
            .map(|a| a.push.clone())
    }

    /// `actions.answer`: the waiting call `raw.call` gets `raw`. False when nothing waits for it (answered late).
    pub fn answer(&self, raw: &Value) -> bool {
        let call = raw["call"].as_str().unwrap_or_default();
        match self.waiting.lock().expect("waiting").remove(call) {
            Some(waiter) => waiter.send(raw.clone()).is_ok(),
            None => false,
        }
    }

    /// Ask a window `raw` (`actions.list`, `actions.show`, `actions.run`) and wait for its answer, at most `wait`.
    ///
    /// # Errors
    ///
    /// No window, the window closed or did not answer in time, or what it refused.
    pub async fn ask(&self, raw: &Value, wait: Duration) -> Result<Value, Failure> {
        let t = raw["t"].as_str().unwrap_or_default().to_owned();
        let push = self.pick(raw["session"].as_str()).ok_or_else(no_window)?;
        let call = format!("a{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let mut pushed = raw.clone();
        if let Some(o) = pushed.as_object_mut() {
            o.remove("id");
            o.insert("t".into(), json!(ACTIONS_CALL));
            o.insert("ask".into(), json!(t));
            o.insert("call".into(), json!(call));
        }
        let (tx, rx) = oneshot::channel();
        self.waiting
            .lock()
            .expect("waiting")
            .insert(call.clone(), tx);
        let late = || {
            Failure::Refused(Refused::new(
                format!(
                    "the Orrery window did not answer `{t}` within {} s",
                    wait.as_secs()
                ),
                "look at the window (still starting, or busy?), then run it again",
            ))
        };
        let answered = tokio::time::timeout(wait, async {
            if push.send(pushed).await.is_err() {
                return None;
            }
            tokio::select! {
                // The answer first: a window that answers and closes at once has both ready, and an unbiased
                // select then reported "closed" for a call that was answered (seen 3 runs in 4 in the test).
                biased;
                got = rx => got.ok(),
                () = push.closed() => None,
            }
        })
        .await;
        self.waiting.lock().expect("waiting").remove(&call);
        let got = match answered {
            Err(_) => return Err(late()),
            Ok(None) => {
                return Err(Failure::Error(format!(
                    "the Orrery window closed before it answered `{t}`: open Orrery, then run it again"
                )));
            }
            Ok(Some(got)) => got,
        };
        if got["ok"] == true {
            return Ok(got.get("value").cloned().unwrap_or(Value::Null));
        }
        if let Ok(refused) = serde_json::from_value::<Refused>(got["refused"].clone()) {
            return Err(Failure::Refused(refused));
        }
        Err(Failure::Error(got["error"].as_str().map_or_else(
            || format!("the Orrery window could not answer `{t}`"),
            str::to_owned,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window: its push, and what reaches it.
    fn window() -> (Push, tokio::sync::mpsc::Receiver<Value>) {
        tokio::sync::mpsc::channel(8)
    }

    /// Answers every call that reaches `rx` with `answer(call)`, on `relay`.
    fn answering(
        relay: &std::sync::Arc<Relay>,
        mut rx: tokio::sync::mpsc::Receiver<Value>,
        answer: fn(&Value) -> Value,
    ) {
        let relay = std::sync::Arc::clone(relay);
        tokio::spawn(async move {
            while let Some(call) = rx.recv().await {
                let mut a = answer(&call);
                a["call"] = call["call"].clone();
                relay.answer(&a);
            }
        });
    }

    #[tokio::test]
    async fn no_window_is_refused_at_once_with_the_fix() {
        let relay = Relay::default();
        let started = std::time::Instant::now();
        let Err(Failure::Refused(r)) = relay.ask(&json!({ "t": ACTIONS_LIST }), ASK_WAIT).await
        else {
            panic!("refused")
        };
        assert!(r.fix.contains("open Orrery"), "{r:?}");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "never left waiting"
        );
    }

    #[tokio::test]
    async fn the_window_gets_the_ask_and_its_answer_comes_back() {
        let relay = std::sync::Arc::new(Relay::default());
        let (push, rx) = window();
        relay.serve(push, vec!["t-01".into()]);
        answering(&relay, rx, |call| {
            assert_eq!(
                (call["t"].as_str(), call["ask"].as_str()),
                (Some(ACTIONS_CALL), Some(ACTIONS_RUN))
            );
            assert!(
                call.get("id").is_none(),
                "the caller's id stays with the caller"
            );
            json!({ "ok": true, "value": { "echo": call["input"] } })
        });
        let got = relay
            .ask(&json!({ "t": ACTIONS_RUN, "id": "r1", "action": "a.b", "input": { "x": 1 }, "session": "t-01" }), RUN_WAIT)
            .await
            .unwrap();
        assert_eq!(got, json!({ "echo": { "x": 1 } }));
    }

    #[tokio::test]
    async fn a_refusal_keeps_its_why_and_fix_and_an_error_its_words() {
        let relay = std::sync::Arc::new(Relay::default());
        let (push, rx) = window();
        relay.serve(push, Vec::new());
        answering(&relay, rx, |call| match call["ask"].as_str() {
            Some(ACTIONS_SHOW) => {
                json!({ "ok": false, "refused": { "why": "no action `x`", "fix": "list them" } })
            }
            _ => json!({ "ok": false, "error": "it broke: try again" }),
        });
        assert_eq!(
            relay
                .ask(&json!({ "t": ACTIONS_SHOW, "action": "x" }), ASK_WAIT)
                .await,
            Err(Failure::Refused(Refused::new("no action `x`", "list them")))
        );
        assert_eq!(
            relay
                .ask(&json!({ "t": ACTIONS_RUN, "action": "x" }), ASK_WAIT)
                .await,
            Err(Failure::Error("it broke: try again".into()))
        );
    }

    #[tokio::test]
    async fn the_window_showing_the_session_answers_else_the_latest() {
        let relay = std::sync::Arc::new(Relay::default());
        let (a, rx_a) = window();
        let (b, rx_b) = window();
        relay.serve(a, vec!["t-01".into()]);
        relay.serve(b, vec!["t-02".into()]);
        answering(&relay, rx_a, |_| json!({ "ok": true, "value": "a" }));
        answering(&relay, rx_b, |_| json!({ "ok": true, "value": "b" }));
        let ask = |s: &str| json!({ "t": ACTIONS_LIST, "session": s });
        assert_eq!(relay.ask(&ask("t-01"), ASK_WAIT).await.unwrap(), "a");
        assert_eq!(relay.ask(&ask("t-02"), ASK_WAIT).await.unwrap(), "b");
        assert_eq!(
            relay.ask(&ask("t-09"), ASK_WAIT).await.unwrap(),
            "b",
            "nobody shows it: the latest"
        );
        assert_eq!(
            relay
                .ask(&json!({ "t": ACTIONS_LIST }), ASK_WAIT)
                .await
                .unwrap(),
            "b"
        );
    }

    #[tokio::test]
    async fn a_closed_window_is_dropped_and_a_silent_one_times_out() {
        let relay = Relay::default();
        let (push, rx) = window();
        relay.serve(push.clone(), Vec::new());
        relay.serve(push, Vec::new());
        assert_eq!(relay.windows(), 1, "serving again replaces, never doubles");
        let Err(Failure::Refused(late)) = relay
            .ask(&json!({ "t": ACTIONS_LIST }), Duration::from_millis(50))
            .await
        else {
            panic!("timed out")
        };
        assert!(late.why.contains("did not answer"), "{late:?}");
        assert!(
            relay.waiting.lock().unwrap().is_empty(),
            "nothing left waiting"
        );
        drop(rx);
        assert_eq!(relay.windows(), 0);
        assert!(matches!(
            relay.ask(&json!({ "t": ACTIONS_LIST }), ASK_WAIT).await,
            Err(Failure::Refused(_))
        ));
    }
}
