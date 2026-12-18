//! The answer to a control request, on the transports that carry frames.
//!
//! `POST /control` has always answered in its response body. A pipe and a
//! WebSocket carry frames one way and requests the other, and a request used
//! to get nothing back: what it did showed up as frames, and what it *said*
//! (`sessions.list`, a `state.watch`'s first value, a refusal) was lost.
//! Harness decision 0045 gives it a frame of its own:
//!
//! ```json
//! {"t":"reply","reqId":"<the request's id>","ok":true,"value":{...}}
//! {"t":"reply","reqId":"<the request's id>","ok":false,"error":"what to do"}
//! {"t":"reply","reqId":"<the request's id>","ok":false,"error":"what to do","code":"too_large"}
//! {"t":"reply","reqId":"<the request's id>","ok":false,"error":"why; fix","refused":{"why":"…","fix":"…"}}
//! ```
//!
//! `code` is there when the request has stable codes (`workspace.*`, harness
//! decision 0051).
//!
//! One per request, after the request has been handled, on the same stream as
//! the frames. A frame always has a `seq` and never a `t`; a reply always has
//! a `t` and never a `seq`, so a client that does not know replies skips them
//! (the TS SDK's frame filter already does). Over HTTP the response body is
//! the reply's `value` and a non-2xx status is `ok: false`.

use orrery_agui::Frame;
use serde::{Deserialize, Serialize};

/// The `code` of a reply to a request this node does not have (harness decision 0180 §3): a client reads it by this
/// code, not by the words of serde's "unknown variant". A node from before it sends no code.
pub const UNSUPPORTED: &str = "unsupported";

/// The `code` of a view call's reply when the path it names is not there (the file system said not found): an
/// answer a view branches on (an empty state), not the node's fault. A node from before it sends no code.
pub const MISSING: &str = "missing";

/// The tag a [`Reply`] carries in `t`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplyTag {
    /// `"reply"`, the only value.
    #[default]
    #[serde(rename = "reply")]
    Reply,
}

/// The answer to one control request (module docs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    /// Always `"reply"`.
    pub t: ReplyTag,
    /// The `id` of the request this answers. Absent only when the request
    /// was so malformed it had none.
    #[serde(rename = "reqId", default, skip_serializing_if = "Option::is_none")]
    pub req_id: Option<String>,
    /// Whether the request was carried out.
    pub ok: bool,
    /// What it answered, when `ok`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
    /// Why not, in words that say what to do, when not `ok`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Why not, as a stable code a client can branch on, when the request
    /// has one (`workspace.*`, harness decision 0051). Over HTTP it is the
    /// `x-orrery-code` header of the refusal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Why policy refused it, and the fix, when it did (a view's call,
    /// decision 0143). `error` says the same in one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<orrery_proto::view::Refused>,
}

impl Reply {
    /// A request carried out.
    #[must_use]
    pub fn ok(req_id: Option<String>, value: serde_json::Value) -> Self {
        Self {
            t: ReplyTag::Reply,
            req_id,
            ok: true,
            value: Some(value),
            error: None,
            code: None,
            refused: None,
        }
    }

    /// A request refused or failed.
    #[must_use]
    pub fn err(req_id: Option<String>, error: impl Into<String>) -> Self {
        Self {
            t: ReplyTag::Reply,
            req_id,
            ok: false,
            value: None,
            error: Some(error.into()),
            code: None,
            refused: None,
        }
    }

    /// A request refused by policy, with why and the fix.
    #[must_use]
    pub fn refused(req_id: Option<String>, refused: orrery_proto::view::Refused) -> Self {
        Self {
            refused: Some(refused.clone()),
            ..Self::err(req_id, refused.to_string())
        }
    }

    /// A request refused, with a stable code.
    #[must_use]
    pub fn failed(
        req_id: Option<String>,
        code: impl Into<String>,
        error: impl Into<String>,
    ) -> Self {
        Self {
            code: Some(code.into()),
            ..Self::err(req_id, error)
        }
    }
}

/// What arrives from a server after the handshake: a frame, or a reply.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Inbound {
    /// The answer to a request this client sent.
    Reply(Reply),
    /// An AG-UI frame.
    Frame(Frame),
}

/// Answer one control request a frame-carrying transport received
/// (`raw` is the request's JSON): the node's own questions by the table
/// (`sessions.list`, `sessions.new`, `sessions.end`, `node.stop`), the rest by
/// the connection's session.
///
/// `local` is whether the client is on this machine, which `node.stop`
/// requires.
pub async fn answer(
    sessions: &crate::node::Sessions,
    session: &crate::node::NodeSession,
    raw: serde_json::Value,
    local: bool,
    bridge: bool,
    sender: &orrery_proto::Sender,
) -> Reply {
    answer_on(sessions, session, raw, local, bridge, sender, None)
        .await
        .unwrap_or_else(|| Reply::err(None, "answered later, with nowhere to send it"))
}

