//! What wraps every route: request ids and one log line per request, JSON
//! errors everywhere under `/api`, security headers, CORS from an allow-list,
//! CSRF for cookie-authenticated writes, rate limits ([`WebLimits`]: sign-in,
//! pairing, joins, relay tickets, and every write), a request body limit,
//! `/healthz` + `/readyz`, and the built web app.
//!
//! # Limits
//!
//! [`WebLimits`], from the environment at start (`orrery-cloud` refuses to
//! start on a value that is not a number). Breaking one is a JSON error that
//! names the setting: `413 too_large`, or `429 rate_limited` with `Retry-After`.
//!
//! | Limit | Variable | Default |
//! |---|---|---|
//! | request body, any `/api` route | `CLOUD_MAX_BODY` | 1 MiB |
//! | body of `PUT /config`, `PUT /machines/:id/config` | `CLOUD_MAX_CONFIG_BODY` | 4 MiB |
//! | body of `POST /node/commands/:id/ack` (logs ingest) | `CLOUD_MAX_LOGS_BODY` | 8 MiB |
//! | body of a `/node/sessions/…` push (entries, blobs) | `CLOUD_MAX_SESSION_BODY` | 32 MiB |
//! | body of `PUT /node/handoffs/:id/bundle` (a handoff's workspace), a snapshot, a session blob (a row too big for a push) | `CLOUD_MAX_BUNDLE_BODY` | 256 MiB |
//! | sign-in, pairing codes, node auth, joins, per address | `CLOUD_RATE_LIMIT` | 20 a minute |
//! | `POST /pair/poll`, `POST /relay/ticket`, per address | `CLOUD_POLL_RATE_LIMIT` | 60 a minute |
//! | writes (`POST`/`PUT`/`PATCH`/`DELETE` under `/api`), per address | `CLOUD_WRITE_RATE_LIMIT_IP` | 600 a minute |
//! | writes, per token (bearer or session cookie) | `CLOUD_WRITE_RATE_LIMIT_TOKEN` | 300 a minute |
//! | magic-link mails, per normalised email address | `CLOUD_MAGIC_LINK_PER_EMAIL` | 5 per 15 minutes |
//!
//! The per-email bucket never answers `429`: an extra request gets the same
//! `202` as any other (no address enumeration), no mail is sent, and it is
//! counted as `orrery_cloud_limited_total{reason="dropped",limit="magic-link-email"}`.
//!
//! Buckets refill evenly and hold a minute's worth (bursts of the same); `0`
//! turns a rate off. The relay's own calls (bearer `RELAY_TOKEN`) skip the
//! write buckets: it speaks for every client. The address is the peer, or the
//! last `X-Forwarded-For` hop with `CLOUD_TRUST_FORWARDED=1` (or the older
//! `CLOUD_TRUST_PROXY=1`): only behind one proxy that sets it, as Caddy does.
//! An IPv4 address is its own bucket; an IPv6 address shares one with its
//! `/64` ([`bucket_addr`]), the block one subscriber is handed, so rotating
//! through a prefix does not reset the limit. The bucket map holds at most
//! [`MAX_BUCKETS`]: past that, the least recently used bucket is dropped.
//!
//! # CSRF (signed double submit)
//!
//! A browser request authenticated by the `orrery_session` cookie that is not
//! `GET`/`HEAD`/`OPTIONS` must carry `X-CSRF-Token`, equal to the
//! `orrery_csrf` cookie. That cookie is readable by the page (not HttpOnly)
//! and is an HMAC of the session token under a key derived from
//! `CLOUD_MASTER_KEY`, so a cookie planted by a sibling domain is useless.
//! `GET /api/v1/csrf` returns it too. Bearer-authenticated calls (TUI, desktop app,
//! nodes, the relay) are not cookie-borne and skip the check.
//!
//! # Logs
//!
//! One line per request: method, the *route template* (`/api/v1/pair/code/:user_code`,
//! never the raw path or query, which can hold a magic-link token), status,
//! milliseconds and the request id. No header, body or cookie is ever logged.

