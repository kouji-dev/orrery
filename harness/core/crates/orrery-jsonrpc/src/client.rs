//! The async peer: one connection, many calls, each cancellable on its own.
//!
//! # Why the desktop app's client could not carry this
//!
//! `ade/src-tauri/src/lsp/client.rs` is a synchronous `recv_timeout`
//! request/response over two OS threads per server. Three things it cannot do,
//! and all three are load-bearing here:
//!
//! - it cannot **stream** a delta;
//! - it cannot hold a long-lived **guest→broker callback** open, because the
//!   direction is baked in;
//! - it has no **per-call cancellation**: `turn.cancel` must reach one in-flight
//!   tool call, not the connection.
//!
//! What did carry over is the design: a pending map keyed by id, a stderr ring,
//! and an error shape that distinguishes "it said no" from "it is gone".

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use parking_lot::Mutex;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, BufReader};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::cancel;
use crate::error::RpcError;
use crate::framing::{Framing, read_frame, write_frame};
use crate::message::{Envelope, Id, Incoming};

/// What answers the frames that arrive unasked for.
///
/// Both directions of the connection are the same code, which is what makes a
/// guest→broker callback ordinary rather than a special case: the host is a
/// peer with a handler, and so is the guest.
#[async_trait]
pub trait Handler: Send + Sync {
    /// Answer a request from the far side.
    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let _ = params;
        Err(RpcError::method_not_found(method))
    }

    /// Answer a request from the far side, told the id it arrived under, so a
    /// later `$/cancel` naming that id can be matched to this one call.
    /// Defaults to [`Handler::request`].
    async fn request_with_id(
        &self,
        id: &Id,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let _ = id;
        self.request(method, params).await
    }

    /// Whether requests for `method` are answered in the order they arrived,
    /// one after another, rather than each on its own task.
    ///
    /// For calls whose effect depends on an earlier call from the same peer
    /// (`ui/show` then `ui/data`): a peer may pipeline them without waiting
    /// for replies, and spawned tasks would race. Only the handler knows its
    /// methods, so it says which; the peer owns arrival order, so it keeps it.
    /// An ordered handler must stay quick and never call back over this
    /// connection: it holds up every ordered request behind it.
    fn ordered(&self, method: &str) -> bool {
        let _ = method;
        false
    }

    /// Take note of a notification. There is no answer, by definition.
    async fn notify(&self, method: &str, params: Value) {
        let _ = (method, params);
    }
}

/// A handler that answers nothing: the right thing for a peer that only calls.
#[derive(Copy, Clone, Debug, Default)]
pub struct NoHandler;

#[async_trait]
impl Handler for NoHandler {}

/// How many inbound notifications wait for the handler before the reader
/// stops reading.
///
/// Past this the reader awaits room, so a flood pushes back through the pipe
/// onto the sender instead of growing the host: nothing is dropped and the
/// order holds.
pub const NOTES_CAPACITY: usize = 1024;

/// How many of the far side's requests run at once.
///
/// One more is refused at once with [`RpcError::busy`], never queued: a queue
/// would be the unbounded growth this exists to stop, and waiting for a slot
/// would stall the reader (see [`Peer::spawn`]).
pub const MAX_INBOUND_REQUESTS: usize = 256;

/// The heartbeat (plan 39 T2.4). Every peer answers it with `{}` itself,
/// before its handler sees anything, so a guest's handler cannot forget it and
/// a busy one cannot delay it.
pub const PING: &str = "$/ping";

/// How many paced frames (our answers, pings' answers, [`Peer::notify_paced`])
/// wait to be written before the next one waits for room.
///
/// Counted in frames, not bytes. A far side that stops reading stops our
/// answers to it and, past this, our reading of its pings; nothing is dropped.
pub const OUTBOUND_ROOM: usize = 1024;

/// A request for an [`Handler::ordered`] method, waiting its turn.
type Queued = (Id, String, Value, OwnedSemaphorePermit);

/// A frame to write, holding its room until it is written, when it is paced.
type Outbound = (Out, Option<OwnedSemaphorePermit>);

/// What the writer is handed: a frame to serialise, or one serialised already.
enum Out {
    Envelope(Box<Envelope>),
    Body(Vec<u8>),
}

