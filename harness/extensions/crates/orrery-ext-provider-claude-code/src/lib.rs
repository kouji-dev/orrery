//! Orrery's agent on your own Claude Code login (decision 0114, plan 48).
//!
//! `claude` runs with no tools of its own and only makes the model calls. A
//! tool call stays open on the control channel while Orrery's loop works, so one
//! [`Provider::stream`] is one model call and thinking and the cache stay
//! `claude`'s own. Anything but the exact next step is a fresh process with the
//! history replayed.
//!
//! No relay and no credential: the login is Claude Code's. Opt-in: never a
//! default, and a second route beside `anthropic`.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod auth;
pub mod history;
pub mod launch;
pub mod live;
pub mod map;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use orrery_ext_api::def::{
    Endpoint, ModelPrice, PriceSheet, ProviderCtx, ProviderDef, ProviderSettings, Reasoning,
    SettingSpec, WindowSheet,
};
use orrery_ext_api::{BrokerFacade, CallCtx, HostError, NativeExtension, ToolDef};
use orrery_provider::{
    Capabilities, HeuristicCounter, ModelEvent, ModelList, ModelRequest, Provider, ProviderAuth,
    ProviderError, StopReason, TokenCounter,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::history::{Expect, Next, ToolMap};
use crate::live::Live;
use crate::map::Mapper;

/// The manifest this extension ships.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The one provider id this extension contributes.
pub const ID: &str = "claude-code";

/// What says this route cannot run without the broker it is meant to have.
pub(crate) const NEEDS_BROKER: &str = "the claude-code provider runs only in its own process";

/// What every model on this route can do. `claude` keeps its own cache.
const CAPABILITIES: Capabilities = Capabilities {
    tools: true,
    images: true,
    cache: true,
    max_context: 200_000,
    max_output: 64_000,
};

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClaudeCode;

#[async_trait]
impl NativeExtension for ClaudeCode {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-claude-code/orrery.toml"
    }

    /// None. A provider is never offered to the model as a tool.
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn providers(&self) -> Vec<ProviderDef> {
        vec![def()]
    }

    async fn call(
        &self,
        tool: &str,
        _input: serde_json::Value,
        _ctx: &CallCtx,
    ) -> Result<orrery_proto::Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: orrery_proto::ExtId::new(ID).expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

/// The one [`ProviderDef`] this crate contributes.
///
/// **No `with_auth`, on purpose.** Over the wire `signs_in` makes the host offer
/// its own key form, and Orrery holds no key here (decision 0114 §2). The login
/// is declared as a command the person runs; the host watches `models`.
#[must_use]
pub fn def() -> ProviderDef {
    ProviderDef::new(
        ID,
        "Claude Code (experimental)",
        Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
            Ok(Arc::new(ClaudeCodeProvider::new(settings, ctx.broker())?) as Arc<dyn Provider>)
        }),
    )
    .with_form("<model>")
    .with_login_command(auth::LOGIN_COMMAND)
    .with_login_notes(auth::LOGIN_WARNING, auth::LOGIN_FOOT)
    // Where the program comes from: the not-installed screen's page.
    .with_key_help("https://code.claude.com/docs")
    .with_endpoint(Endpoint::Fixed("the claude program".to_owned()))
    .with_capabilities(CAPABILITIES)
    // The plan pays, so Orrery counts no spend; there is no price to show.
    .with_prices(
        PriceSheet::from("your Claude plan", "2026-11-05").with(ModelPrice::new("*", 0, 0)),
    )
    .with_windows(
        WindowSheet::from(
            "Claude Code's aliases at their standard window",
            "2026-11-05",
        )
        .with("sonnet", 200_000)
        .with("opus", 200_000)
        .with("haiku", 200_000),
    )
    .with_setting(SettingSpec::reasoning(
        "Adaptive thinking at this effort: low, medium or high. Default off: claude's own.",
    ))
    .with_setting(SettingSpec::new(
        "command",
        "Program",
        "The claude program, when it is not on the search path. Default: claude.",
    ))
    .with_setting(
        SettingSpec::new(
            "allowUsageCredits",
            "Allow usage credits",
            "true lets a response draw on usage credits. Default false: the turn stops.",
        )
        .one_of(&["true", "false"]),
    )
}

