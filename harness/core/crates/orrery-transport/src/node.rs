//! The sessions table: one node, many sessions (platform plan 01).
//!
//! A listener used to be handed one [`Hub`] and one [`ControlHandler`]: one
//! process, one session. A node holds many. Each is a [`NodeSession`] in a
//! [`Sessions`] table; a client names the one it wants (`Hello.session` on a
//! pipe, `?session=` on `GET /events`, `threadId` on `POST /run`, the request's
//! own `session` on `POST /control`), and `new` starts one through the
//! table's [`SessionFactory`].
//!
//! # Which session a name selects
//!
//! - Nothing named: the node's first session, the one it opened at start.
//! - `new`: a session made now, by the factory.
//! - An id the table holds: that one.
//! - An id it does not hold: refused, naming `sessions.list`, **unless** the
//!   table has exactly one session. Then it is that one, as it was when a
//!   kernel served one session and answered on it whatever id a client named.
//!   With two or more there is no right guess, so nothing is guessed.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use orrery_agui::Frame;
use orrery_proto::{QueryOf, Request};
use serde::Serialize;

use crate::Hub;
use crate::auth::Authenticator;
use crate::error::TransportError;
use crate::listener::ControlHandler;
use crate::listener::http::AttachGate;

/// The selector that starts a new session.
pub const NEW: &str = "new";

/// A future a [`ColdReplay`] returns.
pub type HistoryFuture<'a> = Pin<Box<dyn Future<Output = Vec<Frame>> + Send + 'a>>;

/// A session's history from its store, for a joiner the ring no longer
/// reaches (harness decision 0006, plan 08 open question 3): the turn rows,
/// re-encoded the way `orrery replay` draws them.
pub trait ColdReplay: Send + Sync {
    /// Every settled turn, as frames. Their `seq` is restamped by the caller.
    fn history(&self) -> HistoryFuture<'_>;
}

/// One session a node holds.
#[derive(Clone)]
pub struct NodeSession {
    /// Its id, as clients name it.
    pub id: String,
    /// Its fan-out.
    pub hub: Hub,
    /// Its control surface.
    pub control: Arc<dyn ControlHandler>,
    /// Who may attach and answer consent (decision 0041 §2). `None` takes
    /// every client as it comes, and puts none on the consent board.
    pub gate: Option<Arc<dyn AttachGate>>,
    /// Its history past the ring.
    pub cold: Option<Arc<dyn ColdReplay>>,
    /// What to call it in a listing: its workspace, usually.
    pub label: Option<String>,
    /// When it started, in Unix milliseconds.
    pub started_ms: u64,
}

impl std::fmt::Debug for NodeSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeSession")
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl NodeSession {
    /// A session with nothing but a hub and a control surface.
    #[must_use]
    pub fn new(id: impl Into<String>, hub: Hub, control: Arc<dyn ControlHandler>) -> Self {
        Self {
            id: id.into(),
            hub,
            control,
            gate: None,
            cold: None,
            label: None,
            started_ms: unix_ms(),
        }
    }
}

/// Makes a session when a client asks for `new`.
///
/// Called on a thread of its own, never on the listener's runtime: building
/// a kernel may start and block on a runtime of its own.
pub trait SessionFactory: Send + Sync {
    /// Build one.
    ///
    /// # Errors
    ///
    /// Why it could not be built, in words a refusal can quote.
    fn create(&self) -> Result<NodeSession, String>;
}

/// One row of `sessions.list` and `orrery node status --json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct SessionInfo {
    /// The session's id.
    pub id: String,
    /// What it is about: its workspace, usually.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// How many clients are attached right now.
    pub clients: usize,
    /// The last `seq` it has handed out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seq: Option<u64>,
    /// When it started, in Unix milliseconds.
    pub started_ms: u64,
}

/// Every session a node holds.
#[derive(Default)]
pub struct Sessions {
    table: Mutex<IndexMap<String, NodeSession>>,
    factory: Option<Arc<dyn SessionFactory>>,
    auth: Option<Arc<dyn Authenticator>>,
    /// Whether the table answers the `sessions` query itself. A
    /// single-session listener forwards it to its kernel, as it always did.
    node: bool,
    /// What `node.stop` does, when the node can be stopped over the wire.
    stop: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl std::fmt::Debug for Sessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sessions")
            .field("ids", &self.ids())
            .field("auth", &self.auth.is_some())
            .finish_non_exhaustive()
    }
}

impl Sessions {
    /// An empty table that cannot make sessions and checks no token.
    #[must_use]
    pub fn new() -> Self {
        Self {
            node: true,
            ..Self::default()
        }
    }

    /// A table holding one session: what a single-session listener serves.
    #[must_use]
    pub fn single(session: NodeSession) -> Self {
        let table = Self::default();
        table.insert(session);
        table
    }

    /// Make sessions with `factory` when a client asks for `new`.
    #[must_use]
    pub fn with_factory(mut self, factory: Arc<dyn SessionFactory>) -> Self {
        self.factory = Some(factory);
        self
    }