/// The bytes `Envelope::request(id, method, params)` serialises to, with
/// `params` already JSON: written in as they are, never parsed back.
#[must_use]
pub fn request_body(id: &Id, method: &str, params: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(params.len() + method.len() + 48);
    body.extend_from_slice(br#"{"jsonrpc":"2.0","id":"#);
    // An id and a string always serialise.
    let _ = serde_json::to_writer(&mut body, id);
    body.extend_from_slice(br#","method":"#);
    let _ = serde_json::to_writer(&mut body, method);
    body.extend_from_slice(br#","params":"#);
    body.extend_from_slice(params);
    body.push(b'}');
    body
}

type Pending = Arc<Mutex<HashMap<Id, oneshot::Sender<Result<Value, RpcError>>>>>;

/// One end of a JSON-RPC connection.
///
/// Cheap to clone: every clone talks over the same connection, which is what
/// lets a tool call and a cancellation be issued from different tasks.
#[derive(Clone)]
pub struct Peer {
    outbound: mpsc::UnboundedSender<Outbound>,
    /// Room for paced frames: [`OUTBOUND_ROOM`] permits, closed with the writer.
    room: Arc<Semaphore>,
    /// Set once the read loop has ended and every notification it read was handled.
    drained: CancellationToken,
    pending: Pending,
    next_id: Arc<AtomicU64>,
    /// Set when the read loop ends.
    ///
    /// Needed because the outbound channel outlives the connection: the peer
    /// handle itself holds a sender, so `send` keeps succeeding after the child
    /// is gone and a new call would wait for a reply that cannot come. Without
    /// this flag the *second* call to a crashed extension waits out its whole
    /// wall-clock budget instead of failing at once.
    /// A token rather than a flag so [`Peer::closed`] can wait on it.
    closed: CancellationToken,
    /// Set by [`Peer::close`]: stops both pumps. Separate from `closed` so a
    /// far side that only stopped writing still gets our last frames.
    hang_up: CancellationToken,
}

impl std::fmt::Debug for Peer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Peer")
            .field("pending", &self.pending.lock().len())
            .finish_non_exhaustive()
    }
}

impl Peer {
    /// Start a peer over a reader and a writer, with a handler for whatever the
    /// far side asks unprompted.
    ///
    /// Two tasks: one pumps outbound frames, one reads inbound ones and either
    /// completes a pending call or spawns the handler. The handler is spawned
    /// rather than awaited inline, so a slow callback cannot stall the replies
    /// to the other calls on the same connection.
    ///
    /// The reader never waits on a request: at [`MAX_INBOUND_REQUESTS`] the
    /// next one is answered `busy` on the spot. A reader that waited for a
    /// slot could not read the replies to our own calls, and a handler that
    /// calls back to the far side would then never finish to free the slot.
    pub fn spawn<R, W>(reader: R, writer: W, framing: Framing, handler: Arc<dyn Handler>) -> Self
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        // One queue, so frames go out in the order they were sent. What a slow
        // far side can grow (our answers to it, pings' answers, a stream we
        // relay) is paced by `room` and waits; `notify` and `Drop` cannot
        // await, so they and our own calls (each awaited by its caller) are not.
        let (outbound, mut rx) = mpsc::unbounded_channel::<Outbound>();
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let room = Arc::new(Semaphore::new(OUTBOUND_ROOM));

        let closed = CancellationToken::new();
        let hang_up = CancellationToken::new();
        let drained = CancellationToken::new();
        let peer = Self {
            outbound: outbound.clone(),
            room: room.clone(),
            drained: drained.clone(),
            pending: pending.clone(),
            next_id: Arc::new(AtomicU64::new(1)),
            closed: closed.clone(),
            hang_up: hang_up.clone(),
        };

        // Outbound.
        let mut writer = writer;
        let hung_up = hang_up.clone();
        tokio::spawn(async move {
            loop {
                let (out, _room) = tokio::select! {
                    next = rx.recv() => match next {
                        Some(next) => next,
                        None => break,
                    },
                    // `close`: drop the writer, which is the far side's EOF.
                    () = hung_up.cancelled() => break,
                };
                let body = match out {
                    Out::Body(body) => body,
                    Out::Envelope(envelope) => match serde_json::to_vec(&envelope) {
                        Ok(body) => body,
                        Err(e) => {
                            tracing::error!(target: "orrery.jsonrpc", error = %e, "unserialisable frame");
                            continue;
                        }
                    },
                };
                if let Err(e) = write_frame(&mut writer, framing, &body).await {
                    tracing::debug!(target: "orrery.jsonrpc", error = %e, "the connection went away");
                    break;
                }
            }
            // Nothing will be written again: whoever waits for room stops waiting.
            room.close();
        });

        // Notifications, one at a time and in order: a stream of them
        // (`client/frames`) is a stream. A handler's `notify` is quick by
        // contract; a slow one delays the notifications behind it, never a
        // request or a reply.
        //
        // Bounded: when it is full the reader waits for room, which is
        // backpressure through the pipe. That wait always ends, because
        // `notify` is quick by contract and never waits on the reader — a
        // `notify` that awaited a reply over this connection would deadlock.
        let (notes, mut notes_rx) = mpsc::channel::<(String, Value)>(NOTES_CAPACITY);
        let running = Arc::new(Semaphore::new(MAX_INBOUND_REQUESTS));
        let note_handler = handler.clone();
        tokio::spawn(async move {
            while let Some((method, params)) = notes_rx.recv().await {
                note_handler.notify(&method, params).await;
            }
            drained.cancel();
        });

        // Ordered requests: one task answers them in arrival order. Unbounded
        // channel, but each entry holds a request slot, so it is capped at
        // MAX_INBOUND_REQUESTS and the reader never waits on it.
        let (lane, mut lane_rx) = mpsc::unbounded_channel::<Queued>();
        let (lane_handler, lane_replies) = (handler.clone(), peer.clone());
        tokio::spawn(async move {
            while let Some((id, method, params, slot)) = lane_rx.recv().await {
                answer(&lane_handler, &lane_replies, id, &method, params).await;
                drop(slot);
            }
        });

        // Inbound.
        let replies = peer.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(reader);
            loop {
                let frame = tokio::select! {
                    frame = read_frame(&mut reader, framing) => frame,
                    () = hang_up.cancelled() => break,
                };
                match frame {
                    Ok(Some(body)) => {
                        let envelope: Envelope = match serde_json::from_slice(&body) {
                            Ok(envelope) => envelope,
                            Err(e) => {
                                // One bad frame is not a dead connection.
                                tracing::warn!(
                                    target: "orrery.jsonrpc",
                                    error = %e,
                                    "unparseable frame, ignored"
                                );
                                continue;
                            }
                        };
                        dispatch(
                            envelope, &pending, &replies, &handler, &notes, &running, &lane,
                        )
                        .await;
                    }
                    Ok(None) => break,
                    Err(e) => {
                        tracing::debug!(target: "orrery.jsonrpc", error = %e, "read failed");
                        break;
                    }
                }
            }
            // The connection is gone. Every pending call is told, once, rather
            // than waiting on a reply that cannot arrive — and every *future*
            // call is told immediately rather than waiting out its budget.
            closed.cancel();
            let waiting: Vec<_> = pending.lock().drain().map(|(_, tx)| tx).collect();
            for tx in waiting {
                let _ = tx.send(Err(RpcError::Closed));
            }
        });

        peer
    }

    /// Call the far side and wait for its answer.
    ///
    /// `cancel` belongs to **this call**. When it fires, a `$/cancel`
    /// notification naming this request goes out and the call returns
    /// [`RpcError::Cancelled`] — the connection, and every other call on it,
    /// carries on.
    ///
    /// # Errors
    ///
    /// [`RpcError`]: the far side's refusal, a cancellation, or a closed
    /// connection.
    pub async fn call(
        &self,
        method: &str,
        params: Value,
        cancel_token: &CancellationToken,
    ) -> Result<Value, RpcError> {
        self.call_with(cancel_token, |id| {
            Out::Envelope(Box::new(Envelope::request(id, method, params)))
        })
        .await
    }

    /// [`Peer::call`] with `params` serialised already (compact JSON): they
    /// go into the frame as they are, so a large request is serialised once.
    ///
    /// # Errors
    ///
    /// As [`Peer::call`].
    pub async fn call_serialized(
        &self,
        method: &str,
        params: &[u8],
        cancel_token: &CancellationToken,
    ) -> Result<Value, RpcError> {
        self.call_with(cancel_token, |id| {
            Out::Body(request_body(&id, method, params))
        })
        .await
    }

    async fn call_with(
        &self,
        cancel_token: &CancellationToken,
        frame: impl FnOnce(Id) -> Out,
    ) -> Result<Value, RpcError> {
        if !self.is_connected() {
            return Err(RpcError::Closed);
        }

        let id = Id::Num(self.next_id.fetch_add(1, Ordering::SeqCst));
        let (tx, rx) = oneshot::channel();
        self.pending.lock().insert(id.clone(), tx);

        // The read loop may have ended between the check above and the insert,
        // in which case it has already drained the map and will not see ours.
        if !self.is_connected() {
            self.pending.lock().remove(&id);
            return Err(RpcError::Closed);
        }

        if self.outbound.send((frame(id.clone()), None)).is_err() {
            self.pending.lock().remove(&id);
            return Err(RpcError::Closed);
        }

        // From here the far side is working on it. Whatever ends this wait
        // early — the token, or the caller dropping this future because the
        // turn stopped — tells it so with `$/cancel`, rather than leaving it
        // to finish work nobody will read and the pending map holding an
        // entry nobody will claim.
        let _told = CancelOnDrop { peer: self, id };
        tokio::select! {
            answer = rx => answer.unwrap_or(Err(RpcError::Closed)),
            () = cancel_token.cancelled() => Err(RpcError::Cancelled),
        }
    }

    /// Tell the far side something. There is no answer and no waiting.
    pub fn notify(&self, method: &str, params: Value) {
        let _ = self.outbound.send((
            Out::Envelope(Box::new(Envelope::notification(method, params))),
            None,
        ));
    }

    /// Tell the far side something, first waiting for room: for a stream of
    /// notifications whose source can outrun the far side's reading.
    pub async fn notify_paced(&self, method: &str, params: Value) {
        self.send_paced(Envelope::notification(method, params))
            .await;
    }

    /// Queue a frame once there is room. Dropped when nothing will be written
    /// again, which is what an unpaced send to a gone writer does too.
    async fn send_paced(&self, envelope: Envelope) {
        if let Ok(room) = self.room.clone().acquire_owned().await {
            let _ = self
                .outbound
                .send((Out::Envelope(Box::new(envelope)), Some(room)));
        }
    }

    /// Resolves once the connection has ended and every notification read
    /// from it has been handed to the handler: nothing more will arrive.
    /// Holds no handle on the connection.
    pub fn drained(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let drained = self.drained.clone();
        async move { drained.cancelled().await }
    }

    /// How many calls are waiting for an answer.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.pending.lock().len()
    }

    /// Whether the connection is still there.
    ///
    /// False as soon as the read loop ends, which is the moment a child dies —
    /// not whenever the last handle is dropped.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        !self.closed.is_cancelled() && !self.outbound.is_closed()
    }

    /// Resolves when the connection ends: the far side hung up, or the read
    /// failed. At once if it already has.
    pub async fn closed(&self) {
        self.closed.cancelled().await;
    }

    /// End the connection from this side: both pumps stop, the transport is
    /// dropped (the far side reads EOF), and every pending call gets
    /// [`RpcError::Closed`]. Frames not yet written are dropped.
    pub fn close(&self) {
        self.closed.cancel();
        self.hang_up.cancel();
    }

    /// Send `$/ping` and say how long the answer took.
    ///
    /// # Errors
    ///
    /// [`RpcError::TimedOut`] when no answer came within `timeout` — a far
    /// side that is alive but no longer reading — or whatever the call itself
    /// failed with.
    pub async fn ping(&self, timeout: Duration) -> Result<Duration, RpcError> {
        let start = Instant::now();
        let never = CancellationToken::new();
        match tokio::time::timeout(
            timeout,
            self.call(PING, Value::Object(Default::default()), &never),
        )
        .await
        {
            Ok(Ok(_)) => Ok(start.elapsed()),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(RpcError::TimedOut(timeout)),
        }
    }
}

