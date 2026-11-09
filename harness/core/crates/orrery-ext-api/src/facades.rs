//! Host services an extension asks for (plan 40 W2.1): the run (decision
//! 0078), models (0075), the session (0079), tool visibility (0082), the UI
//! (0083) and timers (0078).
//!
//! Each is a facade the harness fills with `ExtRegistry::set_*`, as it fills
//! [`AgentsFacade`](crate::offer::AgentsFacade). Every method is handed the
//! calling extension's id, so the harness checks its grants and labels what it
//! does. [`ExtCtx`] calls them for the extension; a process extension's
//! `run/send`, `model/complete`, … arrive at the same facades through its
//! host. Nothing wired is an `Err` naming the facade, never a hang.

use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::RwLock;
use serde_json::Value;

use crate::context::EntryId;
use crate::offer::{ExtCtx, ExtRegistry};
use crate::wire::{
    CallAt, ModelCallParams, ModelCallReply, NotifyLevel, RunSendParams, RunStatusReply,
    SessionAppendParams, SessionInfo, SessionReadParams, SessionReadReply, TimerSetParams,
    UiA2uiParams, UiHideParams, UiNotifyParams, UiShowParams, UiStatusParams,
};

/// The session's run: send it input, read its state.
#[async_trait]
pub trait RunFacade: Send + Sync {
    /// `ext` sends input, as a client's `run.send` does.
    async fn send(
        &self,
        ext: &str,
        params: RunSendParams,
    ) -> Result<orrery_proto::SendResult, String>;
    /// The run's state and how much input waits.
    async fn status(&self, ext: &str) -> Result<RunStatusReply, String>;
}

/// Model calls through the host, which signs, sends, audits and charges them.
#[async_trait]
pub trait ModelFacade: Send + Sync {
    /// One completion for `ext`; `at` is the call that led here, when there
    /// is one (`ModelRef::Caller` resolves through it).
    async fn complete(
        &self,
        ext: &str,
        at: Option<&CallAt>,
        params: ModelCallParams,
    ) -> Result<ModelCallReply, String>;
    /// [`complete`](Self::complete), each event handed to `chunk` as it
    /// arrives; the reply then carries none. Dropping the future stops the
    /// provider's call. The default streams nothing until the call is done.
    async fn complete_streaming(
        &self,
        ext: &str,
        at: Option<&CallAt>,
        params: ModelCallParams,
        chunk: &(dyn Fn(orrery_provider::ModelEvent) + Send + Sync),
    ) -> Result<ModelCallReply, String> {
        let mut reply = self.complete(ext, at, params).await?;
        for event in std::mem::take(&mut reply.events) {
            chunk(event);
        }
        Ok(reply)
    }
    /// The models `ext` may name, as `provider:model`.
    async fn list(&self, ext: &str) -> Result<Vec<String>, String>;
}

/// The session, through the host.
#[async_trait]
pub trait SessionFacade: Send + Sync {
    /// What session this is.
    async fn info(&self, ext: &str) -> Result<SessionInfo, String>;
    /// A page of a branch, read-only.
    async fn read(&self, ext: &str, params: SessionReadParams) -> Result<SessionReadReply, String>;
    /// Add `ext.message`; the entry the kernel wrote.
    async fn append(&self, ext: &str, params: SessionAppendParams) -> Result<EntryId, String>;
}

/// Which tools this session offers.
#[async_trait]
pub trait ToolsFacade: Send + Sync {
    /// Hide tools matching these globs; the visible set now.
    async fn hide(&self, ext: &str, tools: Vec<String>) -> Result<Vec<String>, String>;
    /// Lift `ext`'s own hides; the visible set now.
    async fn show(&self, ext: &str, tools: Vec<String>) -> Result<Vec<String>, String>;
}

/// The host's own UI: a toast and a status segment, labelled with `ext`.
#[async_trait]
pub trait UiFacade: Send + Sync {
    /// Show a toast.
    async fn notify(&self, ext: &str, params: UiNotifyParams) -> Result<(), String>;
    /// Set or clear one status segment.
    async fn status(&self, ext: &str, params: UiStatusParams) -> Result<(), String>;
    /// Place a surface, or replace the one `ext` placed under that id
    /// (decision 0088). Refused naming the rule, the bad fallback or the path.
    async fn show(&self, ext: &str, params: UiShowParams) -> Result<(), String> {
        let _ = (ext, params);
        Err(
            "ui.show is not wired in this host: placements need a client (decision 0088)"
                .to_owned(),
        )
    }
    /// Remove what `ext` placed under that id; a missing id is not an error.
    async fn hide(&self, ext: &str, params: UiHideParams) -> Result<(), String> {
        let _ = (ext, params);
        Err(
            "ui.hide is not wired in this host: placements need a client (decision 0088)"
                .to_owned(),
        )
    }
    /// One A2UI message for a surface `ext` owns (decision 0122): checked
    /// against the catalog, refused naming the JSON path; the last good
    /// surface stays drawn.
    async fn a2ui(&self, ext: &str, params: UiA2uiParams) -> Result<(), String> {
        let _ = (ext, params);
        Err(
            "ui.a2ui is not wired in this host: surfaces need a client (decision 0122)"
                .to_owned(),
        )
    }
}

