//! `orrery-client/1` over a channel (decision 0038): the same messages for a
//! client in another process and one linked into this one.
//!
//! - [`serve`] is the **host's end**: it hands a client the frames as
//!   `client/frames` notifications and turns `control/*` and `state/*`
//!   requests into calls on a [`Control`], after checking the client's grant.
//! - [`connect`] is the **client's end**: it attaches, and gives back
//!   [`RemoteFrames`] and [`RemoteControl`], which are the [`Frames`] and
//!   [`Control`] traits over the channel.
//! - [`link`] joins the two with an in-memory pipe, so a renderer linked into
//!   the process draws through exactly the messages a spawned one does and
//!   cannot reach further than it (decision 0038 §5).
//!
//! Ordering is the channel's: frames are notifications, delivered in order by
//! `orrery-jsonrpc`, and a [`RemoteControl`] sends one call at a time.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::Duration;

use async_trait::async_trait;
use orrery_agui::Frame;
use orrery_ext_api::ClientGrant;
use orrery_ext_api::client::{
    self, AttachParams, AttachResult, CommandParams, ConsentParams, FramesParams, IntentParams,
    ReattachParams, SubmitParams, UiIntentParams, UnwatchParams, WatchParams, WatchResult, method,
};
use orrery_jsonrpc::{Framing, Handler, Peer, RpcError};
use orrery_proto::ConsentAnswerKind;
use parking_lot::Mutex;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::{Control, Frames, Watched};

/// JSON-RPC code for "your grant does not cover this".
pub const DENIED: i64 = -32001;

/// JSON-RPC code for "this client cannot do that": it does not draw what the
/// call needs (decision 0040 §4, 0041 §2).
pub const REFUSED: i64 = -32002;

/// How often each side looks for a connection that went away.
const POLL: Duration = Duration::from_millis(250);

/// What the host holds a client to.
#[derive(Clone, Debug)]
pub struct ServeOpts {
    /// The extension the client belongs to, named in refusals.
    pub ext: String,
    /// `[grants] client`.
    pub grants: Vec<ClientGrant>,
    /// The one-time secret `client/attach` must present, for a socket.
    pub token: Option<String>,
    /// The element ids the client's manifest says it draws. `None` leaves
    /// what a client draws unchecked (a test's channel).
    pub draws: Option<Vec<String>>,
    /// Every element some installed extension provides, beyond the core set.
    pub known: std::collections::BTreeSet<String>,
    /// Where an attached client says whether it may answer consent.
    pub answerers: Option<Arc<crate::Answerers>>,
    /// Animation definitions sent once at attach, before the first frame
    /// (decision 0043). Empty sends none: a machine client is never given any.
    pub anims: Vec<Arc<orrery_proto::AnimDef>>,
}

impl ServeOpts {
    /// Grants for one extension's client.
    #[must_use]
    pub fn new(ext: impl Into<String>, grants: Vec<ClientGrant>) -> Self {
        Self {
            ext: ext.into(),
            grants,
            token: None,
            draws: None,
            known: std::collections::BTreeSet::new(),
            answerers: None,
            anims: Vec::new(),
        }
    }

    /// The terms of the in-process link: the grants a linked renderer holds.
    #[must_use]
    pub fn linked() -> Self {
        Self::new(
            "linked",
            vec![ClientGrant::Draw, ClientGrant::Consent, ClientGrant::Tty],
        )
    }

    /// Send these animation definitions at attach (decision 0043).
    #[must_use]
    pub fn with_anims(mut self, anims: Vec<Arc<orrery_proto::AnimDef>>) -> Self {
        self.anims = anims;
        self
    }

    /// Hold the client to the elements it draws (decision 0040 §4): what it
    /// declares at `client/attach` wins, else these.
    #[must_use]
    pub fn with_draws(mut self, draws: Vec<String>) -> Self {
        self.draws = Some(draws);
        self
    }

    /// The elements installed extensions provide, so a claim on one is known.
    #[must_use]
    pub fn with_known(mut self, known: std::collections::BTreeSet<String>) -> Self {
        self.known = known;
        self
    }

    /// Register the client with the board of who may answer consent.
    #[must_use]
    pub fn with_answerers(mut self, answerers: Arc<crate::Answerers>) -> Self {
        self.answerers = Some(answerers);
        self
    }

    /// Require this token in `client/attach`.
    #[must_use]
    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }
}

/// The host's end of one client channel. Dropping it ends the client's frames.
pub struct ServedClient {
    done: CancellationToken,
    peer: Arc<OnceLock<Peer>>,
}