/// [`answer`] on a connection that carries frames: `push` takes what a
/// node-level request streams (decision 0145) and the replies it sends later.
/// `None`: the reply went, or will go, through `push`.
pub async fn answer_on(
    sessions: &crate::node::Sessions,
    session: &crate::node::NodeSession,
    raw: serde_json::Value,
    local: bool,
    bridge: bool,
    sender: &orrery_proto::Sender,
    push: Option<&crate::node::Push>,
) -> Option<Reply> {
    let req_id = raw
        .get("id")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    match sessions.node_request_on(&raw, push).await {
        Some(crate::node::NodeAnswer::Reply(reply)) => return Some(reply),
        Some(crate::node::NodeAnswer::Pushed) => return None,
        None => {}
    }
    Some(answer_rest(sessions, session, raw, local, bridge, sender, req_id).await)
}

async fn answer_rest(
    sessions: &crate::node::Sessions,
    session: &crate::node::NodeSession,
    raw: serde_json::Value,
    local: bool,
    bridge: bool,
    sender: &orrery_proto::Sender,
    req_id: Option<String>,
) -> Reply {
    use crate::listener::http::NODE_STOP;
    if let Some(reply) = sessions.bridge_request(&raw, bridge).await {
        return reply;
    }
    match raw.get("t").and_then(serde_json::Value::as_str) {
        Some(NODE_STOP) if local => {
            return if sessions.stop() {
                Reply::ok(req_id, serde_json::json!({ "stopping": true }))
            } else {
                Reply::err(req_id, "this listener cannot be stopped over the wire")
            };
        }
        Some(NODE_STOP) => {
            return Reply::err(
                req_id,
                "a node is stopped from its own machine: `orrery node down` there",
            );
        }
        _ => {}
    }
    let sender = forwarded(sender, &raw, bridge);
    let request: orrery_proto::Request = match serde_json::from_value(raw) {
        Ok(request) => request,
        Err(e) => return Reply::err(req_id, format!("not a control request: {e}")),
    };
    answer_request(session, request, &sender)
}

/// The field a forwarding connection (the node's bridge to a container's
/// `serve`, decision 0058 §3) names the request's own sender in.
pub const FROM: &str = "from";

/// Who a request is from: the connection's sender, or — when the connection
/// is the node's `bridge` and the request names one in [`FROM`] — that one,
/// held to what the connection itself may ([`orrery_proto::Sender::forwarded`]).
/// Any other connection's `from` is ignored: it cannot claim another's number.
#[must_use]
pub fn forwarded(
    sender: &orrery_proto::Sender,
    raw: &serde_json::Value,
    bridge: bool,
) -> orrery_proto::Sender {
    raw.get(FROM)
        .filter(|_| bridge)
        .and_then(|from| serde_json::from_value::<orrery_proto::Sender>(from.clone()).ok())
        .map_or_else(|| sender.clone(), |named| sender.forwarded(named))
}

/// Answer one decoded control request on a session, from `sender`.
#[must_use]
pub fn answer_request(
    session: &crate::node::NodeSession,
    request: orrery_proto::Request,
    sender: &orrery_proto::Sender,
) -> Reply {
    let req_id = Some(request.id().to_string());
    match session.control.control_from(sender, request) {
        Ok(value) => Reply::ok(req_id, value),
        Err(crate::TransportError::Denied { code, message }) => {
            Reply::failed(req_id, code, message)
        }
        Err(e) => Reply::err(req_id, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_nodes_bridge_names_a_sender() {
        let carrier = orrery_proto::Sender {
            conn: orrery_proto::ConnId(5),
            draws: vec!["consent".into()],
            grants: vec!["consent".into()],
            ..orrery_proto::Sender::default()
        };
        let raw = serde_json::json!({ "t": "turn.submit", FROM: { "conn": 2, "client": "web" } });
        assert_eq!(
            forwarded(&carrier, &raw, false),
            carrier,
            "a client's `from` is ignored"
        );
        let named = forwarded(&carrier, &raw, true);
        assert_eq!(
            (named.conn, named.client.as_deref()),
            (orrery_proto::ConnId(2), Some("web"))
        );

        let table = crate::node::Sessions::new().with_bridge(Some("s3cret".into()));
        assert!(table.is_bridge(Some("s3cret")));
        assert!(!table.is_bridge(Some("s3creT")) && !table.is_bridge(None));
        assert!(
            !crate::node::Sessions::new().is_bridge(Some("")),
            "no secret, no bridge"
        );
    }

    #[test]
    fn a_reply_and_a_frame_tell_themselves_apart() {
        let reply =
            serde_json::to_string(&Reply::ok(Some("r1".into()), serde_json::json!(1))).unwrap();
        assert_eq!(reply, r#"{"t":"reply","reqId":"r1","ok":true,"value":1}"#);
        assert!(matches!(
            serde_json::from_str::<Inbound>(&reply).unwrap(),
            Inbound::Reply(_)
        ));
        let frame = Frame::new(
            3,
            orrery_agui::AguiEvent::StateSnapshot {
                snapshot: serde_json::json!({}),
            },
        );
        let text = serde_json::to_string(&frame).unwrap();
        assert!(
            matches!(serde_json::from_str::<Inbound>(&text).unwrap(), Inbound::Frame(f) if f.seq == 3)
        );
    }
}
