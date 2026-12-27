//! Discovery, connection, and what happens when a server dies.
//!
//! # Discovery and connection are different things
//!
//! A server is **discovered** at session start, always: it is in the manifest,
//! the load ledger names it, and `orrery mcp list` can show it — with **no
//! process started**. It is **connected** the first time one of its tools is
//! actually called. `health::discovered_but_not_connected` asserts the absence
//! of the process, not the presence of a flag.
//!
//! # A dead server degrades its tools; it does not stall a turn
//!
//! When the far side goes away, [`Peer::is_connected`](orrery_jsonrpc::Peer)
//! goes false the moment the read loop ends — not when the last handle is
//! dropped — so a call to a dead server comes back
//! [`Outcome::Unloaded`](orrery_proto::Outcome) **immediately** instead of
//! waiting out its wall-clock budget. The model is told the tool is not there
//! and the turn carries on. A reconnect is one more connect: the next call
//! starts a fresh process and the tools work again.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use orrery_jsonrpc::{Handler, NoHandler};
use orrery_proto::{Layer, Outcome, ToolRef};
use orrery_tools::{CallCtx, ToolError, ToolHost};
use parking_lot::Mutex;
use serde_json::Value;

use crate::cache::ToolCache;
use crate::client::{McpClient, McpTool};
use crate::connector::McpConnector;
use crate::error::McpError;
use crate::http::{HttpSession, NetAccess};
use crate::oauth::McpAuth;
use crate::transport::{HttpSpec, StdioConnection, TransportSpec, connect_stdio_with};

/// Where a server is in its lifecycle.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    /// In the manifest. **No process has been started.**
    Discovered,
    /// Connected and answering.
    Connected,
    /// It was connected and is not any more. Its tools degrade; they do not
    /// stall.
    Failed {
        /// What happened, as far as we can tell.
        reason: String,
    },
}

/// One server as configuration declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerSpec {
    /// Its name, without the `mcp.` prefix.
    pub name: String,
    /// How to reach it.
    pub transport: TransportSpec,
    /// Which config layer declared it.
    pub layer: Layer,
    /// `oauth = true`: sign in with OAuth; the host keeps the token. `url` only.
    pub oauth: bool,
    /// `deferred = true`: its tools are searchable rather than declared
    /// (decision 0082).
    pub deferred: bool,
    /// `deferred = false`: declared whatever its tools cost (decision 0118 §1).
    pub declared: bool,
}

impl ServerSpec {
    /// A stdio server declared at a layer.
    #[must_use]
    pub fn stdio(name: impl Into<String>, spec: crate::transport::StdioSpec, layer: Layer) -> Self {
        Self {
            name: name.into(),
            transport: TransportSpec::Stdio(spec),
            layer,
            oauth: false,
            deferred: false,
            declared: false,
        }
    }

    /// A server reached by `url`, declared at a layer.
    #[must_use]
    pub fn http(name: impl Into<String>, spec: HttpSpec, layer: Layer) -> Self {
        Self {
            name: name.into(),
            transport: TransportSpec::Http(spec),
            layer,
            oauth: false,
            deferred: false,
            declared: false,
        }
    }
}

/// A live connection to one server.
struct Session {
    client: Arc<McpClient>,
    /// Held so the child is killed when the session is dropped, which is the
    /// whole of its job — there is nothing to read from it. `None` for a
    /// server reached by `url`.
    connection: Option<StdioConnection>,
}

const ENDED: &str = "its session has ended, so it is not started again";

/// Every discovered server, and the ones that have been connected.
///
/// Discovery fills this; nothing in [`Servers::discover`] starts a process.
pub struct Servers {
    specs: Vec<ServerSpec>,
    sessions: Mutex<BTreeMap<String, Session>>,
    /// Set by [`Servers::stop_all`], under the `sessions` lock.
    stopped: std::sync::atomic::AtomicBool,
    /// Whichever servers have died since they were connected.
    failed: Mutex<BTreeMap<String, String>>,
    /// How many processes this has ever started. The `discovered_but_not
    /// _connected` assertion is a count, not a flag.
    started: AtomicUsize,
    handler: Arc<dyn Handler>,
    net: Option<NetAccess>,
    auth: Option<Arc<dyn McpAuth>>,
    cache: Option<ToolCache>,
}

