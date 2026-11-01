//! The async peer: one connection, many calls, each cancellable on its own.
//!
//! # Why the ADE's client could not carry this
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
use tokio::sync::{Semaphore, mpsc, oneshot};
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

/// A request for an [`Handler::ordered`] method, waiting its turn.
type Queued = (Id, String, Value, tokio::sync::OwnedSemaphorePermit);

type Pending = Arc<Mutex<HashMap<Id, oneshot::Sender<Result<Value, RpcError>>>>>;

/// One end of a JSON-RPC connection.
///
/// Cheap to clone: every clone talks over the same connection, which is what
/// lets a tool call and a cancellation be issued from different tasks.
#[derive(Clone)]
pub struct Peer {
    outbound: mpsc::UnboundedSender<Envelope>,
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
        // Unbounded on purpose: only this side puts frames here — our calls,
        // our notifications, our answers, each answer behind a capped handler —
        // so the far side cannot grow it. Bounding it would make `notify` and
        // `Drop` (which cannot await) fail or block instead.
        let (outbound, mut rx) = mpsc::unbounded_channel::<Envelope>();
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));

        let closed = CancellationToken::new();
        let hang_up = CancellationToken::new();
        let peer = Self {
            outbound: outbound.clone(),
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
                let envelope = tokio::select! {
                    next = rx.recv() => match next {
                        Some(envelope) => envelope,
                        None => return,
                    },
                    // `close`: drop the writer, which is the far side's EOF.
                    () = hung_up.cancelled() => return,
                };
                let body = match serde_json::to_vec(&envelope) {
                    Ok(body) => body,
                    Err(e) => {
                        tracing::error!(target: "orrery.jsonrpc", error = %e, "unserialisable frame");
                        continue;
                    }
                };
                if let Err(e) = write_frame(&mut writer, framing, &body).await {
                    tracing::debug!(target: "orrery.jsonrpc", error = %e, "the connection went away");
                    return;
                }
            }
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

        if self
            .outbound
            .send(Envelope::request(id.clone(), method, params))
            .is_err()
        {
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
        let _ = self.outbound.send(Envelope::notification(method, params));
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
            // Answered here, never by the handler and never behind a slot.
            let _ = replies
                .outbound
                .send(Envelope::result(id, Value::Object(Default::default())));
        }
        Incoming::Request { id, method, params } => {
            // `try_`, never a wait: the reader must stay free (see `Peer::spawn`).
            let Ok(slot) = running.clone().try_acquire_owned() else {
                let busy = RpcError::busy(MAX_INBOUND_REQUESTS).to_object();
                let _ = replies.outbound.send(Envelope::failure(id, busy));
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
    let _ = replies.outbound.send(frame);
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
