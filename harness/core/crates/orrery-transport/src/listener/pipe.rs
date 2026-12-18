//! The named-pipe / UDS listener: `orrery attach` on the same machine.
//!
//! `interprocess` gives one API over both, so there is no `#[cfg]` fork here and
//! no second framing story on Windows. Frames are length-prefixed
//! ([`crate::frame`]); the format is negotiated by the first frame, which is
//! always JSON.
//!
//! A disconnect is not the end of anything. The turn is the kernel's, not the
//! connection's: a client that drops mid-turn comes back with
//! `session.attach(since)` and is handed the gap.

use std::time::Duration;

use interprocess::local_socket::ListenerOptions;
use interprocess::local_socket::tokio::prelude::*;
use orrery_agui::Frame;
use orrery_platform::{Channels as _, Os};
use orrery_proto::Request;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::JoinHandle;

use std::sync::Arc;

use crate::error::TransportError;
use crate::frame::{Codec, Hello, WireFormat, read_body, write_body};
use crate::listener::ControlHandler;
use crate::listener::http::Declared;
use crate::node::{NodeSession, Sessions, with_history};
use crate::reply::Inbound;
use crate::{ClientStream, Hub};

/// What the server says back to a [`Hello`]. Always JSON, like the `Hello`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HelloAck {
    /// The format that was agreed. Never anything the client did not ask for.
    pub format: WireFormat,
    /// The protocol version this server speaks.
    pub protocol: String,
    /// The last `seq` the session has reached, so a client knows how far behind
    /// it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seq: Option<u64>,
    /// Set when the requested `since` was older than the replay ring and the
    /// client has to ask the session store instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_too_old: Option<u64>,
    /// The session this connection is on: the one `Hello.session` selected,
    /// or the one `new` started (platform plan 01).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The machine the session runs on: the node's id on the account once
    /// joined, its host name before (harness decision 0046), so a client can
    /// say where it is streaming from. Absent on a bare `serve`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// The number this connection was given (decision 0058): a flow's
    /// question whose `requester.conn` is another is somebody else's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conn: Option<orrery_proto::ConnId>,
    /// Why the connection was refused, in words that say what to do. Nothing
    /// follows a refused acknowledgement; the connection closes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// A running pipe listener.
#[derive(Debug)]
pub struct PipeServer {
    name: String,
    task: JoinHandle<()>,
}

impl PipeServer {
    /// The name clients connect to.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Stop accepting. Connections already open are dropped with it.
    pub fn shutdown(self) {
        self.task.abort();
    }
}

/// Start accepting connections on `name`, for one session.
///
/// Every connection gets its own [`ClientStream`], which means its own
/// coalescer: a client attached from a terminal that has been scrolled away
/// does not slow down the one that is being watched.
///
/// # Errors
///
/// [`TransportError::Io`] when the name is taken or cannot be created.
pub fn serve<H>(
    name: &str,
    hub: Hub,
    tick: Duration,
    control: H,
) -> Result<PipeServer, TransportError>
where
    H: ControlHandler,
{
    let session = NodeSession::new(String::new(), hub, Arc::new(control));
    serve_node(name, Arc::new(Sessions::single(session)), tick)
}

/// Start accepting connections on `name`, for every session a node holds.
///
/// The `Hello` selects the session (`session`: an id, `new`, or nothing for
/// the node's first), presents the client's token, and declares what it
/// draws; see [`crate::node`] and [`crate::auth`]. Only this user can reach the
/// name ([`orrery_platform::Channels::shared_name`]), so a client without a token
/// is let in and one with a token is held to it.
///
/// # Errors
///
/// [`TransportError::Io`] when the name is taken or cannot be created.
pub fn serve_node(
    name: &str,
    sessions: Arc<Sessions>,
    tick: Duration,
) -> Result<PipeServer, TransportError> {
    let ns = Os::shared_name(name, true).map_err(TransportError::Io)?;
    let listener = orrery_platform::owner_only_listener(ListenerOptions::new().name(ns))
        .and_then(|o| o.create_tokio())
        .map_err(TransportError::Io)?;
    let owned = name.to_owned();
    let task = tokio::spawn(async move {
        loop {
            let Ok(conn) = listener.accept().await else {
                continue;
            };
            let sessions = Arc::clone(&sessions);
            tokio::spawn(async move {
                if let Err(err) = connection(conn, sessions, tick).await {
                    tracing::debug!(?err, "pipe connection ended");
                }
            });
        }
    });
    Ok(PipeServer { name: owned, task })
}

