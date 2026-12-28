//! The guest half of the protocol: what answers the host's `ext/load`,
//! `tool/call`, `workflow/check`, `workflow/run`, `grader/grade`,
//! `provider/stream`, the hooks in [`crate::hooks`], `$/cancel` and `ext/shutdown`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt as _;
use orrery_ext_api::def::{GraderCtx, GraderDef, ProviderCtx, ProviderDef};
use orrery_ext_api::offer::{Caller, ExtCtx, ExtRegistry, Visibility};
use orrery_ext_api::wire;
use orrery_ext_api::workflow::WorkflowEngine;
use orrery_ext_api::{
    CallCtx, ExtensionManifest, NativeExtension, SurfaceEmit, SurfaceSink, ToolBudget, ToolDef,
};
use orrery_jsonrpc::{Framing, Handler, Id, Peer, RpcError, cancel};
use orrery_proto::{CallId, ExtId, Outcome, Surface};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::RpcBroker;

/// How long a guest that answered `ext/shutdown` waits for the host to hang up
/// before it leaves on its own. The host waits 500 ms for the answer.
const SHUTDOWN_GRACE: Duration = Duration::from_millis(500);

/// Serve `ext` over one reader and writer until the host shuts it down or
/// hangs up.
///
/// `token` is `Some` on a pipe channel: the first request is then
/// `ext/hello { token }`, and a refusal ends the guest with the host's reason.
/// [`serve`](crate::serve) calls this; a test calls it over an in-memory pipe.
///
/// # Errors
///
/// The manifest does not parse, or the host refused `ext/hello`.
pub async fn serve_on<R, W>(
    ext: Arc<dyn NativeExtension>,
    reader: R,
    writer: W,
    token: Option<String>,
) -> std::io::Result<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let manifest = ExtensionManifest::from_toml_str(ext.manifest(), ext.manifest_path())
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let (outbox, queued) = Outbox::new();
    let guest = Arc::new(Guest {
        engine: ext.workflow_engine(),
        graders: ext.graders(),
        providers: ext.providers(),
        ext,
        id: manifest.name,
        peer: OnceLock::new(),
        calls: Mutex::new(HashMap::new()),
        shutdown: CancellationToken::new(),
        registry: ExtRegistry::new(),
        outbox,
        conversations: Mutex::default(),
    });
    let peer = Peer::spawn(reader, writer, Framing::ContentLength, guest.clone());
    let _ = guest.peer.set(peer.clone());
    tokio::spawn(forward(queued, peer.clone()));
    let tree = Arc::new(crate::RpcAgents::new(peer.clone(), guest.id.as_str()));
    guest.registry.set_agents(tree.clone());
    guest.registry.set_asker(tree);
    // `ctx.call` reaches other extensions through the host (decision 0010 §4).
    guest
        .registry
        .set_dispatch(Arc::new(crate::RpcDispatch::new(peer.clone())));
    // The run, models, the session, tools, the UI and timers: each a request to the host.
    let host = Arc::new(crate::RpcHost::new(peer.clone()));
    guest.registry.set_run(host.clone());
    guest.registry.set_model(host.clone());
    guest.registry.set_session(host.clone());
    guest.registry.set_tools(host.clone());
    guest.registry.set_ui(host.clone());
    guest.registry.set_timers(host.clone());
    crate::host::set_host((*host).clone());

    if let Some(token) = token {
        peer.call(
            crate::HELLO,
            serde_json::json!({ "token": token }),
            &CancellationToken::new(),
        )
        .await
        .map_err(|e| std::io::Error::other(format!("the host refused `{}`: {e}", crate::HELLO)))?;
    }

    tokio::select! {
        () = peer.closed() => {}
        () = async {
            guest.shutdown.cancelled().await;
            let _ = tokio::time::timeout(SHUTDOWN_GRACE, peer.closed()).await;
        } => {}
    }
    // Whatever is still running was for a host that is gone.
    for (_, token) in guest.calls.lock().expect("calls lock").drain() {
        token.cancel();
    }
    Ok(())
}

