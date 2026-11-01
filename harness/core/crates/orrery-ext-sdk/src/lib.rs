//! Serve an `orrery-ext-api` extension as its own process (decision 0066 §7).
//!
//! An extension written against [`NativeExtension`] runs beside `orrery` with
//! a one-line `main`:
//!
//! ```no_run
//! # use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
//! # #[derive(Default)] struct MyExtension;
//! # #[async_trait::async_trait] impl NativeExtension for MyExtension {
//! #   fn manifest(&self) -> &str { "" }
//! #   fn tools(&self) -> Vec<ToolDef> { vec![] }
//! #   async fn call(&self, _: &str, _: serde_json::Value, _: &CallCtx)
//! #       -> Result<orrery_proto::Outcome, HostError> { unreachable!() }
//! # }
//! fn main() { orrery_ext_sdk::serve(MyExtension::default()) }
//! ```
//!
//! - The channel is the one the host named: `ORRERY_EXT_ENDPOINT=pipe:<name>`
//!   (a named pipe on Windows, a Unix socket elsewhere), opened with
//!   `ext/hello {token}` from `ORRERY_EXT_TOKEN`; stdio when it is unset.
//! - `ctx.broker` is an RPC client: every call is a `broker/*` request to the
//!   host, under the tool call's own cancel token.
//! - `ctx.agents_handle()` is core's agent tree over `agents/*` requests:
//!   spawn, join, list, under the tool call's cancel token.
//! - A workflow engine (`NativeExtension::workflow_engine`) is served as
//!   `workflow/check` and `workflow/run`; each of its steps is a
//!   `workflow/step` request back to the host, under the run's cancel token.
//! - Graders (`NativeExtension::graders`) are listed in `ext/load` and served
//!   as `grader/grade`; a grader's transcript store and judge are the host's,
//!   reached as `session/read` (read only) and `judge/complete`.
//! - Providers (`NativeExtension::providers`) are listed in `ext/load`, their
//!   capabilities, prices and windows as data, and served as `provider/stream`:
//!   each `ModelEvent` a `provider/event` notification, then the answer. A
//!   provider's credentials and files are reached through the host's broker.
//! - `ctx.call("<ext>.<tool>", input)` is an `ext/call` to the host
//!   ([`RpcDispatch`]): checked as any call by `ext:<id>`, the callee started
//!   if it is parked. What the extension registers after `ext/load` — through
//!   a clone of the `ExtCtx` `register` was handed — goes up as
//!   `ext/register`, each disposer as `ext/unregister`; it lives as long as
//!   this process (decision 0010).
//! - Its policy handlers and routers are listed as hooks and answered as
//!   `policy/check` and `router/route` (decision 0067).
//! - The run, models, the session, tool visibility, the UI and timers
//!   (plan 40): `ctx.send`, `ctx.complete`, `ctx.session_read`, `ctx.tools_hide`,
//!   `ctx.ui_notify`, `ctx.timer`, … on an `ExtCtx` are requests to the host
//!   ([`RpcHost`]). A streamed completion and a question with a kind are on
//!   [`host()`]; a fired timer reaches each [`on_timer`] handler.
//! - Code mode (decision 0092 §3): [`component`] / [`structure`] build
//!   `ui.show` params, [`RpcHost::ui_data`] sets or patches the data, an
//!   action reaches each [`on_ui_event`] handler. [`catalog`] builds the
//!   structure: a wrong catalog id or prop is a compile error.
//! - Interceptors, drivers, a context builder and sections, memory,
//!   compactors, a tool selector and an MCP connector registered through
//!   `ExtCtx` are listed as hooks and answered from its registry.
//! - Configuration and the data folder arrive with `ext/load`; read them with
//!   [`config`] (one key: [`config_get`]) and [`data_dir`].
//! - Logs go to stderr. Stdout may be the channel.
//!
//! Implementation plan: `harness/docs/plans/39-every-extension-a-process.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod agents;
mod broker;
mod calls;
pub mod catalog;
mod grader;
mod guest;
mod hooks;
mod host;
mod workflow;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use orrery_ext_api::NativeExtension;
use serde_json::Value;

pub use agents::RpcAgents;
pub use broker::{RpcBroker, net_notification};
pub use calls::RpcDispatch;
pub use grader::{RpcJudge, RpcTranscripts};
pub use guest::serve_on;
pub use host::{
    ModelStream, RpcHost, TimerHandler, UiData, UiEventHandler, component, host, on_timer,
    on_ui_event, structure,
};
pub use workflow::RpcSteps;