/// Refuse a connection: an acknowledgement that says why, then nothing.
async fn refuse<W: AsyncWrite + Unpin>(
    writer: &mut W,
    hello: &Hello,
    why: String,
) -> Result<(), TransportError> {
    let ack = HelloAck {
        format: hello.format,
        protocol: orrery_agui::AGUI_PROTOCOL_VERSION.to_owned(),
        last_seq: None,
        replay_too_old: None,
        session: None,
        machine: None,
        conn: None,
        refused: Some(why),
    };
    write_body(writer, &Codec::new(WireFormat::Json).encode(&ack)?).await
}

async fn connection<S>(
    conn: S,
    sessions: Arc<Sessions>,
    tick: Duration,
) -> Result<(), TransportError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (mut reader, mut writer) = tokio::io::split(conn);

    // The handshake is JSON whatever comes next, because the frame that names
    // the format cannot be in the format it names.
    let json = Codec::new(WireFormat::Json);
    let hello: Hello = json.decode(&read_body(&mut reader).await?)?;
    let codec = Codec::new(hello.format);

    if sessions.bridge_only() && !sessions.is_bridge(hello.bridge.as_deref()) {
        return refuse(
            &mut writer,
            &hello,
            crate::node::Sessions::BRIDGE_ONLY.to_owned(),
        )
        .await;
    }
    // This user's by construction: no token is fine, a bad one is not.
    if let Err(why) = crate::auth::admit(sessions.auth(), hello.token.as_deref(), true) {
        return refuse(&mut writer, &hello, why).await;
    }
    let session = match sessions.select(hello.session.as_deref()).await {
        Ok(session) => session,
        Err(why) => return refuse(&mut writer, &hello, why).await,
    };
    // On the consent board while connected, as an HTTP subscriber is
    // (decision 0041 section 2): a client that draws consent may answer.
    let declared = Declared {
        client: hello.client.clone(),
        draws: hello.draws.clone(),
    };
    let attached = match &session.gate {
        Some(gate) => match gate.attach(&declared) {
            Ok(guard) => Some(guard),
            Err(why) => return refuse(&mut writer, &hello, why).await,
        },
        None => None,
    };
    // Who every request on this connection is from (decision 0058): a local
    // pipe client is its own requester, like any other.
    let connected = sessions.connected(
        crate::listener::sender_of(sessions.next_conn(), &declared, session.gate.as_ref()),
        &session,
        false,
    );
    let hub = session.hub.clone();

    // Subscribe before joining, so nothing published in between is lost; the
    // overlap is dropped below by number.
    let mut stream: ClientStream = hub.subscribe(tick);
    let join = hub.join(hello.since);
    let (mut replay, replay_too_old) = match join.replay {
        Ok(frames) => (frames, None),
        Err(crate::ReplayError::TooOld { earliest }) => match &session.cold {
            // Past the ring: the store's history, then what the ring holds.
            Some(cold) => (with_history(cold.history().await, join.held), None),
            None => (Vec::new(), Some(earliest)),
        },
    };
    // The screen as it stands, to this client alone (platform plan 01 gap 6).
    replay.extend(join.snapshot);
    let ack = HelloAck {
        format: hello.format,
        protocol: orrery_agui::AGUI_PROTOCOL_VERSION.to_owned(),
        last_seq: join.last,
        replay_too_old,
        session: Some(session.id.clone()).filter(|id| !id.is_empty()),
        machine: sessions.machine(),
        conn: Some(connected.sender().conn),
        refused: None,
    };
    write_body(&mut writer, &json.encode(&ack)?).await?;

    for frame in replay {
        write_body(&mut writer, &codec.encode(&frame)?).await?;
    }

    // One task reads control requests and answers each with a reply frame
    // (harness decision 0045), one writes frames; they share the writer a
    // whole frame at a time. A client that stops reading stalls its own
    // writer and nothing else. Requests go to this connection's session,
    // whichever id they carry.
    let writer = std::sync::Arc::new(tokio::sync::Mutex::new(writer));
    let replies = std::sync::Arc::clone(&writer);
    // What node-level requests stream on this connection (decision 0145), a
    // whole message at a time like everything else.
    let (push, mut pushed) =
        tokio::sync::mpsc::channel::<serde_json::Value>(crate::node::PUSH_DEPTH);
    let pushes = std::sync::Arc::clone(&writer);
    let drain = tokio::spawn(async move {
        while let Some(value) = pushed.recv().await {
            let Ok(body) = codec.encode(&value) else {
                continue;
            };
            if write_body(&mut *pushes.lock().await, &body).await.is_err() {
                return;
            }
        }
    });
    let mine = session.clone();
    let table = Arc::clone(&sessions);
    let from = connected.sender().clone();
    let mut reader_task = tokio::spawn(async move {
        loop {
            let Ok(body) = read_body(&mut reader).await else {
                return;
            };
            // The node's own requests (`sessions.new`, …) first; they have no
            // `Request` type, so the body is read as a value once.
            let reply = match codec.decode::<serde_json::Value>(&body) {
                Ok(raw) => match table.node_request_on(&raw, Some(&push)).await {
                    Some(crate::node::NodeAnswer::Reply(reply)) => reply,
                    // Its reply comes through `push`.
                    Some(crate::node::NodeAnswer::Pushed) => continue,
                    None => match (
                        // A pipe is never the node's bridge (that is a socket).
                        crate::reply::forwarded(&from, &raw, false),
                        serde_json::from_value::<Request>(raw),
                    ) {
                        (from, Ok(request)) => crate::reply::answer_request(&mine, request, &from),
                        (_, Err(e)) => {
                            crate::reply::Reply::err(None, format!("not a control request: {e}"))
                        }
                    },
                },
                Err(e) => crate::reply::Reply::err(None, format!("not a control request: {e}")),
            };
            let Ok(body) = codec.encode(&reply) else {
                continue;
            };
            if write_body(&mut *replies.lock().await, &body).await.is_err() {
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
                let body = codec.encode(&frame)?;
                write_body(&mut *writer.lock().await, &body).await?;
            }
        }
        Ok::<(), TransportError>(())
    };
    // The client hanging up ends the reader; that is the connection over,
    // even with nothing to write (it leaves the consent board now, not at
    // the next frame).
    let write_result = tokio::select! {
        result = writing => result,
        _ = &mut reader_task => Ok(()),
    };

    reader_task.abort();
    drain.abort();
    // Off the consent board with the connection.
    drop(attached);
    drop(connected);
    write_result
}

