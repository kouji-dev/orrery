//! The three listeners, and the one control surface they share.
//!
//! | Transport | Used by |
//! |---|---|
//! | [`inproc`] | `orrery` (ratatui), `orrery run`, single-shot |
//! | [`pipe`] | `orrery attach` on the same machine |
//! | [`http`] | Ink, any AG-UI client, the desktop app later |
//! | [`ws`] | a browser, the relay, `orrery attach machine/session` |
//!
//! TCP + TLS is phase 4, same frames, `tokio-rustls`.
//!
//! # What stays ours
//!
//! AG-UI's input path is a run invocation, not a session protocol.
//! `session.attach(since)`, `turn.cancel`, `intent` and `query` have no
//! counterpart in it, so they ride a control RPC — `POST /control` over HTTP,
//! a [`Request`](orrery_proto::Request) frame on the byte-stream transports,
//! and a plain method call in-process. Three spellings, one vocabulary.

pub mod channel;
pub mod http;
pub mod inproc;
pub mod pipe;
pub mod ws;

use orrery_proto::{Request, Sender};

use crate::error::TransportError;

/// What a listener hands a control request to.
///
/// The kernel implements it. Nothing in this crate does: the transport's job is
/// to get a [`Request`] to somebody who can answer it, not to answer it.
pub trait ControlHandler: Send + Sync + 'static {
    /// Handle one control request.
    ///
    /// # Errors
    ///
    /// Whatever the kernel could not do.
    fn control(&self, request: Request) -> Result<serde_json::Value, TransportError>;

    /// Handle one control request from `sender`, the connection that carried
    /// it (decision 0058). A handler that does not care who asks keeps the
    /// default, which is [`Self::control`].
    ///
    /// # Errors
    ///
    /// As [`Self::control`], and the refusals that depend on who asked
    /// ([`TransportError::Denied`]).
    fn control_from(
        &self,
        sender: &Sender,
        request: Request,
    ) -> Result<serde_json::Value, TransportError> {
        let _ = sender;
        self.control(request)
    }

    /// `sender`'s connection closed: what it alone was asked (a flow's
    /// question) is over (decision 0058 §5).
    fn detached(&self, sender: &Sender) {
        let _ = sender;
    }
}

/// One connection on a session, from admission to hang-up: dropping it is the
/// client leaving, which the session's control is told
/// ([`ControlHandler::detached`]).
pub struct Connected {
    sender: Sender,
    control: std::sync::Arc<dyn ControlHandler>,
    table: Option<std::sync::Arc<crate::node::Conns>>,
}

impl std::fmt::Debug for Connected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connected")
            .field("sender", &self.sender)
            .finish_non_exhaustive()
    }
}

impl Connected {
    /// A connection, told to `control` when it ends; `table` holds it while
    /// it lasts (the HTTP listener looks a `POST /control` up there).
    pub(crate) fn new(
        sender: Sender,
        control: std::sync::Arc<dyn ControlHandler>,
        table: Option<std::sync::Arc<crate::node::Conns>>,
    ) -> Self {
        Self {
            sender,
            control,
            table,
        }
    }

    /// Who this connection is.
    #[must_use]
    pub fn sender(&self) -> &Sender {
        &self.sender
    }
}

impl Drop for Connected {
    fn drop(&mut self) {
        if let Some(table) = &self.table {
            table.remove(self.sender.conn);
        }
        self.control.detached(&self.sender);
    }
}

impl<F> ControlHandler for F
where
    F: Fn(Request) -> Result<serde_json::Value, TransportError> + Send + Sync + 'static,
{
    fn control(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        self(request)
    }
}

/// What a declared client holds when its gate says nothing else: `draw` and
/// `consent` for a client that says what it draws, nothing for one that
/// does not (decision 0041 §2).
#[must_use]
pub fn declared_grants(declared: &http::Declared) -> Vec<String> {
    if declared.draws.is_some() {
        vec!["draw".to_owned(), orrery_proto::sender::CONSENT.to_owned()]
    } else {
        Vec::new()
    }
}

/// The sender a connection is, from what it declared: the gate's grants,
/// else [`declared_grants`].
#[must_use]
pub fn sender_of(
    conn: orrery_proto::ConnId,
    declared: &http::Declared,
    gate: Option<&std::sync::Arc<dyn http::AttachGate>>,
) -> Sender {
    Sender {
        conn,
        client: declared.client.clone(),
        draws: declared.draws.clone().unwrap_or_default(),
        grants: gate.map_or_else(|| declared_grants(declared), |g| g.grants(declared)),
        user: None,
        account: None,
    }
}