/// Sends `$/cancel` for a call that is still pending when its wait ends.
///
/// A call that was answered, or whose connection closed, is no longer in the
/// pending map, so dropping this after either says nothing.
struct CancelOnDrop<'a> {
    peer: &'a Peer,
    id: Id,
}

impl Drop for CancelOnDrop<'_> {
    fn drop(&mut self) {
        if self.peer.pending.lock().remove(&self.id).is_some() {
            self.peer.notify(cancel::METHOD, cancel::params(&self.id));
        }
    }
}

/// Route one inbound frame.
async fn dispatch(
    envelope: Envelope,
    pending: &Pending,
    replies: &Peer,
    handler: &Arc<dyn Handler>,
    notes: &mpsc::Sender<(String, Value)>,
    running: &Arc<Semaphore>,
    lane: &mpsc::UnboundedSender<Queued>,
) {
    match envelope.classify() {
        Incoming::Result { id, result } => complete(pending, &id, Ok(result)),
        Incoming::Failure { id, error } => complete(pending, &id, Err(error.into())),
        Incoming::Request { id, method, .. } if method == PING => {
            // Answered here, never by the handler and never behind a slot; but
            // paced, so a far side that pings and never reads cannot grow us.
            replies
                .send_paced(Envelope::result(id, Value::Object(Default::default())))
                .await;
        }
        Incoming::Request { id, method, params } => {
            // `try_`, never a wait for a slot: the reader must stay free (see
            // `Peer::spawn`). Waiting for room only waits for the far side to read.
            let Ok(slot) = running.clone().try_acquire_owned() else {
                let busy = RpcError::busy(MAX_INBOUND_REQUESTS).to_object();
                replies.send_paced(Envelope::failure(id, busy)).await;
                return;
            };
            if handler.ordered(&method) {
                let _ = lane.send((id, method, params, slot));
                return;
            }
            let handler = handler.clone();
            let replies = replies.clone();
            tokio::spawn(async move {
                answer(&handler, &replies, id, &method, params).await;
                drop(slot);
            });
        }
        Incoming::Notification { method, params } => {
            let _ = notes.send((method, params)).await;
        }
        Incoming::Junk { why } => {
            tracing::warn!(target: "orrery.jsonrpc", why, "frame ignored");
        }
    }
}

