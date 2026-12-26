//! Sign-in (decision 0008): GitHub OAuth web flow and email magic links. Both
//! end in a web session cookie and a redirect to the web app.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{
    Scope, User, WEB_SESSION_TTL, WebUser, account_for_email, clear_cookie, issue_token,
    session_cookie,
};
use crate::crypto::{ct_eq, new_token, sha256_hex, user_code};
use crate::error::{ApiError, ApiResult};
use crate::integrations::{RevokeTarget, revoke_on_relay};
use crate::new_id;
use crate::web::MAGIC_LINK_EMAIL_WINDOW;

const OAUTH_STATE_TTL: i64 = 600;
const MAGIC_TTL: i64 = 900;
/// Wrong codes a mail's code survives; past it only its link works.
const CODE_TRIES: i64 = 5;
/// Codes tried per mail address in [`MAGIC_LINK_EMAIL_WINDOW`], over all its mails.
const CODE_TRIES_PER_EMAIL: u32 = 10;

fn signed_in(state: &AppState, token: &str) -> Response {
    let mut resp = Redirect::to(&format!("{}/", state.cfg.base_url)).into_response();
    if let Ok(v) = session_cookie(state, token).parse() {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}

fn github_redirect_uri(state: &AppState) -> String {
    format!("{}/api/v1/auth/github/callback", state.cfg.base_url)
}

/// The cookie that binds a GitHub sign-in's `state` to the browser that
/// started it: a `state` that comes back in another browser is refused.
pub const OAUTH_STATE_COOKIE: &str = "orrery_oauth_state";
const OAUTH_COOKIE_PATH: &str = "/api/v1/auth/github";

fn oauth_cookie(state: &AppState, value: &str, max_age: i64) -> String {
    let secure = if state.cfg.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    format!(
        "{OAUTH_STATE_COOKIE}={value}; Path={OAUTH_COOKIE_PATH}; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    )
}

pub async fn github_start(State(state): State<AppState>) -> ApiResult<Response> {
    let gh = state.svc.github.clone().ok_or_else(|| {
        ApiError::unavailable(
            "github_not_configured",
            "GitHub sign-in is off on this server: set GITHUB_CLIENT_ID and GITHUB_CLIENT_SECRET, or use an email link",
        )
    })?;
    let st = new_token("ocs");
    let now = state.now();
    let st2 = st.clone();
    state
        .db
        .call(move |c| {
            c.execute("DELETE FROM oauth_states WHERE expires_at <= ?1", [now])?;
            c.execute(
                "INSERT INTO oauth_states (state, created_at, expires_at) VALUES (?1, ?2, ?3)",
                params![st2, now, now + OAUTH_STATE_TTL],
            )?;
            Ok(())
        })
        .await?;
    let mut resp =
        Redirect::to(&gh.authorize_url(&st, &github_redirect_uri(&state))).into_response();
    if let Ok(v) = oauth_cookie(&state, &st, OAUTH_STATE_TTL).parse() {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(resp)
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// The callback is a browser navigation: whatever goes wrong lands on the
/// web app's `/sign-in?error=<code>` (the page says what to do), never on
/// raw JSON. The state cookie is cleared either way.
pub async fn github_callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<CallbackQuery>,
) -> Response {
    let mut resp = match github_finish(&state, &headers, q).await {
        Ok(token) => signed_in(&state, &token),
        Err(e) => {
            tracing::warn!(code = e.code, message = %e.message, "GitHub sign-in refused");
            Redirect::to(&format!("{}/sign-in?error={}", state.cfg.base_url, e.code))
                .into_response()
        }
    };
    if let Ok(v) = oauth_cookie(&state, "", 0).parse() {
        resp.headers_mut().append(header::SET_COOKIE, v);
    }
    resp
}

fn request_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(';'))
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

async fn github_finish(
    state: &AppState,
    headers: &HeaderMap,
    q: CallbackQuery,
) -> ApiResult<String> {
    let gh = state.svc.github.clone().ok_or_else(|| {
        ApiError::unavailable(
            "github_not_configured",
            "GitHub sign-in is off on this server",
        )
    })?;
    if let Some(e) = q.error {
        return Err(ApiError::bad_request(
            "github_denied",
            format!("GitHub said `{e}`; try signing in again"),
        ));
    }
    let (Some(code), Some(st)) = (q.code, q.state) else {
        return Err(ApiError::bad_request(
            "bad_callback",
            "missing `code` or `state`; start sign-in again",
        ));
    };
    // Bound to the browser that started it: the cookie must carry this state.
    let bound = request_cookie(headers, OAUTH_STATE_COOKIE)
        .is_some_and(|c| crate::crypto::ct_eq(c.as_bytes(), st.as_bytes()));
    if !bound {
        return Err(ApiError::bad_request(
            "bad_state",
            "this sign-in was started in another browser or tab, or its state was changed; start again",
        ));
    }
    let now = state.now();
    let valid = state
        .db
        .call(move |c| {
            Ok(c.execute(
                "DELETE FROM oauth_states WHERE state = ?1 AND expires_at > ?2",
                params![st, now],
            )? == 1)
        })
        .await?;
    if !valid {
        return Err(ApiError::bad_request(
            "bad_state",
            "this sign-in attempt expired or was already used; start again",
        ));
    }
    let user = gh
        .exchange(&code, &github_redirect_uri(state))
        .await
        .map_err(|e| {
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "github_failed",
                format!("GitHub sign-in failed: {e}"),
            )
        })?;
    let token = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let by_github: Option<String> = tx
                .query_row("SELECT id FROM accounts WHERE github_id = ?1", [user.id], |r| r.get(0))
                .optional()?;
            let account_id = match by_github {
                Some(id) => id,
                None => {
                    // Link to the email account only when GitHub vouches for the email.
                    let by_email: Option<String> = match &user.verified_email {
                        Some(e) => tx
                            .query_row("SELECT id FROM accounts WHERE email = ?1 AND github_id IS NULL", [e], |r| {
                                r.get(0)
                            })
                            .optional()?,
                        None => None,
                    };
                    match by_email {
                        Some(id) => id,
                        None => {
                            let id = new_id();
                            let email_free = match &user.verified_email {
                                Some(e) => tx
                                    .query_row("SELECT id FROM accounts WHERE email = ?1", [e], |r| {
                                        r.get::<_, String>(0)
                                    })
                                    .optional()?
                                    .is_none(),
                                None => false,
                            };
                            let email = if email_free { user.verified_email.clone() } else { None };
                            tx.execute(
                                "INSERT INTO accounts (id, email, created_at) VALUES (?1, ?2, ?3)",
                                params![id, email, now],
                            )?;
                            id
                        }
                    }
                }
            };
            tx.execute(
                "UPDATE accounts SET github_id = ?1, github_login = ?2, name = COALESCE(name, ?3) WHERE id = ?4",
                params![user.id, user.login, user.name, account_id],
            )?;
            let (_, token) = issue_token(&tx, now, &account_id, Scope::Web, None, Some("web"), Some(WEB_SESSION_TTL))?;
            tx.commit()?;
            Ok(token)
        })
        .await?;
    Ok(token)
}