/// The variable naming the channel: `pipe:<name>`, or unset for stdio.
pub const ENDPOINT_ENV: &str = "ORRERY_EXT_ENDPOINT";
/// The variable holding the one-time token `ext/hello` presents.
pub const TOKEN_ENV: &str = "ORRERY_EXT_TOKEN";
/// The first request on a pipe channel: `{ "token": … }`.
pub const HELLO: &str = "ext/hello";

/// What `ext/load` and `config/changed` said. One process serves one
/// extension, so this is process-wide.
#[derive(Default)]
struct Settings {
    config: Option<Value>,
    data_dir: Option<PathBuf>,
}

static SETTINGS: RwLock<Settings> = RwLock::new(Settings {
    config: None,
    data_dir: None,
});

/// This extension's `[extensions.<id>]` table, as `ext/load` (or the last
/// `config/changed`) sent it. `{}` before the load.
#[must_use]
pub fn config() -> Value {
    SETTINGS
        .read()
        .ok()
        .and_then(|s| s.config.clone())
        .unwrap_or_else(|| Value::Object(Default::default()))
}

/// One key of this extension's `[extensions.<id>]` table: `config.get` in the
/// context API (decision 0075 §6), as `ctx.config.get(key)` is in `@getorrery/ext`.
#[must_use]
pub fn config_get(key: &str) -> Option<Value> {
    SETTINGS.read().ok()?.config.as_ref()?.get(key).cloned()
}

/// The folder the host named for this extension's own bigger files, if any
/// (decision 0066 §6). Orrery does not restore what is in it.
#[must_use]
pub fn data_dir() -> Option<PathBuf> {
    SETTINGS.read().ok().and_then(|s| s.data_dir.clone())
}

fn set_settings(config: Option<Value>, data_dir: Option<Option<PathBuf>>) {
    if let Ok(mut s) = SETTINGS.write() {
        if let Some(config) = config {
            s.config = Some(config);
        }
        if let Some(data_dir) = data_dir {
            s.data_dir = data_dir;
        }
    }
}

/// Serve `ext` on the channel the host started this process with, until the
/// host shuts it down or goes away. Exits the process with status 1, the
/// reason on stderr, when the channel cannot be opened.
pub fn serve<E: NativeExtension + 'static>(ext: E) {
    // Multi-thread: the agent tree's sync methods block on a round trip,
    // and another worker must drive the connection meanwhile.
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => fail(&e),
    };
    if let Err(e) = runtime.block_on(run(Arc::new(ext))) {
        fail(&e);
    }
}

fn fail(e: &dyn std::fmt::Display) -> ! {
    eprintln!("orrery-ext-sdk: {e}");
    std::process::exit(1)
}

async fn run(ext: Arc<dyn NativeExtension>) -> std::io::Result<()> {
    match std::env::var(ENDPOINT_ENV).ok().filter(|e| !e.is_empty()) {
        Some(endpoint) => {
            let stream = dial(&endpoint).await?;
            let (reader, writer) = tokio::io::split(stream);
            let token = std::env::var(TOKEN_ENV).unwrap_or_default();
            serve_on(ext, reader, writer, Some(token)).await
        }
        None => serve_on(ext, tokio::io::stdin(), tokio::io::stdout(), None).await,
    }
}

/// Connect to a `pipe:<name>` endpoint, the way the host's listener names it.
async fn dial(endpoint: &str) -> std::io::Result<interprocess::local_socket::tokio::Stream> {
    use interprocess::local_socket::traits::tokio::Stream as _;
    let Some(name) = endpoint.strip_prefix("pipe:") else {
        return Err(std::io::Error::other(format!(
            "{ENDPOINT_ENV} `{endpoint}` is not an endpoint: expected `pipe:<name>`"
        )));
    };
    #[cfg(windows)]
    let socket = {
        use interprocess::local_socket::{GenericNamespaced, ToNsName};
        name.to_ns_name::<GenericNamespaced>()?
    };
    #[cfg(unix)]
    let socket = {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        name.to_fs_name::<GenericFilePath>()?
    };
    interprocess::local_socket::tokio::Stream::connect(socket)
        .await
        .map_err(|e| std::io::Error::other(format!("cannot reach the host at {endpoint} ({e})")))
}