use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, HttpBody};
use axum::extract::{ConnectInfo, DefaultBodyLimit, MatchedPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use tower_http::services::{ServeDir, ServeFile};
use tracing::Instrument;

use crate::AppState;
use crate::auth::{SESSION_COOKIE, WEB_SESSION_TTL};
use crate::crypto::{b64url, ct_eq};
use crate::error::ApiError;

pub const CSRF_COOKIE: &str = "orrery_csrf";
pub const CSRF_HEADER: &str = "x-csrf-token";
pub const REQUEST_ID: &str = "x-request-id";

/// Wrap the API router with everything above, and serve the web app.
pub fn wrap(api: Router, state: AppState) -> Router {
    let mut app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/metrics", get(metrics))
        .route("/admin/drain", axum::routing::post(admin_drain));
    if state.cfg.dev {
        // A request that takes as long as it is told: the drain drill's
        // in-flight request (docs/operations.md §6 "Graceful stop"). CLOUD_DEV=1 only.
        app = app.route("/dev/slow", get(dev_slow));
    }
    let mut app = app.with_state(state.clone()).merge(api);
    if let Some(dist) = state.cfg.web_dist.clone() {
        app = app.fallback_service(spa(dist));
    }
    // The body limit is the guard's (per route, named in the 413), not axum's 2 MiB.
    app.layer(DefaultBodyLimit::disable())
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .layer(middleware::from_fn_with_state(state, context))
}

/// The built Angular app: files as they are, anything else → `index.html`
/// (client-side routes such as `/machines/…` and `/pair?code=…`).
pub fn spa(dist: PathBuf) -> ServeDir<ServeFile> {
    let index = dist.join("index.html");
    // `ServeDir::fallback` keeps the fallback's 200, which a deep link needs.
    ServeDir::new(dist)
        .append_index_html_on_directories(true)
        .fallback(ServeFile::new(index))
}

async fn healthz() -> impl IntoResponse {
    axum::Json(serde_json::json!({ "ok": true }))
}

/// Ready when the database answers and the server is not draining.
async fn readyz(State(state): State<AppState>) -> Response {
    if state.drain.is_draining() {
        return ApiError::unavailable(
            "draining",
            "the server is shutting down: send new requests to another instance",
        )
        .into_response();
    }
    match state
        .db
        .call(|c| Ok(c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0))?))
        .await
    {
        Ok(_) => axum::Json(serde_json::json!({ "ok": true, "database": "ok" })).into_response(),
        Err(_) => {
            ApiError::unavailable("not_ready", "the database does not answer").into_response()
        }
    }
}

/// Who is asking, for the operator routes: (the bearer equals
/// `CLOUD_METRICS_TOKEN`, the peer is loopback that no proxy forwarded).
/// Behind a proxy (`CLOUD_TRUST_PROXY`) loopback is the proxy itself.
fn operator(state: &AppState, req: &Request) -> (bool, bool) {
    let bearer = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim);
    let token_ok = match (&state.cfg.metrics_token, bearer) {
        (Some(want), Some(got)) => ct_eq(want.as_bytes(), got.as_bytes()),
        _ => false,
    };
    let forwarded = req.headers().contains_key("x-forwarded-for")
        || req.headers().contains_key(header::FORWARDED);
    let loopback = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|c| c.0.ip().is_loopback());
    (token_ok, loopback && !forwarded && !state.cfg.trust_proxy)
}

/// `POST /admin/drain`: start the graceful drain ([`crate::drain`]), as a
/// shutdown signal would. Both loopback (not forwarded) and the
/// `CLOUD_METRICS_TOKEN` bearer: a drill or an orchestrator on the host.
async fn admin_drain(State(state): State<AppState>, req: Request) -> Response {
    if state.cfg.metrics_token.is_none() {
        return ApiError::forbidden(
            "drain over HTTP is off: set CLOUD_METRICS_TOKEN, or send SIGTERM / Ctrl-C to the process",
        )
        .into_response();
    }
    let (token_ok, direct) = operator(&state, &req);
    if !(token_ok && direct) {
        return ApiError::forbidden(
            "drain is asked from loopback (not through a proxy) with `Authorization: Bearer <CLOUD_METRICS_TOKEN>`",
        )
        .into_response();
    }
    let first = state.drain.begin();
    if first {
        tracing::info!("drain asked over HTTP");
    }
    (
        StatusCode::ACCEPTED,
        axum::Json(serde_json::json!({
            "draining": true,
            "already": !first,
            "grace_secs": state.cfg.drain_grace.as_secs(),
            "timeout_secs": state.cfg.drain_timeout.as_secs(),
        })),
    )
        .into_response()
}

/// `GET /dev/slow?ms=N` (CLOUD_DEV=1): answers after N ms (at most 120 s).
async fn dev_slow(
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let ms = q
        .get("ms")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1000)
        .min(120_000);
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
    axum::Json(serde_json::json!({ "slept_ms": ms })).into_response()
}

