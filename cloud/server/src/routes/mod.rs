//! `/api/v1` routes. The table in `cloud/server/README.md` lists them all.

use axum::Router;
use axum::routing::{delete, get, post};

use crate::AppState;

pub mod account;
pub mod billing;
pub mod config;
pub mod instances;
pub mod machines;
pub mod pair;
pub mod push;
pub mod relay;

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
        .route("/auth/magic/verify", get(account::magic_verify))
        .route("/auth/logout", post(account::logout))
        .route("/me", get(account::me))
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
        .route(
            "/machines/:id/config/keys/:key",
            delete(config::machine_delete),
        )
        .route("/sessions", get(machines::sessions))
        // config sync (people)
        .route("/config", get(config::user_get).put(config::user_put))
        .route("/config/keys/:key", delete(config::user_delete))
        .route("/config/deliveries", get(config::deliveries))
        // nodes
        .route("/node/auth", post(machines::node_auth))
        .route("/node/register", post(machines::register))
        .route("/node/heartbeat", post(machines::heartbeat))
        .route("/node/config", get(config::node_config))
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
        .route("/relay/notify", post(push::relay_notify))
        // push
        .route("/push/subscriptions", get(push::list).post(push::subscribe))
        .route("/push/subscriptions/:id", delete(push::unsubscribe));
    Router::new().nest("/api/v1", api).with_state(state)
}
