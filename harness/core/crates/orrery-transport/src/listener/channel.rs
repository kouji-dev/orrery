//! One client on a message channel: the protocol a WebSocket and a relayed
//! connection share (harness decision 0045).
//!
//! The pipe frames each body with a length; a message channel already has
//! one, so the body *is* the message. JSON text, always:
//!
//! 1. client → server: a [`Hello`];
//! 2. server → client: a [`HelloAck`] (with `refused` set, and nothing after,
//!    when the client is not let in);
//! 3. server → client: one AG-UI frame per message, replay first;
//! 4. client → server: one control [`Request`](orrery_proto::Request) per
//!    message, each answered by one [`Reply`](crate::reply::Reply).
//!
//! # A client that names no session, on a node that holds none
//!
//! One rule, for every message channel (the node's own `/ws` and a relayed
//! client alike): a `Hello` that names no session — no `session`, no
//! `?session=`, nothing after the relay's `/client/<machine>/` — reaching a
//! node that holds no session yet (a container node before its first one) is
//! **let in on no session** rather than refused. Its `HelloAck` carries no
//! `session` and `refused` is unset; it may ask the node-level requests the
//! table owns — `sessions.list`, `sessions.new`, `sessions.end` — and any
//! other request is answered with an error naming the fix (start one with
//! `sessions.new`, then attach to its id). No frames flow: there is no
//! session to stream. This is how the desktop app, the web app and `orrery attach`
//! start the first session on another machine. A client that names no
//! session on a node that holds one gets that node's first session, as
//! before; naming `new` still starts one at the handshake.
//!
//! The channel is a stream of incoming messages and a sender of outgoing
//! ones, so the same code serves a socket (`listener::ws`) and one of the
//! many clients a relay multiplexes over a node's single outbound socket
//! (`orrery-relay`).

use std::sync::Arc;
use std::time::Duration;

use futures_util::{Stream, StreamExt};
use serde::Serialize;
use tokio::sync::mpsc;

use crate::error::TransportError;
use crate::frame::{Hello, WireFormat};
use crate::listener::http::Declared;
use crate::listener::pipe::HelloAck;
use crate::node::{Sessions, with_history};
use crate::reply::{Reply, answer_on};

/// A connection's [`Push`](crate::node::Push), drained into `out` as text:
/// what `terminal.attach` and `view.*` stream (decision 0145).
fn pushed_into(out: &mpsc::Sender<String>) -> (crate::node::Push, tokio::task::JoinHandle<()>) {
    let (push, mut pushed) = mpsc::channel::<serde_json::Value>(crate::node::PUSH_DEPTH);
    let out = out.clone();
    let drain = tokio::spawn(async move {
        while let Some(value) = pushed.recv().await {
            if out.send(value.to_string()).await.is_err() {
                return;
            }
        }
    });
    (push, drain)
}

/// How a channel's client was let as far as the handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admission {
    /// On this machine (a loopback peer): no token is fine, a bad one is not.
    Local,
    /// From elsewhere: a token the node signed, or nothing.
    Remote,
    /// Through the relay, which checked the client's account against this
    /// node's before it opened the channel (decision 0045). The node takes
    /// the relay's word and checks no token of its own.
    Relayed,
}

/// What a channel is served with.
#[derive(Clone, Debug)]
pub struct ChannelOpts {
    /// The coalescing tick this client gets.
    pub tick: Duration,
    /// How it got here.
    pub admission: Admission,
    /// A token presented outside the `Hello` (an `Authorization` header, a
    /// `?token=`). The `Hello`'s own wins when both are there.
    pub token: Option<String>,
    /// The session to use when the `Hello` names none (the relay's
    /// `/client/<machine>/<session>` path).
    pub session: Option<String>,
}

impl ChannelOpts {
    /// A client with the default everything but how it got here.
    #[must_use]
    pub fn new(tick: Duration, admission: Admission) -> Self {
        Self {
            tick,
            admission,
            token: None,
            session: None,
        }
    }
}