/// A connected pipe client.
#[derive(Debug)]
pub struct PipeClient<S> {
    reader: tokio::io::ReadHalf<S>,
    writer: tokio::io::WriteHalf<S>,
    codec: Codec,
    ack: HelloAck,
}

/// Connect to a pipe listener.
///
/// # Errors
///
/// [`TransportError::Io`] when the name is not being served, or
/// [`TransportError::Codec`] when the handshake is not understood.
pub async fn connect(
    name: &str,
    hello: Hello,
) -> Result<PipeClient<interprocess::local_socket::tokio::Stream>, TransportError> {
    let ns = Os::shared_name(name, false).map_err(TransportError::Io)?;
    let conn = interprocess::local_socket::tokio::Stream::connect(ns)
        .await
        .map_err(TransportError::Io)?;
    // Before a byte goes out: the name may have been taken first by another account (audit S12).
    orrery_platform::served_by_this_user(&conn).map_err(TransportError::Io)?;
    let (mut reader, mut writer) = tokio::io::split(conn);
    let json = Codec::new(WireFormat::Json);
    write_body(&mut writer, &json.encode(&hello)?).await?;
    let ack: HelloAck = json.decode(&read_body(&mut reader).await?)?;
    if let Some(why) = ack.refused {
        return Err(TransportError::Refused(why));
    }
    Ok(PipeClient {
        reader,
        writer,
        codec: Codec::new(ack.format),
        ack,
    })
}