    /// Check tokens with `auth` (see [`crate::auth`]).
    #[must_use]
    pub fn with_auth(mut self, auth: Arc<dyn Authenticator>) -> Self {
        self.auth = Some(auth);
        self
    }

    /// Stop the node with `stop` when `node.stop` arrives from its own
    /// machine (`orrery node down`).
    #[must_use]
    pub fn with_stop(mut self, stop: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.stop = Some(stop);
        self
    }

    /// Ask the node to stop. False when it cannot be stopped this way.
    pub fn stop(&self) -> bool {
        match &self.stop {
            Some(stop) => {
                stop();
                true
            }
            None => false,
        }
    }

    /// What checks tokens, if anything does.
    #[must_use]
    pub fn auth(&self) -> Option<&dyn Authenticator> {
        self.auth.as_deref()
    }

    /// Add a session. The first one added is the default.
    pub fn insert(&self, session: NodeSession) {
        self.table
            .lock()
            .expect("sessions")
            .insert(session.id.clone(), session);
    }

    /// One session, by id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<NodeSession> {
        self.table.lock().expect("sessions").get(id).cloned()
    }

    /// Every session's id, oldest first.
    #[must_use]
    pub fn ids(&self) -> Vec<String> {
        self.table
            .lock()
            .expect("sessions")
            .keys()
            .cloned()
            .collect()
    }

    /// How many sessions there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.table.lock().expect("sessions").len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every session, as `sessions.list` answers.
    #[must_use]
    pub fn list(&self) -> Vec<SessionInfo> {
        self.table
            .lock()
            .expect("sessions")
            .values()
            .map(|s| SessionInfo {
                id: s.id.clone(),
                label: s.label.clone(),
                clients: s.hub.client_count(),
                last_seq: s.hub.last_seq(),
                started_ms: s.started_ms,
            })
            .collect()
    }

    /// The session a name selects, without making one (module docs).
    ///
    /// # Errors
    ///
    /// The refusal, naming `sessions.list`.
    pub fn find(&self, selector: Option<&str>) -> Result<NodeSession, String> {
        let table = self.table.lock().expect("sessions");
        let selector = selector.map(str::trim).filter(|s| !s.is_empty());
        let found = match selector {
            None => table.values().next().cloned(),
            Some(id) => table.get(id).cloned().or_else(|| {
                (table.len() == 1)
                    .then(|| table.values().next().cloned())
                    .flatten()
            }),
        };
        found.ok_or_else(|| match selector {
            None => "this node holds no session yet; ask for `new`".to_owned(),
            Some(id) => format!(
                "this node has no session `{id}`; `sessions.list` (or `orrery node status`) names them, and `new` starts one"
            ),
        })
    }

    /// The session a name selects, making it when the name is `new`.
    ///
    /// # Errors
    ///
    /// The refusal: no such session, or one that could not be made.
    pub async fn select(&self, selector: Option<&str>) -> Result<NodeSession, String> {
        if selector.map(str::trim) != Some(NEW) {
            return self.find(selector);
        }
        let Some(factory) = self.factory.clone() else {
            return Err("this listener serves one session and cannot start another".to_owned());
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        // A thread of its own: a kernel build starts a runtime and blocks on
        // it, which a runtime's own threads may not do.
        std::thread::Builder::new()
            .name("orrery-node-new-session".to_owned())
            .spawn(move || {
                let _ = tx.send(factory.create());
            })
            .map_err(|e| format!("could not start a session: {e}"))?;
        let session = rx
            .await
            .map_err(|_| "the new session's builder stopped before it finished".to_owned())??;
        self.insert(session.clone());
        Ok(session)
    }

    /// The session a control request is about: the id it names, or for a
    /// consent answer (which names only its prompt) the session that asked.
    ///
    /// # Errors
    ///
    /// As [`Sessions::find`].
    pub fn route(&self, request: &Request) -> Result<NodeSession, String> {
        if let Request::ConsentAnswer { prompt, .. } = request {
            let prompt = prompt.to_string();
            let asked = self
                .table
                .lock()
                .expect("sessions")
                .values()
                .find(|s| s.hub.consent_state(&prompt).is_some())
                .cloned();
            return asked.map_or_else(|| self.find(None), Ok);
        }
        self.find(session_of(request).as_deref())
    }

    /// Answer one control request for the node: `sessions.list` here, the
    /// rest by the session it routes to.
    ///
    /// # Errors
    ///
    /// The session's own error, or [`TransportError::Refused`] when the
    /// request names no session this node has.
    pub fn control(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        if let Request::Query {
            of: QueryOf::Sessions {},
            ..
        } = &request
            && self.node
        {
            return Ok(self.list_value());
        }
        let session = self.route(&request).map_err(TransportError::Refused)?;
        session.control.control(request)
    }

    /// `{"sessions": [...]}`: the answer to `sessions.list`.
    #[must_use]
    pub fn list_value(&self) -> serde_json::Value {
        serde_json::json!({ "sessions": self.list() })
    }
}