struct Guest {
    ext: Arc<dyn NativeExtension>,
    /// The workflow engine it contributes, if any.
    engine: Option<Arc<dyn WorkflowEngine>>,
    /// The graders it contributes.
    graders: Vec<GraderDef>,
    /// The providers it contributes.
    providers: Vec<ProviderDef>,
    id: ExtId,
    /// Set right after the peer starts; a request cannot arrive before.
    peer: OnceLock<Peer>,
    /// In-flight `tool/call`s and `workflow/run`s, by the JSON-RPC request id they arrived under:
    /// the id a `$/cancel` names.
    calls: Mutex<HashMap<Id, CancellationToken>>,
    shutdown: CancellationToken,
    /// What `register` offers at runtime, and the tools it adds.
    registry: Arc<ExtRegistry>,
    /// What goes up to the host while a call runs, in order.
    outbox: Outbox,
    /// The conversations the host sends in parts (`request_delta`).
    conversations: Mutex<crate::conversations::Conversations>,
}

/// One thing for the host, or a mark that everything before it has arrived.
enum Up {
    Send(&'static str, Value),
    Flush(oneshot::Sender<()>),
}

/// The guest's surface draws and state writes, sent to the host one at a time
/// and in order. A call [`flush`](Outbox::flush)es before it answers, so the
/// host has everything the call did before its result, as on the native path.
#[derive(Clone)]
struct Outbox(mpsc::UnboundedSender<Up>);

impl Outbox {
    fn new() -> (Self, mpsc::UnboundedReceiver<Up>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self(tx), rx)
    }

    fn send(&self, method: &'static str, params: Value) {
        let _ = self.0.send(Up::Send(method, params));
    }

    /// Until the host has answered everything sent before now.
    async fn flush(&self) {
        let (done, sent) = oneshot::channel();
        if self.0.send(Up::Flush(done)).is_ok() {
            let _ = sent.await;
        }
    }
}

/// Each request awaited before the next: the order the guest did things in is
/// the order the host sees them.
async fn forward(mut queued: mpsc::UnboundedReceiver<Up>, peer: Peer) {
    let never = CancellationToken::new();
    while let Some(up) = queued.recv().await {
        match up {
            Up::Send(method, params) => {
                if let Err(e) = peer.call(method, params, &never).await {
                    eprintln!("orrery-ext-sdk: `{method}` did not reach the host: {e}");
                }
            }
            Up::Flush(done) => {
                let _ = done.send(());
            }
        }
    }
}

/// `ctx.ui` in a process extension: each surface a `ui/surface` request for
/// the call that drew it.
struct CallUi {
    outbox: Outbox,
    call: String,
}

impl SurfaceEmit for CallUi {
    fn emit(&self, surface: &Surface) {
        let params = wire::UiSurfaceParams {
            call: self.call.clone(),
            surface: surface.clone(),
        };
        self.outbox.send(
            wire::UI_SURFACE,
            serde_json::to_value(params).expect("a surface always serialises"),
        );
    }
}

pub(crate) fn visibility_name(v: Visibility) -> &'static str {
    match v {
        Visibility::Private => "private",
        Visibility::Run => "run",
        Visibility::Public => "public",
    }
}

pub(crate) fn to_wire(def: ToolDef) -> wire::ToolWire {
    wire::ToolWire {
        name: def.name,
        description: def.description,
        input_schema: def.input_schema,
        atomic: def.atomic,
        requires: def.requires,
        ceiling: def.ceiling.map(|c| wire::CeilingWire {
            wall_clock_ms: c.wall_clock_ms,
            output_bytes: c.output_bytes,
            memory_bytes: c.memory_bytes,
            result_bytes: c.result_bytes,
        }),
        command: def.command,
    }
}

/// A provider as the wire lists it: everything but its builders.
fn provider_wire(def: &ProviderDef) -> wire::ProviderWire {
    wire::ProviderWire {
        id: def.id.clone(),
        label: def.label.clone(),
        grant: def.grant.clone(),
        form: def.form.clone(),
        endpoint: def.endpoint.clone(),
        key_help: def.key_help.clone(),
        multi: def.multi,
        settings: def.settings.clone(),
        prices: def.prices.clone(),
        windows: def.windows.clone(),
        capabilities: def.capabilities,
        context: def.context.clone(),
        signs_in: def.auth.is_some() || def.oauth.is_some(),
        oauth: def.oauth.clone(),
        login_command: def.login_command.clone(),
        login_warning: def.login_warning.clone(),
        login_foot: def.login_foot.clone(),
        vars: def
            .vars
            .iter()
            .map(|v| wire::AuthVarWire {
                name: v.name.to_owned(),
                key: v.key.to_owned(),
                required: v.required,
                secret: v.secret,
            })
            .collect(),
        // Every provider this SDK serves takes its requests in parts: `provide` makes them whole.
        request_delta: true,
    }
}

