//! What the command tree (`orrery-cli-core`) calls back into here, handed
//! over once by the binary: `cmd::cluster::set(orrery_node::hooks())`.

use std::path::Path;
use std::sync::Arc;

#[cfg(feature = "cloud")]
use orrery_cli_core::args::Cli;
#[cfg(feature = "cloud")]
use orrery_cli_core::cmd::attach::WsRoute;
use orrery_cli_core::cmd::cluster::{Hooks, Host};
#[cfg(feature = "cloud")]
use orrery_cli_core::exit::{Exit, fail, fail_with};
use orrery_cli_core::session::{Session, Setup};
#[cfg(feature = "cloud")]
use orrery_cli_core::style::Report;
use orrery_transport::node::{NodeSession, RepoInfo};

use crate::cmd::node::Hosting;

/// The node and Cloud commands, as the command tree reaches them.
#[must_use]
pub fn hooks() -> Hooks {
    Hooks {
        hosting: |cli, setup| Arc::new(Hosting::from_setup(cli, setup)),
        #[cfg(feature = "cloud")]
        relay_route,
        #[cfg(feature = "cloud")]
        relay_lists,
        #[cfg(feature = "cloud")]
        client_login: || crate::cmd::cloud::client_login().map(|l| (l.relay_url, l.token)),
        #[cfg(feature = "cloud")]
        moving: crate::cmd::handoff::moving,
        #[cfg(feature = "cloud")]
        handoff: crate::flows::handoff::boxed,
    }
}

#[async_trait::async_trait]
impl Host for Hosting {
    fn setup(&self) -> &Setup {
        Hosting::setup(self)
    }

    fn refresh(
        &self,
        setup: &mut Setup,
        workspace: &Path,
        profile: Option<&str>,
    ) -> Result<(), String> {
        Hosting::refresh(self, setup, workspace, profile)
    }

    fn host_in(&self, session: Session, workspace: &Path, repo: Option<&RepoInfo>) -> NodeSession {
        Hosting::host_in(self, session, workspace, repo)
    }

    async fn leave(&self) {
        Hosting::leave(self).await;
    }
}

/// Whether the relay this terminal is signed in to lists `machine` (decision 0161: it is asked before SSH).
#[cfg(feature = "cloud")]
fn relay_lists(machine: &str) -> bool {
    let Some(login) = crate::cmd::cloud::client_login() else {
        return false;
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .is_ok_and(|runtime| {
            runtime
                .block_on(crate::cmd::cloud::list_machines(&login))
                .is_ok_and(|list| crate::cmd::cloud::pick_machine(&list, machine).is_ok())
        })
}

/// Resolve `<machine>/<session>` through Orrery Cloud, or exit saying how to
/// sign in or which machines there are. A session on a machine that is
/// offline is read from Cloud instead, read-only (`cmd/kept.rs`).
#[cfg(feature = "cloud")]
fn relay_route(cli: &Cli, machine: &str, session: Option<&str>) -> WsRoute {
    let Some(login) = crate::cmd::cloud::client_login() else {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{machine}` is another machine: it is reached through the relay, signed in to Orrery Cloud"
            ))
            .step("sign in", "orrery login https://<relay>")
            .step("or attach to a session here", "orrery attach <session>"),
        );
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")));
    let machines = runtime
        .block_on(crate::cmd::cloud::list_machines(&login))
        .unwrap_or_else(|e| {
            fail_with(
                Exit::Kernel,
                &Report::failure(format!("could not list your machines ({e})")).step(
                    "sign in again if the token was revoked",
                    "orrery login https://<relay>",
                ),
            )
        });
    let found = crate::cmd::cloud::pick_machine(&machines, machine)
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    let id = found["id"].as_str().unwrap_or(machine).to_owned();
    if found["presence"].as_str() == Some("offline")
        && let Some(s) = session.filter(|s| *s != orrery_transport::node::NEW)
    {
        crate::cmd::kept::read(
            cli,
            &crate::cmd::kept::Offline {
                login: &login,
                machine_id: &id,
                machine,
                session: s,
            },
        );
    }
    if found["presence"].as_str() == Some("offline") {
        Report::warning(format!(
            "`{machine}` looks offline; trying the relay anyway"
        ))
        .note("start its node there: `orrery node up`")
        .eprint();
    }
    let session = session.map(|s| format!("/{s}")).unwrap_or_default();
    WsRoute {
        url: format!(
            "{}/client/{id}{session}",
            orrery_relay::cloud::ws_url(&login.relay_url)
        ),
        token: Some(login.token),
        label: machine.to_owned(),
        relayed: true,
    }
}
