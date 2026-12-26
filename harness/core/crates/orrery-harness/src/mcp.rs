//! MCP servers on the **run path**.
//!
//! # Why this module exists at all
//!
//! `orrery-mcp` was built, tested and exported, `orrery-cli` depended on it for
//! `orrery mcp list | tools` — and `orrery-harness` depended on it for nothing.
//! So an inspection command performed a real handshake and listed
//! `mcp.fixture.echo`, and a real turn calling that name answered "no-such-tool:
//! there is no tool called `mcp.fixture.echo` in this agent's tool set". The
//! subsystem existed; the product did not have it. That is the same defect as
//! the inert `[permissions]` and the inert `maxUsd`, and it has one shape: an
//! inspection command sees the subsystem and the run path does not.
//!
//! # No second namespacing scheme, and no second door
//!
//! An MCP server is extension id `mcp.<server>` (plan 13), so its tools are
//! ordinary [`ToolRef`]s registered in the ordinary [`Registry`] behind the
//! ordinary policy check. [`RoutingHost`] is the one new thing, and it is four
//! lines: the registry has one host, and an `mcp.*` reference belongs to the
//! MCP host while everything else belongs to the extension table. Nothing here
//! dispatches; `Registry::dispatch` does, with its policy check, exactly as it
//! does for a local tool.
//!
//! # Discovery, connection, and the one honest deviation
//!
//! §4.11 says a server is discovered at session start and connected when first
//! needed. [`Servers::discover`] still starts nothing, and the MCP host still
//! reconnects a dead server on the next call. But a tool the model was never
//! offered cannot be "needed", so **the tool list is asked for while the
//! session is being assembled** — one `initialize` plus one `tools/list` per
//! declared server. A server that will not start degrades: it is recorded and
//! the harness opens without it, because somebody else's server failing is not
//! this harness failing.
//!
//! # `list_changed` cannot grow this session, and says so
//!
//! [`Registry`] is `Arc`-shared and immutable once the kernel holds it, so a
//! tool announced mid-session cannot be added to it (a person adding or
//! removing a server is another matter: `Harness::reload_tools` builds a new
//! registry, decision 0060 §5). That is the conservative
//! direction and the plan's own rule — "a tool set that grows after the
//! manifest was approved is exactly what the manifest exists to prevent" — so
//! [`watch_for_growth`] re-resolves against what was admitted and **records the
//! refusal** rather than letting the growth pass unseen. Never silently
//! available, in either direction.
//!
//! Implementation plan: `harness/docs/plans/13-skills-mcp.md`

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use orrery_audit::{Audit, AuditEvent};
use orrery_mcp::oauth::token_grant;
use orrery_mcp::{ListChangedWatch, McpConnector, McpHost, ServerSpec, Servers};
use orrery_proto::{Outcome, Subject, ToolRef};
use orrery_tools::{CallCtx, PolicyCheck, Registry, ToolError, ToolHost};

/// The registry's host when MCP servers are declared.
///
/// One host, two destinations, chosen by the one bit that already means this:
/// `ExtId::is_mcp`.
pub struct RoutingHost {
    table: Arc<dyn ToolHost>,
    mcp: Arc<McpHost>,
}

impl std::fmt::Debug for RoutingHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RoutingHost")
            .field("mcp", &self.mcp)
            .finish_non_exhaustive()
    }
}

impl RoutingHost {
    /// Route `mcp.*` to `mcp`, and everything else to `table`.
    #[must_use]
    pub fn new(table: Arc<dyn ToolHost>, mcp: Arc<McpHost>) -> Self {
        Self { table, mcp }
    }
}

