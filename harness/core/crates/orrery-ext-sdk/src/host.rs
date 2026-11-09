//! Host services in a process extension (plan 40 W3.4): the run (decision
//! 0078), models (0075), the session (0079), tool visibility (0082), the UI
//! (0083) and timers (0078), each a request to the host.
//!
//! [`RpcHost`] fills `orrery-ext-api`'s facades on the guest's registry, so
//! `ctx.complete(…)`, `ctx.send(…)`, `ctx.session_read(…)`, `ctx.tools_hide(…)`,
//! `ctx.ui_notify(…)`, `ctx.timer(…)` on an `ExtCtx` work as they do in
//! process. What the facades do not cover — a streamed completion, a question
//! with a kind — is on [`RpcHost`] itself, reached with [`host`]. A fired
//! timer reaches every handler given to [`on_timer`].
//!
//! Surfaces (decision 0122): build one with [`crate::catalog::Surface`], send
//! it and every change with `ctx.ui_a2ui` (or [`RpcHost::a2ui`]), hear its
//! presses with [`on_action`].

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use async_trait::async_trait;
use orrery_ext_api::context::EntryId;
use orrery_ext_api::facades::{
    ModelFacade, RunFacade, SessionFacade, TimerFacade, ToolsFacade, UiFacade,
};
use orrery_ext_api::wire::{self, AskKind, CallAt};
use orrery_jsonrpc::Peer;
use orrery_provider::ModelEvent;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::mpsc;

/// The host behind this process's channel, as requests.
#[derive(Clone, Debug)]
pub struct RpcHost {
    peer: Peer,
}

/// The host [`serve`](crate::serve) is connected to, once it is.
static HOST: RwLock<Option<RpcHost>> = RwLock::new(None);

/// Streamed completions in flight, by the stream id `model/complete` named.
static STREAMS: LazyLock<Mutex<HashMap<u64, mpsc::UnboundedSender<ModelEvent>>>> =
    LazyLock::new(Default::default);
static NEXT_STREAM: AtomicU64 = AtomicU64::new(1);

/// Told of each `timer/fired`.
pub type TimerHandler = Arc<dyn Fn(wire::TimerFiredParams) + Send + Sync>;
static TIMERS: RwLock<Vec<TimerHandler>> = RwLock::new(Vec::new());

/// Told of each press on a surface it owns that is not one of the host's own
/// events: an A2UI `action`, its context already resolved.
pub type ActionHandler = Arc<dyn Fn(orrery_proto::a2ui::Action) + Send + Sync>;
static ACTIONS: RwLock<Vec<ActionHandler>> = RwLock::new(Vec::new());

/// Be told of every press on a surface this extension owns (`ui/a2ui` with an
/// `action`); match on `surface_id` and `name`. Runs on the connection's task:
/// keep it short, and spawn anything that waits.
pub fn on_action(handler: ActionHandler) {
    if let Ok(mut all) = ACTIONS.write() {
        all.push(handler);
    }
}

/// The host this process serves, once `serve` has connected: a streamed
/// completion and a question with a kind are asked through it.
#[must_use]
pub fn host() -> Option<RpcHost> {
    HOST.read().ok()?.clone()
}

pub(crate) fn set_host(host: RpcHost) {
    if let Ok(mut slot) = HOST.write() {
        *slot = Some(host);
    }
}

/// Be told of every timer this extension set when it fires (`timer/fired`,
/// with the tag it was set with). Runs on the connection's task: keep it
/// short, and spawn anything that waits.
pub fn on_timer(handler: TimerHandler) {
    if let Ok(mut all) = TIMERS.write() {
        all.push(handler);
    }
}

/// A completion arriving as it is made: each event on `events`, then the
/// reply, whose `events` are empty.
#[derive(Debug)]
pub struct ModelStream {
    /// One event at a time; ends when the host has answered.
    pub events: mpsc::UnboundedReceiver<ModelEvent>,
    /// The host's answer: usage, the model that answered, any fallback.
    pub reply: tokio::task::JoinHandle<Result<wire::ModelCallReply, String>>,
}