/// `GET /metrics`: Prometheus text ([`crate::metrics`]). A bearer equal to
/// `CLOUD_METRICS_TOKEN`, or loopback that no proxy forwarded. Behind a
/// proxy (`CLOUD_TRUST_PROXY`) loopback is the proxy itself, so only the
/// token opens it (security review I7).
async fn metrics(State(state): State<AppState>, req: Request) -> Response {
    let (token_ok, direct) = operator(&state, &req);
    if !(token_ok || direct) {
        let mut resp = (
            StatusCode::UNAUTHORIZED,
            "metrics are read from loopback, or with `Authorization: Bearer <CLOUD_METRICS_TOKEN>`
",
        )
            .into_response();
        resp.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Bearer realm=\"metrics\""),
        );
        return resp;
    }
    let now = state.now();
    let gauges = state
        .db
        .call(move |c| {
            let mut g = crate::metrics::Gauges::default();
            let mut st = c.prepare(
                "SELECT m.last_seen_at, m.relay_online, m.relay_at,
                   (SELECT COUNT(*) FROM machine_sessions s WHERE s.machine_id = m.id AND s.needs_you = 1)
                 FROM machines m",
            )?;
            let rows = st.query_map([], |r| {
                Ok(crate::routes::machines::presence(
                    now,
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get::<_, i64>(3)? > 0,
                ))
            })?;
            for p in rows {
                *g.machines.entry(p?).or_insert(0) += 1;
            }
            let mut st = c.prepare("SELECT state, COUNT(*) FROM machine_sessions GROUP BY state")?;
            for r in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                let (k, n) = r?;
                g.sessions.insert(k, n);
            }
            let mut st = c.prepare("SELECT state, COUNT(*) FROM instances GROUP BY state")?;
            for r in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                let (k, n) = r?;
                g.instances.insert(k, n);
            }
            g.commands_pending = c.query_row(
                "SELECT COUNT(*) FROM node_commands WHERE state = 'pending'",
                [],
                |r| r.get(0),
            )?;
            Ok(g)
        })
        .await;
    match gauges {
        Ok(g) => (
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
            )],
            state.metrics.render(&g),
        )
            .into_response(),
        Err(e) => e.into_response(),
    }
}

// ---------------------------------------------------------------- context

fn valid_request_id(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 64
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Request id, the request's span and log line, JSON errors, security and cache headers.
async fn context(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let id = req
        .headers()
        .get(REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .filter(|v| valid_request_id(v))
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(|m| m.as_str().to_string())
        .unwrap_or_else(|| {
            if path.starts_with("/api/") {
                "(unmatched api)".into()
            } else {
                "(web app)".into()
            }
        });
    let span = tracing::info_span!("request", id = %id, method = %method, route = %route);
    let started = Instant::now();
    let mut resp = next.run(req).instrument(span.clone()).await;
    let status = resp.status();
    if path.starts_with("/api/") && (status.is_client_error() || status.is_server_error()) {
        resp = json_error(resp).await;
    }
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&id) {
        h.insert(REQUEST_ID, v);
    }
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    // A handler may ask for a stricter one (the magic-link page: `no-referrer`).
    h.entry(header::REFERRER_POLICY)
        .or_insert(HeaderValue::from_static("same-origin"));
    if state.cfg.secure_cookies() {
        h.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    if path.starts_with("/api/") {
        h.entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store"));
    } else if is_hashed_asset(&path) {
        h.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
    } else if path == "/metrics" {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    } else if !path.starts_with("/healthz") && !path.starts_with("/readyz") {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    state
        .metrics
        .request(method.as_str(), &route, status.as_u16());
    let ms = started.elapsed().as_millis() as u64;
    let _e = span.enter();
    if status.is_server_error() {
        tracing::warn!(status = status.as_u16(), ms, "request");
    } else {
        tracing::info!(status = status.as_u16(), ms, "request");
    }
    resp
}

/// `main-ABCD1234.js`: Angular's output hashing, safe to cache forever.
fn is_hashed_asset(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or_default();
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return false;
    };
    if !matches!(
        ext,
        "js" | "css" | "woff2" | "woff" | "png" | "svg" | "jpg" | "webp"
    ) {
        return false;
    }
    stem.rsplit_once('-').is_some_and(|(_, h)| {
        h.len() == 8
            && h.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    })
}

fn code_for(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "bad_request",
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not_found",
        405 => "method_not_allowed",
        413 => "too_large",
        415 => "unsupported_media_type",
        422 => "bad_json",
        429 => "rate_limited",
        s if s >= 500 => "internal",
        _ => "error",
    }
}

/// Any error that is not already `{error, message}` (axum's own rejections:
/// bad JSON, wrong method, unknown route) becomes one.
async fn json_error(resp: Response) -> Response {
    let is_json = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    if is_json {
        return resp;
    }
    let (mut parts, body) = resp.into_parts();
    let text = axum::body::to_bytes(body, 16 * 1024)
        .await
        .map(|b| String::from_utf8_lossy(&b).trim().to_string())
        .unwrap_or_default();
    let message = if text.is_empty() {
        match parts.status.as_u16() {
            404 => "no such route; see cloud/server/README.md for the API".to_string(),
            405 => "this route does not take that method".to_string(),
            _ => parts
                .status
                .canonical_reason()
                .unwrap_or("error")
                .to_string(),
        }
    } else {
        text
    };
    let body =
        serde_json::json!({ "error": code_for(parts.status), "message": message }).to_string();
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    Response::from_parts(parts, Body::from(body))
}

// ---------------------------------------------------------------- guard

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(';'))
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

/// The CSRF token for a session token.
pub fn csrf_token(master: &[u8; 32], session: &str) -> String {
    let hk = hkdf::Hkdf::<Sha256>::new(Some(b"orrery-cloud/csrf"), master);
    let mut key = [0u8; 32];
    hk.expand(b"orrery-cloud/csrf/v1", &mut key)
        .expect("32 bytes is a valid HKDF length");
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("HMAC takes any key");
    mac.update(session.as_bytes());
    b64url(&mac.finalize().into_bytes())
}

