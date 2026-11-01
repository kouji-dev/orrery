//! The client as a library (decision 0093): `Client::builder()`, your own
//! components, `run()`.
//!
//! ```no_run
//! use orrery_client_ratatui::Client;
//! use ratatui::text::Line;
//!
//! fn main() -> std::process::ExitCode {
//!     Client::builder()
//!         .component("acme.gantt", |props: &serde_json::Value, _width: u16| {
//!             vec![Line::from(format!("gantt: {props}"))]
//!         })
//!         .run()
//! }
//! ```
//!
//! [`Client::run`] is the whole `orrery-ratatui` executable: the host starts
//! it with the terminal (`tty`) and names a per-spawn channel in
//! `ORRERY_ENDPOINT` (`pipe:<name>`), the one-time secret in `ORRERY_TOKEN`
//! and the session in `ORRERY_SESSION`. It attaches over `orrery-client/1` and
//! runs the same renderer the binary links, over the channel's frames and
//! control. `ORRERY_INTERACTIVE=0` is a watcher (`attach`, `replay`, `run`):
//! inline, no keys. With `ORRERY_CONFORMANCE=1` it answers the install-time
//! fixture probe on stdio instead (decisions 0039 §5, 0040 §5), your
//! components included.

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::Arc;

use orrery_client_host::{RenderCtx, RendererFactory};

use crate::components::{self, Component};
use crate::host::Factory;

/// Your own client: ours, plus the components you registered.
#[derive(Debug)]
pub struct Client {
    _built: (),
}

/// What [`Client::builder`] returns.
#[derive(Default)]
pub struct Builder {
    components: Vec<(String, Arc<dyn Component>)>,
}

impl std::fmt::Debug for Builder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.components.iter().map(|(k, _)| k))
            .finish()
    }
}

impl Client {
    /// Start building one. With no components it is the shipped client.
    #[must_use]
    pub fn builder() -> Builder {
        Builder::default()
    }

    /// Run as the host's client process, or answer the fixture probe. The
    /// exit code is the process's: 2 when there is no terminal to draw in.
    #[must_use]
    pub fn run(self) -> ExitCode {
        if std::env::var("ORRERY_CONFORMANCE").is_ok_and(|v| v == "1") {
            return probe();
        }
        let interactive = std::env::var("ORRERY_INTERACTIVE").map_or(true, |v| v != "0");
        let tty = std::io::stdout().is_terminal();
        // The linked client's refusal, word for word in substance: keys cannot come
        // from a closed or piped stdin.
        if interactive && !(tty && std::io::stdin().is_terminal()) {
            eprintln!(
                "orrery-ratatui: no terminal to draw in: stdin is not a terminal, so it cannot read keys. Use `orrery run -p \"...\"` to send a prompt, `--json` for events, or `orrery serve` and `orrery attach`"
            );
            return ExitCode::from(2);
        }
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(e) => {
                eprintln!("orrery-ratatui: could not start a runtime: {e}");
                return ExitCode::FAILURE;
            }
        };
        match runtime.block_on(attach(tty, interactive)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("orrery-ratatui: {e}");
                ExitCode::FAILURE
            }
        }
    }
}

impl Builder {
    /// Draw `kind` (an element id, `<ext>.<name>`) with `component` wherever a
    /// `custom` node or surface of that kind arrives. Its props are the
    /// node's `props` (a surface's `payload`).
    #[must_use]
    pub fn component(mut self, kind: impl Into<String>, component: impl Component) -> Self {
        self.components.push((kind.into(), Arc::new(component)));
        self
    }

    /// Register the components for this process.
    ///
    /// # Errors
    ///
    /// A sentence with the fix: a kind that is not `<ext>.<name>`, or one
    /// registered twice.
    pub fn build(self) -> Result<Client, String> {
        let mut seen = std::collections::BTreeSet::new();
        for (kind, _) in &self.components {
            let namespaced = kind
                .split_once('.')
                .is_some_and(|(ext, name)| !ext.is_empty() && !name.is_empty());
            if !namespaced {
                return Err(format!(
                    "component `{kind}` is not an element id: name it `<ext>.<name>`, as its `[[provides.elements]] id` is (e.g. `acme.gantt`)"
                ));
            }
            if !seen.insert(kind.as_str()) {
                return Err(format!(
                    "component `{kind}` is registered twice: keep one `.component(\"{kind}\", ...)`"
                ));
            }
        }
        for (kind, c) in self.components {
            components::register(kind, c);
        }
        Ok(Client { _built: () })
    }