impl std::fmt::Debug for Servers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Servers")
            .field("discovered", &self.specs.len())
            .field("connected", &self.sessions.lock().len())
            .field("started", &self.started.load(Ordering::SeqCst))
            .finish_non_exhaustive()
    }
}

impl Servers {
    /// Take the manifest's servers. **Starts nothing.**
    #[must_use]
    pub fn discover(specs: Vec<ServerSpec>) -> Self {
        Self {
            specs,
            sessions: Mutex::new(BTreeMap::new()),
            stopped: std::sync::atomic::AtomicBool::new(false),
            failed: Mutex::new(BTreeMap::new()),
            started: AtomicUsize::new(0),
            handler: Arc::new(NoHandler),
            net: None,
            auth: None,
            cache: None,
        }
    }

    /// How a server reached by `url` is reached: the broker and the grant that
    /// mints its `net` tokens. Without it such a server cannot connect.
    #[must_use]
    pub fn with_net(mut self, net: NetAccess) -> Self {
        self.net = Some(net);
        self
    }

    /// Where `oauth = true` servers get their tokens: the host's store.
    #[must_use]
    pub fn with_auth(mut self, auth: Arc<dyn McpAuth>) -> Self {
        self.auth = Some(auth);
        self
    }

    /// Keep each server's tool list on disk, so a lazy server lists its tools
    /// without a handshake.
    #[must_use]
    pub fn with_cache(mut self, cache: ToolCache) -> Self {
        self.cache = Some(cache);
        self
    }

    /// The tools kept for a server that is **not** connected, when the cache
    /// has its declaration. Starts nothing.
    #[must_use]
    pub fn cached_tools(&self, name: &str) -> Option<Vec<McpTool>> {
        if self.sessions.lock().contains_key(name) {
            return None;
        }
        self.cache.as_ref()?.load(self.spec(name)?)
    }

    /// Connect, ask for the tools, and keep them in the cache.
    ///
    /// # Errors
    ///
    /// Whatever [`Servers::connect`] or `tools/list` raises.
    pub async fn list_and_keep(&self, name: &str) -> Result<Vec<McpTool>, McpError> {
        let tools = self.connect(name).await?.list_tools().await?;
        if let (Some(cache), Some(spec)) = (&self.cache, self.spec(name)) {
            if let Err(e) = cache.store(spec, &tools) {
                tracing::debug!(target: "orrery.mcp.cache", server = name, %e, "tool list not cached");
            }
        }
        Ok(tools)
    }

    /// Answer what a server says unprompted — `tools/list_changed`, above all.
    #[must_use]
    pub fn with_handler(mut self, handler: Arc<dyn Handler>) -> Self {
        self.handler = handler;
        self
    }

    /// Every discovered server, whether or not it has been connected.
    #[must_use]
    pub fn discovered(&self) -> &[ServerSpec] {
        &self.specs
    }

    /// One server's declaration.
    #[must_use]
    pub fn spec(&self, name: &str) -> Option<&ServerSpec> {
        self.specs.iter().find(|s| s.name == name)
    }

    /// How many processes have been started, ever.
    ///
    /// Zero after discovery, and that is the assertion.
    #[must_use]
    pub fn started(&self) -> usize {
        self.started.load(Ordering::SeqCst)
    }

    /// Where a server is in its lifecycle, right now.
    #[must_use]
    pub fn health(&self, name: &str) -> Option<Health> {
        self.spec(name)?;
        if let Some(session) = self.sessions.lock().get(name) {
            if session.client.is_connected() {
                return Some(Health::Connected);
            }
            return Some(Health::Failed {
                reason: "the connection closed".to_owned(),
            });
        }
        Some(match self.failed.lock().get(name) {
            Some(reason) => Health::Failed {
                reason: reason.clone(),
            },
            None => Health::Discovered,
        })
    }