/// Watch one of its own state keys and send each later write up as `state/set`.
fn mirror_key(registry: &Arc<ExtRegistry>, id: &str, outbox: &Outbox, key: &str) {
    let (outbox, name) = (outbox.clone(), key.to_owned());
    // A watch is told the value at once; the host has that already.
    let first = std::sync::atomic::AtomicBool::new(true);
    let watched = registry.watch(
        &Caller::Own(id.to_owned()),
        id,
        key,
        Arc::new(move |value: &Value| {
            if !first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                let params = wire::StateSetParams {
                    key: name.clone(),
                    value: value.clone(),
                };
                outbox.send(wire::STATE_SET, serde_json::json!(params));
            }
        }),
    );
    if let Ok(disposer) = watched {
        disposer.keep();
    }
}

/// The caller a `tool/call` named, as the registry names callers.
fn caller_of(caller: Option<&str>) -> Caller {
    match caller {
        Some("person") => Caller::Person,
        Some(c) if c.starts_with("agent:") => Caller::Agent(c["agent:".len()..].to_owned()),
        Some(c) if c.starts_with("ext:") => Caller::Extension(c["ext:".len()..].to_owned()),
        _ => Caller::Client,
    }
}

pub(crate) fn params<T: serde::de::DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    // A host that sends no params at all means `{}`.
    let params = if params.is_null() {
        Value::Object(Default::default())
    } else {
        params
    };
    serde_json::from_value(params).map_err(|e| RpcError::invalid_params(e.to_string()))
}

impl Guest {
    async fn load(&self, p: wire::LoadParams) -> Value {
        let declared = p.declared;
        crate::set_settings(Some(p.config), Some(p.data_dir.map(Into::into)));
        let mut problems = Vec::new();
        if let Err(e) = self.ext.activate().await {
            problems.push(format!("it could not start: {e}"));
        }
        let ctx = if declared {
            ExtCtx::new(self.registry.clone(), self.id.as_str(), crate::config())
        } else {
            ExtCtx::undeclared(self.registry.clone(), self.id.as_str())
        };
        if let Err(e) = self.ext.register(&ctx).await {
            problems.push(format!("it could not register what it offers: {e}"));
        }
        self.mirror_state();
        let runtime_tools = self.registry.tools().into_iter().map(|(_, def)| def);
        let reply = wire::LoadReply {
            tools: self
                .ext
                .tools()
                .into_iter()
                .chain(runtime_tools)
                .map(to_wire)
                .collect(),
            offers: self.offers(),
            problems,
            workflow_engine: self.engine.is_some(),
            graders: self
                .graders
                .iter()
                .map(|d| wire::GraderWire {
                    id: d.id.clone(),
                    label: d.label.clone(),
                })
                .collect(),
            providers: self.providers.iter().map(provider_wire).collect(),
        };
        // From here on, what it registers or disposes goes up as it happens.
        let (outbox, weak, id) = (
            self.outbox.clone(),
            Arc::downgrade(&self.registry),
            self.id.to_string(),
        );
        let mirror_outbox = outbox.clone();
        crate::calls::forward(
            &self.registry,
            self.id.as_str(),
            Arc::new(move |method, params| outbox.send(method, params)),
            Arc::new(move |key| {
                if let Some(registry) = weak.upgrade() {
                    mirror_key(&registry, &id, &mirror_outbox, key);
                }
            }),
        );
        serde_json::to_value(reply).expect("a load reply always serialises")
    }

    /// Every write to its own state keys goes up as `state/set`: the host's
    /// copy is the one clients, the session and other extensions see
    /// (decision 0010 §3), and this registry is only the guest's.
    fn mirror_state(&self) {
        let id = self.id.as_str();
        let keys = self
            .registry
            .show(id)
            .map(|(_, keys, _)| keys)
            .unwrap_or_default();
        for (key, _) in keys {
            mirror_key(&self.registry, id, &self.outbox, &key);
        }
    }