#[async_trait]
impl ToolHost for RoutingHost {
    async fn call(
        &self,
        r#ref: &ToolRef,
        input: serde_json::Value,
        ctx: &CallCtx,
    ) -> Result<Outcome, ToolError> {
        if r#ref.ext.is_mcp() {
            self.mcp.call(r#ref, input, ctx).await
        } else {
            self.table.call(r#ref, input, ctx).await
        }
    }
}

/// Put what every declared server offers in the registry, through
/// `connector`.
///
/// The default connector answers a server's tools from the tool-metadata
/// cache without starting it (decision 0084 §7), and connects only on a miss;
/// a `deferred = true` server's tools are registered like any other and
/// offered behind `tools.search` ([`crate::core_tools::OfferGate`]).
///
/// Returns the fully-qualified names that were admitted, which is what
/// [`watch_for_growth`] compares a later `tools/list` against.
///
/// Nothing here fails the build: a server that will not start is marked failed
/// and recorded, and the session opens without its tools.
pub async fn install(
    registry: &mut Registry,
    connector: &dyn McpConnector,
    specs: &[ServerSpec],
    subject: &Subject,
    policy: &dyn PolicyCheck,
    audit: &Audit,
) -> BTreeSet<String> {
    let mut admitted = BTreeSet::new();
    for spec in specs {
        let name = &spec.name;
        let tools = match connector.tools(name).await {
            Ok(tools) => tools,
            Err(e) => {
                connector.degraded(name, &e.to_string());
                record_problem(audit, name, "unreachable", &e.to_string());
                continue;
            }
        };
        match orrery_mcp::register_server(registry, spec, &tools, subject, policy, audit) {
            Ok(reconciliation) => {
                for decision in &reconciliation.decisions {
                    if decision.is_available() {
                        admitted.insert(decision.r#ref().to_string());
                    }
                }
            }
            Err(e) => record_problem(audit, name, "unloadable", &e.to_string()),
        }
    }
    admitted
}

/// Watch for `tools/list_changed` and record what it would have added.
///
/// The registry cannot grow after the kernel holds it, so this admits nothing.
/// What it does is make the growth **visible**: the stream says which tools
/// appeared and that this session refused them, instead of a server quietly
/// offering something nobody agreed to and nobody could see.
///
/// It ends when `stop` fires: the registry was rebuilt over another set of
/// servers (decision 0060 §5).
pub fn watch_for_growth(
    servers: Arc<Servers>,
    watch: Arc<ListChangedWatch>,
    audit: Audit,
    admitted: BTreeSet<String>,
    stop: tokio_util::sync::CancellationToken,
) {
    tokio::spawn(async move {
        loop {
            tokio::select! {
                () = watch.changed() => {}
                () = stop.cancelled() => return,
            }
            let names: Vec<String> = servers
                .discovered()
                .iter()
                .map(|s| s.name.clone())
                .collect();
            for server in names {
                let Ok(client) = servers.connect(&server).await else {
                    continue;
                };
                let Ok(tools) = client.list_tools().await else {
                    continue;
                };
                for tool in &tools {
                    let Ok(r#ref) = orrery_mcp::tool_ref(&server, &tool.name) else {
                        continue;
                    };
                    if admitted.contains(&r#ref.to_string()) {
                        continue;
                    }
                    let reason = format!(
                        "`{ref}` appeared after this session's tool set was approved, so it \
                         was not added to it; start a new session to pick it up",
                        r#ref = r#ref
                    );
                    tracing::warn!(
                        target: "orrery.mcp.register",
                        tool = %r#ref,
                        "an MCP server grew mid-session; the new tool was refused, not admitted"
                    );
                    record_problem(&audit, &server, "tool-refused", &reason);
                }
            }
        }
    });
}

/// One line in the stream about a server that could not contribute.
fn record_problem(audit: &Audit, server: &str, status: &str, problem: &str) {
    let Ok(ext) = orrery_mcp::ext_id(server) else {
        return;
    };
    tracing::warn!(
        target: "orrery.mcp.health",
        server,
        status,
        problem,
        "an MCP server did not contribute what it declared"
    );
    audit.append(AuditEvent::ExtensionLoad {
        ext,
        status: status.to_owned(),
        contributions: Vec::new(),
        problems: vec![problem.to_owned()],
    });
}

/// How a server is described to an extension's connector: how it is reached,
/// never its process environment.
fn server_json(spec: &ServerSpec) -> serde_json::Value {
    let mut out =
        serde_json::json!({ "name": spec.name, "oauth": spec.oauth, "deferred": spec.deferred });
    match &spec.transport {
        orrery_mcp::TransportSpec::Stdio(s) => {
            out["command"] = s.program.clone().into();
            out["args"] = serde_json::json!(s.args);
            if let Some(cwd) = &s.cwd {
                out["cwd"] = cwd.display().to_string().into();
            }
        }
        orrery_mcp::TransportSpec::Http(h) => {
            out["url"] = h.url.clone().into();
            out["headers"] = serde_json::json!(h.headers);
        }
        #[allow(unreachable_patterns)]
        _ => {}
    }
    out
}

/// `[mcp] connector = "<name>"`: an extension's connector, as core's. Core
/// keeps the ids, the policy check, the audit and reconciliation; the
/// extension only reaches the servers.
pub struct ExtConnector {
    handler: Arc<dyn orrery_ext_api::hooks::McpConnectorHandler>,
    specs: Vec<ServerSpec>,
    links: parking_lot::Mutex<std::collections::BTreeMap<String, String>>,
    conversation: crate::stage::Conversation,
}

impl ExtConnector {
    /// Over `handler`, for these servers.
    #[must_use]
    pub fn new(
        handler: Arc<dyn orrery_ext_api::hooks::McpConnectorHandler>,
        specs: Vec<ServerSpec>,
        conversation: crate::stage::Conversation,
    ) -> Self {
        Self {
            handler,
            specs,
            links: parking_lot::Mutex::default(),
            conversation,
        }
    }

    async fn link(&self, server: &str) -> Result<String, orrery_mcp::McpError> {
        if let Some(link) = self.links.lock().get(server) {
            return Ok(link.clone());
        }
        let spec = self
            .specs
            .iter()
            .find(|s| s.name == server)
            .ok_or_else(|| orrery_mcp::McpError::Unknown {
                server: server.to_owned(),
            })?;
        let link = self
            .handler
            .connect(&server_json(spec))
            .await
            .map_err(|e| orrery_mcp::McpError::transport(server, e))?;
        self.links.lock().insert(server.to_owned(), link.clone());
        Ok(link)
    }
}

fn unsupported(server: &str, what: &str) -> orrery_mcp::McpError {
    orrery_mcp::McpError::transport(
        server,
        format!("the `[mcp] connector` in use does not support {what}"),
    )
}

#[async_trait]
impl McpConnector for ExtConnector {
    async fn connect(&self, server: &str) -> Result<(), orrery_mcp::McpError> {
        self.link(server).await.map(|_| ())
    }

    async fn tools(&self, server: &str) -> Result<Vec<orrery_mcp::McpTool>, orrery_mcp::McpError> {
        let link = self.link(server).await?;
        let tools = self
            .handler
            .tools(&link)
            .await
            .map_err(|e| orrery_mcp::McpError::transport(server, e))?;
        Ok(tools
            .into_iter()
            .map(|d| orrery_mcp::McpTool {
                name: d.name,
                description: d.description,
                input_schema: d.input_schema,
            })
            .collect())
    }

    async fn call(
        &self,
        server: &str,
        tool: &str,
        arguments: serde_json::Value,
        _cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<orrery_mcp::ToolResult, orrery_mcp::McpError> {
        let link = self.link(server).await?;
        let agent = orrery_kernel::current_agent().unwrap_or_else(|| "main".to_owned());
        let at = crate::stage::call_at(&self.conversation, &agent, None);
        let (raw, is_error) = match self.handler.call(&link, tool, arguments, &at).await {
            Outcome::Ok { value, .. } => (value.unwrap_or(serde_json::Value::Null), false),
            other => (
                serde_json::json!({ "content": [{ "type": "text", "text": format!("{other:?}") }] }),
                true,
            ),
        };
        let content = raw
            .get("content")
            .and_then(|c| c.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(orrery_mcp::ToolResult {
            content,
            is_error,
            raw,
        })
    }

    async fn prompts(
        &self,
        server: &str,
    ) -> Result<Vec<orrery_mcp::McpPrompt>, orrery_mcp::McpError> {
        let link = self.link(server).await?;
        let listed = self
            .handler
            .prompts(&link)
            .await
            .map_err(|e| orrery_mcp::McpError::transport(server, e))?;
        Ok(listed
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect())
    }

    async fn prompt(
        &self,
        server: &str,
        _name: &str,
        _arguments: serde_json::Value,
    ) -> Result<serde_json::Value, orrery_mcp::McpError> {
        Err(unsupported(server, "`prompts/get`"))
    }

    async fn resources(
        &self,
        server: &str,
    ) -> Result<Vec<orrery_mcp::McpResource>, orrery_mcp::McpError> {
        let link = self.link(server).await?;
        let listed = self
            .handler
            .resources(&link)
            .await
            .map_err(|e| orrery_mcp::McpError::transport(server, e))?;
        Ok(listed
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect())
    }

    async fn read(
        &self,
        server: &str,
        _uri: &str,
    ) -> Result<serde_json::Value, orrery_mcp::McpError> {
        Err(unsupported(server, "`resources/read`"))
    }

    async fn disconnect(&self, server: &str) {
        let link = self.links.lock().remove(server);
        if let Some(link) = link {
            self.handler.disconnect(&link).await;
        }
    }

    fn degraded(&self, server: &str, _reason: &str) {
        self.links.lock().remove(server);
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The URL a server is reached at, when it is reached by one.
fn url_of(spec: &ServerSpec) -> Option<&str> {
    match &spec.transport {
        orrery_mcp::TransportSpec::Http(h) => Some(&h.url),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

/// Where `oauth = true` servers' tokens live: the host's credential store,
/// as a provider's are (decision 0003: runtime state, never config), one per
/// address ([`token_grant`]). A token due to expire is renewed at its issuer
/// first.
pub struct HostMcpAuth {
    store: Arc<dyn orrery_ext_api::creds::CredStore>,
    net: Option<orrery_mcp::NetAccess>,
}

impl HostMcpAuth {
    /// Tokens in `store`, renewed through `net`.
    #[must_use]
    pub fn new(
        store: Arc<dyn orrery_ext_api::creds::CredStore>,
        net: Option<orrery_mcp::NetAccess>,
    ) -> Self {
        Self { store, net }
    }

    async fn record(&self, server: &str, url: &str) -> Option<orrery_oauth::TokenRecord> {
        let stored = self.store.get(&token_grant(server, url)?).await.ok()??;
        orrery_oauth::TokenRecord::from_json(&stored, server).ok()
    }

    /// Renew `record` at its issuer and keep the answer.
    async fn renew(
        &self,
        server: &str,
        url: &str,
        record: &orrery_oauth::TokenRecord,
    ) -> Option<String> {
        let (net, issuer, refresh) = (
            self.net.as_ref()?,
            record.issuer.as_ref()?,
            record.refresh.as_deref()?,
        );
        let meta = orrery_mcp::oauth::AuthServer {
            issuer: String::new(),
            authorization_endpoint: String::new(),
            token_endpoint: issuer.token_url.clone(),
            registration_endpoint: None,
            scopes_supported: Vec::new(),
            code_challenge_methods_supported: Vec::new(),
        };
        let body = orrery_mcp::oauth::refresh_body(refresh, &issuer.client_id, url);
        let answer = orrery_mcp::oauth::token_request(net, server, &meta, body)
            .await
            .ok()?;
        let mut next =
            orrery_oauth::TokenRecord::from_response(&answer, now_ms(), record.refresh.clone())
                .ok()?;
        next.issuer = record.issuer.clone();
        let _ = self
            .store
            .put(&token_grant(server, url)?, &next.to_json().ok()?)
            .await;
        Some(next.access)
    }
}

#[async_trait]
impl orrery_mcp::McpAuth for HostMcpAuth {
    async fn access_token(&self, server: &str, url: &str) -> Option<String> {
        let record = self.record(server, url).await?;
        if orrery_oauth::due(&record, now_ms()) {
            return self.renew(server, url, &record).await;
        }
        Some(record.access)
    }

    async fn refused(&self, server: &str, url: &str, _challenge: Option<&str>) -> Option<String> {
        let record = self.record(server, url).await?;
        self.renew(server, url, &record).await
    }
}

/// How servers reached by `url` reach the network: through the broker, each
/// request a `net(<host>)` the engine settles as a granted call. Declaring
/// the server is the grant, and a `deny` rule still wins.
///
/// shortcut: one subject, `mcp`, for every server; `NetGrant` is not told
/// which server asks. Give it the server once it is.
#[must_use]
pub fn net_access(
    engine: Arc<orrery_policy::PolicyEngine>,
    broker: Arc<orrery_broker::LocalBroker>,
    scope: orrery_proto::AgentScope,
    budget: orrery_tools::ToolBudget,
) -> orrery_mcp::NetAccess {
    let subject = orrery_proto::ExtId::new("mcp").map_or(Subject::Agent, Subject::Ext);
    let grant = move |host: &str| match engine.check_granted(
        &orrery_policy::PendingCall::net(host),
        &subject,
        &scope,
    ) {
        orrery_policy::Decision::Allow { token, .. } => Ok(token),
        orrery_policy::Decision::Deny { reason, .. } => Err(reason),
        _ => Err(format!(
            "`net(domain: {host})` needs consent; allow it under [permissions]"
        )),
    };
    orrery_mcp::NetAccess {
        broker,
        grant: Arc::new(grant),
        budget,
    }
}

/// `orrery mcp login <name>`: OAuth 2.1 with PKCE against a server reached
/// by `url`, the code caught on a loopback port, the token kept in `store`
/// under [`token_grant`]. `open` is shown the URL to visit.
///
/// # Errors
///
/// What failed, in words a person can act on.
pub async fn login(
    spec: &ServerSpec,
    store: Arc<dyn orrery_ext_api::creds::CredStore>,
    net: &orrery_mcp::NetAccess,
    open: impl FnOnce(&str),
) -> Result<(), String> {
    let server = spec.name.as_str();
    let url = url_of(spec).ok_or_else(|| {
        format!("`{server}` is started with `command`; OAuth is for a server reached by `url`")
    })?;
    let grant =
        token_grant(server, url).ok_or_else(|| format!("`{server}` has no usable `url`"))?;
    let meta = orrery_mcp::oauth::discover(net, server, url, None)
        .await
        .map_err(|e| e.to_string())?;
    let callback = orrery_oauth::Callback::bind(0, "/callback")
        .await
        .map_err(|e| format!("could not listen for the sign-in callback: {e}"))?;
    let redirect = format!("http://127.0.0.1:{}/callback", callback.port());
    let client_id = orrery_mcp::oauth::register_client(net, server, &meta, &redirect)
        .await
        .map_err(|e| e.to_string())?;
    let pkce = orrery_oauth::Pkce::new().map_err(|e| e.to_string())?;
    let state = orrery_oauth::pkce::random_token(16).map_err(|e| e.to_string())?;
    open(&orrery_mcp::oauth::authorize_url(
        &meta, &client_id, &redirect, &pkce, &state, url, None,
    ));
    let code = callback.wait(&state).await.map_err(|e| e.to_string())?;
    let body = orrery_mcp::oauth::code_exchange_body(&code.code, &pkce, &redirect, &client_id, url);
    let answer = orrery_mcp::oauth::token_request(net, server, &meta, body)
        .await
        .map_err(|e| e.to_string())?;
    let mut record = orrery_oauth::TokenRecord::from_response(&answer, now_ms(), None)
        .map_err(|e| e.to_string())?;
    record.issuer = Some(orrery_oauth::Issuer {
        token_url: meta.token_endpoint.clone(),
        client_id,
        client_secret: None,
        form: true,
    });
    store
        .put(&grant, &record.to_json().map_err(|e| e.to_string())?)
        .await
        .map_err(|e| format!("the token could not be kept: {e}"))?;
    // Before tokens were kept per address there was one per name. It is never
    // read; a refresh token nobody uses should not stay on disk.
    if let Err(e) = store.clear(&format!("mcp.{server}")).await {
        tracing::warn!(target: "orrery.mcp", server, "the old token could not be removed: {e}");
    }
    Ok(())
}