fn csrf_cookie(state: &AppState, value: &str, max_age: i64) -> String {
    let secure = if state.cfg.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    format!("{CSRF_COOKIE}={value}; Path=/; SameSite=Strict; Max-Age={max_age}{secure}")
}

/// The session token a response sets (`Some("")` when it clears it).
fn session_set(resp: &Response) -> Option<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|c| {
            let first = c.split(';').next()?;
            first
                .strip_prefix(SESSION_COOKIE)
                .and_then(|r| r.strip_prefix('='))
                .map(str::to_string)
        })
}

/// The rate-limit key for an address: an IPv4 address as is (an IPv4-mapped
/// IPv6 one too), an IPv6 address by its `/64`, anything unparsable as given.
pub fn bucket_addr(addr: &str) -> String {
    match addr.trim().parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => v4.to_string(),
        Ok(IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let s = v6.segments();
                format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
            }
        },
        Err(_) => addr.to_string(),
    }
}

/// The address a request came from, as itself (not bucketed like
/// [`bucket_addr`]): the last `X-Forwarded-For` hop when a proxy is trusted
/// (`CLOUD_TRUST_PROXY`, `CLOUD_TRUST_FORWARDED`), else the socket's peer.
/// `None` when neither names a valid address.
pub fn source_ip(
    state: &AppState,
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
) -> Option<String> {
    if state.cfg.trust_proxy || state.cfg.web_limits.trust_forwarded {
        let last = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .rfind(|v| !v.is_empty());
        if let Some(ip) = last.and_then(|v| v.parse::<IpAddr>().ok()) {
            return Some(canonical_ip(ip).to_string());
        }
    }
    peer.map(|p| canonical_ip(p.ip()).to_string())
}

/// An IPv4-mapped IPv6 address as the IPv4 address it is.
fn canonical_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

fn client_addr(state: &AppState, limits: &WebLimits, req: &Request) -> String {
    if state.cfg.trust_proxy || limits.trust_forwarded {
        if let Some(last) = req
            .headers()
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .rfind(|v| !v.is_empty())
        {
            return bucket_addr(last);
        }
    }
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| bucket_addr(&c.0.ip().to_string()))
        .unwrap_or_else(|| "unknown".into())
}

/// Which limit a path falls under, if any.
fn limited(path: &str) -> Option<&'static str> {
    const GROUPS: &[(&str, &str)] = &[
        ("/api/v1/pair/poll", "pair-poll"),
        ("/api/v1/relay/ticket", "relay-ticket"),
        ("/api/v1/auth/magic/", "magic-link"),
        ("/api/v1/auth/github/", "github"),
        ("/api/v1/pair/start", "pair-start"),
        ("/api/v1/pair/approve", "pair-decide"),
        ("/api/v1/pair/deny", "pair-decide"),
        ("/api/v1/pair/code/", "pair-decide"),
        ("/api/v1/node/auth", "node-auth"),
        ("/api/v1/instances/join", "join"),
        // `/machines/join` and `/machines/join-token` (plan 14).
        ("/api/v1/machines/join", "join"),
    ];
    GROUPS
        .iter()
        .find(|(p, _)| path.starts_with(p))
        .map(|(_, g)| *g)
}

