//! What wraps every route: request ids and one log line per request, JSON
//! errors everywhere under `/api`, security headers, CORS from an allow-list,
//! CSRF for cookie-authenticated writes, rate limits on the sign-in, pairing
//! and join routes, `/healthz` + `/readyz`, and the built web app.
//!
//! # CSRF (signed double submit)
//!
//! A browser request authenticated by the `orrery_session` cookie that is not
//! `GET`/`HEAD`/`OPTIONS` must carry `X-CSRF-Token`, equal to the
//! `orrery_csrf` cookie. That cookie is readable by the page (not HttpOnly)
//! and is an HMAC of the session token under a key derived from
//! `CLOUD_MASTER_KEY`, so a cookie planted by a sibling domain is useless.
//! `GET /api/v1/csrf` returns it too. Bearer-authenticated calls (TUI, ADE,
//! nodes, the relay) are not cookie-borne and skip the check.
//!
//! # Logs
//!
//! One line per request: method, the *route template* (`/api/v1/pair/code/:user_code`,
//! never the raw path or query, which can hold a magic-link token), status,
//! milliseconds and the request id. No header, body or cookie is ever logged.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, MatchedPath, Request, State};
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
        .with_state(state.clone())
        .merge(api);
    if let Some(dist) = state.cfg.web_dist.clone() {
        app = app.fallback_service(spa(dist));
    }
    app.layer(middleware::from_fn_with_state(state.clone(), guard))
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

/// Ready when the database answers.
async fn readyz(State(state): State<AppState>) -> Response {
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

/// `GET /metrics`: Prometheus text ([`crate::metrics`]). A bearer equal to
/// `CLOUD_METRICS_TOKEN`, or loopback that no proxy forwarded.
async fn metrics(State(state): State<AppState>, req: Request) -> Response {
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
    let direct = loopback && !forwarded;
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
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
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

fn client_addr(state: &AppState, req: &Request) -> String {
    if state.cfg.trust_proxy {
        if let Some(last) = req
            .headers()
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .rfind(|v| !v.is_empty())
        {
            return last.to_string();
        }
    }
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_else(|| "unknown".into())
}

/// Which limit a path falls under, if any.
fn limited(path: &str) -> Option<&'static str> {
    const GROUPS: &[(&str, &str)] = &[
        ("/api/v1/auth/magic/", "magic-link"),
        ("/api/v1/auth/github/", "github"),
        ("/api/v1/pair/start", "pair-start"),
        ("/api/v1/pair/approve", "pair-decide"),
        ("/api/v1/pair/deny", "pair-decide"),
        ("/api/v1/pair/code/", "pair-decide"),
        ("/api/v1/node/auth", "node-auth"),
        ("/api/v1/instances/join", "join"),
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

    if api {
        if let Some(group) = limited(&path) {
            let who = client_addr(&state, &req);
            if let Err(wait) = state.limiter.check(group, &who) {
                let mut resp = ApiError::new(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limited",
                    format!(
                        "too many attempts from this address; wait {} seconds and try again",
                        wait.as_secs().max(1)
                    ),
                )
                .into_response();
                if let Ok(v) = HeaderValue::from_str(&wait.as_secs().max(1).to_string()) {
                    resp.headers_mut().insert(header::RETRY_AFTER, v);
                }
                return resp;
            }
        }
    }

    let session = cookie_value(req.headers(), SESSION_COOKIE).filter(|s| !s.is_empty());
    let csrf_cookie_val = cookie_value(req.headers(), CSRF_COOKIE);
    let expected = session
        .as_deref()
        .map(|s| csrf_token(&state.cfg.master_key, s));
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let bearer = req.headers().contains_key(header::AUTHORIZATION);
    if api && !safe && !bearer {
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

/// A token bucket per `(group, client address)`: `per_minute` attempts, refilled
/// evenly. In memory, per process: one server instance is the deployment.
pub struct RateLimiter {
    per_minute: u32,
    buckets: Mutex<HashMap<(String, String), (f64, Instant)>>,
}

impl RateLimiter {
    pub fn new(per_minute: u32) -> Self {
        Self {
            per_minute: per_minute.max(1),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// `Err(wait)` when the bucket is empty.
    pub fn check(&self, group: &str, who: &str) -> Result<(), Duration> {
        let cap = f64::from(self.per_minute);
        let per_sec = cap / 60.0;
        let now = Instant::now();
        let mut b = self.buckets.lock().unwrap_or_else(|p| p.into_inner());
        if b.len() > 50_000 {
            b.retain(|_, (tokens, at)| *tokens + at.elapsed().as_secs_f64() * per_sec < cap);
        }
        let entry = b
            .entry((group.to_string(), who.to_string()))
            .or_insert((cap, now));
        let refilled = (entry.0 + now.duration_since(entry.1).as_secs_f64() * per_sec).min(cap);
        if refilled >= 1.0 {
            *entry = (refilled - 1.0, now);
            Ok(())
        } else {
            *entry = (refilled, now);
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