#[derive(Deserialize)]
pub struct MagicStart {
    email: String,
}

fn normalize_email(e: &str) -> ApiResult<String> {
    let e = e.trim().to_lowercase();
    let ok = e.len() <= 254
        && e.split_once('@')
            .is_some_and(|(l, d)| !l.is_empty() && d.contains('.') && !d.starts_with('.'))
        && !e.contains(char::is_whitespace);
    if ok {
        Ok(e)
    } else {
        Err(ApiError::bad_request(
            "bad_email",
            "enter an email address like you@example.com",
        ))
    }
}

/// The per-email bucket's key: the normalised address without a `+tag`, so
/// `ada+1@x.com` and `ada+2@x.com` share one; hashed, so the limiter holds no address.
fn magic_bucket_key(email: &str) -> String {
    let key = match email.split_once('@') {
        Some((local, domain)) => {
            let local = local.split_once('+').map_or(local, |(l, _)| l);
            format!("{local}@{domain}")
        }
        None => email.to_string(),
    };
    sha256_hex(&key)
}

/// Same answer whether the address has an account, and whether the mail went out.
fn magic_sent() -> (StatusCode, Json<Value>) {
    (
        StatusCode::ACCEPTED,
        Json(json!({ "sent": true, "expires_in": MAGIC_TTL })),
    )
}

/// The cookie that binds a magic link to the browser that asked for it: a
/// random nonce, HttpOnly, sent only to `/api/v1/auth/magic`. The link's row
/// holds the nonce's hash; verify requires the browser to present the nonce.
pub const SIGNIN_COOKIE: &str = "orrery_signin";
const SIGNIN_COOKIE_PATH: &str = "/api/v1/auth/magic";