/// CORS, rate limits, CSRF, and the CSRF cookie that follows the session cookie.
async fn guard(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let api = path.starts_with("/api/");
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|o| o.trim_end_matches('/').to_string());
    let allowed_origin = origin
        .as_deref()
        .filter(|o| state.cfg.cors_origins.iter().any(|a| a == o))
        .map(str::to_string);

    // Preflight.
    if api
        && req.method() == Method::OPTIONS
        && req
            .headers()
            .contains_key(header::ACCESS_CONTROL_REQUEST_METHOD)
    {
        let Some(o) = allowed_origin else {
            return ApiError::forbidden(
                "this origin may not call the API: add it to CLOUD_CORS_ORIGINS",
            )
            .into_response();
        };
        let mut resp = StatusCode::NO_CONTENT.into_response();
        cors_headers(resp.headers_mut(), &o);
        let h = resp.headers_mut();
        h.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE"),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("authorization, content-type, x-csrf-token, x-request-id"),
        );
        h.insert(
            header::ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static("600"),
        );
        return resp;
    }

    let mut req = req;
    let mut limit = None;
    if api {
        let limits = state.limiter.limits();
        if let Some(resp) = rate_limit(&state, &limits, &req, &path) {
            return resp;
        }
        let (max, knob) = body_limit(&limits, req.method(), &path);
        req = match limit_body(req, max, knob) {
            Ok(req) => req,
            Err(resp) => {
                state.metrics.refused("too_large", knob);
                return resp;
            }
        };
        limit = Some((max, knob));
    }

    let session = cookie_value(req.headers(), SESSION_COOKIE).filter(|s| !s.is_empty());
    let csrf_cookie_val = cookie_value(req.headers(), CSRF_COOKIE);
    let expected = session
        .as_deref()
        .map(|s| csrf_token(&state.cfg.master_key, s));
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    // CSRF guards the cookie only: it is skipped for a parsed `Bearer` token,
    // never for any other `Authorization` (auth refuses those outright).
    let bearer = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .is_some_and(|t| !t.trim().is_empty());
    // The magic link's "Sign in" form posts without the header; its
    // `orrery_signin` cookie (SameSite=Lax, a random nonce) already binds it to
    // the browser that asked, which a cross-site form cannot present.
    let magic_form = path == "/api/v1/auth/magic/verify";
    if api && !safe && !bearer && !magic_form {
        if let Some(want) = &expected {
            let got = req
                .headers()
                .get(CSRF_HEADER)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            if !ct_eq(got.as_bytes(), want.as_bytes()) {
                return ApiError::new(
                    StatusCode::FORBIDDEN,
                    "csrf",
                    "missing or wrong X-CSRF-Token: send the value of the orrery_csrf cookie \
                     (or of GET /api/v1/csrf) in the X-CSRF-Token header",
                )
                .into_response();
            }
        }
    }

    let mut resp = next.run(req).await;
    // A chunked body that went over its cap while the handler read it: the
    // same refusal as a declared one, not the framework's plain text.
    if let Some((max, knob)) = limit
        && resp.status() == StatusCode::PAYLOAD_TOO_LARGE
        && !resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/json"))
    {
        state.metrics.refused("too_large", knob);
        resp = too_large(max, knob);
    }

    // Keep the CSRF cookie in step with the session cookie.
    match session_set(&resp) {
        Some(t) if t.is_empty() => append_cookie(&mut resp, &csrf_cookie(&state, "", 0)),
        Some(t) => {
            let v = csrf_token(&state.cfg.master_key, &t);
            append_cookie(&mut resp, &csrf_cookie(&state, &v, WEB_SESSION_TTL));
        }
        None => {
            if let Some(want) = &expected {
                if csrf_cookie_val.as_deref() != Some(want.as_str()) {
                    append_cookie(&mut resp, &csrf_cookie(&state, want, WEB_SESSION_TTL));
                }
            }
        }
    }
    if let Some(o) = allowed_origin {
        if api {
            cors_headers(resp.headers_mut(), &o);
        }
    }
    resp
}

pub fn too_many(message: String, wait: Duration) -> Response {
    let secs = wait.as_secs().max(1);
    let mut resp = ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        format!("{message}; wait {secs} seconds and try again"),
    )
    .into_response();
    if let Ok(v) = HeaderValue::from_str(&secs.to_string()) {
        resp.headers_mut().insert(header::RETRY_AFTER, v);
    }
    resp
}

/// The token a request is authenticated with (bearer, else session cookie).
fn credential(req: &Request) -> Option<String> {
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_string())
        .or_else(|| cookie_value(req.headers(), SESSION_COOKIE))
        .filter(|t| !t.is_empty())
}

/// The sign-in/pairing bucket, then the write buckets (address, token): the
/// first that is empty answers `429`.
fn rate_limit(state: &AppState, limits: &WebLimits, req: &Request, path: &str) -> Option<Response> {
    let who = client_addr(state, limits, req);
    if let Some(group) = limited(path) {
        let (per_minute, knob) = match group {
            "pair-poll" | "relay-ticket" => (limits.polls_per_minute, "CLOUD_POLL_RATE_LIMIT"),
            _ => (state.cfg.rate_limit_per_minute, "CLOUD_RATE_LIMIT"),
        };
        if let Err(wait) = state.limiter.check_at(group, &who, per_minute) {
            state.metrics.refused("rate_limited", group);
            return Some(too_many(
                format!("too many attempts from this address: {per_minute} a minute ({knob})"),
                wait,
            ));
        }
    }
    let write = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !write {
        return None;
    }
    let token = credential(req);
    let relay = match (&state.cfg.relay_token, &token) {
        (Some(want), Some(got)) => ct_eq(want.as_bytes(), got.as_bytes()),
        _ => false,
    };
    if relay {
        return None;
    }
    if let Err(wait) = state.limiter.check_at("writes", &who, limits.writes_per_ip) {
        state.metrics.refused("rate_limited", "writes");
        return Some(too_many(
            format!(
                "too many writes from this address: {} a minute (CLOUD_WRITE_RATE_LIMIT_IP)",
                limits.writes_per_ip
            ),
            wait,
        ));
    }
    if let Some(t) = token {
        // Keyed by a digest: no token is held in the limiter's memory.
        let key = b64url(&<Sha256 as sha2::Digest>::digest(t.as_bytes())[..16]);
        if let Err(wait) = state
            .limiter
            .check_at("writes-token", &key, limits.writes_per_token)
        {
            state.metrics.refused("rate_limited", "writes-token");
            return Some(too_many(
                format!(
                    "too many writes with this token: {} a minute (CLOUD_WRITE_RATE_LIMIT_TOKEN)",
                    limits.writes_per_token
                ),
                wait,
            ));
        }
    }
    None
}