    /// The client for a server, connecting it if this is the first time it is
    /// needed.
    ///
    /// A server whose connection has since died is reconnected here: the dead
    /// session is dropped — which kills whatever is left of the process — and a
    /// fresh one takes its place.
    ///
    /// # Errors
    ///
    /// [`McpError::Unknown`] for a name that was never discovered,
    /// [`McpError::Transport`] when it cannot be started, and whatever
    /// [`McpClient::initialize`] raises.
    pub async fn connect(&self, name: &str) -> Result<Arc<McpClient>, McpError> {
        if let Some(session) = self.sessions.lock().get(name) {
            if session.client.is_connected() {
                return Ok(session.client.clone());
            }
        }
        if self.stopped.load(Ordering::SeqCst) {
            return Err(McpError::transport(name, ENDED));
        }
        // Dead, or never connected. Drop whatever is there and start again.
        if let Some(gone) = self.sessions.lock().remove(name) {
            drop(gone);
            self.failed.lock().insert(
                name.to_owned(),
                "the connection closed; reconnecting".to_owned(),
            );
        }

        let spec = self.spec(name).ok_or_else(|| McpError::Unknown {
            server: name.to_owned(),
        })?;
        let (client, connection) = match &spec.transport {
            TransportSpec::Stdio(stdio) => {
                self.started.fetch_add(1, Ordering::SeqCst);
                let connection = connect_stdio_with(stdio, self.handler.clone()).await?;
                let client = Arc::new(McpClient::over(connection.peer().clone(), name));
                (client, Some(connection))
            }
            TransportSpec::Http(http) => {
                let net = self.net.clone().ok_or_else(|| {
                    McpError::transport(
                        name,
                        format!(
                            "`mcp_servers.{name}` is reached by `url`, which goes through a \
                             session's network grant; run it from `orrery` or `orrery run`"
                        ),
                    )
                })?;
                if spec.oauth && self.auth.is_none() {
                    return Err(McpError::Login {
                        server: name.to_owned(),
                    });
                }
                self.started.fetch_add(1, Ordering::SeqCst);
                let session = Arc::new(HttpSession::new(
                    name,
                    http.clone(),
                    net,
                    spec.oauth,
                    self.auth.clone(),
                    self.handler.clone(),
                ));
                (Arc::new(McpClient::over_http(session, name)), None)
            }
        };
        client.initialize().await?;

        self.failed.lock().remove(name);
        let mut sessions = self.sessions.lock();
        // Stopped while this one was starting: dropping it kills its process.
        if self.stopped.load(Ordering::SeqCst) {
            return Err(McpError::transport(name, ENDED));
        }
        sessions.insert(
            name.to_owned(),
            Session {
                client: client.clone(),
                connection,
            },
        );
        Ok(client)
    }

    /// Note that a server has gone, without waiting to find out.
    pub fn mark_failed(&self, name: &str, reason: impl Into<String>) {
        let reason = reason.into();
        tracing::warn!(target: "orrery.mcp.health", server = name, %reason, "MCP server degraded");
        self.sessions.lock().remove(name);
        self.failed.lock().insert(name.to_owned(), reason);
    }

    /// Stop a server and forget its session. It stays discovered.
    pub fn disconnect(&self, name: &str) {
        self.sessions.lock().remove(name);
    }

    /// Stop every server for good and wait until each process is gone: none
    /// is connected again.
    pub async fn stop_all(&self) {
        let gone = {
            let mut sessions = self.sessions.lock();
            self.stopped.store(true, Ordering::SeqCst);
            std::mem::take(&mut *sessions)
        };
        for mut connection in gone.into_values().filter_map(|s| s.connection) {
            connection.kill().await;
        }
    }
}

/// The [`ToolHost`] that carries an `mcp.<server>` call to its server.
///
/// Registered as the registry's host, so an MCP tool is dispatched by exactly
/// the same seven steps as a local one — the policy check included, because
/// there is no other way in.
#[derive(Clone)]
pub struct McpHost {
    connector: Arc<dyn McpConnector>,
    servers: Option<Arc<Servers>>,
}