fn signin_cookie(state: &AppState, value: &str, max_age: i64) -> String {
    let secure = if state.cfg.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    format!(
        "{SIGNIN_COOKIE}={value}; Path={SIGNIN_COOKIE_PATH}; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    )
}

/// This browser's sign-in nonce: the one it already holds (so every link it
/// asked for in the last 15 minutes works), else a fresh one.
fn signin_nonce(headers: &HeaderMap) -> String {
    request_cookie(headers, SIGNIN_COOKIE)
        .filter(|v| {
            v.starts_with("osn_")
                && v.len() <= 128
                && v.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .unwrap_or_else(|| new_token("osn"))
}

/// `202 {sent, expires_in}`, plus the browser-binding cookie.
fn magic_sent_bound(state: &AppState, nonce: &str) -> Response {
    let mut resp = magic_sent().into_response();
    if let Ok(v) = signin_cookie(state, nonce, MAGIC_TTL).parse() {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}

pub async fn magic_start(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<MagicStart>,
) -> ApiResult<Response> {
    let email = normalize_email(&body.email)?;
    // Set whether or not a mail goes out: the answer stays the same either way.
    let nonce = signin_nonce(&headers);
    // Per address on top of the per-IP bucket (`web.rs`): an extra request is
    // dropped, not refused, so the answer says nothing about the address.
    let per_email = state.limiter.limits().magic_links_per_email;
    if state
        .limiter
        .check_window(
            "magic-link-email",
            &magic_bucket_key(&email),
            per_email,
            MAGIC_LINK_EMAIL_WINDOW,
        )
        .is_err()
    {
        state.metrics.refused("dropped", "magic-link-email");
        return Ok(magic_sent_bound(&state, &nonce));
    }
    let (token, code) = (new_token("ocm"), user_code());
    let now = state.now();
    let (hash, em, browser) = (sha256_hex(&token), email.clone(), sha256_hex(&nonce));
    let coded = code_hash(&nonce, &code);
    state
        .db
        .call(move |c| {
            c.execute("DELETE FROM magic_links WHERE expires_at <= ?1", [now])?;
            c.execute(
                "INSERT INTO magic_links (hash, email, created_at, expires_at, browser_hash, code_hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![hash, em, now, now + MAGIC_TTL, browser, coded],
            )?;
            Ok(())
        })
        .await?;
    let link = format!(
        "{}/api/v1/auth/magic/verify?token={token}",
        state.cfg.base_url
    );
    let body = format!(
        "Sign in to Orrery Cloud:\n\n{link}\n\n\
         Or type this code where you asked to sign in: {code}\n\n\
         Either works once, for 15 minutes. Give the code to nobody: it signs in whoever asked for it. \
         If you did not ask for it, ignore this mail."
    );
    state
        .svc
        .mailer
        .send(&email, "Your Orrery sign-in link", &body)
        .await
        .map_err(|e| ApiError::upstream(format!("could not send the sign-in mail: {e}")))?;
    Ok(magic_sent_bound(&state, &nonce))
}

#[derive(Deserialize)]
pub struct MagicVerify {
    token: String,
}

/// What a link's row says about this browser, without spending it.
enum Link {
    /// Live, and this browser asked for it: the address it signs in.
    Mine(String),
    /// The link is live but this browser did not ask for it.
    OtherBrowser,
}

fn magic_lookup(
    c: &crate::sql::Connection,
    now: i64,
    hash: &str,
    browser: Option<&str>,
) -> ApiResult<Link> {
    let row: Option<(String, Option<String>)> = c
        .query_row(
            "SELECT email, browser_hash FROM magic_links
             WHERE hash = ?1 AND used_at IS NULL AND expires_at > ?2",
            params![hash, now],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((email, bound)) = row else {
        return Err(ApiError::bad_request(
            "link_used_or_expired",
            "this sign-in link was already used or has expired; ask for a new one",
        ));
    };
    let same_browser = match (bound, browser) {
        (Some(want), Some(got)) => crate::crypto::ct_eq(want.as_bytes(), got.as_bytes()),
        _ => false,
    };
    Ok(if same_browser {
        Link::Mine(email)
    } else {
        Link::OtherBrowser
    })
}

fn other_browser(state: &AppState) -> Response {
    tracing::warn!("magic link opened in a browser that did not ask for it; not signed in");
    Redirect::to(&format!(
        "{}/sign-in?error=link_other_browser",
        state.cfg.base_url
    ))
    .into_response()
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The interstitial a link opens: the address it signs in to and one button.
/// Nothing is spent until that button POSTs, so a mail scanner that fetches
/// the link spends nothing (security review I2).
fn confirm_page(email: &str, token: &str) -> Response {
    let (email, token) = (html_escape(email), html_escape(token));
    let body = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Sign in to Orrery</title>
<style>
:root{{color-scheme:light dark;--bg:#f6f6f4;--fg:#1c1c1a;--muted:#6b6b66;--card:#fff;--line:#deded8;--accent:#3a5bd9;--on:#fff}}
@media (prefers-color-scheme:dark){{:root{{--bg:#151514;--fg:#ececea;--muted:#9a9a94;--card:#1e1e1c;--line:#33332f;--accent:#7d95f0;--on:#10121a}}}}
body{{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif}}
main{{box-sizing:border-box;width:min(400px,100% - 32px);padding:28px;background:var(--card);border:1px solid var(--line);border-radius:10px}}
h1{{margin:0 0 8px;font-size:18px;font-weight:600}}p{{margin:0 0 20px;color:var(--muted)}}b{{color:var(--fg);font-weight:500;word-break:break-all}}
button{{width:100%;padding:10px 14px;border:0;border-radius:7px;background:var(--accent);color:var(--on);font:inherit;font-weight:500;cursor:pointer}}
button:focus-visible{{outline:2px solid var(--accent);outline-offset:2px}}
</style></head>
<body><main>
<h1>Sign in to Orrery</h1>
<p>Continue as <b>{email}</b>. If you did not ask to sign in, close this page.</p>
<form method="post" action="/api/v1/auth/magic/verify">
<input type="hidden" name="token" value="{token}">
<button type="submit" autofocus>Sign in</button>
</form>
</main></body></html>
"#
    );
    let mut resp = (StatusCode::OK, body).into_response();
    let h = resp.headers_mut();
    for (k, v) in [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        ),
    ] {
        h.insert(k, axum::http::HeaderValue::from_static(v));
    }
    resp
}

/// `GET /auth/magic/verify?token=`: the link in the mail. It spends nothing:
/// in the browser that asked for it, a page naming the account with a
/// "Sign in" button that POSTs the token (security review I2); elsewhere
/// `/sign-in?error=link_other_browser`; a used or expired link, `400`.
pub async fn magic_verify_page(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<MagicVerify>,
) -> ApiResult<Response> {
    let now = state.now();
    let hash = sha256_hex(&q.token);
    let browser = request_cookie(&headers, SIGNIN_COOKIE).map(|n| sha256_hex(&n));
    let link = state
        .db
        .call(move |c| magic_lookup(c, now, &hash, browser.as_deref()))
        .await?;
    Ok(match link {
        Link::Mine(email) => confirm_page(&email, &q.token),
        Link::OtherBrowser => other_browser(&state),
    })
}

/// `POST /auth/magic/verify` (form `token=`): the page's button. The link
/// signs in only the browser that asked for it (its `orrery_signin` cookie):
/// posted from anywhere else it lands on `/sign-in?error=link_other_browser`
/// ("open this link in the browser you started from"), creates no account
/// and stays unused, so the right browser can still open it.
pub async fn magic_verify(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Form(q): axum::extract::Form<MagicVerify>,
) -> ApiResult<Response> {
    let now = state.now();
    let hash = sha256_hex(&q.token);
    let browser = request_cookie(&headers, SIGNIN_COOKIE).map(|n| sha256_hex(&n));
    let verified = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let Link::Mine(email) = magic_lookup(&tx, now, &hash, browser.as_deref())? else {
                return Ok(None);
            };
            let token = spend(&tx, now, &hash, &email)?;
            tx.commit()?;
            Ok(Some(token))
        })
        .await?;
    match verified {
        Some(token) => {
            let mut resp = signed_in(&state, &token);
            if let Ok(v) = signin_cookie(&state, "", 0).parse() {
                resp.headers_mut().append(header::SET_COOKIE, v);
            }
            Ok(resp)
        }
        None => Ok(other_browser(&state)),
    }
}

/// Use a mail up, link and code alike, and sign its address in.
fn spend(
    c: &crate::sql::Connection,
    now: i64,
    hash: &str,
    email: &str,
) -> rusqlite::Result<String> {
    c.execute(
        "UPDATE magic_links SET used_at = ?1 WHERE hash = ?2 AND used_at IS NULL",
        params![now, hash],
    )?;
    let account_id = account_for_email(c, now, email)?;
    let (_, token) = issue_token(
        c,
        now,
        &account_id,
        Scope::Web,
        None,
        Some("web"),
        Some(WEB_SESSION_TTL),
    )?;
    Ok(token)
}

/// A code as typed (any case, spaces or `-` anywhere), hashed with the nonce
/// of the browser that asked: the store holds only the nonce's hash, so a copy
/// of it cannot be searched for the code.
fn code_hash(nonce: &str, code: &str) -> String {
    let code: String = code
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect();
    sha256_hex(&format!("{nonce}:{}", code.to_ascii_uppercase()))
}

#[derive(Deserialize)]
pub struct MagicCode {
    code: String,
}

/// `POST /auth/magic/code {code}`: the code in the mail, typed in the browser
/// (or the Home Screen app) that asked for it, known by its `orrery_signin`
/// cookie. The same session cookie as the link. One answer for a wrong, used
/// or expired code and for another browser: it says nothing about the address.
pub async fn magic_code(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(b): Json<MagicCode>,
) -> ApiResult<Response> {
    const LIVE: &str = "browser_hash = ?1 AND used_at IS NULL AND expires_at > ?2
           AND code_hash IS NOT NULL AND code_tries < ?3";
    let refused = || {
        ApiError::bad_request(
            "code_wrong_or_expired",
            "this code is wrong, was already used or has expired: check the newest mail and type it where you asked for it, or ask for a new one",
        )
    };
    let nonce = request_cookie(&headers, SIGNIN_COOKIE).ok_or_else(refused)?;
    let now = state.now();
    let (browser, want) = (sha256_hex(&nonce), code_hash(&nonce, &b.code));
    let mine = browser.clone();
    let emails: Vec<String> = state
        .db
        .call(move |c| {
            Ok(c.prepare(&format!(
                "SELECT DISTINCT email FROM magic_links WHERE {LIVE}"
            ))?
            .query_map(params![mine, now, CODE_TRIES], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
        })
        .await?;
    for email in &emails {
        if let Err(wait) = state.limiter.check_window(
            "magic-code",
            &magic_bucket_key(email),
            CODE_TRIES_PER_EMAIL,
            MAGIC_LINK_EMAIL_WINDOW,
        ) {
            state.metrics.refused("rate_limited", "magic-code");
            return Ok(crate::web::too_many(
                "too many codes tried for this address: open the link in the mail instead".into(),
                wait,
            ));
        }
    }
    let token = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let live: Vec<(String, String, String)> = tx
                .prepare(&format!(
                    "SELECT hash, email, code_hash FROM magic_links WHERE {LIVE}"
                ))?
                .query_map(params![browser, now, CODE_TRIES], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let hit = live
                .iter()
                .find(|(_, _, coded)| ct_eq(coded.as_bytes(), want.as_bytes()));
            let token = match hit {
                Some((hash, email, _)) => Some(spend(&tx, now, hash, email)?),
                None => {
                    tx.execute(
                        &format!("UPDATE magic_links SET code_tries = code_tries + 1 WHERE {LIVE}"),
                        params![browser, now, CODE_TRIES],
                    )?;
                    None
                }
            };
            // Committed either way: a wrong try counts.
            tx.commit()?;
            Ok(token)
        })
        .await?
        .ok_or_else(refused)?;
    let mut resp = Json(json!({ "signed_in": true })).into_response();
    for cookie in [session_cookie(&state, &token), signin_cookie(&state, "", 0)] {
        if let Ok(v) = cookie.parse() {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    Ok(resp)
}

/// Sign out: the caller's token, and from a browser session also the web
/// app's relay tokens: live relay tickets (`ticket:` labels, 60 s) and the
/// account-wide client tokens the web chat used to mint and keep
/// (`Web chat · …`, before relay tickets; security review M2).
pub async fn logout(State(state): State<AppState>, User(p): User) -> ApiResult<Response> {
    let now = state.now();
    let web = p.scope == Scope::Web;
    let hashes = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let mut hashes: Vec<String> = tx
                .query_row(
                    "SELECT hash FROM tokens WHERE id = ?1",
                    [&p.token_id],
                    |r| r.get(0),
                )
                .optional()?
                .into_iter()
                .collect();
            tx.execute(
                "UPDATE tokens SET revoked_at = ?1 WHERE id = ?2",
                params![now, p.token_id],
            )?;
            if web {
                const WEB_RELAY: &str =
                    "account_id = ?1 AND scope = 'client' AND revoked_at IS NULL
                       AND (label LIKE 'ticket:%' OR label LIKE 'Web chat · %')";
                {
                    let mut st =
                        tx.prepare(&format!("SELECT hash FROM tokens WHERE {WEB_RELAY}"))?;
                    let rows = st.query_map([&p.account_id], |r| r.get::<_, String>(0))?;
                    for h in rows {
                        hashes.push(h?);
                    }
                }
                tx.execute(
                    &format!("UPDATE tokens SET revoked_at = ?2 WHERE {WEB_RELAY}"),
                    params![p.account_id, now],
                )?;
            }
            tx.commit()?;
            Ok(hashes)
        })
        .await?;
    // Close what those tokens hold open on the relay now (security review M1).
    let targets: Vec<RevokeTarget> = hashes.into_iter().map(RevokeTarget::TokenHash).collect();
    revoke_on_relay(state.svc.relay.as_ref(), &targets).await;
    let mut resp = StatusCode::NO_CONTENT.into_response();
    if let Ok(v) = clear_cookie(&state).parse() {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(resp)
}

pub async fn me(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let scope = p.scope.as_str();
    let id = p.account_id.clone();
    let acct = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT id, email, github_login, name, created_at, display_currency FROM accounts WHERE id = ?1",
                [&id],
                |r| {
                    Ok(json!({
                        "id": r.get::<_, String>(0)?,
                        "email": r.get::<_, Option<String>>(1)?,
                        "github_login": r.get::<_, Option<String>>(2)?,
                        "name": r.get::<_, Option<String>>(3)?,
                        "created_at": r.get::<_, i64>(4)?,
                        "display_currency": r.get::<_, String>(5)?,
                    }))
                },
            )?)
        })
        .await?;
    Ok(Json(json!({
        "account": acct,
        "scope": scope,
        // Where clients reach sessions: the relay itself, and the attach path
        // this server's origin forwards to it (`/relay/attach/<machine>/<session>`).
        // `attach_base_url` is absolute, so a relay on another domain works;
        // `attach_base` is the same-origin path the web app's proxy forwards.
        "relay": {
            "url": state.cfg.relay_url,
            "attach_base": "/relay/attach",
            "attach_base_url": state.cfg.attach_base_url,
        },
        "push": { "vapid_public_key": state.svc.push.public_key() },
        "billing": { "provider": state.svc.billing.name(), "card_required": state.svc.billing.needs_card() },
        "currencies": crate::currency::supported(),
    })))
}

#[derive(Deserialize)]
pub struct UpdateMe {
    display_currency: Option<String>,
    name: Option<String>,
}

/// `PATCH /me`: the display currency and the name. Prices stay billed in EUR.
pub async fn update_me(
    State(state): State<AppState>,
    User(p): User,
    Json(b): Json<UpdateMe>,
) -> ApiResult<Json<Value>> {
    let cur = b
        .display_currency
        .as_deref()
        .map(|c| crate::currency::normalize(c).ok_or_else(|| super::instances::bad_currency(c)))
        .transpose()?;
    let name = b.name.as_deref().map(super::pair::clean_name).transpose()?;
    let id = p.account_id.clone();
    state
        .db
        .call(move |c| {
            c.execute(
                "UPDATE accounts SET display_currency = COALESCE(?1, display_currency), name = COALESCE(?2, name)
                 WHERE id = ?3",
                params![cur, name, id],
            )?;
            Ok(())
        })
        .await?;
    me(State(state), User(p)).await
}

/// The CSRF token for this browser session (also in the `orrery_csrf` cookie).
pub async fn csrf(
    State(state): State<AppState>,
    User(p): User,
    headers: axum::http::HeaderMap,
) -> ApiResult<Json<Value>> {
    let _ = p;
    let session = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == crate::auth::SESSION_COOKIE)
        .map(|(_, v)| v.to_string());
    match session {
        Some(s) => Ok(Json(json!({
            "header": "X-CSRF-Token",
            "token": crate::web::csrf_token(&state.cfg.master_key, &s),
        }))),
        None => Ok(Json(json!({ "header": "X-CSRF-Token", "token": null,
            "note": "bearer-authenticated calls need no CSRF token" }))),
    }
}

pub async fn list_tokens(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let now = state.now();
    let current = p.token_id.clone();
    let rows = state
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT id, scope, label, machine_id, created_at, last_used_at, expires_at FROM tokens
                 WHERE account_id = ?1 AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > ?2)
                 ORDER BY created_at DESC",
            )?;
            let rows = st
                .query_map(params![p.account_id, now], |r| {
                    let id: String = r.get(0)?;
                    Ok(json!({
                        "id": id,
                        "scope": r.get::<_, String>(1)?,
                        "label": r.get::<_, Option<String>>(2)?,
                        "machine_id": r.get::<_, Option<String>>(3)?,
                        "created_at": r.get::<_, i64>(4)?,
                        "last_used_at": r.get::<_, Option<i64>>(5)?,
                        "expires_at": r.get::<_, Option<i64>>(6)?,
                        "current": id == current,
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(json!({ "tokens": rows })))
}

pub async fn revoke_token(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let now = state.now();
    let caller = p.scope;
    let hash = state
        .db
        .call(move |c| {
            let row: Option<(String, String)> = c
                .query_row(
                    "SELECT scope, hash FROM tokens WHERE id = ?1 AND account_id = ?2 AND revoked_at IS NULL",
                    params![id, p.account_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((scope, hash)) = row else {
                return Err(ApiError::not_found("token"));
            };
            match scope.as_str() {
                // A paired device may sign itself or another device out, never
                // the browser: a stolen client token cannot lock the person
                // out of the web app where they would revoke it.
                "web" if caller != Scope::Web => {
                    return Err(ApiError::forbidden(
                        "a paired device cannot sign out a browser session; do it from the web app",
                    ));
                }
                _ => {}
            }
            c.execute(
                "UPDATE tokens SET revoked_at = ?1 WHERE id = ?2 AND account_id = ?3 AND revoked_at IS NULL",
                params![now, id, p.account_id],
            )?;
            Ok(hash)
        })
        .await?;
    // The relay closes the sockets this token holds open now, not at its next
    // re-check (security review M1).
    revoke_on_relay(state.svc.relay.as_ref(), &[RevokeTarget::TokenHash(hash)]).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct CloseAccount {
    /// The account's email (or its GitHub login when it has no email), typed by the person.
    confirm: String,
}

/// What the account holds, counted before it goes, and what the provider and
/// billing must be told.
struct Holdings {
    email: Option<String>,
    login: Option<String>,
    /// Instances whose server is being created right now.
    creating: Vec<String>,
    /// `(instance id, name, provider server id)` of every live instance.
    servers: Vec<(String, String, String)>,
    firewalls: Vec<String>,
    /// Subscription ids still billing.
    subscriptions: Vec<String>,
    counts: Value,
}

fn strings(
    c: &crate::sql::Connection,
    sql: &str,
    account_id: &str,
) -> rusqlite::Result<Vec<String>> {
    c.prepare(sql)?
        .query_map([account_id], |r| r.get(0))?
        .collect()
}

fn holdings(c: &crate::sql::Connection, account_id: &str) -> ApiResult<Holdings> {
    let (email, login): (Option<String>, Option<String>) = c.query_row(
        "SELECT email, github_login FROM accounts WHERE id = ?1",
        [account_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let creating = strings(
        c,
        "SELECT name FROM instances WHERE account_id = ?1 AND state = 'creating' AND provider_server_id IS NULL",
        account_id,
    )?;
    let servers = c
        .prepare(
            "SELECT id, name, provider_server_id FROM instances
             WHERE account_id = ?1 AND state NOT IN ('destroyed', 'failed') AND provider_server_id IS NOT NULL",
        )?
        .query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let firewalls = strings(
        c,
        "SELECT provider_firewall_id FROM instances
         WHERE account_id = ?1 AND state NOT IN ('destroyed', 'failed') AND provider_firewall_id IS NOT NULL",
        account_id,
    )?;
    let subscriptions = strings(
        c,
        "SELECT external_id FROM billing_items WHERE account_id = ?1 AND ended_at IS NULL AND external_id IS NOT NULL",
        account_id,
    )?;
    let count =
        |sql: &str| -> rusqlite::Result<i64> { c.query_row(sql, [account_id], |r| r.get(0)) };
    let counts = json!({
        "instances": count("SELECT COUNT(*) FROM instances WHERE account_id = ?1 AND state != 'destroyed'")?,
        "machines": count("SELECT COUNT(*) FROM machines WHERE account_id = ?1")?,
        "sessions": count(
            "SELECT COUNT(*) FROM machine_sessions s JOIN machines m ON m.id = s.machine_id WHERE m.account_id = ?1",
        )?,
        "session_logs": count(
            "SELECT COUNT(*) FROM session_logs l JOIN machines m ON m.id = l.machine_id WHERE m.account_id = ?1",
        )?,
        "tokens": count("SELECT COUNT(*) FROM tokens WHERE account_id = ?1 AND revoked_at IS NULL")?,
        "config_keys": count("SELECT COUNT(*) FROM config_keys WHERE account_id = ?1")?,
        "vault_keys": count("SELECT COUNT(*) FROM vault_keys WHERE account_id = ?1")?,
        "ssh_keys": count("SELECT COUNT(*) FROM ssh_keys WHERE account_id = ?1")?,
        "push_subscriptions": count("SELECT COUNT(*) FROM push_subscriptions WHERE account_id = ?1")?,
    });
    Ok(Holdings {
        email,
        login,
        creating,
        servers,
        firewalls,
        subscriptions,
        counts,
    })
}

/// `DELETE /account {confirm}`: close the account (privacy notice §5). A
/// browser session only: a paired device cannot close the account it is
/// paired to. Cancels the subscriptions and deletes the servers first (best
/// effort: each failure is logged and answered, the rest still go), then
/// revokes every token and deletes the account row, which takes machines,
/// sessions, logs, config, the vault key, SSH keys, push subscriptions and
/// billing lines with it (`ON DELETE CASCADE`). Backups keep the rows until
/// they rotate out (`cloud/README.md` "Backups").
pub async fn close(
    State(state): State<AppState>,
    WebUser(p): WebUser,
    Json(b): Json<CloseAccount>,
) -> ApiResult<Response> {
    let acct = p.account_id.clone();
    let h = state.db.call(move |c| holdings(c, &acct)).await?;
    let typed = b.confirm.trim().to_lowercase();
    let is = |v: &Option<String>| {
        v.as_deref()
            .is_some_and(|v| v.trim().to_lowercase() == typed)
    };
    let confirmed = !typed.is_empty()
        && if h.email.is_some() {
            is(&h.email)
        } else {
            is(&h.login)
        };
    if !confirmed {
        let what = if h.email.is_some() {
            "the account's email"
        } else {
            "your GitHub login"
        };
        return Err(ApiError::bad_request(
            "confirm_mismatch",
            format!("type {what} exactly in `confirm` to close the account; nothing changed"),
        ));
    }
    // Mark the account as closing before anything is torn down: `POST /instances`
    // refuses with 409 `account_closing` from here on and the provisioner aborts
    // what it is still creating (security review M5), so nothing new appears
    // while the holdings below are removed.
    let (acct, now) = (p.account_id.clone(), state.now());
    state
        .db
        .call(move |c| crate::db::mark_closing(c, &acct, now))
        .await?;

    let mut failures: Vec<Value> = Vec::new();
    // Billing first: a subscription left running charges for nothing.
    let mut cancelled = 0;
    let mut ended: Vec<String> = Vec::new();
    let mut gone: Vec<String> = Vec::new();
    for sub in &h.subscriptions {
        match state.svc.billing.end_item(sub).await {
            Ok(()) => {
                cancelled += 1;
                ended.push(sub.clone());
            }
            Err(e) => {
                tracing::error!(account = %p.account_id, subscription = %sub, error = %e,
                    "account closure: could not cancel the subscription; cancel it by hand");
                failures.push(json!({ "what": "subscription", "id": sub, "error": e }));
            }
        }
    }
    let mut destroyed = 0;
    if !h.servers.is_empty() {
        let ids: Vec<String> = h.servers.iter().map(|(_, _, s)| s.clone()).collect();
        match state.svc.provider.clone() {
            Some(prov) => {
                let done = crate::provider::destroy_all_for_account(
                    prov,
                    &p.account_id,
                    &ids,
                    h.firewalls.clone(),
                    state.cfg.provision_poll,
                )
                .await;
                for (t, (iid, name, _)) in done.iter().zip(&h.servers) {
                    match &t.result {
                        Ok(()) => {
                            destroyed += 1;
                            gone.push(iid.clone());
                        }
                        Err(e) => failures.push(json!({
                            "what": "instance", "id": iid, "name": name, "server_id": t.server_id, "error": e,
                        })),
                    }
                }
            }
            None => {
                for (iid, name, sid) in &h.servers {
                    tracing::error!(account = %p.account_id, server = %sid,
                        "account closure: no cloud provider configured; delete the server by hand");
                    failures.push(json!({
                        "what": "instance", "id": iid, "name": name, "server_id": sid,
                        "error": "no cloud provider is configured on this server (HETZNER_TOKEN)",
                    }));
                }
            }
        }
    }

    // Item 16: what went is written down, so a retry does only what is left.
    let now = state.now();
    let acct = p.account_id.clone();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            for sub in &ended {
                tx.execute(
                    "UPDATE billing_items SET ended_at = ?1 WHERE account_id = ?2 AND external_id = ?3 AND ended_at IS NULL",
                    params![now, acct, sub],
                )?;
            }
            for iid in &gone {
                tx.execute(
                    "UPDATE instances SET state = 'destroyed', destroyed_at = ?1, join_token_hash = NULL, machine_id = NULL
                     WHERE id = ?2 AND account_id = ?3",
                    params![now, iid, acct],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await?;
    // Anything left: the account stays (still `closing`, so nothing new is
    // created) and the person closes it again; nothing is billed or kept
    // running behind a deleted account.
    if !failures.is_empty() {
        let what = failures
            .iter()
            .map(|f| match f["what"].as_str() {
                Some("instance") => format!(
                    "instance {}",
                    f["name"].as_str().or(f["id"].as_str()).unwrap_or("?")
                ),
                _ => format!("subscription {}", f["id"].as_str().unwrap_or("?")),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let why = failures[0]["error"]
            .as_str()
            .unwrap_or("unknown")
            .to_owned();
        tracing::warn!(target: "audit", account = %p.account_id, failures = failures.len(),
            "account close incomplete; the account stays");
        return Err(ApiError::new(
            StatusCode::BAD_GATEWAY,
            "close_incomplete",
            format!(
                "the account is still open: {what} could not be removed ({why}). Everything else that could go has gone; close the account again to retry, or contact support."
            ),
        ));
    }

    let (acct, email) = (p.account_id.clone(), h.email.clone());
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            tx.execute(
                "UPDATE tokens SET revoked_at = ?1 WHERE account_id = ?2 AND revoked_at IS NULL",
                params![now, acct],
            )?;
            if let Some(e) = &email {
                tx.execute("DELETE FROM magic_links WHERE email = ?1", [e])?;
            }
            tx.execute("DELETE FROM accounts WHERE id = ?1", [&acct])?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    // Every socket the account still holds on the relay closes now (security
    // review M1): its nodes, its clients, its web chats.
    revoke_on_relay(
        state.svc.relay.as_ref(),
        &[RevokeTarget::AccountId(p.account_id.clone())],
    )
    .await;

    let mut counts = h.counts;
    counts["instances_destroyed"] = json!(destroyed);
    counts["subscriptions_cancelled"] = json!(cancelled);
    // The audit line: ids and numbers, never the email.
    tracing::info!(
        target: "audit",
        account = %p.account_id,
        instances = destroyed,
        subscriptions = cancelled,
        failures = failures.len(),
        "account closed"
    );
    let aborted = h.creating.clone();
    let mut resp = Json(json!({
        "aborted_creations": aborted,
        "closed": true,
        "destroyed": counts,
        "failures": failures,
        "kept": "database backups keep these rows until they rotate out (14 days); invoices stay with Stripe as the law requires",
    }))
    .into_response();
    if let Ok(v) = clear_cookie(&state).parse() {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(resp)
}