/// The largest body a route takes, and the setting that moves it.
fn body_limit(limits: &WebLimits, method: &Method, path: &str) -> (usize, &'static str) {
    let config_put = *method == Method::PUT
        && (path == "/api/v1/config"
            || (path.starts_with("/api/v1/machines/") && path.ends_with("/config")));
    let logs = *method == Method::POST
        && path.starts_with("/api/v1/node/commands/")
        && path.ends_with("/ack");
    // A session's entries and blobs (decision 0013): one turn holds its
    // attachments inline, up to 10 MiB decoded (`attach::MAX_MESSAGE_BYTES`).
    let session = path.starts_with("/api/v1/node/sessions/");
    let bundle = *method == Method::PUT
        && ((path.starts_with("/api/v1/node/handoffs/") && path.ends_with("/bundle"))
            || (path.starts_with("/api/v1/node/sessions/")
                && (path.ends_with("/snapshot") || path.contains("/blobs/"))));
    if bundle {
        (limits.max_bundle_body, "CLOUD_MAX_BUNDLE_BODY")
    } else if config_put {
        (limits.max_config_body, "CLOUD_MAX_CONFIG_BODY")
    } else if session {
        (limits.max_session_body, "CLOUD_MAX_SESSION_BODY")
    } else if logs {
        (limits.max_logs_body, "CLOUD_MAX_LOGS_BODY")
    } else {
        (limits.max_body, "CLOUD_MAX_BODY")
    }
}

fn too_large(max: usize, knob: &str) -> Response {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "too_large",
        format!("the request body is over {max} bytes, the most this route takes ({knob})"),
    )
    .into_response()
}

/// Refuse a body over `max`: by `Content-Length` before any handler runs,
/// else (a chunked body) as the handler reads it. Nothing is buffered here,
/// so a caller who has not signed in cannot make the server hold `max` bytes.
#[allow(clippy::result_large_err)] // the refusal is the response itself, sent at once
fn limit_body(req: Request, max: usize, knob: &str) -> Result<Request, Response> {
    let declared = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > max as u64) {
        return Err(too_large(max, knob));
    }
    if declared.is_some() || req.body().is_end_stream() {
        // Hyper holds a body to its Content-Length: no more can arrive.
        return Ok(req);
    }
    let (parts, body) = req.into_parts();
    Ok(Request::from_parts(
        parts,
        Body::new(http_body_util::Limited::new(body, max)),
    ))
}

fn append_cookie(resp: &mut Response, cookie: &str) {
    if let Ok(v) = HeaderValue::from_str(cookie) {
        resp.headers_mut().append(header::SET_COOKIE, v);
    }
}

fn cors_headers(h: &mut HeaderMap, origin: &str) {
    if let Ok(v) = HeaderValue::from_str(origin) {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
    }
    h.insert(
        header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
        HeaderValue::from_static("true"),
    );
    h.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("x-request-id, retry-after"),
    );
    h.append(header::VARY, HeaderValue::from_static("Origin"));
}

// ---------------------------------------------------------------- limiter

/// The body and rate limits (module docs, "Limits").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebLimits {
    /// Largest request body on any `/api` route, bytes (`CLOUD_MAX_BODY`).
    pub max_body: usize,
    /// On `PUT /config` and `PUT /machines/:id/config` (`CLOUD_MAX_CONFIG_BODY`).
    pub max_config_body: usize,
    /// On `POST /node/commands/:id/ack`, which carries logs (`CLOUD_MAX_LOGS_BODY`).
    pub max_logs_body: usize,
    /// On a `/node/sessions/…` push (`CLOUD_MAX_SESSION_BODY`): a turn with
    /// 10 MiB of attachments is about 13.4 MiB as base64, and must pass, or
    /// every row after it waits behind it.
    pub max_session_body: usize,
    /// On `PUT /node/handoffs/:id/bundle`, a moved session's workspace (`CLOUD_MAX_BUNDLE_BODY`).
    pub max_bundle_body: usize,
    /// `POST /pair/poll` and `POST /relay/ticket` a minute per address (`CLOUD_POLL_RATE_LIMIT`).
    pub polls_per_minute: u32,
    /// Writes a minute per address (`CLOUD_WRITE_RATE_LIMIT_IP`).
    pub writes_per_ip: u32,
    /// Writes a minute per token (`CLOUD_WRITE_RATE_LIMIT_TOKEN`).
    pub writes_per_token: u32,
    /// The address is the last `X-Forwarded-For` hop (`CLOUD_TRUST_FORWARDED`).
    pub trust_forwarded: bool,
    /// Magic-link mails per normalised address per [`MAGIC_LINK_EMAIL_WINDOW`]
    /// (`CLOUD_MAGIC_LINK_PER_EMAIL`; `0` off). Extra requests are dropped silently.
    pub magic_links_per_email: u32,
}