/// The session id a request names, if it names one.
#[must_use]
pub fn session_of(request: &Request) -> Option<String> {
    match request {
        Request::SessionAttach { session, .. }
        | Request::TurnSubmit { session, .. }
        | Request::RunSend { session, .. }
        | Request::StateWatch { session, .. }
        | Request::StateUnwatch { session, .. }
        | Request::TurnCancel { session, .. }
        | Request::Intent { session, .. }
        | Request::UiIntent { session, .. }
        | Request::Command { session, .. } => Some(session.to_string()),
        _ => None,
    }
}

/// Put a session's history in front of what the ring still holds.
///
/// History frames are numbered just below the ring's earliest frame — all of
/// them the same number — because they come from the store, not from this
/// run of the encoder, and claiming live numbers for them would be a lie a
/// client could act on (re-attaching `since` one of them).
#[must_use]
pub fn with_history(history: Vec<Frame>, held: Vec<Frame>) -> Vec<Frame> {
    let before = held.first().map_or(0, |f| f.seq.saturating_sub(1));
    history
        .into_iter()
        .map(|f| Frame {
            seq: before,
            merged_from: None,
            event: f.event,
        })
        .chain(held)
        .collect()
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_proto::{ReqId, SessionId, TurnId, UserInput};

    fn session(id: &str, answers: &'static str) -> NodeSession {
        NodeSession::new(
            id,
            Hub::new(id),
            Arc::new(move |_: Request| Ok(serde_json::json!(answers))),
        )
    }

    fn submit(to: &str) -> Request {
        Request::TurnSubmit {
            id: ReqId::new(),
            session: to.parse().unwrap(),
            input: UserInput::text("hi"),
        }
    }

    struct Factory;
    impl SessionFactory for Factory {
        fn create(&self) -> Result<NodeSession, String> {
            Ok(session(&SessionId::new().to_string(), "made"))
        }
    }

    #[test]
    fn nothing_named_selects_the_first_session() {
        let table = Sessions::new();
        let (a, b) = (SessionId::new().to_string(), SessionId::new().to_string());
        table.insert(session(&a, "a"));
        table.insert(session(&b, "b"));
        assert_eq!(table.find(None).unwrap().id, a);
        assert_eq!(table.find(Some(&b)).unwrap().id, b);
    }

    #[test]
    fn an_unknown_id_is_refused_when_there_are_two() {
        let table = Sessions::new();
        table.insert(session(&SessionId::new().to_string(), "a"));
        table.insert(session(&SessionId::new().to_string(), "b"));
        let why = table.find(Some(&SessionId::new().to_string())).unwrap_err();
        assert!(why.contains("sessions.list"), "{why}");
    }

    #[test]
    fn with_one_session_any_id_answers_on_it() {
        let only = SessionId::new().to_string();
        let table = Sessions::single(session(&only, "a"));
        assert_eq!(
            table.find(Some(&SessionId::new().to_string())).unwrap().id,
            only
        );
    }

    #[tokio::test]
    async fn new_starts_a_session_and_lists_it() {
        let table = Sessions::new().with_factory(Arc::new(Factory));
        table.insert(session(&SessionId::new().to_string(), "first"));
        let made = table.select(Some(NEW)).await.unwrap();
        assert_eq!(table.len(), 2);
        assert_eq!(table.list()[1].id, made.id);
        assert_eq!(
            table.control(submit(&made.id)).unwrap(),
            serde_json::json!("made"),
            "a request naming the new session reaches it"
        );
    }

    #[tokio::test]
    async fn new_without_a_factory_is_refused() {
        let table = Sessions::single(session(&SessionId::new().to_string(), "a"));
        assert!(table.select(Some(NEW)).await.is_err());
    }

    #[test]
    fn requests_route_by_the_session_they_name() {
        let table = Sessions::new();
        let (a, b) = (SessionId::new().to_string(), SessionId::new().to_string());
        table.insert(session(&a, "a"));
        table.insert(session(&b, "b"));
        assert_eq!(table.control(submit(&b)).unwrap(), serde_json::json!("b"));
        assert_eq!(table.control(submit(&a)).unwrap(), serde_json::json!("a"));
        let listed = table
            .control(Request::Query {
                id: ReqId::new(),
                of: QueryOf::Sessions {},
            })
            .unwrap();
        assert_eq!(listed["sessions"].as_array().unwrap().len(), 2);
        let cancel = Request::TurnCancel {
            id: ReqId::new(),
            session: SessionId::new(),
            turn: TurnId::new(),
        };
        assert!(matches!(
            table.control(cancel),
            Err(TransportError::Refused(_))
        ));
    }

    #[test]
    fn history_sits_below_the_ring() {
        let hub = Hub::new("s");
        let ev = orrery_agui::AguiEvent::StateSnapshot {
            snapshot: serde_json::json!({}),
        };
        let held = vec![
            Frame {
                seq: 40,
                merged_from: None,
                event: ev.clone(),
            },
            Frame {
                seq: 41,
                merged_from: None,
                event: ev.clone(),
            },
        ];
        let history = vec![Frame {
            seq: 1,
            merged_from: None,
            event: ev,
        }];
        let all = with_history(history, held);
        assert_eq!(
            all.iter().map(|f| f.seq).collect::<Vec<_>>(),
            vec![39, 40, 41]
        );
        drop(hub);
    }
}