impl std::fmt::Debug for McpHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpHost")
            .field("servers", &self.servers)
            .finish_non_exhaustive()
    }
}

impl McpHost {
    /// A host over a set of discovered servers: the in-process connector.
    #[must_use]
    pub fn new(servers: Arc<Servers>) -> Self {
        Self {
            connector: servers.clone(),
            servers: Some(servers),
        }
    }

    /// A host over another connector, `[mcp] connector = "<name>"`.
    #[must_use]
    pub fn over(connector: Arc<dyn McpConnector>) -> Self {
        Self {
            connector,
            servers: None,
        }
    }

    /// The in-process servers behind it, when that is the connector.
    #[must_use]
    pub fn servers(&self) -> Option<&Arc<Servers>> {
        self.servers.as_ref()
    }

    /// The connector it calls through.
    #[must_use]
    pub fn connector(&self) -> &Arc<dyn McpConnector> {
        &self.connector
    }
}

/// The server name inside an `mcp.<server>` extension id.
#[must_use]
pub fn server_of(r#ref: &ToolRef) -> Option<&str> {
    r#ref.ext.as_str().strip_prefix(crate::register::PREFIX)
}

#[async_trait]
impl ToolHost for McpHost {
    /// Carry the call, or say the tool is not there. **Never stall.**
    async fn call(
        &self,
        r#ref: &ToolRef,
        input: Value,
        ctx: &CallCtx,
    ) -> Result<Outcome, ToolError> {
        let Some(server) = server_of(r#ref) else {
            return Ok(Outcome::Unloaded {
                ext: r#ref.ext.clone(),
            });
        };

        // Held to the call's wall clock: a server that never answers would
        // otherwise hold the turn until Esc, and `run -p` forever. Starting it
        // (spawn and `initialize`) counts too.
        let limit = std::time::Duration::from_millis(ctx.budget().wall_clock_ms);
        let timed_out = || {
            Ok(Outcome::Failed {
                code: "mcp-timeout".to_owned(),
                message: format!(
                    "`{server}` did not answer within {} s; try again, or check the server",
                    limit.as_secs()
                ),
            })
        };
        let cancelled = || {
            Ok(Outcome::Cancelled {
                reason: orrery_proto::CancelReason::User,
            })
        };
        let connected = tokio::select! {
            connected = tokio::time::timeout(limit, self.connector.connect(server)) => connected,
            () = ctx.cancel().cancelled() => return cancelled(),
        };
        let Ok(connected) = connected else {
            self.connector.degraded(
                server,
                &format!("did not start within {} s", limit.as_secs()),
            );
            return timed_out();
        };
        match connected {
            Ok(()) => {}
            // Signing in is the person's to do; say how rather than hide it.
            Err(e @ McpError::Login { .. }) => {
                return Ok(Outcome::Failed {
                    code: "mcp-login".to_owned(),
                    message: e.to_string(),
                });
            }
            Err(e) => {
                // A server that will not start is a degraded tool, not a
                // failed turn: the model is told, and the turn carries on.
                self.connector.degraded(server, &e.to_string());
                return Ok(Outcome::Unloaded {
                    ext: r#ref.ext.clone(),
                });
            }
        }

        // Dropping the call on Esc tells the server with `$/cancel`.
        let called = tokio::select! {
            called = tokio::time::timeout(limit, self.connector.call(server, &r#ref.name, input, ctx.cancel())) => called,
            () = ctx.cancel().cancelled() => return cancelled(),
        };
        let Ok(called) = called else {
            return timed_out();
        };
        match called {
            Ok(result) if result.is_error => Ok(Outcome::Failed {
                code: "mcp-tool-error".to_owned(),
                message: result.text(),
            }),
            Ok(result) => Ok(Outcome::Ok {
                surface: None,
                value: Some(result.raw),
            }),
            Err(McpError::Rpc { source, .. })
                if matches!(*source, orrery_jsonrpc::RpcError::Closed) =>
            {
                self.connector
                    .degraded(server, "the connection closed mid-call");
                Ok(Outcome::Unloaded {
                    ext: r#ref.ext.clone(),
                })
            }
            Err(e) => Ok(Outcome::Failed {
                code: "mcp-transport".to_owned(),
                message: e.to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::server_of;
    use orrery_proto::ToolRef;

    #[test]
    fn the_server_name_comes_back_out_of_the_reference() {
        let r#ref: ToolRef = "mcp.jira.create_issue".parse().unwrap();
        assert_eq!(server_of(&r#ref), Some("jira"));

        let local: ToolRef = "ripgrep.search".parse().unwrap();
        assert_eq!(server_of(&local), None);
    }

    /// Used after the end, a server would start again and outlive its session.
    #[tokio::test]
    async fn a_stopped_server_is_not_started_again() {
        let spec = crate::transport::StdioSpec::new("no-such-program");
        let servers = super::Servers::discover(vec![super::ServerSpec::stdio(
            "s",
            spec,
            orrery_proto::Layer::User,
        )]);
        servers.stop_all().await;
        let why = servers.connect("s").await.unwrap_err().to_string();
        assert!(why.contains("ended"), "{why}");
        assert_eq!(servers.started(), 0);
    }

    /// A server that never finishes starting.
    struct Hangs;

    #[async_trait::async_trait]
    impl crate::McpConnector for Hangs {
        async fn connect(&self, _: &str) -> Result<(), crate::McpError> {
            std::future::pending().await
        }
        async fn tools(&self, _: &str) -> Result<Vec<crate::client::McpTool>, crate::McpError> {
            Ok(Vec::new())
        }
        async fn call(
            &self,
            _: &str,
            _: &str,
            _: serde_json::Value,
            _: &tokio_util::sync::CancellationToken,
        ) -> Result<crate::client::ToolResult, crate::McpError> {
            std::future::pending().await
        }
        async fn prompts(&self, _: &str) -> Result<Vec<crate::client::McpPrompt>, crate::McpError> {
            Ok(Vec::new())
        }
        async fn prompt(
            &self,
            _: &str,
            _: &str,
            _: serde_json::Value,
        ) -> Result<serde_json::Value, crate::McpError> {
            Ok(serde_json::Value::Null)
        }
        async fn resources(
            &self,
            _: &str,
        ) -> Result<Vec<crate::client::McpResource>, crate::McpError> {
            Ok(Vec::new())
        }
        async fn read(&self, _: &str, _: &str) -> Result<serde_json::Value, crate::McpError> {
            Ok(serde_json::Value::Null)
        }
        async fn disconnect(&self, _: &str) {}
    }

    fn ctx(ms: u64) -> orrery_tools::CallCtx {
        orrery_tools::CallCtx::new(
            orrery_proto::CallId::new(),
            orrery_proto::Subject::Agent,
            orrery_proto::AgentScope {
                agent: "main".to_owned(),
                branch: orrery_proto::BranchId::new(),
                tools: vec!["*".to_owned()],
                grant: orrery_proto::Grant::nothing(),
            },
            orrery_tools::ToolBudget::new(ms, 1 << 20),
        )
    }

    #[tokio::test]
    async fn a_server_that_never_starts_is_held_to_the_calls_limit() {
        use orrery_tools::ToolHost;
        let host = super::McpHost::over(std::sync::Arc::new(Hangs));
        let r#ref: ToolRef = "mcp.slow.go".parse().unwrap();
        let outcome = host
            .call(&r#ref, serde_json::json!({}), &ctx(50))
            .await
            .unwrap();
        assert!(
            matches!(&outcome, orrery_proto::Outcome::Failed { code, .. } if code == "mcp-timeout"),
            "{outcome:?}"
        );

        let cancel = tokio_util::sync::CancellationToken::new();
        cancel.cancel();
        let outcome = host
            .call(
                &r#ref,
                serde_json::json!({}),
                &ctx(60_000).with_cancel(cancel),
            )
            .await
            .unwrap();
        assert!(
            matches!(outcome, orrery_proto::Outcome::Cancelled { .. }),
            "{outcome:?}"
        );
    }
}