    /// [`Builder::build`], then [`Client::run`]. A build error is printed and
    /// exits 2.
    #[must_use]
    pub fn run(self) -> ExitCode {
        match self.build() {
            Ok(client) => client.run(),
            Err(e) => {
                eprintln!("orrery-ratatui: {e}");
                ExitCode::from(2)
            }
        }
    }
}

async fn attach(tty: bool, interactive: bool) -> Result<(), String> {
    let endpoint = std::env::var("ORRERY_ENDPOINT").unwrap_or_default();
    let Some(name) = endpoint.strip_prefix("pipe:") else {
        return Err(format!(
            "ORRERY_ENDPOINT is `{endpoint}`; this client needs the terminal, so the host hands it a `pipe:` channel (grant `tty`)"
        ));
    };
    let stream = dial(name)
        .await
        .map_err(|e| format!("could not reach {endpoint}: {e}"))?;
    let (r, w) = tokio::io::split(stream);
    let mut attach = orrery_ext_api::client::AttachParams::new();
    attach.session = std::env::var("ORRERY_SESSION")
        .ok()
        .filter(|s| !s.is_empty());
    attach.token = std::env::var("ORRERY_TOKEN").ok();
    let (mut frames, control) =
        orrery_client_host::wire::connect(r, w, orrery_jsonrpc::Framing::ContentLength, attach)
            .await
            .map_err(|e| format!("the host refused the attach: {e}"))?;
    let mut renderer = Factory
        .open(RenderCtx {
            tty,
            interactive,
            conn: orrery_proto::ConnId::LOCAL,
        })
        .map_err(|e| format!("could not start the renderer: {e}"))?;
    let outcome = renderer.render(&mut frames, &control).await;
    control.detach();
    outcome.map_err(|e| e.to_string())
}

/// What a client does with `pipe:<name>`: a named pipe on Windows, a Unix
/// socket's path elsewhere (decision 0066 §4).
async fn dial(name: &str) -> std::io::Result<interprocess::local_socket::tokio::Stream> {
    use interprocess::local_socket::traits::tokio::Stream as _;
    #[cfg(windows)]
    let name = {
        use interprocess::local_socket::{GenericNamespaced, ToNsName};
        name.to_ns_name::<GenericNamespaced>()?
    };
    #[cfg(unix)]
    let name = {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        name.to_fs_name::<GenericFilePath>()?
    };
    interprocess::local_socket::tokio::Stream::connect(name).await
}

/// One fixture case: `Ok` when this client draws `element` from `props`.
/// A registered component draws its own kind; the rest is the shared renderer.
///
/// # Errors
///
/// Why the element cannot be drawn.
pub fn probe_case(element: &str, props: &serde_json::Value) -> Result<(), String> {
    // The screen's modes, not elements with props: the app draws them.
    if matches!(element, "layout" | "fullscreen" | "overlay") {
        return Ok(());
    }
    if components::draw(element, props, 60).is_some() {
        return Ok(());
    }
    orrery_cells::el::render(element, props.clone(), 60, false)
        .map(drop)
        .map_err(|e| e.to_string())
}

/// The fixture probe: one `{element, case, props}` line in, one
/// `{element, case, ok}` line out, until stdin ends.
fn probe() -> ExitCode {
    use std::io::{BufRead, Write};
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(case) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let element = case["element"].as_str().unwrap_or_default();
        let answer = match probe_case(element, &case["props"]) {
            Ok(()) => serde_json::json!({ "element": element, "case": case["case"], "ok": true }),
            Err(e) => {
                serde_json::json!({ "element": element, "case": case["case"], "ok": false, "error": e })
            }
        };
        if writeln!(out, "{answer}")
            .and_then(|()| out.flush())
            .is_err()
        {
            break;
        }
    }
    ExitCode::SUCCESS
}