/// A refused acknowledgement, as text: what a channel sends instead of
/// letting a client in, and then nothing.
#[must_use]
pub fn refusal(why: impl Into<String>) -> String {
    let ack = HelloAck {
        format: WireFormat::Json,
        protocol: orrery_agui::AGUI_PROTOCOL_VERSION.to_owned(),
        last_seq: None,
        replay_too_old: None,
        session: None,
        machine: None,
        conn: None,
        refused: Some(why.into()),
    };
    serde_json::to_string(&ack).unwrap_or_default()
}

fn json<T: Serialize>(value: &T) -> Result<String, TransportError> {
    serde_json::to_string(value).map_err(|e| TransportError::Codec(e.to_string()))
}

/// Serve one client on a message channel until either side hangs up.
///
/// # Errors
///
/// [`TransportError::Closed`] when the outgoing side went away mid-stream,
/// [`TransportError::Codec`] when a frame would not encode.
pub async fn serve_channel<I>(
    sessions: Arc<Sessions>,
    opts: ChannelOpts,
    mut inbound: I,
    out: mpsc::Sender<String>,
) -> Result<(), TransportError>
where
    I: Stream<Item = String> + Unpin + Send + 'static,
{
    let Some(first) = inbound.next().await else {
        return Ok(());
    };
    let hello: Hello = match serde_json::from_str(&first) {
        Ok(hello) => hello,
        Err(e) => {
            let _ = out
                .send(refusal(format!(
                    "the first message must be a Hello ({e}); see harness decision 0045"
                )))
                .await;
            return Ok(());
        }
    };
    if sessions.bridge_only() && !sessions.is_bridge(hello.bridge.as_deref()) {
        let _ = out
            .send(refusal(crate::node::Sessions::BRIDGE_ONLY.to_owned()))
            .await;
        return Ok(());
    }
    let local = opts.admission == Admission::Local;
    if opts.admission != Admission::Relayed {
        let token = hello.token.as_deref().or(opts.token.as_deref());
        if let Err(why) = crate::auth::admit(sessions.auth(), token, local) {
            let _ = out.send(refusal(why)).await;
            return Ok(());
        }
    }
    let selector = hello
        .session
        .as_deref()
        .or(opts.session.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if selector.is_none() && sessions.find(None).is_err() {
        serve_node_only(&sessions, inbound, &out).await;
        return Ok(());
    }
    let session = match sessions.select(selector).await {
        Ok(session) => session,
        Err(why) => {
            let _ = out.send(refusal(why)).await;
            return Ok(());
        }
    };
    // On the consent board while connected (decision 0041 section 2).
    let declared = Declared {
        client: hello.client.clone(),
        draws: hello.draws.clone(),
    };
    let attached = match &session.gate {
        Some(gate) => match gate.attach(&declared) {
            Ok(guard) => Some(guard),
            Err(why) => {
                let _ = out.send(refusal(why)).await;
                return Ok(());
            }
        },
        None => None,
    };
    // Who every request on this connection is from (decision 0058). The
    // relay's word on the account is taken only from the relay.
    let mut sender =
        crate::listener::sender_of(sessions.next_conn(), &declared, session.gate.as_ref());
    if opts.admission == Admission::Relayed {
        sender.user.clone_from(&hello.user);
        sender.account.clone_from(&hello.account);
    }
    let conn = sender.conn;
    let bridge = sessions.is_bridge(hello.bridge.as_deref());
    let connected = sessions.connected(sender, &session, false);

    // Subscribe before joining; the overlap is dropped below by number.
    let mut stream = session.hub.subscribe(opts.tick);
    let join = session.hub.join(hello.since);
    let (mut replay, replay_too_old) = match join.replay {
        Ok(frames) => (frames, None),
        Err(crate::ReplayError::TooOld { earliest }) => match &session.cold {
            Some(cold) => (with_history(cold.history().await, join.held), None),
            None => (Vec::new(), Some(earliest)),
        },
    };
    replay.extend(join.snapshot);
    let ack = HelloAck {
        // A message channel is JSON whatever the `Hello` asked for: a browser
        // has no CBOR codec, and a relay forwards text.
        format: WireFormat::Json,
        protocol: orrery_agui::AGUI_PROTOCOL_VERSION.to_owned(),
        last_seq: join.last,
        replay_too_old,
        session: Some(session.id.clone()).filter(|id| !id.is_empty()),
        machine: sessions.machine(),
        conn: Some(conn),
        refused: None,
    };
    out.send(json(&ack)?)
        .await
        .map_err(|_| TransportError::Closed)?;
    for frame in &replay {
        out.send(json(frame)?)
            .await
            .map_err(|_| TransportError::Closed)?;
    }

    // One task answers requests, this one writes frames: a client that
    // stops reading stalls its own writer and nothing else.
    let replies = out.clone();
    let table = Arc::clone(&sessions);
    let mine = session.clone();
    let from = connected.sender().clone();
    let (push, drain) = pushed_into(&out);
    let mut reader = tokio::spawn(async move {
        while let Some(text) = inbound.next().await {
            let reply = match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(raw) => {
                    match answer_on(&table, &mine, raw, local, bridge, &from, Some(&push)).await {
                        Some(reply) => reply,
                        // Its reply comes through `push`.
                        None => continue,
                    }
                }
                Err(e) => Reply::err(None, format!("not JSON: {e}")),
            };
            let Ok(text) = serde_json::to_string(&reply) else {
                continue;
            };
            if replies.send(text).await.is_err() {
                return;
            }
        }
    });
    let seen = join.last;
    let writing = async {
        while let Some(batch) = stream.next_batch().await {
            for frame in batch {
                if seen.is_some_and(|seen| frame.seq <= seen) {
                    continue;
                }
                out.send(json(&frame)?)
                    .await
                    .map_err(|_| TransportError::Closed)?;
            }
        }
        Ok::<(), TransportError>(())
    };
    let result = tokio::select! {
        result = writing => result,
        _ = &mut reader => Ok(()),
    };
    reader.abort();
    drain.abort();
    drop(attached);
    drop(connected);
    result
}