impl std::fmt::Debug for ServedClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServedClient")
            .field("closed", &self.done.is_cancelled())
            .finish()
    }
}

impl ServedClient {
    /// Resolves when the client detached, the frames ended or the connection
    /// went away.
    pub async fn closed(&self) {
        self.done.cancelled().await;
    }

    /// The channel's peer, for a host that wants to notify it directly.
    #[must_use]
    pub fn peer(&self) -> Option<&Peer> {
        self.peer.get()
    }
}

impl Drop for ServedClient {
    fn drop(&mut self) {
        self.done.cancel();
    }
}

struct HostHandler {
    opts: ServeOpts,
    frames: Mutex<Option<Box<dyn Frames>>>,
    control: Arc<dyn Control>,
    peer: Arc<OnceLock<Peer>>,
    done: CancellationToken,
    /// What the client declared at attach, which is what it draws.
    attached: Mutex<Option<Vec<String>>>,
}

impl HostHandler {
    /// The element ids this client draws: its attach, else its manifest.
    fn draws(&self) -> Option<Vec<String>> {
        self.attached.lock().clone().or_else(|| self.opts.draws.clone())
    }
}

fn parse<T: serde::de::DeserializeOwned>(method: &str, params: Value) -> Result<T, RpcError> {
    serde_json::from_value(params)
        .map_err(|e| RpcError::invalid_params(format!("`{method}`: {e}")))
}

fn denied(why: String, need: &str) -> RpcError {
    RpcError::Rpc {
        code: DENIED,
        message: why,
        data: Some(serde_json::json!({ "grant": need })),
    }
}

#[async_trait]
impl Handler for HostHandler {
    async fn request(&self, m: &str, params: Value) -> Result<Value, RpcError> {
        if let Err(why) = client::check(&self.opts.ext, m, &self.opts.grants) {
            return match client::required_grant(m) {
                Some(need) => Err(denied(why, need.as_str())),
                None => Err(RpcError::method_not_found(m)),
            };
        }
        if m == method::CONSENT
            && let Some(draws) = self.draws()
            && let Err(why) =
                orrery_ext_api::elements::consent_verdict(&self.opts.ext, &draws, &self.opts.grants)
        {
            return Err(RpcError::Rpc {
                code: REFUSED,
                message: why,
                data: Some(serde_json::json!({ "element": "consent" })),
            });
        }
        let ok = || Ok(serde_json::json!({}));
        match m {
            method::ATTACH => {
                let p: AttachParams = parse(m, params)?;
                if p.protocol != client::PROTOCOL {
                    return Err(RpcError::invalid_params(format!(
                        "this host speaks {}, and the client named `{}`",
                        client::PROTOCOL,
                        p.protocol
                    )));
                }
                if let Some(want) = &self.opts.token
                    && p.token.as_deref() != Some(want.as_str())
                {
                    return Err(RpcError::invalid_params(
                        "`client/attach` needs the token in $ORRERY_TOKEN",
                    ));
                }
                if let Some(manifest_draws) = &self.opts.draws {
                    let draws = if p.capabilities.is_empty() {
                        manifest_draws.clone()
                    } else {
                        p.capabilities.clone()
                    };
                    let a = orrery_ext_api::elements::assess(&draws, &self.opts.known);
                    if let Some(why) = a.refusal(&self.opts.ext) {
                        return Err(RpcError::Rpc {
                            code: REFUSED,
                            message: why,
                            data: Some(serde_json::json!({ "missing": a.missing_required })),
                        });
                    }
                    *self.attached.lock() = Some(draws);
                }
                let Some(frames) = self.frames.lock().take() else {
                    return Err(RpcError::invalid_params(
                        "this channel is already attached: one client per channel",
                    ));
                };
                if let Some(since) = p.since {
                    self.control.reattach(since);
                }
                if let Some(peer) = self.peer.get() {
                    tokio::spawn(pump(
                        frames,
                        peer.clone(),
                        self.done.clone(),
                        self.opts.anims.clone(),
                    ));
                }
                if let (Some(board), Some(draws)) = (&self.opts.answerers, self.draws()) {
                    let guard = board.register(orrery_ext_api::elements::consent_verdict(
                        &self.opts.ext,
                        &draws,
                        &self.opts.grants,
                    ));
                    let done = self.done.clone();
                    tokio::spawn(async move {
                        done.cancelled().await;
                        drop(guard);
                    });
                }
                Ok(serde_json::to_value(AttachResult {
                    protocol: client::PROTOCOL.to_owned(),
                    grants: self
                        .opts
                        .grants
                        .iter()
                        .map(|g| g.as_str().to_owned())
                        .collect(),
                })
                .expect("serialisable"))
            }
            method::DETACH => {
                self.done.cancel();
                ok()
            }
            method::SUBMIT => {
                let p: SubmitParams = parse(m, params)?;
                self.control.submit(p.text);
                ok()
            }
            method::CANCEL => {
                self.control.cancel();
                ok()
            }
            method::CONSENT => {
                let p: ConsentParams = parse(m, params)?;
                self.control.consent(&p.prompt, p.answer);
                ok()
            }
            method::INTENT => {
                let p: IntentParams = parse(m, params)?;
                self.control.intent(&p.surface, p.value);
                ok()
            }
            method::UI_INTENT => {
                let p: UiIntentParams = parse(m, params)?;
                self.control.ui_intent(&p.node, &p.action, p.value);
                ok()
            }
            method::COMMAND => {
                let p: CommandParams = parse(m, params)?;
                self.control.command(&p.name, p.args);
                ok()
            }
            method::REATTACH => {
                let p: ReattachParams = parse(m, params)?;
                self.control.reattach(p.since);
                ok()
            }
            method::WATCH => {
                let p: WatchParams = parse(m, params)?;
                match self.control.watch(&p.ext, &p.key) {
                    Ok(w) => Ok(serde_json::to_value(WatchResult {
                        watch: w.watch,
                        value: w.value,
                    })
                    .expect("serialisable")),
                    Err(e) => Err(RpcError::invalid_params(e)),
                }
            }
            method::UNWATCH => {
                let p: UnwatchParams = parse(m, params)?;
                self.control.unwatch(p.watch);
                ok()
            }
            method::EXTENSIONS_STATUS => {
                let control = Arc::clone(&self.control);
                // It samples the OS: off the channel's thread.
                tokio::task::spawn_blocking(move || control.extensions_status())
                    .await
                    .map_err(|e| RpcError::internal(e.to_string()))?
                    .map_err(RpcError::invalid_params)
            }
            other => Err(RpcError::method_not_found(other)),
        }
    }
}