    /// `policy/check`: one of its policy handlers, by name.
    fn policy(&self, p: wire::PolicyCheckParams) -> Result<Value, RpcError> {
        let policy = self
            .registry
            .policy_named(self.id.as_str(), &p.name)
            .ok_or_else(|| {
                RpcError::invalid_params(format!("`{}` has no policy `{}`", self.id, p.name))
            })?;
        let deny = policy.deny_for(&p.agent, &p.subject, &p.tool, &p.input);
        Ok(serde_json::to_value(wire::PolicyCheckReply { deny })
            .expect("a policy answer always serialises"))
    }

    /// `router/route`: one of its routers, by name.
    fn route(&self, p: wire::RouterRouteParams) -> Result<Value, RpcError> {
        let router = self
            .registry
            .router(&format!("{}.{}", self.id, p.name))
            .map_err(|_| {
                RpcError::invalid_params(format!("`{}` has no router `{}`", self.id, p.name))
            })?;
        let answer = router.route(&p.from, &p.to, &p.mode, &p.text, &p.agents);
        Ok(serde_json::to_value(wire::RouteWire::from(answer)).expect("a route always serialises"))
    }

    /// What `register` offered, in the wire's shape: the state keys with their
    /// first values, the agent definitions, prompt sections and views.
    fn offers(&self) -> wire::OffersWire {
        let id = self.id.as_str();
        let state = self
            .registry
            .show(id)
            .map(|(_, keys, _)| keys)
            .unwrap_or_default()
            .into_iter()
            .map(|(key, visibility)| wire::StateWire {
                initial: self
                    .registry
                    .state_read(&Caller::Own(id.to_owned()), id, &key)
                    .unwrap_or(Value::Null),
                key,
                visibility: visibility_name(visibility).to_owned(),
            })
            .collect();
        // The registry is this guest's alone: everything in it is its own.
        wire::OffersWire {
            state,
            agents: self.registry.agent_definitions(),
            prompt_sections: self
                .registry
                .prompt_sections()
                .into_iter()
                .map(|(_, name, text)| wire::PromptSectionWire { name, text })
                .collect(),
            views: self.registry.views().into_iter().map(|(_, v)| v).collect(),
            policies: self
                .registry
                .command_allowlists(id)
                .into_iter()
                .map(|(name, allowlist)| wire::PolicyWire { name, allowlist })
                .collect(),
            hooks: self
                .registry
                .hooks(id)
                .into_iter()
                .map(|(kind, name)| wire::HookWire::new(kind, name))
                .chain(crate::hooks::all(&self.registry, id))
                .collect(),
            rules: self
                .registry
                .intercept_rules()
                .into_iter()
                .filter(|(e, _)| e == id)
                .map(|(_, r)| r)
                .collect(),
            context_sections: self
                .registry
                .sections()
                .into_iter()
                .filter(|(e, _, _)| e == id)
                .map(|(_, d, _)| d)
                .collect(),
            subscribes: self.registry.subscribes(id),
        }
    }

    /// One `tool/call`, cancellable by the request id it arrived under.
    async fn call(&self, id: Id, p: wire::CallParams) -> Result<Value, RpcError> {
        let peer = self
            .peer
            .get()
            .cloned()
            .ok_or_else(|| RpcError::internal("the connection is not up yet"))?;
        let token = CancellationToken::new();
        self.calls
            .lock()
            .expect("calls lock")
            .insert(id.clone(), token.clone());
        let budget = ToolBudget {
            wall_clock_ms: p.budget.wall_clock_ms,
            output_bytes: p.budget.output_bytes,
            memory_bytes: p.budget.memory_bytes,
            result_bytes: p.budget.result_bytes,
        };
        let mut ctx = CallCtx::new(
            p.call.parse().unwrap_or_else(|_| CallId::new()),
            self.id.clone(),
            p.tool.clone(),
            budget,
            token.clone(),
            Arc::new(RpcBroker::new(peer, token).in_call(p.call.clone())),
        )
        .with_ui(SurfaceSink::to(Arc::new(CallUi {
            outbox: self.outbox.clone(),
            call: p.call.clone(),
        })));
        // The wire names the caller only; a model's call is `agent:<id>`.
        ctx.agent = p
            .caller
            .as_deref()
            .and_then(|c| c.strip_prefix("agent:"))
            .map(str::to_owned);
        ctx.caller = p.caller;
        let ext = self.id.as_str();
        let answer = if self.registry.has_tool(ext, &p.tool) {
            // shortcut: a runtime tool gets no token. `$/cancel` ends what it asks of
            // the host (its agents, the person, the model), so a wait for an agent is
            // given up; its own work goes on.
            // `run`, not `call`: the host's dispatch already checked it, and
            // `call` would send it back up as an `ext/call`.
            let caller = caller_of(ctx.caller.as_deref());
            let run = self.registry.run(&caller, ext, &p.tool, p.input);
            match crate::agents::scoped(ctx.cancel.clone(), run).await {
                Ok(value) => {
                    // A tool may give a client something to draw beside what
                    // the model reads (decision 0021), as the native path splits it.
                    let (value, surface) = orrery_ext_api::offer::split_surface(value);
                    Ok(Outcome::Ok {
                        surface,
                        value: Some(value),
                    })
                }
                Err(e) => Ok(Outcome::Failed {
                    code: "failed".to_owned(),
                    message: e.to_string(),
                }),
            }
        } else {
            crate::agents::scoped(ctx.cancel.clone(), self.ext.call(&p.tool, p.input, &ctx))
                .await
                .map_err(|e| RpcError::internal(e.to_string()))
        };
        self.outbox.flush().await;
        self.calls.lock().expect("calls lock").remove(&id);
        let outcome = answer?;
        Ok(
            serde_json::to_value(wire::CallReply { outcome })
                .expect("an outcome always serialises"),
        )
    }