/// The window of [`WebLimits::magic_links_per_email`].
pub const MAGIC_LINK_EMAIL_WINDOW: Duration = Duration::from_secs(15 * 60);

impl Default for WebLimits {
    fn default() -> Self {
        Self {
            max_body: 1 << 20,
            max_config_body: 4 << 20,
            max_logs_body: 8 << 20,
            max_session_body: 32 << 20,
            max_bundle_body: 256 << 20,
            polls_per_minute: 60,
            writes_per_ip: 600,
            writes_per_token: 300,
            trust_forwarded: false,
            magic_links_per_email: 5,
        }
    }
}

fn env_num<T: std::str::FromStr>(name: &str, d: T) -> Result<T, String>
where
    T::Err: std::fmt::Display,
{
    match std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
    {
        Some(v) => v
            .parse()
            .map_err(|e| format!("{name} `{v}` is not a number: {e}")),
        None => Ok(d),
    }
}

fn env_size(name: &str, d: usize) -> Result<usize, String> {
    match env_num(name, d)? {
        0 => Err(format!("{name} must be at least 1 byte")),
        n => Ok(n),
    }
}

impl WebLimits {
    /// From the environment (read here until `config.rs` carries them), or
    /// which variable is wrong.
    pub fn from_env() -> Result<Self, String> {
        let d = Self::default();
        Ok(Self {
            max_body: env_size("CLOUD_MAX_BODY", d.max_body)?,
            max_config_body: env_size("CLOUD_MAX_CONFIG_BODY", d.max_config_body)?,
            max_logs_body: env_size("CLOUD_MAX_LOGS_BODY", d.max_logs_body)?,
            max_session_body: env_size("CLOUD_MAX_SESSION_BODY", d.max_session_body)?,
            max_bundle_body: env_size("CLOUD_MAX_BUNDLE_BODY", d.max_bundle_body)?,
            polls_per_minute: env_num("CLOUD_POLL_RATE_LIMIT", d.polls_per_minute)?,
            writes_per_ip: env_num("CLOUD_WRITE_RATE_LIMIT_IP", d.writes_per_ip)?,
            writes_per_token: env_num("CLOUD_WRITE_RATE_LIMIT_TOKEN", d.writes_per_token)?,
            trust_forwarded: std::env::var("CLOUD_TRUST_FORWARDED")
                .is_ok_and(|v| matches!(v.trim(), "1" | "true")),
            magic_links_per_email: env_num("CLOUD_MAGIC_LINK_PER_EMAIL", d.magic_links_per_email)?,
        })
    }
}

/// Tokens left, when last touched, and its place in the use order
/// ([`Buckets::order`]).
type Bucket = (f64, Instant, u64);

/// The most buckets held at once; past it the least recently used goes.
pub const MAX_BUCKETS: usize = 50_000;

/// The buckets and their use order: `order` maps a use counter to its key,
/// so the least recently used bucket is the first entry.
#[derive(Default)]
struct Buckets {
    map: HashMap<(String, String), Bucket>,
    order: BTreeMap<u64, (String, String)>,
    tick: u64,
}

/// A token bucket per `(group, key)`: `per_minute` attempts, refilled evenly,
/// a minute's worth at most. In memory, per process: one server instance is
/// the deployment. At most `cap` buckets ([`MAX_BUCKETS`]), the least
/// recently used evicted first: an evicted bucket comes back full, which an
/// idle one is anyway, and a flood of new keys cannot grow the map.
pub struct RateLimiter {
    per_minute: u32,
    cap: usize,
    limits: Mutex<WebLimits>,
    buckets: Mutex<Buckets>,
}

impl RateLimiter {
    /// `per_minute` for the sign-in groups ([`check`](Self::check)); the rest
    /// from [`WebLimits::from_env`] (`main` has already refused a bad value).
    pub fn new(per_minute: u32) -> Self {
        Self::with_cap(per_minute, MAX_BUCKETS)
    }

    /// As [`new`](Self::new), holding at most `cap` buckets (tests).
    pub fn with_cap(per_minute: u32, cap: usize) -> Self {
        Self {
            per_minute: per_minute.max(1),
            cap: cap.max(1),
            limits: Mutex::new(WebLimits::from_env().unwrap_or_default()),
            buckets: Mutex::new(Buckets::default()),
        }
    }

    /// How many buckets are held.
    pub fn len(&self) -> usize {
        self.buckets
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .map
            .len()
    }