async fn pull(mut frames: Box<dyn Frames>) -> (Box<dyn Frames>, Vec<Frame>) {
    let batch = frames.next_batch().await;
    (frames, batch)
}

/// Send frames until they end, the client leaves or the connection goes.
///
/// One read is kept pending across the poll ticks: a source that coalesces a
/// burst would lose what it had already taken if the read were re-made.
async fn pump(
    frames: Box<dyn Frames>,
    peer: Peer,
    done: CancellationToken,
    anims: Vec<Arc<orrery_proto::AnimDef>>,
) {
    // The definitions go first, as one batch, so a client has them before it
    // draws the first frame that names one.
    if !anims.is_empty() {
        let values: Vec<Value> = anims
            .iter()
            .filter_map(|def| serde_json::to_value(orrery_agui::anim_frame(def)).ok())
            .collect();
        peer.notify(
            method::FRAMES,
            serde_json::to_value(FramesParams { frames: values }).expect("serialisable"),
        );
    }
    let mut read = Box::pin(pull(frames));
    let mut poll = tokio::time::interval(POLL);
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = done.cancelled() => break,
            _ = poll.tick() => {
                if !peer.is_connected() {
                    break;
                }
            }
            (frames, batch) = &mut read => {
                if batch.is_empty() {
                    break;
                }
                let values: Vec<Value> = batch
                    .iter()
                    .filter_map(|f| serde_json::to_value(f).ok())
                    .collect();
                peer.notify(
                    method::FRAMES,
                    serde_json::to_value(FramesParams { frames: values }).expect("serialisable"),
                );
                read = Box::pin(pull(frames));
            }
        }
    }
    peer.notify(method::END, serde_json::json!({}));
    done.cancel();
}

/// Serve one client over a reader and a writer.
///
/// Must be called inside a tokio runtime. Frames start flowing when the client
/// sends `client/attach`.
pub fn serve<R, W>(
    reader: R,
    writer: W,
    framing: Framing,
    frames: Box<dyn Frames>,
    control: Arc<dyn Control>,
    opts: ServeOpts,
) -> ServedClient
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let done = CancellationToken::new();
    let peer_cell: Arc<OnceLock<Peer>> = Arc::new(OnceLock::new());
    let handler = Arc::new(HostHandler {
        opts,
        frames: Mutex::new(Some(frames)),
        control,
        peer: Arc::clone(&peer_cell),
        done: done.clone(),
        attached: Mutex::new(None),
    });
    let peer = Peer::spawn(reader, writer, framing, handler);
    let _ = peer_cell.set(peer.clone());
    // A connection that goes away ends the client, whether or not it ever
    // attached.
    let watch_done = done.clone();
    tokio::spawn(async move {
        let mut poll = tokio::time::interval(POLL);
        loop {
            tokio::select! {
                () = watch_done.cancelled() => return,
                _ = poll.tick() => {
                    if !peer.is_connected() {
                        watch_done.cancel();
                        return;
                    }
                }
            }
        }
    });
    ServedClient {
        done,
        peer: peer_cell,
    }
}