    fn engine(&self) -> Result<&Arc<dyn WorkflowEngine>, RpcError> {
        self.engine.as_ref().ok_or_else(|| {
            RpcError::invalid_params(format!("`{}` serves no workflow engine", self.id))
        })
    }

    /// One `workflow/run`, cancellable by the request id it arrived under;
    /// its steps are `workflow/step` requests to the host.
    async fn run(&self, id: Id, p: wire::WorkflowRunParams) -> Result<Value, RpcError> {
        let engine = self.engine()?.clone();
        let peer = self
            .peer
            .get()
            .cloned()
            .ok_or_else(|| RpcError::internal("the connection is not up yet"))?;
        let token = CancellationToken::new();
        self.calls
            .lock()
            .expect("calls lock")
            .insert(id.clone(), token.clone());
        let steps = Arc::new(crate::RpcSteps::new(peer, p.run, token.clone()));
        let report = engine.run(&p.text, &p.file, p.budget, steps, token).await;
        self.calls.lock().expect("calls lock").remove(&id);
        let report = report.map_err(RpcError::invalid_params)?;
        Ok(serde_json::to_value(report).expect("a workflow report always serialises"))
    }

    /// One `grader/grade`, cancellable by the request id it arrived under.
    /// The grader is built for this grading alone, over the host's broker,
    /// transcript and judge.
    async fn grade(&self, id: Id, p: wire::GraderGradeParams) -> Result<Value, RpcError> {
        let def = self
            .graders
            .iter()
            .find(|d| d.id == p.grader)
            .ok_or_else(|| {
                RpcError::invalid_params(format!("`{}` serves no grader `{}`", self.id, p.grader))
            })?;
        let peer = self
            .peer
            .get()
            .cloned()
            .ok_or_else(|| RpcError::internal("the connection is not up yet"))?;
        let token = CancellationToken::new();
        let store = p.transcripts.then(|| {
            Arc::new(crate::RpcTranscripts::new(
                peer.clone(),
                p.grade,
                token.clone(),
            )) as Arc<dyn orrery_session::SessionStore>
        });
        let judge = p.judge.map(|model| {
            let judge = crate::RpcJudge::new(peer.clone(), p.grade, token.clone());
            (Arc::new(judge) as Arc<dyn orrery_provider::Provider>, model)
        });
        let ctx = GraderCtx::new(Arc::new(RpcBroker::new(peer, token.clone())))
            .with_store(store)
            .with_judge(judge);
        let reply = match (def.build)(&ctx) {
            None => wire::GradeReply::Error(orrery_grader::GradeError::Unavailable {
                grader: p.grader,
                detail: "this host did not bind what it needs (a judge, for the model grader)"
                    .to_owned(),
            }),
            Some(grader) => {
                self.calls
                    .lock()
                    .expect("calls lock")
                    .insert(id.clone(), token.clone());
                let graded = tokio::select! {
                    graded = grader.grade(p.input) => Some(graded),
                    () = token.cancelled() => None,
                };
                self.calls.lock().expect("calls lock").remove(&id);
                match graded.ok_or(RpcError::Cancelled)? {
                    Ok(score) => wire::GradeReply::Score(score),
                    Err(e) => wire::GradeReply::Error(e),
                }
            }
        };
        Ok(serde_json::to_value(reply).expect("a grade always serialises"))
    }

