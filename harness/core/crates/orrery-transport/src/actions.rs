//! The node's relay for the app's actions (decision 0188 §2): `orrery command`
//! asks the node, the node asks an app window connected to it, and hands back
//! what the window answered.
//!
//! The wire:
//!
//! - an app window, on a connection that carries frames, says it holds the
//!   actions: `{t:"actions.serve", sessions:["t-01", …], seal}` (the node's terminal
//!   ids its tabs show, and a random word of its own), again whenever they
//!   change; the connection closing ends it. Answered `{serving:true, proves:true}`;
//! - a caller asks `{t:"actions.list"}`, `{t:"actions.show", action}` or
//!   `{t:"actions.run", action, input, session, node, proof}`;
//! - the node pushes the ask to one window as `{t:"actions.call", call, ask, …}`
//!   (the ask's own fields, its `id`, `proof` and `seal` dropped);
//! - the window answers `{t:"actions.answer", call, ok, value}` or
//!   `{t:"actions.answer", call, ok:false, error}` /
//!   `{…, ok:false, refused:{why, fix}}`.
//!
//! Which window: the one whose tabs show the session named; else the one that
//! said so last. No window: refused at once. A window that does not answer in
//! time, or closes first: refused, saying what to do. The node checks nothing
//! of the action: the window does (`exposed`, the input).
//!
//! Who is calling: `session` is the caller's word. A session's programs also
//! have a proof of it ([`Proofs`]); when `proof` holds for `session`, the call
//! carries the window's own `seal` back. A caller never sees a seal, and a
//! node from before this sends none, so a window that finds its seal knows the
//! node checked.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use orrery_proto::view::Refused;
use ring::hmac;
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

/// The proofs of one run of the node: the id of a session, signed with a secret made at the start and kept in memory
/// only. Nothing is kept for a session, and every proof ends with the node.
#[derive(Debug)]
pub struct Proofs(hmac::Key);

impl Default for Proofs {
    fn default() -> Self {
        Self::new()
    }
}

impl Proofs {
    /// A new secret: no proof made before holds.
    #[must_use]
    pub fn new() -> Self {
        Self(
            hmac::Key::generate(hmac::HMAC_SHA256, &ring::rand::SystemRandom::new())
                .expect("the system's random source"),
        )
    }

    /// What the programs of session `id` get, and nobody else. Hex.
    #[must_use]
    pub fn of(&self, id: &str) -> String {
        hmac::sign(&self.0, id.as_bytes())
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Whether `given` is the proof of `id`; a wrong one takes the same time wherever it differs.
    #[must_use]
    pub fn holds(&self, id: &str, given: &str) -> bool {
        // Signed once more: `verify` compares signatures, in constant time.
        let given = hmac::sign(&self.0, given.as_bytes());
        hmac::verify(&self.0, self.of(id).as_bytes(), given.as_ref()).is_ok()
    }
}

/// A window that holds the actions.
struct App {
    push: Push,
    sessions: Vec<String>,
    /// Its own word, given back with a call whose proof held. A window from before proofs has none.
    seal: Option<String>,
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
        "open Orrery Desktop, then run it again",
    ))
}

impl Relay {
    /// `actions.serve` from the connection whose frames go to `push`: it holds the actions for `sessions`, and
    /// knows by `seal` that a call was proved. Sent again, it replaces all of it and becomes the latest.
    pub fn serve(&self, push: Push, sessions: Vec<String>, seal: Option<String>) {
        let mut apps = self.apps.lock().expect("apps");
        apps.retain(|a| !a.push.is_closed() && !a.push.same_channel(&push));
        apps.push(App {
            push,
            sessions,
            seal,
        });
    }

    /// How many windows hold the actions now.
    #[must_use]
    pub fn windows(&self) -> usize {
        let mut apps = self.apps.lock().expect("apps");
        apps.retain(|a| !a.push.is_closed());
        apps.len()
    }