/// The provider, built from one settings table.
pub struct ClaudeCodeProvider {
    command: Option<String>,
    allow_credits: bool,
    reasoning: Option<Reasoning>,
    broker: Option<Arc<dyn BrokerFacade>>,
    auth: Arc<auth::ClaudeAuth>,
}

impl ClaudeCodeProvider {
    /// From `[providers.claude-code]`.
    ///
    /// # Errors
    ///
    /// A setting outside its values, naming the key.
    pub fn new(
        settings: &ProviderSettings,
        broker: Option<Arc<dyn BrokerFacade>>,
    ) -> Result<Self, ProviderError> {
        let allow_credits = match settings.get("allow_usage_credits").map(str::trim) {
            None | Some("" | "false") => false,
            Some("true") => true,
            Some(other) => {
                return Err(ProviderError::BadRequest(format!(
                    "`allowUsageCredits = \"{other}\"` is neither true nor false: fix it in [providers.claude-code]"
                )));
            }
        };
        let command = settings.get("command").map(str::to_owned);
        Ok(Self {
            auth: Arc::new(auth::ClaudeAuth::new(broker.clone(), command.clone())),
            command,
            allow_credits,
            reasoning: settings.reasoning()?,
            broker,
        })
    }
}

/// The thinking asked for: an agent's own effort, else the `reasoning` setting.
fn effort_of(req: &ModelRequest, reasoning: Option<Reasoning>) -> Option<String> {
    req.effort.clone().or_else(|| {
        reasoning
            .filter(|r| *r != Reasoning::Off)
            .map(|r| r.as_str().to_owned())
    })
}

/// What a live process cannot change once started.
fn key_of(req: &ModelRequest, extra: &serde_json::Value, command: Option<&str>) -> u64 {
    let mut hasher = DefaultHasher::new();
    req.model.hash(&mut hasher);
    req.system.as_deref().hash(&mut hasher);
    command.hash(&mut hasher);
    extra.to_string().hash(&mut hasher);
    for tool in req.tools.iter() {
        tool.name.hash(&mut hasher);
        tool.description.hash(&mut hasher);
        tool.input_schema.to_string().hash(&mut hasher);
    }
    hasher.finish()
}

type Events = mpsc::Sender<Result<ModelEvent, ProviderError>>;

/// One model call, from the pool's process or a fresh one, to its `Done`.
async fn turn(
    broker: Option<Arc<dyn BrokerFacade>>,
    command: Option<String>,
    allow_credits: bool,
    effort: Option<String>,
    req: ModelRequest,
    tx: &Events,
) -> Result<(), ProviderError> {
    let map = ToolMap::new(&req.tools);
    let extra = launch::extra_body(req.max_output_tokens, effort.as_deref());
    let key = key_of(&req, &extra, command.as_deref());
    let mut live = if let Some((live, next)) = live::take(key, &req.messages, &map) {
        // Before anything further reaches the model.
        if live.on_credits() && !allow_credits {
            return Err(ProviderError::BadRequest(map::CREDITS.to_owned()));
        }
        match next {
            Next::Answer(answers) => live.answer(answers),
            Next::Say(frame) => live.send(&frame),
        }
        live
    } else {
        // No process to reuse, but this route already drew on credits: a
        // fresh one would bill them too.
        if !allow_credits && live::on_credits_for(key) {
            return Err(ProviderError::BadRequest(map::CREDITS.to_owned()));
        }
        let broker = broker.ok_or_else(|| ProviderError::Auth(NEEDS_BROKER.to_owned()))?;
        let frames = history::frames(&req.messages, &map)?;
        let program = auth::ready(&broker, command.as_deref()).await?;
        let cwd = auth::workspace(&broker).await?;
        let system = req.system.as_deref().unwrap_or_default();
        let mut live = Live::start(&program, &req.model, system, &extra, &req.tools, &map, &cwd)?;
        live.replay(&frames).await?;
        live
    };

    let mapper = pump(&mut live, &map, allow_credits, tx).await?;
    let stop = mapper
        .stop
        .ok_or_else(|| live.unreadable("a response with no stop reason"))?;
    let expect = Expect {
        prefix: history::hash_messages(&req.messages),
        len: req.messages.len(),
        text: mapper.text,
        calls: mapper.calls,
    };
    if live.on_credits() {
        live::mark_credits(key);
    }
    // In the pool before `Done`, so the next request finds it.
    live::park(key, expect, live);
    let _ = tx.send(Ok(ModelEvent::Done { stop })).await;
    Ok(())
}