    /// One `provider/stream`, cancellable by the request id it arrived under.
    /// The provider is built for this stream from the settings the host sent,
    /// its credentials and files reached through the host's broker; each
    /// event goes up as a `provider/event` before the answer.
    // shortcut: built per stream, never cached; cache by settings if a build
    // ever costs more than a file read.
    async fn provide(&self, id: Id, p: wire::ProviderStreamParams) -> Result<Value, RpcError> {
        let def = self
            .providers
            .iter()
            .find(|d| d.id == p.provider)
            .ok_or_else(|| {
                RpcError::invalid_params(format!(
                    "`{}` serves no provider `{}`",
                    self.id, p.provider
                ))
            })?;
        let peer = self
            .peer
            .get()
            .cloned()
            .ok_or_else(|| RpcError::internal("the connection is not up yet"))?;
        let token = CancellationToken::new();
        let broker: Arc<dyn orrery_ext_api::BrokerFacade> =
            Arc::new(RpcBroker::new(peer.clone(), token.clone()).in_provider_stream(p.stream));
        let creds = orrery_ext_api::creds::BrokerCredStore::new(self.id.as_str(), broker.clone());
        let ctx = ProviderCtx::new(Arc::new(creds)).with_broker(broker);
        // A request in parts is made whole here, so the provider's code sees
        // exactly the request it would have been sent whole.
        let mut wire_request = p.request;
        let key = wire_request
            .conversation
            .take()
            .map(|key| format!("{}/{key}", p.provider));
        let base = wire_request.messages_base.take();
        let messages = std::mem::take(&mut wire_request.messages);
        let whole = match &key {
            Some(key) => self
                .conversations
                .lock()
                .expect("conversations lock")
                .assemble(key, base, messages),
            None => base.is_none().then_some(messages),
        };
        let Some(whole) = whole else {
            return Err(RpcError::Rpc {
                code: wire::NEED_FULL,
                message: "this conversation is not held here: send the request whole".to_owned(),
                data: None,
            });
        };
        wire_request.messages = whole;
        let request: orrery_provider::ModelRequest = wire_request.into();
        let sent = key.as_ref().map(|_| Arc::clone(&request.messages));
        let reply = match (def.build)(&p.settings, &ctx) {
            Err(e) => wire::ProviderStreamReply {
                events: 0,
                error: Some(e),
            },
            Ok(provider) => {
                self.calls
                    .lock()
                    .expect("calls lock")
                    .insert(id.clone(), token.clone());
                let mut stream = provider.stream(request, token.clone());
                let (mut events, mut error) = (0u64, None);
                let ended = loop {
                    let next = tokio::select! {
                        // The stream first: a provider that waits on its cancel sees it and ends.
                        biased;
                        next = stream.next() => next,
                        () = token.cancelled() => break false,
                    };
                    match next {
                        None => break true,
                        Some(Ok(event)) => {
                            let params = wire::ProviderEventParams {
                                stream: p.stream,
                                event,
                            };
                            // Paced: a model faster than the host reads waits here, not in memory.
                            peer.notify_paced(wire::PROVIDER_EVENT, serde_json::json!(params))
                                .await;
                            events += 1;
                        }
                        Some(Err(e)) => {
                            error = Some(e);
                            break true;
                        }
                    }
                };
                self.calls.lock().expect("calls lock").remove(&id);
                drop(stream);
                // Kept for the next part, once the provider has let the request go.
                if let (Some(key), Some(sent)) = (key, sent) {
                    if let Some(messages) = orrery_provider::reclaim_messages(sent) {
                        self.conversations
                            .lock()
                            .expect("conversations lock")
                            .put(key, messages);
                    }
                }
                if !ended {
                    return Err(RpcError::Cancelled);
                }
                wire::ProviderStreamReply { events, error }
            }
        };
        Ok(serde_json::to_value(reply).expect("a stream reply always serialises"))
    }