    /// The window for `session`: the one whose tabs show it, else the latest (module docs). With its seal.
    fn pick(&self, session: Option<&str>) -> Option<(Push, Option<String>)> {
        let mut apps = self.apps.lock().expect("apps");
        apps.retain(|a| !a.push.is_closed());
        session
            .and_then(|s| {
                apps.iter()
                    .rev()
                    .find(|a| a.sessions.iter().any(|x| x == s))
            })
            .or_else(|| apps.last())
            .map(|a| (a.push.clone(), a.seal.clone()))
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
    /// `proved`: the caller showed the proof of the session it names ([`Proofs::holds`]).
    ///
    /// # Errors
    ///
    /// No window, the window closed or did not answer in time, or what it refused.
    pub async fn ask(&self, raw: &Value, proved: bool, wait: Duration) -> Result<Value, Failure> {
        let t = raw["t"].as_str().unwrap_or_default().to_owned();
        let (push, seal) = self.pick(raw["session"].as_str()).ok_or_else(no_window)?;
        let call = format!("a{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let mut pushed = raw.clone();
        if let Some(o) = pushed.as_object_mut() {
            // The proof is for the node alone, and only the node may say a seal.
            for own in ["id", "proof", "seal"] {
                o.remove(own);
            }
            // What a caller says of itself, like `session`: nothing to add to its own.
            if !o.get("from").is_some_and(Value::is_string) || o.get("from") == o.get("session") {
                o.remove("from");
            }
            if let Some(seal) = seal.filter(|_| proved) {
                o.insert("seal".into(), json!(seal));
            }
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
        let Err(Failure::Refused(r)) = relay
            .ask(&json!({ "t": ACTIONS_LIST }), false, ASK_WAIT)
            .await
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
        relay.serve(push, vec!["t-01".into()], None);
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
            .ask(&json!({ "t": ACTIONS_RUN, "id": "r1", "action": "a.b", "input": { "x": 1 }, "session": "t-01" }), false, RUN_WAIT)
            .await
            .unwrap();
        assert_eq!(got, json!({ "echo": { "x": 1 } }));
    }

    #[tokio::test]
    async fn a_refusal_keeps_its_why_and_fix_and_an_error_its_words() {
        let relay = std::sync::Arc::new(Relay::default());
        let (push, rx) = window();
        relay.serve(push, Vec::new(), None);
        answering(&relay, rx, |call| match call["ask"].as_str() {
            Some(ACTIONS_SHOW) => {
                json!({ "ok": false, "refused": { "why": "no action `x`", "fix": "list them" } })
            }
            _ => json!({ "ok": false, "error": "it broke: try again" }),
        });
        assert_eq!(
            relay
                .ask(
                    &json!({ "t": ACTIONS_SHOW, "action": "x" }),
                    false,
                    ASK_WAIT
                )
                .await,
            Err(Failure::Refused(Refused::new("no action `x`", "list them")))
        );
        assert_eq!(
            relay
                .ask(&json!({ "t": ACTIONS_RUN, "action": "x" }), false, ASK_WAIT)
                .await,
            Err(Failure::Error("it broke: try again".into()))
        );
    }

    #[tokio::test]
    async fn the_window_showing_the_session_answers_else_the_latest() {
        let relay = std::sync::Arc::new(Relay::default());
        let (a, rx_a) = window();
        let (b, rx_b) = window();
        relay.serve(a, vec!["t-01".into()], None);
        relay.serve(b, vec!["t-02".into()], None);
        answering(&relay, rx_a, |_| json!({ "ok": true, "value": "a" }));
        answering(&relay, rx_b, |_| json!({ "ok": true, "value": "b" }));
        let ask = |s: &str| json!({ "t": ACTIONS_LIST, "session": s });
        assert_eq!(relay.ask(&ask("t-01"), false, ASK_WAIT).await.unwrap(), "a");
        assert_eq!(relay.ask(&ask("t-02"), false, ASK_WAIT).await.unwrap(), "b");
        assert_eq!(
            relay.ask(&ask("t-09"), false, ASK_WAIT).await.unwrap(),
            "b",
            "nobody shows it: the latest"
        );
        assert_eq!(
            relay
                .ask(&json!({ "t": ACTIONS_LIST }), false, ASK_WAIT)
                .await
                .unwrap(),
            "b"
        );
    }

    #[tokio::test]
    async fn a_closed_window_is_dropped_and_a_silent_one_times_out() {
        let relay = Relay::default();
        let (push, rx) = window();
        relay.serve(push.clone(), Vec::new(), None);
        relay.serve(push, Vec::new(), None);
        assert_eq!(relay.windows(), 1, "serving again replaces, never doubles");
        let Err(Failure::Refused(late)) = relay
            .ask(
                &json!({ "t": ACTIONS_LIST }),
                false,
                Duration::from_millis(50),
            )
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
            relay
                .ask(&json!({ "t": ACTIONS_LIST }), false, ASK_WAIT)
                .await,
            Err(Failure::Refused(_))
        ));
    }

    #[test]
    fn a_proof_holds_for_its_own_id_only() {
        let proofs = Proofs::new();
        let proof = proofs.of("t-5f-01");
        assert!(proofs.holds("t-5f-01", &proof));
        assert_eq!(proof.len(), 64, "32 bytes in hex");
        for given in ["", "x", &proof[..63], &proofs.of("t-5f-02")] {
            assert!(!proofs.holds("t-5f-01", given), "{given}");
        }
        assert!(
            !Proofs::new().holds("t-5f-01", &proof),
            "another run of the node made it"
        );
        assert!(!format!("{proofs:?}").contains(&proof));
    }

    /// What the window is pushed for one ask of `raw`.
    async fn pushed(seal: Option<&str>, raw: Value, proved: bool) -> Value {
        let relay = std::sync::Arc::new(Relay::default());
        let (push, rx) = window();
        relay.serve(push, vec!["t-01".into()], seal.map(str::to_owned));
        // The fake window gives back what it was pushed.
        answering(
            &relay,
            rx,
            |call| json!({ "ok": true, "value": call.clone() }),
        );
        relay.ask(&raw, proved, ASK_WAIT).await.unwrap()
    }

    #[tokio::test]
    async fn the_seal_reaches_the_window_only_with_a_good_proof() {
        let run = json!({ "t": ACTIONS_RUN, "action": "a.b", "session": "t-01" });
        assert_eq!(pushed(Some("w1"), run.clone(), true).await["seal"], "w1");
        assert!(pushed(Some("w1"), run, false).await.get("seal").is_none());
    }

    #[tokio::test]
    async fn a_seal_or_a_proof_from_a_caller_is_never_relayed() {
        for ask in [ACTIONS_RUN, ACTIONS_SHOW, ACTIONS_LIST] {
            let raw = json!({ "t": ask, "session": "t-01", "proof": "p", "seal": "forged" });
            let call = pushed(Some("w1"), raw.clone(), false).await;
            assert!(
                call.get("seal").is_none() && call.get("proof").is_none(),
                "{call}"
            );
            let call = pushed(Some("w1"), raw, true).await;
            assert_eq!(call["seal"], "w1");
            assert!(call.get("proof").is_none(), "{call}");
        }
    }

    #[tokio::test]
    async fn the_session_a_call_comes_from_reaches_the_window() {
        let from = |from: Value| json!({ "t": ACTIONS_RUN, "action": "a.b", "session": "t-01", "from": from });
        let call = pushed(Some("w1"), from(json!("t-02")), false).await;
        assert_eq!(
            (&call["from"], &call["session"]),
            (&json!("t-02"), &json!("t-01"))
        );
        for own in [json!("t-01"), json!(7), Value::Null] {
            let call = pushed(Some("w1"), from(own), true).await;
            assert!(call.get("from").is_none(), "{call}");
        }
    }

    #[tokio::test]
    async fn a_window_without_a_seal_gets_none() {
        let raw = json!({ "t": ACTIONS_RUN, "action": "a.b", "session": "t-01", "seal": "forged" });
        assert!(pushed(None, raw, true).await.get("seal").is_none());
    }
}