/// Read one response. A tool stop ends at `message_stop`, because `claude` is
/// then waiting on the hold; any other waits for `result`, which is where the
/// usage-credit signal has arrived by.
async fn pump(
    live: &mut Live,
    map: &ToolMap,
    allow_credits: bool,
    tx: &Events,
) -> Result<Mapper, ProviderError> {
    let mut mapper = Mapper::default();
    loop {
        let Some(frame) = live.next().await else {
            return Err(live.gone());
        };
        match frame["type"].as_str().unwrap_or("a frame with no type") {
            "stream_event" => {
                let events = mapper
                    .event(&frame["event"], map)
                    .map_err(|what| live.unreadable(&what))?;
                for event in events {
                    if tx.send(Ok(event)).await.is_err() {
                        return Err(ProviderError::Connection(
                            "the stream was dropped".to_owned(),
                        ));
                    }
                }
                if mapper.stopped && mapper.stop == Some(StopReason::ToolUse) {
                    return Ok(mapper);
                }
            }
            "result" => {
                if frame["is_error"] == serde_json::Value::Bool(true) {
                    return Err(map::classify(&frame));
                }
                if live.on_credits() && !allow_credits {
                    return Err(ProviderError::BadRequest(map::CREDITS.to_owned()));
                }
                return Ok(mapper);
            }
            live::NOT_JSON => return Err(live.unreadable("a line that is not JSON")),
            _ => {}
        }
    }
}

impl Provider for ClaudeCodeProvider {
    fn id(&self) -> &str {
        ID
    }

    fn capabilities(&self) -> &Capabilities {
        &CAPABILITIES
    }

    /// Cancelling, or dropping the stream, drops the process: its request closes.
    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let (tx, rx) = mpsc::channel(64);
        let child = cancel.child_token();
        let guard = child.clone().drop_guard();
        let effort = effort_of(&req, self.reasoning);
        let (broker, command, allow) = (
            self.broker.clone(),
            self.command.clone(),
            self.allow_credits,
        );
        tokio::spawn(async move {
            let ended = tokio::select! {
                biased;
                () = child.cancelled() => return,
                ended = turn(broker, command, allow, effort, req, &tx) => ended,
            };
            if let Err(e) = ended {
                let _ = tx.send(Err(e)).await;
            }
        });
        Box::pin(futures_util::stream::unfold(
            (rx, guard),
            |(mut rx, guard)| async move { rx.recv().await.map(|item| (item, (rx, guard))) },
        ))
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        Arc::new(HeuristicCounter::new())
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        Arc::clone(&self.auth) as Arc<dyn ProviderAuth>
    }

    /// `initialize`, which makes no model call. Logged out or missing is the
    /// group's own short line (`Listed::Refused`), not a list.
    fn models(&self) -> ModelList {
        let (broker, command) = (self.broker.clone(), self.command.clone());
        Box::pin(async move {
            let broker = broker.ok_or_else(|| ProviderError::Auth(NEEDS_BROKER.to_owned()))?;
            let program = match auth::status(&broker, command.as_deref()).await? {
                (auth::Status::LoggedIn { .. }, Some(program)) => program,
                (auth::Status::LoggedOut, _) => {
                    return Err(ProviderError::Auth(auth::NOT_LOGGED_IN_SHORT.to_owned()));
                }
                _ => return Err(ProviderError::Auth(auth::NOT_FOUND_SHORT.to_owned())),
            };
            let scratch = std::env::temp_dir();
            live::list_models(&program, &scratch).await.map(Some)
        })
    }
}