/// The client's end of the frames: [`Frames`] over the channel.
pub struct RemoteFrames {
    rx: mpsc::UnboundedReceiver<Vec<Frame>>,
    peer: Peer,
    pending: VecDeque<Frame>,
    _keep: Option<ServedClient>,
}

impl std::fmt::Debug for RemoteFrames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteFrames").finish_non_exhaustive()
    }
}

#[async_trait]
impl Frames for RemoteFrames {
    async fn next_frame(&mut self) -> Option<Frame> {
        loop {
            if let Some(f) = self.pending.pop_front() {
                return Some(f);
            }
            let batch = self.next_batch().await;
            if batch.is_empty() {
                return None;
            }
            self.pending.extend(batch);
        }
    }

    async fn next_batch(&mut self) -> Vec<Frame> {
        if !self.pending.is_empty() {
            return self.pending.drain(..).collect();
        }
        let mut poll = tokio::time::interval(POLL);
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                batch = self.rx.recv() => {
                    let Some(mut all) = batch else { return Vec::new() };
                    // Whatever else already arrived is one draw, not several.
                    while let Ok(more) = self.rx.try_recv() {
                        all.extend(more);
                    }
                    return all;
                }
                _ = poll.tick() => {
                    if !self.peer.is_connected() {
                        // Frames that landed before the connection closed are
                        // still owed.
                        let mut all = Vec::new();
                        while let Ok(more) = self.rx.try_recv() {
                            all.extend(more);
                        }
                        return all;
                    }
                }
            }
        }
    }
}

/// What the client's peer does with what the host sends.
struct ClientHandler {
    frames: Mutex<Option<mpsc::UnboundedSender<Vec<Frame>>>>,
}

#[async_trait]
impl Handler for ClientHandler {
    async fn notify(&self, m: &str, params: Value) {
        match m {
            method::FRAMES => {
                let Ok(p) = serde_json::from_value::<FramesParams>(params) else {
                    return;
                };
                let frames: Vec<Frame> = p
                    .frames
                    .into_iter()
                    .filter_map(|v| serde_json::from_value(v).ok())
                    .collect();
                if let Some(tx) = self.frames.lock().as_ref() {
                    let _ = tx.send(frames);
                }
            }
            method::END => {
                self.frames.lock().take();
            }
            _ => {}
        }
    }
}

/// The client's end of the control: [`Control`] over the channel.
///
/// Calls are sent one at a time, in the order made. A refusal (a method
/// outside the grant) is logged with the host's words.
pub struct RemoteControl {
    calls: mpsc::UnboundedSender<(&'static str, Value)>,
    peer: Peer,
    handle: tokio::runtime::Handle,
}

impl std::fmt::Debug for RemoteControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteControl").finish_non_exhaustive()
    }
}

impl RemoteControl {
    fn send(&self, method: &'static str, params: impl serde::Serialize) {
        if let Ok(v) = serde_json::to_value(params) {
            let _ = self.calls.send((method, v));
        }
    }

    /// Tell the host this client is leaving.
    pub fn detach(&self) {
        self.send(method::DETACH, serde_json::json!({}));
    }
}

impl Control for RemoteControl {
    fn submit(&self, text: String) {
        self.send(method::SUBMIT, SubmitParams { text });
    }
    fn cancel(&self) {
        self.send(method::CANCEL, serde_json::json!({}));
    }
    fn consent(&self, prompt: &str, answer: ConsentAnswerKind) {
        self.send(
            method::CONSENT,
            ConsentParams {
                prompt: prompt.to_owned(),
                answer,
            },
        );
    }
    fn intent(&self, surface: &str, value: Value) {
        self.send(
            method::INTENT,
            IntentParams {
                surface: surface.to_owned(),
                value,
            },
        );
    }
    fn ui_intent(&self, node: &str, action: &str, value: Value) {
        self.send(
            method::UI_INTENT,
            UiIntentParams {
                node: node.to_owned(),
                action: action.to_owned(),
                value,
            },
        );
    }
    fn command(&self, name: &str, args: Option<Value>) {
        self.send(
            method::COMMAND,
            CommandParams {
                name: name.to_owned(),
                args,
            },
        );
    }
    fn reattach(&self, since: u64) {
        self.send(method::REATTACH, ReattachParams { since });
    }

