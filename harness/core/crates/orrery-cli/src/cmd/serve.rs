//! `orrery serve` - kernel only; print the endpoint; keep running.
//!
//! # Two listeners, because two clients
//!
//! With no `--listen`, `serve` opens **both** phase-1 byte transports over one
//! hub and prints both endpoints, most-local first:
//!
//! ```text
//! pipe:orrery-<session>
//! http://127.0.0.1:53124
//! ```
//!
//! Open question 2, decided: one string with a scheme prefix, and the grammar
//! is [`orrery_client::Endpoint`]'s — `attach` parses it with `FromStr` and
//! `ORRERY_ENDPOINT` carries the same string, so there is one spelling and one
//! parser rather than a URL for HTTP and something else for pipes. `--listen`
//! picks one transport: `pipe:<name>`, or a `host:port` for HTTP.
//!
//! Sessions outlive clients: nothing here counts connections, and the process
//! runs until it is stopped.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` task 4.

use std::io::Write;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use orrery_transport::listener::{http, pipe};
use orrery_transport::node::Sessions;

use crate::args::Cli;
use crate::exit::{Exit, fail, fail_with};
use crate::style::{self, Report};

/// How often a connected client's frames are merged. 33ms is a frame at 30Hz,
/// which is what a terminal can actually show.
pub const TICK: Duration = Duration::from_millis(33);

/// Start a kernel with no client attached.
///
/// It holds a sessions table like a node does (platform plan 01): the
/// session it opened is the first, a client may ask for `new`, and a pipe
/// client that draws consent may answer prompts. Tokens are checked when this
/// machine's node has a key (`orrery node token` made one); `serve` never
/// makes one. `orrery node` is the long-running form.
pub fn dispatch(cli: &Cli, listen: Option<&str>) -> ! {
    let setup = crate::cmd::setup(cli);
    let session = crate::cmd::session_from(&setup);
    let hosting = Arc::new(crate::cmd::node::Hosting::from_setup(cli, setup));
    let id = session.id();
    let harness = session.harness();
    let first = hosting.host(session);
    let mut table = Sessions::new()
        .with_factory(Arc::new(crate::cmd::node::NewSessions(Arc::clone(
            &hosting,
        ))))
        .with_workspace(Arc::new(crate::cmd::node::PersonActions::new(
            &hosting.setup().state_dir,
        )));
    if let Some(key) = crate::cmd::node::existing_key() {
        table = table.with_auth(Arc::new(key.verifier()));
    }
    table.insert(first);
    let table = Arc::new(table);

    let endpoints = harness.block_on(async {
        let mut endpoints: Vec<String> = Vec::new();
        let want_pipe = listen.is_none_or(|l| l.starts_with("pipe:"));
        let want_http = listen.is_none_or(|l| !l.starts_with("pipe:"));

        if want_pipe {
            let name = listen
                .and_then(|l| l.strip_prefix("pipe:"))
                .map_or_else(|| format!("orrery-{id}"), str::to_owned);
            match pipe::serve_node(&name, Arc::clone(&table), TICK) {
                // Leaked on purpose: the server lives as long as the process,
                // and dropping the handle would stop accepting.
                Ok(server) => {
                    endpoints.push(format!("pipe:{}", server.name()));
                    std::mem::forget(server);
                }
                Err(e) => fail(Exit::Kernel, format!("could not open the pipe: {e}")),
            }
        }

        if want_http {
            let addr: SocketAddr = match listen {
                Some(l) => match l.trim_start_matches("http://").parse() {
                    Ok(addr) => addr,
                    Err(_) => fail_with(
                        Exit::Usage,
                        &Report::failure(format!("`{l}` is not an address"))
                            .step("listen over HTTP", "orrery serve --listen 127.0.0.1:0")
                            .step("or over a named pipe", "orrery serve --listen pipe:<name>"),
                    ),
                },
                None => SocketAddr::from(([127, 0, 0, 1], 0)),
            };
            // Each session's own gate decides who attaches and who may
            // answer consent: an HTTP client declares what it draws in
            // `GET /events` (decision 0041 section 2).
            match http::serve_node(
                addr,
                Arc::clone(&table),
                http::HttpConfig {
                    tick: TICK,
                    ..http::HttpConfig::default()
                },
            )
            .await
            {
                Ok(server) => {
                    endpoints.push(server.base_url());
                    std::mem::forget(server);
                }
                Err(e) => fail(Exit::Kernel, format!("could not listen on {addr}: {e}")),
            }
        }
        // Where to attach, in the session's writer lease (platform plan 01
        // gap 7): a second process refused this session can say so.
        if let Err(e) = harness.advertise(endpoints.first().cloned()).await {
            tracing::debug!(error = %e, "the lease does not carry the endpoint");
        }
        endpoints
    });

    // stdout is data: the endpoints and nothing else, so
    // `ORRERY_ENDPOINT=$(orrery serve | head -1)` is a working line.
    {
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        for endpoint in &endpoints {
            // Data, and therefore a candidate for `$(...)`: painted only when
            // stdout is a terminal, which is exactly when nothing is capturing
            // it.
            let _ = writeln!(out, "{}", style::id(endpoint));
        }
        let _ = out.flush();
    }
    // The session id on stderr, in one stable shape, because a client that
    // speaks AG-UI names the session it attaches to and the endpoint does not
    // carry one.
    // `orrery: session <id>` stays the first line and stays that exact shape:
    // a client reads the id back off it.
    Report::success(format!("session {id}"))
        .step("attach a renderer", "orrery attach <endpoint>")
        .note("^C to stop; sessions outlive clients")
        .eprint();

    // Sessions outlive clients. Stopping `serve` (^C, the terminal closing,
    // `SIGTERM`) is leaving (decision 0028): what runs ends `closed`, and
    // `orrery --continue` carries it on.
    harness.block_on(async {
        crate::cmd::interactive::quit_signal(true).await;
        hosting.leave().await;
    });
    Exit::Ok.exit()
}