    /// No bucket is held.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The limits in force.
    pub fn limits(&self) -> WebLimits {
        self.limits
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Replace the limits (tests; a reload).
    pub fn set_limits(&self, limits: WebLimits) {
        *self.limits.lock().unwrap_or_else(|p| p.into_inner()) = limits;
    }

    /// `Err(wait)` when the bucket is empty, at the sign-in rate.
    pub fn check(&self, group: &str, who: &str) -> Result<(), Duration> {
        self.check_at(group, who, self.per_minute)
    }

    /// `Err(wait)` when the bucket is empty; `per_minute == 0` is off.
    pub fn check_at(&self, group: &str, who: &str, per_minute: u32) -> Result<(), Duration> {
        self.check_window(group, who, per_minute, Duration::from_secs(60))
    }

    /// `Err(wait)` when the bucket is empty: `n` attempts per `window`, refilled
    /// evenly, `n` at most; `n == 0` is off.
    pub fn check_window(
        &self,
        group: &str,
        who: &str,
        n: u32,
        window: Duration,
    ) -> Result<(), Duration> {
        if n == 0 {
            return Ok(());
        }
        let cap = f64::from(n);
        let per_sec = cap / window.as_secs_f64().max(1.0);
        let now = Instant::now();
        let key = (group.to_string(), who.to_string());
        let mut guard = self.buckets.lock().unwrap_or_else(|p| p.into_inner());
        let b = &mut *guard;
        if !b.map.contains_key(&key) {
            while b.map.len() >= self.cap {
                let Some((_, oldest)) = b.order.pop_first() else {
                    break;
                };
                b.map.remove(&oldest);
            }
        }
        b.tick += 1;
        let tick = b.tick;
        let entry = b.map.entry(key.clone()).or_insert((cap, now, tick));
        b.order.remove(&entry.2);
        b.order.insert(tick, key);
        let refilled = (entry.0 + now.duration_since(entry.1).as_secs_f64() * per_sec).min(cap);
        if refilled >= 1.0 {
            *entry = (refilled - 1.0, now, tick);
            Ok(())
        } else {
            *entry = (refilled, now, tick);
            Err(Duration::from_secs_f64((1.0 - refilled) / per_sec))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_trips_and_is_per_address() {
        let l = RateLimiter::new(3);
        for _ in 0..3 {
            assert!(l.check("magic-link", "10.0.0.1").is_ok());
        }
        let wait = l.check("magic-link", "10.0.0.1").unwrap_err();
        assert!(wait.as_secs() <= 20);
        assert!(l.check("magic-link", "10.0.0.2").is_ok());
        assert!(l.check("pair-start", "10.0.0.1").is_ok());
    }

    #[test]
    fn ipv6_keys_by_slash_64_and_ipv4_by_address() {
        assert_eq!(bucket_addr("203.0.113.7"), "203.0.113.7");
        assert_eq!(bucket_addr("::ffff:203.0.113.7"), "203.0.113.7");
        let a = bucket_addr("2001:db8:1:2:aaaa::1");
        assert_eq!(a, "2001:db8:1:2::/64");
        assert_eq!(a, bucket_addr("2001:db8:1:2:ffff:ffff:ffff:fffe"));
        assert_ne!(a, bucket_addr("2001:db8:1:3::1"));
        assert_eq!(bucket_addr("unknown"), "unknown");
        // One /64 is one bucket: rotating addresses inside it does not reset the limit.
        let l = RateLimiter::new(2);
        assert!(l.check("magic-link", &bucket_addr("2001:db8::1")).is_ok());
        assert!(l.check("magic-link", &bucket_addr("2001:db8::2")).is_ok());
        assert!(l.check("magic-link", &bucket_addr("2001:db8::3")).is_err());
    }

    #[test]
    fn bucket_map_is_capped_least_recently_used_first() {
        let l = RateLimiter::with_cap(1, 3);
        assert!(l.check("g", "a").is_ok());
        assert!(l.check("g", "b").is_ok());
        assert!(l.check("g", "c").is_ok());
        // `a` is used again (refused: its one attempt is spent), so `b` is now the oldest.
        assert!(l.check("g", "a").is_err());
        assert!(l.check("g", "d").is_ok());
        assert_eq!(l.len(), 3);
        // `b` was evicted and comes back full; `a` was kept, still empty.
        assert!(l.check("g", "b").is_ok());
        assert!(l.check("g", "a").is_err());
        // A flood of fresh keys never grows the map past its cap.
        for i in 0..1000 {
            let _ = l.check("g", &format!("rot-{i}"));
        }
        assert_eq!(l.len(), 3);
    }

    #[test]
    fn hashed_assets() {
        assert!(is_hashed_asset("/main-ABCD1234.js"));
        assert!(is_hashed_asset("/styles-5INURTSO.css"));
        assert!(!is_hashed_asset("/ngsw-worker.js"));
        assert!(!is_hashed_asset("/index.html"));
    }

    #[test]
    fn csrf_token_is_bound_to_the_session_and_key() {
        let a = csrf_token(&[1; 32], "ocw_a");
        assert_eq!(a, csrf_token(&[1; 32], "ocw_a"));
        assert_ne!(a, csrf_token(&[1; 32], "ocw_b"));
        assert_ne!(a, csrf_token(&[2; 32], "ocw_a"));
    }
}
