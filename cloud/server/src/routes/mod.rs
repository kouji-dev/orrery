//! `/api/v1` routes. The table in `cloud/server/README.md` lists them all.

use axum::Router;
use axum::routing::{delete, get, post, put};

use crate::AppState;

pub mod account;
pub mod audit;
pub mod billing;
pub mod changes;
pub mod commands;
pub mod config;
pub mod handoffs;
pub mod identity;
pub mod instances;
pub mod legal;
pub mod machines;
pub mod observe;
pub mod pair;
pub mod push;
pub mod relay;
pub mod sessions;
pub mod ssh;

/// Routes added for the web app and production (sessions from the web, node
/// commands, SSH keys, card on file, Stripe webhook, VAPID, preferences).
fn production() -> Router<AppState> {
    Router::new()
        .route("/csrf", get(account::csrf))
        .route("/machines/:id/restart", post(commands::restart))
        .route(
            "/sessions/:machine/:session/stop",
            post(commands::stop_session),
        )
        .route("/sessions/:machine/:session/logs", get(observe::logs))
        .route("/sessions/:machine/:session/metrics", get(observe::metrics))
        .route("/node/commands", get(commands::node_commands))
        .route("/node/commands/:id/ack", post(commands::node_ack))
        .route("/node/commands/:id/progress", post(commands::node_progress))
        .route(
            "/machines/:id/extensions/install",
            post(commands::install_extension),
        )
        .route("/machines/:id/commands/:cid", get(commands::command_status))
        .route("/node/ssh-keys", get(ssh::node_keys))
        .route("/ssh-keys", get(ssh::list).post(ssh::add))
        .route("/ssh-keys/:id", delete(ssh::remove))
        .route("/instances/:id/ssh-keys", put(ssh::set_for_instance))
        .route("/billing/card", post(billing::card_setup))
        .route("/billing/stripe/webhook", post(billing::stripe_webhook))
        .route("/push/vapid", get(push::vapid))
        // Sessions kept in Cloud (platform decision 0013). The person's routes
        // name their id `:machine`: `/sessions/:machine/:session/…` shares the
        // segment, and the router wants one name per position.
        .route("/node/sessions/:id/lease", post(sessions::lease))
        .route("/node/sessions/:id/entries", post(sessions::entries))
        .route("/node/sessions/:id/blobs/:hash", put(sessions::put_blob))
        .route("/sessions/kept", get(sessions::list))
        .route("/sessions/:machine", delete(sessions::remove))
        .route("/sessions/:machine/log", get(sessions::log))
        .route("/sessions/:machine/blobs/:hash", get(sessions::get_blob))
        // A session moves between machines (platform decision 0014).
        .route(
            "/sessions/:machine/handoff",
            get(handoffs::latest).post(handoffs::ask),
        )
        .route("/node/machines", get(handoffs::machines))
        .route("/node/sessions/:id/handoff", post(handoffs::node_ask))
        .route("/node/sessions/:id/log", get(handoffs::node_log))
        .route(
            "/node/sessions/:id/snapshot",
            put(handoffs::put_snapshot).get(handoffs::get_snapshot),
        )
        .route("/node/handoffs", get(handoffs::pending))
        .route("/node/handoffs/:id", get(handoffs::get_one))
        .route("/node/handoffs/:id/progress", post(handoffs::progress))
        .route(
            "/node/handoffs/:id/bundle",
            put(handoffs::put_bundle).get(handoffs::get_bundle),
        )
        .route("/node/handoffs/:id/ready", post(handoffs::ready))
        .route("/node/handoffs/:id/refuse", post(handoffs::refuse))
        .route("/node/handoffs/:id/fail", post(handoffs::refuse))
        .route("/node/handoffs/:id/claim", post(handoffs::claim))
        .route("/node/handoffs/:id/done", post(handoffs::done))
        // Plan 14: one identity per machine, hosts, config history, events.
        .route("/machines/join-token", post(identity::join_token))
        .route("/machines/join", post(identity::join))
        .route("/machines/:id/limits", put(identity::put_limits))
        .route("/hosts", get(identity::hosts))
        .route("/instances/:id/machines", post(identity::add_machine))
        .route(
            "/sessions/:machine/continue",
            post(identity::continue_session),
        )
        .route("/node/config/push", post(changes::push))
        .route("/config/history", get(config::history))
        .route("/config/history/:id/restore", post(config::restore))
        .route("/events", get(crate::events::stream))
        .route("/audit", get(audit::list))
}