    /// Blocks the calling thread until the host answers (five seconds at
    /// most), so it must not be called on a single-threaded runtime's only
    /// thread.
    fn watch(&self, ext: &str, key: &str) -> Result<Watched, String> {
        let peer = self.peer.clone();
        let params = serde_json::to_value(WatchParams {
            ext: ext.to_owned(),
            key: key.to_owned(),
        })
        .map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel();
        self.handle.spawn(async move {
            let never = CancellationToken::new();
            let _ = tx.send(peer.call(method::WATCH, params, &never).await);
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(v)) => {
                let w: WatchResult = serde_json::from_value(v).map_err(|e| e.to_string())?;
                Ok(Watched {
                    watch: w.watch,
                    value: w.value,
                })
            }
            Ok(Err(RpcError::Rpc { message, .. })) => Err(message),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err("the host did not answer `state/watch`".to_owned()),
        }
    }

    fn unwatch(&self, watch: u64) {
        self.send(method::UNWATCH, UnwatchParams { watch });
    }

    /// Blocks like [`watch`](Self::watch), for the same five seconds.
    fn extensions_status(&self) -> Result<Value, String> {
        let peer = self.peer.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.handle.spawn(async move {
            let never = CancellationToken::new();
            let asked = peer
                .call(method::EXTENSIONS_STATUS, serde_json::json!({}), &never)
                .await;
            let _ = tx.send(asked);
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(RpcError::Rpc { message, .. })) => Err(message),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err("the host did not answer `extensions/status`".to_owned()),
        }
    }
}

/// Attach to a host over a reader and a writer.
///
/// # Errors
///
/// [`RpcError`]: the host refused (the wrong protocol, a missing token, no
/// `draw` grant) or the connection is gone.
pub async fn connect<R, W>(
    reader: R,
    writer: W,
    framing: Framing,
    attach: AttachParams,
) -> Result<(RemoteFrames, RemoteControl), RpcError>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (tx, rx) = mpsc::unbounded_channel();
    let handler = Arc::new(ClientHandler {
        frames: Mutex::new(Some(tx)),
    });
    let peer = Peer::spawn(reader, writer, framing, handler);
    let never = CancellationToken::new();
    peer.call(
        method::ATTACH,
        serde_json::to_value(&attach).expect("serialisable"),
        &never,
    )
    .await?;

    let (calls, mut queue) = mpsc::unbounded_channel::<(&'static str, Value)>();
    let sender = peer.clone();
    tokio::spawn(async move {
        let never = CancellationToken::new();
        while let Some((m, params)) = queue.recv().await {
            match sender.call(m, params, &never).await {
                Ok(_) => {}
                Err(RpcError::Closed) => break,
                Err(e) => tracing::warn!(target: "orrery.client", method = m, "{e}"),
            }
        }
    });

    Ok((
        RemoteFrames {
            rx,
            peer: peer.clone(),
            pending: VecDeque::new(),
            _keep: None,
        },
        RemoteControl {
            calls,
            peer,
            handle: tokio::runtime::Handle::current(),
        },
    ))
}

/// The in-process channel: `frames` and `control` on the host's end, the
/// returned adapters on the renderer's. Same messages as a spawned client.
///
/// # Panics
///
/// Never in practice: the channel is in memory and the grants are complete.
pub async fn link(
    frames: Box<dyn Frames>,
    control: Arc<dyn Control>,
) -> (RemoteFrames, RemoteControl) {
    link_as(frames, control, ServeOpts::linked(), AttachParams::new())
        .await
        .expect("an in-memory channel attaches")
}

/// [`link`] for a client an installed package declares: held to its grants and
/// to what it draws, exactly as a spawned one is (decisions 0040, 0041).
///
/// # Errors
///
/// [`RpcError`]: the host refused the attach, for instance because the client
/// does not draw what it needs to run.
pub async fn link_as(
    frames: Box<dyn Frames>,
    control: Arc<dyn Control>,
    opts: ServeOpts,
    attach: AttachParams,
) -> Result<(RemoteFrames, RemoteControl), RpcError> {
    let (host, client_end) = tokio::io::duplex(1 << 20);
    let (hr, hw) = tokio::io::split(host);
    let (cr, cw) = tokio::io::split(client_end);
    let served = serve(
        hr,
        hw,
        Framing::ContentLength,
        frames,
        control,
        opts,
    );
    let (mut rf, rc) = connect(cr, cw, Framing::ContentLength, attach).await?;
    rf._keep = Some(served);
    Ok((rf, rc))
}