/// `model/event`, `ui/a2ui` and `timer/fired`, if `method` is one: handled here.
pub(crate) fn notification(method: &str, params: &Value) -> bool {
    match method {
        wire::MODEL_EVENT => {
            if let Ok(p) = serde_json::from_value::<wire::ModelEventParams>(params.clone())
                && let Some(tx) = STREAMS.lock().expect("streams lock").get(&p.stream)
            {
                let _ = tx.send(p.event);
            }
            true
        }
        wire::UI_A2UI => {
            if let Ok(wire::UiA2uiParams {
                action: Some(a), ..
            }) = serde_json::from_value::<wire::UiA2uiParams>(params.clone())
            {
                let handlers = ACTIONS.read().map(|h| h.clone()).unwrap_or_default();
                for handler in handlers {
                    handler(a.clone());
                }
            }
            true
        }
        wire::TIMER_FIRED => {
            if let Ok(p) = serde_json::from_value::<wire::TimerFiredParams>(params.clone()) {
                let handlers = TIMERS.read().map(|h| h.clone()).unwrap_or_default();
                for handler in handlers {
                    handler(p.clone());
                }
            }
            true
        }
        _ => false,
    }
}

impl RpcHost {
    /// The host behind `peer`.
    #[must_use]
    pub fn new(peer: Peer) -> Self {
        Self { peer }
    }

    /// One A2UI message for a surface it owns (`ui/a2ui`).
    ///
    /// # Errors
    ///
    /// The host's refusal, naming the JSON path; the last good surface stays
    /// drawn.
    pub async fn a2ui(&self, msg: wire::UiA2uiParams) -> Result<(), String> {
        self.request::<Value>(wire::UI_A2UI, json!(msg))
            .await
            .map(|_| ())
    }

    /// One request, under the current tool call's cancel token.
    async fn request<T: DeserializeOwned>(&self, method: &str, params: Value) -> Result<T, String> {
        let answer = self
            .peer
            .call(method, params, &crate::agents::current())
            .await
            .map_err(crate::agents::words)?;
        serde_json::from_value(answer)
            .map_err(|e| format!("the host answered `{method}` with something unusable: {e}"))
    }

    /// One completion, streamed: `model/complete` with a stream id, each
    /// `model/event` on [`ModelStream::events`].
    #[must_use]
    pub fn complete_stream(&self, mut params: wire::ModelCallParams) -> ModelStream {
        let stream = NEXT_STREAM.fetch_add(1, Ordering::Relaxed);
        let (tx, events) = mpsc::unbounded_channel();
        STREAMS.lock().expect("streams lock").insert(stream, tx);
        params.stream = Some(stream);
        let (host, cancel) = (self.clone(), crate::agents::current());
        let reply = tokio::spawn(crate::agents::scoped(cancel, async move {
            let reply = host.request(wire::MODEL_COMPLETE, json!(params)).await;
            // Dropping the sender ends `events` once what is queued is read.
            STREAMS.lock().expect("streams lock").remove(&stream);
            reply
        }));
        ModelStream { events, reply }
    }

    /// Ask the person with a kind (decision 0083): choose, confirm, text or
    /// a form. The answer is a string, or JSON for several choices and a form.
    ///
    /// # Errors
    ///
    /// The host's refusal: nobody can answer here, or the person cancelled.
    pub async fn ask(&self, question: &str, kind: AskKind) -> Result<Value, String> {
        let params = wire::PersonAskParams {
            question: question.to_owned(),
            choices: Vec::new(),
            kind: Some(kind),
        };
        self.request(wire::PERSON_ASK, json!(params)).await
    }
}

#[async_trait]
impl ModelFacade for RpcHost {
    async fn complete(
        &self,
        _ext: &str,
        at: Option<&CallAt>,
        mut params: wire::ModelCallParams,
    ) -> Result<wire::ModelCallReply, String> {
        // `at` rides in the params: what `ModelRef::Caller` resolves through
        // and the segment is parented to.
        if params.at.is_none() {
            params.at = at.cloned();
        }
        self.request(wire::MODEL_COMPLETE, json!(params)).await
    }