/// Timers the host holds. When one fires the host tells the extension
/// (`timer/fired` for a process; the bus in process).
#[async_trait]
pub trait TimerFacade: Send + Sync {
    /// Start one; its id.
    async fn set(&self, ext: &str, params: TimerSetParams) -> Result<u64, String>;
    /// Drop one of `ext`'s; whether it was still pending.
    async fn cancel(&self, ext: &str, timer: u64) -> Result<bool, String>;
}

/// The facades, each set once the harness has it.
#[derive(Default)]
pub(crate) struct Facades {
    run: RwLock<Option<Arc<dyn RunFacade>>>,
    model: RwLock<Option<Arc<dyn ModelFacade>>>,
    session: RwLock<Option<Arc<dyn SessionFacade>>>,
    tools: RwLock<Option<Arc<dyn ToolsFacade>>>,
    ui: RwLock<Option<Arc<dyn UiFacade>>>,
    timers: RwLock<Option<Arc<dyn TimerFacade>>>,
    /// `ui/*` calls made before the harness wired the UI (an extension's first
    /// `ext/load` runs while the session is still being built), replayed by
    /// [`ExtRegistry::replay_early_ui`].
    early_ui: Arc<EarlyUi>,
}

/// How many early `ui/*` calls are held before one is refused.
const EARLY_UI_MAX: usize = 256;

/// One `ui/*` call held until the UI is wired.
enum EarlyCall {
    Notify(UiNotifyParams),
    Status(UiStatusParams),
    Show(Box<UiShowParams>),
    Hide(UiHideParams),
    A2ui(Box<UiA2uiParams>),
}

/// The UI facade before the harness has one: it keeps each call, in order.
#[derive(Default)]
struct EarlyUi(parking_lot::Mutex<Vec<(String, EarlyCall)>>);

impl EarlyUi {
    fn hold(&self, ext: &str, call: EarlyCall) -> Result<(), String> {
        let mut held = self.0.lock();
        if held.len() >= EARLY_UI_MAX {
            return Err(format!(
                "the screen is not up yet and {EARLY_UI_MAX} ui calls already wait for it:                  call ui/* from a `session` event or after `ext/load` has been answered"
            ));
        }
        held.push((ext.to_owned(), call));
        Ok(())
    }
}

#[async_trait]
impl UiFacade for EarlyUi {
    async fn notify(&self, ext: &str, params: UiNotifyParams) -> Result<(), String> {
        self.hold(ext, EarlyCall::Notify(params))
    }
    async fn status(&self, ext: &str, params: UiStatusParams) -> Result<(), String> {
        self.hold(ext, EarlyCall::Status(params))
    }
    async fn show(&self, ext: &str, params: UiShowParams) -> Result<(), String> {
        self.hold(ext, EarlyCall::Show(Box::new(params)))
    }
    async fn hide(&self, ext: &str, params: UiHideParams) -> Result<(), String> {
        self.hold(ext, EarlyCall::Hide(params))
    }
    async fn a2ui(&self, ext: &str, params: UiA2uiParams) -> Result<(), String> {
        self.hold(ext, EarlyCall::A2ui(Box::new(params)))
    }
}

fn wired<T: ?Sized>(
    slot: &RwLock<Option<Arc<T>>>,
    what: &str,
    setter: &str,
) -> Result<Arc<T>, String> {
    slot.read().clone().ok_or_else(|| {
        format!("{what} is not wired here: the host has not called `ExtRegistry::{setter}`")
    })
}