impl<S> PipeClient<S>
where
    S: AsyncRead + AsyncWrite,
{
    /// What the server said at the handshake.
    #[must_use]
    pub fn ack(&self) -> &HelloAck {
        &self.ack
    }

    /// The next frame, or `None` when the connection closes. Replies to
    /// requests are stepped over: [`PipeClient::next_message`] has them.
    pub async fn next_frame(&mut self) -> Option<Frame> {
        next_frame_of(&mut self.reader, self.codec).await
    }

    /// The next frame or reply, or `None` when the connection closes.
    pub async fn next_message(&mut self) -> Option<Inbound> {
        loop {
            let body = read_body(&mut self.reader).await.ok()?;
            if let Ok(message) = self.codec.decode::<Inbound>(&body) {
                return Some(message);
            }
        }
    }

    /// Send a control request.
    ///
    /// # Errors
    ///
    /// [`TransportError::Io`] or [`TransportError::Codec`].
    pub async fn send(&mut self, request: &Request) -> Result<(), TransportError> {
        let body = self.codec.encode(request)?;
        write_body(&mut self.writer, &body).await
    }

    /// Split into a half that reads frames and a half that sends requests,
    /// so a renderer can draw while its keys are being sent.
    #[must_use]
    pub fn into_split(self) -> (PipeFrames<S>, PipeRequests<S>) {
        (
            PipeFrames {
                reader: self.reader,
                codec: self.codec,
            },
            PipeRequests {
                writer: self.writer,
                codec: self.codec,
            },
        )
    }
}

/// The reading half of a [`PipeClient`].
#[derive(Debug)]
pub struct PipeFrames<S> {
    reader: tokio::io::ReadHalf<S>,
    codec: Codec,
}

impl<S: AsyncRead> PipeFrames<S> {
    /// The next frame, or `None` when the connection closes. Replies to
    /// requests are stepped over.
    pub async fn next_frame(&mut self) -> Option<Frame> {
        next_frame_of(&mut self.reader, self.codec).await
    }

    /// The next frame or reply, or `None` when the connection closes: for a
    /// client that needs what its requests answered (`turn.submit`'s turn).
    pub async fn next_message(&mut self) -> Option<Inbound> {
        loop {
            let body = read_body(&mut self.reader).await.ok()?;
            if let Ok(message) = self.codec.decode::<Inbound>(&body) {
                return Some(message);
            }
        }
    }
}

/// The next frame on a pipe, stepping over replies (decision 0045).
async fn next_frame_of<R: AsyncRead + Unpin>(reader: &mut R, codec: Codec) -> Option<Frame> {
    loop {
        let body = read_body(reader).await.ok()?;
        match codec.decode::<Inbound>(&body) {
            Ok(Inbound::Frame(frame)) => return Some(frame),
            Ok(Inbound::Reply(_)) => {}
            // What it always did with a body it could not read: the end.
            Err(_) => return None,
        }
    }
}

/// The writing half of a [`PipeClient`].
#[derive(Debug)]
pub struct PipeRequests<S> {
    writer: tokio::io::WriteHalf<S>,
    codec: Codec,
}

impl<S: AsyncWrite> PipeRequests<S> {
    /// Send a control request.
    ///
    /// # Errors
    ///
    /// [`TransportError::Io`] or [`TransportError::Codec`].
    pub async fn send(&mut self, request: &Request) -> Result<(), TransportError> {
        let body = self.codec.encode(request)?;
        write_body(&mut self.writer, &body).await
    }
}