/// Run one request through the handler and send its reply.
async fn answer(handler: &Arc<dyn Handler>, replies: &Peer, id: Id, method: &str, params: Value) {
    let frame = match handler.request_with_id(&id, method, params).await {
        Ok(result) => Envelope::result(id, result),
        Err(e) => Envelope::failure(id, e.to_object()),
    };
    replies.send_paced(frame).await;
}

/// Hand an answer to whoever is waiting for it.
fn complete(pending: &Pending, id: &Id, answer: Result<Value, RpcError>) {
    match pending.lock().remove(id) {
        Some(tx) => {
            let _ = tx.send(answer);
        }
        // An answer to a call that was cancelled, or that nobody made. Not an
        // error: the cancel raced the reply, which is normal.
        None => tracing::debug!(target: "orrery.jsonrpc", %id, "answer for an unknown call"),
    }
}

/// Read a child's stderr into a ring, so a chatty guest cannot grow the host.
pub async fn pump_stderr<R>(reader: R, ring: Arc<crate::framing::StderrRing>)
where
    R: AsyncRead + Unpin,
{
    crate::framing::pump_stderr(reader, ring).await;
}

/// Read a line at a time from anything, for a transport that needs it.
pub async fn read_line<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
) -> std::io::Result<Option<String>> {
    let mut line = String::new();
    match reader.read_line(&mut line).await? {
        0 => Ok(None),
        _ => Ok(Some(line)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request built around serialised params is the bytes the envelope
    /// makes of the same params, ids of both kinds and a method that escapes.
    #[test]
    fn a_serialized_request_is_the_envelope_byte_for_byte() {
        let params = serde_json::json!({ "a": [1, 2.5, null], "q": "say \"hi\"\n", "e": {} });
        let raw = serde_json::to_vec(&params).expect("serialises");
        for id in [Id::Num(7), Id::Text("x\"y".to_owned())] {
            let envelope = Envelope::request(id.clone(), "provider/stream", params.clone());
            let whole = serde_json::to_vec(&envelope).expect("serialises");
            assert_eq!(request_body(&id, "provider/stream", &raw), whole);
        }
    }
}