    async fn list(&self, _ext: &str) -> Result<Vec<String>, String> {
        let reply: wire::ModelListReply = self.request(wire::MODEL_LIST, json!({})).await?;
        Ok(reply.models)
    }
}

#[async_trait]
impl RunFacade for RpcHost {
    async fn send(
        &self,
        _ext: &str,
        params: wire::RunSendParams,
    ) -> Result<orrery_proto::SendResult, String> {
        self.request(wire::RUN_SEND, json!(params)).await
    }

    async fn status(&self, _ext: &str) -> Result<wire::RunStatusReply, String> {
        self.request(wire::RUN_STATUS, json!({})).await
    }
}

#[async_trait]
impl SessionFacade for RpcHost {
    async fn info(&self, _ext: &str) -> Result<wire::SessionInfo, String> {
        self.request(wire::SESSION_INFO, json!({})).await
    }

    async fn read(
        &self,
        _ext: &str,
        params: wire::SessionReadParams,
    ) -> Result<wire::SessionReadReply, String> {
        self.request(wire::SESSION_READ, json!(params)).await
    }

    async fn append(
        &self,
        _ext: &str,
        params: wire::SessionAppendParams,
    ) -> Result<EntryId, String> {
        let reply: Value = self.request(wire::SESSION_APPEND, json!(params)).await?;
        reply["entry"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("the host answered `{}` with no entry", wire::SESSION_APPEND))
    }
}

#[async_trait]
impl ToolsFacade for RpcHost {
    async fn hide(&self, _ext: &str, tools: Vec<String>) -> Result<Vec<String>, String> {
        let reply: wire::ToolsVisibleReply = self
            .request(wire::TOOLS_HIDE, json!(wire::ToolsParams { tools }))
            .await?;
        Ok(reply.visible)
    }

    async fn show(&self, _ext: &str, tools: Vec<String>) -> Result<Vec<String>, String> {
        let reply: wire::ToolsVisibleReply = self
            .request(wire::TOOLS_SHOW, json!(wire::ToolsParams { tools }))
            .await?;
        Ok(reply.visible)
    }
}

#[async_trait]
impl UiFacade for RpcHost {
    async fn notify(&self, _ext: &str, params: wire::UiNotifyParams) -> Result<(), String> {
        self.request::<Value>(wire::UI_NOTIFY, json!(params))
            .await
            .map(|_| ())
    }

    async fn status(&self, _ext: &str, params: wire::UiStatusParams) -> Result<(), String> {
        self.request::<Value>(wire::UI_STATUS, json!(params))
            .await
            .map(|_| ())
    }

    async fn show(&self, _ext: &str, params: wire::UiShowParams) -> Result<(), String> {
        self.request::<Value>(wire::UI_SHOW, json!(params))
            .await
            .map(|_| ())
    }

    async fn hide(&self, _ext: &str, params: wire::UiHideParams) -> Result<(), String> {
        self.request::<Value>(wire::UI_HIDE, json!(params))
            .await
            .map(|_| ())
    }

    async fn a2ui(&self, _ext: &str, params: wire::UiA2uiParams) -> Result<(), String> {
        self.a2ui(params).await
    }
}

#[async_trait]
impl TimerFacade for RpcHost {
    async fn set(&self, _ext: &str, params: wire::TimerSetParams) -> Result<u64, String> {
        let reply: wire::TimerSetReply = self.request(wire::TIMER_SET, json!(params)).await?;
        Ok(reply.timer)
    }

    async fn cancel(&self, _ext: &str, timer: u64) -> Result<bool, String> {
        let reply: Value = self
            .request(wire::TIMER_CANCEL, json!(wire::TimerCancelParams { timer }))
            .await?;
        Ok(reply["cancelled"].as_bool().unwrap_or(false))
    }
}