async fn api_not_found() -> crate::error::ApiError {
    crate::error::ApiError::not_found("route (see cloud/server/README.md for the API)")
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route(
            "/health",
            get(|| async { axum::Json(serde_json::json!({ "ok": true })) }),
        )
        // accounts and sign-in
        .route("/auth/github/start", get(account::github_start))
        .route("/auth/github/callback", get(account::github_callback))
        .route("/auth/magic/start", post(account::magic_start))
        .route(
            "/auth/magic/verify",
            get(account::magic_verify_page).post(account::magic_verify),
        )
        .route("/auth/magic/code", post(account::magic_code))
        .route("/auth/logout", post(account::logout))
        .route("/me", get(account::me).patch(account::update_me))
        .route("/account", delete(account::close))
        .route("/tokens", get(account::list_tokens))
        .route("/tokens/:id", delete(account::revoke_token))
        // device-code pairing
        .route("/pair/start", post(pair::start))
        .route("/pair/poll", post(pair::poll))
        .route("/pair/approve", post(pair::approve))
        .route("/pair/deny", post(pair::deny))
        .route("/pair/code/:user_code", get(pair::show))
        // machines (people)
        .route("/machines", get(machines::list))
        .route(
            "/machines/:id",
            get(machines::get_one).delete(machines::remove),
        )
        .route(
            "/machines/:id/config",
            get(config::machine_get).put(config::machine_put),
        )
        .route("/machines/:id/changes", get(changes::list))
        .route("/machines/:id/changes/resolve", post(changes::resolve))
        .route(
            "/machines/:id/config/keys/:key",
            delete(config::machine_delete),
        )
        .route(
            "/sessions",
            get(machines::sessions).post(commands::start_session),
        )
        // config sync (people)
        .route("/config", get(config::user_get).put(config::user_put))
        .route("/config/keys/:key", delete(config::user_delete))
        .route("/config/deliveries", get(config::deliveries))
        // nodes
        .route("/node/auth", post(machines::node_auth))
        .route("/node/auth/challenge", get(machines::node_auth_challenge))
        .route("/node/register", post(machines::register))
        .route("/node/heartbeat", post(machines::heartbeat))
        .route("/node/config", get(config::node_config))
        .route("/node/config/upload", post(changes::upload))
        .route("/node/notify", post(push::node_notify))
        // instances and billing
        .route("/instances/sizes", get(instances::sizes))
        .route("/instances", get(instances::list).post(instances::create))
        .route("/instances/join", post(instances::join))
        .route(
            "/instances/:id",
            get(instances::get_one).delete(instances::destroy),
        )
        .route("/instances/:id/power-off", post(instances::power_off))
        .route("/instances/:id/power-on", post(instances::power_on))
        .route("/billing", get(billing::summary))
        // relay hooks
        .route("/relay/presence", post(relay::presence))
        .route("/relay/verify", post(relay::verify))
        .route("/relay/locate", post(relay::locate))
        .route("/relay/notify", post(push::relay_notify))
        .route("/relay/ticket", post(relay::ticket))
        // push
        .route("/push/subscriptions", get(push::list).post(push::subscribe))
        .route("/push/subscriptions/:id", delete(push::unsubscribe))
        .merge(production())
        .fallback(api_not_found);
    Router::new()
        .nest("/api/v1", api)
        // The Terms, Privacy notice and Refund policy (docs/legal), as pages.
        .route("/legal/:doc", get(legal::page))
        .with_state(state)
}