impl ExtRegistry {
    /// Give extensions the run (the harness does, once it has one).
    pub fn set_run(&self, run: Arc<dyn RunFacade>) {
        *self.facades.run.write() = Some(run);
    }
    /// Give extensions model calls.
    pub fn set_model(&self, model: Arc<dyn ModelFacade>) {
        *self.facades.model.write() = Some(model);
    }
    /// Give extensions the session.
    pub fn set_session(&self, session: Arc<dyn SessionFacade>) {
        *self.facades.session.write() = Some(session);
    }
    /// Give extensions tool visibility.
    pub fn set_tools(&self, tools: Arc<dyn ToolsFacade>) {
        *self.facades.tools.write() = Some(tools);
    }
    /// Give extensions the UI's toast and status line.
    pub fn set_ui(&self, ui: Arc<dyn UiFacade>) {
        *self.facades.ui.write() = Some(ui);
    }
    /// Give extensions timers.
    pub fn set_timers(&self, timers: Arc<dyn TimerFacade>) {
        *self.facades.timers.write() = Some(timers);
    }

    /// The run facade.
    ///
    /// # Errors
    ///
    /// When none is wired, naming the setter.
    pub fn run_facade(&self) -> Result<Arc<dyn RunFacade>, String> {
        wired(&self.facades.run, "`run/*`", "set_run")
    }
    /// The model facade.
    ///
    /// # Errors
    ///
    /// When none is wired, naming the setter.
    pub fn model_facade(&self) -> Result<Arc<dyn ModelFacade>, String> {
        wired(&self.facades.model, "`model/*`", "set_model")
    }
    /// The session facade.
    ///
    /// # Errors
    ///
    /// When none is wired, naming the setter.
    pub fn session_facade(&self) -> Result<Arc<dyn SessionFacade>, String> {
        wired(&self.facades.session, "`session/*`", "set_session")
    }
    /// The tools facade.
    ///
    /// # Errors
    ///
    /// When none is wired, naming the setter.
    pub fn tools_facade(&self) -> Result<Arc<dyn ToolsFacade>, String> {
        wired(
            &self.facades.tools,
            "`tools/hide` and `tools/show`",
            "set_tools",
        )
    }
    /// The UI facade.
    ///
    /// # Errors
    ///
    /// When none is wired, naming the setter.
    pub fn ui_facade(&self) -> Result<Arc<dyn UiFacade>, String> {
        // Before the harness wires the UI the calls are held, not refused:
        // `ext/load` may run before the session's screen exists (decision 0088 §5).
        Ok(self
            .facades
            .ui
            .read()
            .clone()
            .unwrap_or_else(|| self.facades.early_ui.clone()))
    }

    /// Hand the `ui/*` calls made before [`set_ui`](Self::set_ui) to the UI
    /// now wired, in the order they came. A call it refuses becomes a
    /// warning notice from that extension.
    pub async fn replay_early_ui(&self) {
        let Some(ui) = self.facades.ui.read().clone() else {
            return;
        };
        let held = std::mem::take(&mut *self.facades.early_ui.0.lock());
        for (ext, call) in held {
            let done = match call {
                EarlyCall::Notify(p) => ui.notify(&ext, p).await,
                EarlyCall::Status(p) => ui.status(&ext, p).await,
                EarlyCall::Show(p) => ui.show(&ext, *p).await,
                EarlyCall::Hide(p) => ui.hide(&ext, p).await,
                EarlyCall::A2ui(p) => ui.a2ui(&ext, *p).await,
            };
            // Its sender was answered `{}` long ago: tell the person through
            // the extension's own notice, which a screen draws as a toast and
            // `run -p` says on stderr. Never raw stderr: a screen may own it.
            if let Err(why) = done {
                tracing::warn!(target: "orrery.ext", ext, %why, "an early ui call was refused");
                let text = format!("an early ui call was refused: {why}");
                let _ = ui
                    .notify(
                        &ext,
                        UiNotifyParams {
                            level: NotifyLevel::Warn,
                            text,
                        },
                    )
                    .await;
            }
        }
    }
    /// The timer facade.
    ///
    /// # Errors
    ///
    /// When none is wired, naming the setter.
    pub fn timer_facade(&self) -> Result<Arc<dyn TimerFacade>, String> {
        wired(&self.facades.timers, "`timer/*`", "set_timers")
    }
}

/// Every method here fails, naming the facade, when the host has not wired it.
impl ExtCtx {
    /// One of its own `[extensions.<id>]` settings: the context API's
    /// `config.get`.
    #[must_use]
    pub fn config_get(&self, key: &str) -> Option<Value> {
        self.params().get(key).cloned()
    }

    /// One model completion through the host (decision 0075).
    ///
    /// # Errors
    ///
    /// Nothing wired, or the host's refusal or the model's failure.
    pub async fn complete(
        &self,
        at: Option<&CallAt>,
        params: ModelCallParams,
    ) -> Result<ModelCallReply, String> {
        self.registry
            .model_facade()?
            .complete(&self.ext, at, params)
            .await
    }