    /// One `provider/models`: the provider built from the settings the host
    /// sent, asked what it serves, cancellable as a stream is.
    async fn models(&self, id: Id, p: wire::ProviderModelsParams) -> Result<Value, RpcError> {
        let def = self
            .providers
            .iter()
            .find(|d| d.id == p.provider)
            .ok_or_else(|| {
                RpcError::invalid_params(format!(
                    "`{}` serves no provider `{}`",
                    self.id, p.provider
                ))
            })?;
        let peer = self
            .peer
            .get()
            .cloned()
            .ok_or_else(|| RpcError::internal("the connection is not up yet"))?;
        let token = CancellationToken::new();
        let broker: Arc<dyn orrery_ext_api::BrokerFacade> =
            Arc::new(RpcBroker::new(peer, token.clone()).in_provider_stream(p.stream));
        let creds = orrery_ext_api::creds::BrokerCredStore::new(self.id.as_str(), broker.clone());
        let ctx = ProviderCtx::new(Arc::new(creds)).with_broker(broker);
        let reply = match (def.build)(&p.settings, &ctx) {
            Err(e) => wire::ProviderModelsReply {
                models: None,
                error: Some(e),
            },
            Ok(provider) => {
                self.calls
                    .lock()
                    .expect("calls lock")
                    .insert(id.clone(), token.clone());
                let listed = tokio::select! {
                    listed = provider.models() => Some(listed),
                    () = token.cancelled() => None,
                };
                self.calls.lock().expect("calls lock").remove(&id);
                match listed.ok_or(RpcError::Cancelled)? {
                    Ok(models) => wire::ProviderModelsReply {
                        models,
                        error: None,
                    },
                    Err(e) => wire::ProviderModelsReply {
                        models: None,
                        error: Some(e),
                    },
                }
            }
        };
        Ok(serde_json::to_value(reply).expect("a models reply always serialises"))
    }

    /// `$/cancel {id}`: stops the one tool call that id names. An id that is not
    /// in flight (it already finished, or never was) is a no-op.
    fn cancel(&self, id: &Id) {
        if let Some(token) = self.calls.lock().expect("calls lock").get(id) {
            token.cancel();
        }
    }
}

#[async_trait]
impl Handler for Guest {
    async fn request_with_id(&self, id: &Id, method: &str, p: Value) -> Result<Value, RpcError> {
        match method {
            wire::LOAD => Ok(self.load(params(p)?).await),
            wire::CALL => self.call(id.clone(), params(p)?).await,
            wire::WORKFLOW_RUN => self.run(id.clone(), params(p)?).await,
            wire::GRADER_GRADE => self.grade(id.clone(), params(p)?).await,
            wire::PROVIDER_STREAM => self.provide(id.clone(), params(p)?).await,
            wire::PROVIDER_MODELS => self.models(id.clone(), params(p)?).await,
            wire::POLICY_CHECK => self.policy(params(p)?),
            wire::ROUTER_ROUTE => self.route(params(p)?),
            wire::WORKFLOW_CHECK => {
                let p: wire::WorkflowCheckParams = params(p)?;
                let summary = self
                    .engine()?
                    .check(&p.text, &p.file)
                    .map_err(RpcError::invalid_params)?;
                Ok(serde_json::to_value(summary).expect("a workflow summary always serialises"))
            }
            wire::SHUTDOWN => {
                if let Err(e) = self.ext.deactivate().await {
                    eprintln!("orrery-ext-sdk: {}: deactivate failed: {e}", self.id);
                }
                self.shutdown.cancel();
                Ok(Value::Null)
            }
            other => match crate::hooks::answer(&self.registry, self.id.as_str(), other, p).await {
                Some(answer) => answer,
                None => Err(RpcError::method_not_found(other)),
            },
        }
    }

    async fn notify(&self, method: &str, p: Value) {
        if crate::broker::net_notification(method, &p) || crate::host::notification(method, &p) {
            return;
        }
        match method {
            cancel::METHOD => {
                if let Some(id) = cancel::requested(method, &p) {
                    self.cancel(&id);
                }
            }
            wire::CONFIG_CHANGED => {
                let config = p
                    .get("config")
                    .cloned()
                    .unwrap_or_else(|| Value::Object(Default::default()));
                crate::set_settings(Some(config), None);
            }
            _ => {}
        }
    }
}
