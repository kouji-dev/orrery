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
//! Code mode (decision 0092 §3): show a declared component or an inline
//! structure with [`component`] / [`structure`] through `ctx.ui_show`, change
//! its data with [`RpcHost::ui_data`], hear its actions with [`on_ui_event`].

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

/// Told of each `ui/event`: an action a person took in a component it showed.
pub type UiEventHandler = Arc<dyn Fn(wire::UiEventParams) + Send + Sync>;
static UI_EVENTS: RwLock<Vec<UiEventHandler>> = RwLock::new(Vec::new());

/// Be told of every action in a component this extension showed (`ui/event`,
/// `{id, action, value}`); match on `id` to tell components apart. Runs on
/// the connection's task: keep it short, and spawn anything that waits.
pub fn on_ui_event(handler: UiEventHandler) {
    if let Ok(mut all) = UI_EVENTS.write() {
        all.push(handler);
    }
}

/// `ui.show` params for a component it declared (`[[provides.components]]`),
/// with its first data, one JSON object.
#[must_use]
pub fn component(
    id: impl Into<String>,
    placement: orrery_ext_api::Placement,
    name: impl Into<String>,
    data: Value,
) -> wire::UiShowParams {
    wire::UiShowParams {
        id: id.into(),
        placement,
        surface: None,
        component: Some(name.into()),
        structure: None,
        data: Some(data),
        fallback: None,
        title: None,
    }
}

/// `ui.show` params for an inline structure over the catalog (checked by the
/// host against `orrery/1`), with its first data.
#[must_use]
pub fn structure(
    id: impl Into<String>,
    placement: orrery_ext_api::Placement,
    structure: Value,
    data: Value,
) -> wire::UiShowParams {
    wire::UiShowParams {
        structure: Some(structure),
        component: None,
        ..component(id, placement, String::new(), data)
    }
}

/// The data of one component it showed, by id: [`set`](Self::set) the whole
/// object or [`patch`](Self::patch) it (`ui/data`).
#[derive(Clone, Debug)]
pub struct UiData {
    host: RpcHost,
    id: String,
}

impl UiData {
    /// Replace the whole data object; the host diffs it.
    ///
    /// # Errors
    ///
    /// Not an object, or the host's refusal (the schema, the size, an unknown
    /// id); the last good data stays drawn.
    pub async fn set(&self, value: Value) -> Result<(), String> {
        let Value::Object(set) = value else {
            return Err(format!(
                "ui.data `{}`: `set` takes one JSON object, like {{\"failed\": 0}}",
                self.id
            ));
        };
        self.send(wire::UiDataParams {
            id: self.id.clone(),
            set: Some(set),
            patch: None,
        })
        .await
    }

    /// Apply RFC 6902 operations, in order, all or none.
    ///
    /// # Errors
    ///
    /// The host's refusal; the last good data stays drawn.
    pub async fn patch(&self, ops: Vec<wire::PatchOp>) -> Result<(), String> {
        self.send(wire::UiDataParams {
            id: self.id.clone(),
            set: None,
            patch: Some(ops),
        })
        .await
    }

    async fn send(&self, params: wire::UiDataParams) -> Result<(), String> {
        self.host
            .request::<Value>(wire::UI_DATA, json!(params))
            .await
            .map(|_| ())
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

/// `model/event`, `ui/event` and `timer/fired`, if `method` is one: handled here.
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
        wire::UI_EVENT => {
            if let Ok(p) = serde_json::from_value::<wire::UiEventParams>(params.clone()) {
                let handlers = UI_EVENTS.read().map(|h| h.clone()).unwrap_or_default();
                for handler in handlers {
                    handler(p.clone());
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

    /// The data of the component it showed under `id` (`ui/data`).
    #[must_use]
    pub fn ui_data(&self, id: impl Into<String>) -> UiData {
        UiData {
            host: self.clone(),
            id: id.into(),
        }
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