    /// The models it may name.
    ///
    /// # Errors
    ///
    /// Nothing wired, or the host's refusal.
    pub async fn models(&self) -> Result<Vec<String>, String> {
        self.registry.model_facade()?.list(&self.ext).await
    }

    /// Send input to the run (decision 0078).
    ///
    /// # Errors
    ///
    /// Nothing wired, or the host's refusal.
    pub async fn send(&self, params: RunSendParams) -> Result<orrery_proto::SendResult, String> {
        self.registry.run_facade()?.send(&self.ext, params).await
    }

    /// The run's state.
    ///
    /// # Errors
    ///
    /// Nothing wired.
    pub async fn run_status(&self) -> Result<RunStatusReply, String> {
        self.registry.run_facade()?.status(&self.ext).await
    }

    /// What session this is.
    ///
    /// # Errors
    ///
    /// Nothing wired.
    pub async fn session_info(&self) -> Result<SessionInfo, String> {
        self.registry.session_facade()?.info(&self.ext).await
    }

    /// A page of a branch.
    ///
    /// # Errors
    ///
    /// Nothing wired, or no `session.read` grant.
    pub async fn session_read(
        &self,
        params: SessionReadParams,
    ) -> Result<SessionReadReply, String> {
        self.registry
            .session_facade()?
            .read(&self.ext, params)
            .await
    }

    /// Add text the model sees from the next pass; the entry written.
    ///
    /// # Errors
    ///
    /// Nothing wired, or no `session.write` grant.
    pub async fn session_append(&self, params: SessionAppendParams) -> Result<EntryId, String> {
        self.registry
            .session_facade()?
            .append(&self.ext, params)
            .await
    }

    /// Hide tools from this session; the visible set now.
    ///
    /// # Errors
    ///
    /// Nothing wired.
    pub async fn tools_hide(&self, tools: Vec<String>) -> Result<Vec<String>, String> {
        self.registry.tools_facade()?.hide(&self.ext, tools).await
    }

    /// Lift its own hides; the visible set now.
    ///
    /// # Errors
    ///
    /// Nothing wired.
    pub async fn tools_show(&self, tools: Vec<String>) -> Result<Vec<String>, String> {
        self.registry.tools_facade()?.show(&self.ext, tools).await
    }

    /// Show the host's toast.
    ///
    /// # Errors
    ///
    /// Nothing wired.
    pub async fn ui_notify(&self, params: UiNotifyParams) -> Result<(), String> {
        self.registry.ui_facade()?.notify(&self.ext, params).await
    }

    /// Set or clear one of its status segments.
    ///
    /// # Errors
    ///
    /// Nothing wired.
    pub async fn ui_status(&self, params: UiStatusParams) -> Result<(), String> {
        self.registry.ui_facade()?.status(&self.ext, params).await
    }

    /// Place a surface beside the thread, in the band or the footer, or
    /// replace the one it placed under that id (decision 0088).
    ///
    /// # Errors
    ///
    /// Nothing wired, or the host's refusal: a denied placement (with the
    /// rule), a fallback that is not core, a surface that fails its schema.
    pub async fn ui_show(&self, params: UiShowParams) -> Result<(), String> {
        self.registry.ui_facade()?.show(&self.ext, params).await
    }

    /// Remove what it placed under that id.
    ///
    /// # Errors
    ///
    /// Nothing wired.
    pub async fn ui_hide(&self, params: UiHideParams) -> Result<(), String> {
        self.registry.ui_facade()?.hide(&self.ext, params).await
    }

    /// One A2UI message for a surface it owns (decision 0122).
    ///
    /// # Errors
    ///
    /// Nothing wired, a surface it does not own, or a message the host
    /// refused (too big, not our catalog, data that does not bind), naming
    /// the JSON path.
    pub async fn ui_a2ui(&self, params: UiA2uiParams) -> Result<(), String> {
        self.registry.ui_facade()?.a2ui(&self.ext, params).await
    }

    /// Start a timer; its id.
    ///
    /// # Errors
    ///
    /// Nothing wired, or the host's refusal.
    pub async fn timer(&self, params: TimerSetParams) -> Result<u64, String> {
        self.registry.timer_facade()?.set(&self.ext, params).await
    }

    /// Drop one of its timers; whether it was still pending.
    ///
    /// # Errors
    ///
    /// Nothing wired.
    pub async fn timer_cancel(&self, timer: u64) -> Result<bool, String> {
        self.registry.timer_facade()?.cancel(&self.ext, timer).await
    }
}