/// What a client let in on no session is told when it asks a session's
/// request (module docs).
pub const NO_SESSION: &str = "this machine holds no session yet, so this connection is on none: start one with `sessions.new`, then attach to its id";

/// Serve a client let in on no session (module docs): a `HelloAck` with no
/// session, then node-level requests only, until it hangs up. The caller has
/// already read the `Hello` and checked the client may in.
pub async fn serve_node_only<I>(sessions: &Sessions, mut inbound: I, out: &mpsc::Sender<String>)
where
    I: Stream<Item = String> + Unpin,
{
    let ack = HelloAck {
        format: WireFormat::Json,
        protocol: orrery_agui::AGUI_PROTOCOL_VERSION.to_owned(),
        last_seq: None,
        replay_too_old: None,
        session: None,
        machine: sessions.machine(),
        conn: None,
        refused: None,
    };
    let Ok(text) = json(&ack) else {
        return;
    };
    if out.send(text).await.is_err() {
        return;
    }
    let (push, drain) = pushed_into(out);
    // The drain goes with this connection, however it ends.
    let _drain = AbortOnDrop(drain);
    while let Some(text) = inbound.next().await {
        let reply = match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(raw) => match sessions.node_request_on(&raw, Some(&push)).await {
                Some(crate::node::NodeAnswer::Reply(reply)) => reply,
                Some(crate::node::NodeAnswer::Pushed) => continue,
                None => Reply::err(
                    raw.get("id")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                    NO_SESSION,
                ),
            },
            Err(e) => Reply::err(None, format!("not JSON: {e}")),
        };
        let Ok(text) = serde_json::to_string(&reply) else {
            continue;
        };
        if out.send(text).await.is_err() {
            return;
        }
    }
}

/// Aborts its task when dropped.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
