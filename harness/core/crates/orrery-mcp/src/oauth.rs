//! OAuth for a server reached by `url` with `oauth = true` (decision 0084 §3).
//!
//! # The tokens are the host's
//!
//! A token is runtime state the host keeps (decision 0003): never in config,
//! never in a connector. The transport asks [`McpAuth`] for one per request and
//! tells it when the server refused one; the host renews or says a login is
//! needed. With no token, a call fails with [`McpError::Login`], whose message
//! says to run `orrery mcp login <name>`.
//!
//! # The protocol steps live here
//!
//! The MCP authorization spec, which is OAuth 2.1 with PKCE:
//! [`discover`] (protected-resource metadata, RFC 9728, then
//! authorization-server metadata, RFC 8414), [`register_client`] (dynamic
//! registration, RFC 7591), [`authorize_url`], and [`token_request`] with
//! [`code_exchange_body`] or [`refresh_body`]. Every request goes through the
//! broker's `net`. The login command composes them with `orrery-oauth`'s
//! loopback callback.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;

use crate::error::McpError;
use crate::http::NetAccess;

pub use orrery_oauth::Pkce;

/// Where the host keeps a server's OAuth tokens.
#[async_trait]
pub trait McpAuth: Send + Sync {
    /// The access token held for `server` at `url`, renewed first if it is due.
    /// `None` when nobody has signed in there: a token issued for another
    /// address is never the answer, whatever the server is called.
    async fn access_token(&self, server: &str, url: &str) -> Option<String>;

    /// The server refused the token it was sent (HTTP 401; `challenge` is its
    /// `WWW-Authenticate`). A renewed token to retry with once, or `None` when
    /// only a fresh login will do.
    async fn refused(&self, server: &str, url: &str, challenge: Option<&str>) -> Option<String> {
        let _ = (server, url, challenge);
        None
    }
}

/// `url` as addresses are compared: parsed as the HTTP client parses it, with
/// no default port, fragment or last slash. The path and the query stay,
/// since two paths of one host can have two owners. `None` when it is no URL
/// with a host.
#[must_use]
pub fn address_of(url: &str) -> Option<String> {
    let mut parsed = url::Url::parse(url).ok()?;
    parsed.host_str().filter(|h| !h.is_empty())?;
    parsed.set_fragment(None);
    if let Some(path) = parsed.path().strip_suffix('/').map(str::to_owned) {
        parsed.set_path(&path);
    }
    Some(parsed.into())
}

/// The credential-store grant the OAuth token of `server` at `url` is kept
/// under. The address is hashed: it can hold a `=` or a key in its query.
#[must_use]
pub fn token_grant(server: &str, url: &str) -> Option<String> {
    let address = address_of(url)?;
    Some(format!(
        "mcp.{server}-{}",
        blake3::hash(address.as_bytes()).to_hex()
    ))
}

/// What an authorization server says about itself (RFC 8414).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AuthServer {
    /// Its issuer.
    #[serde(default)]
    pub issuer: String,
    /// Where a person signs in.
    pub authorization_endpoint: String,
    /// Where a code becomes a token.
    pub token_endpoint: String,
    /// Where a client registers itself, when it offers that.
    #[serde(default)]
    pub registration_endpoint: Option<String>,
    /// The scopes it knows.
    #[serde(default)]
    pub scopes_supported: Vec<String>,
    /// The PKCE methods it accepts. Empty means it did not say.
    #[serde(default)]
    pub code_challenge_methods_supported: Vec<String>,
    /// Whether it promises to name itself in its answers (RFC 9207).
    #[serde(default)]
    pub authorization_response_iss_parameter_supported: Option<bool>,
}

impl AuthServer {
    /// Whether an answer naming `iss` comes from this server, to be asked
    /// before its code is sent anywhere: a hostile server can lead a person to
    /// the page of a vendor they trust, and take the vendor's code.
    ///
    /// # Errors
    ///
    /// When another server is named, or none though this one promised to.
    pub fn issued(&self, iss: Option<&str>) -> Result<(), String> {
        // As they were compared: `shown` would print two different ones alike.
        let me = crate::http::plain(&self.issuer);
        match iss {
            Some(iss) if iss == self.issuer => Ok(()),
            Some(iss) => Err(format!(
                "the answer came from `{}`, not from `{me}`, so its code was not used. If you \
                 approved access there, remove it in that account",
                crate::http::plain(iss)
            )),
            None if self.names_itself() => Err(format!(
                "`{me}` says its answers name it, and this one names nobody, so its code was not \
                 used. If the page you approved belongs to someone else, remove that access there"
            )),
            None => Ok(()),
        }
    }

    fn names_itself(&self) -> bool {
        self.authorization_response_iss_parameter_supported == Some(true)
    }

    /// Whether this is the metadata of `issuer`, describing one sign-in Orrery
    /// can make.
    fn check(&self, issuer: &str) -> Result<(), String> {
        let trim = |url: &'_ str| url.strip_suffix('/').unwrap_or(url).to_owned();
        if trim(&self.issuer) != trim(issuer) {
            return Err(format!(
                "it is about the issuer `{}`, not `{}`; the server must publish its own address",
                crate::http::plain(&self.issuer),
                crate::http::plain(issuer)
            ));
        }
        let page = url::Url::parse(&self.authorization_endpoint)
            .ok()
            .filter(|page| matches!(page.scheme(), "http" | "https"))
            // `https://bank.example@evil.example` reads as the bank's.
            .filter(|page| page.username().is_empty() && page.password().is_none())
            .ok_or("its sign-in page is not a plain http(s) URL")?;
        let home = url::Url::parse(issuer).map_err(|e| format!("its issuer is not a URL: {e}"))?;
        let elsewhere = page.origin() != home.origin();
        if page.fragment().is_some()
            || page
                .query_pairs()
                .any(|(key, _)| elsewhere || SETS.contains(&&*key))
        {
            return Err(
                "the address of its sign-in page carries parameters that could replace Orrery's"
                    .to_owned(),
            );
        }
        if elsewhere && !self.names_itself() {
            return Err(format!(
                "its sign-in page is on `{}`, and it does not promise that answers name their \
                 issuer (`authorization_response_iss_parameter_supported`), so your sign-in \
                 there could end up with another server",
                page.origin().ascii_serialization()
            ));
        }
        let methods = &self.code_challenge_methods_supported;
        if !methods.is_empty() && !methods.iter().any(|m| m == "S256") {
            return Err(
                "the authorization server does not offer PKCE S256, which MCP requires".to_owned(),
            );
        }
        Ok(())
    }
}

/// The parameters that decide who gets the code: what [`authorize_url`] sets,
/// and the two that make a server read all of them from somewhere else
/// (RFC 9101, RFC 9126).
const SETS: [&str; 9] = [
    "response_type",
    "client_id",
    "redirect_uri",
    "code_challenge",
    "code_challenge_method",
    "state",
    "resource",
    "request",
    "request_uri",
];

/// `scheme://authority` of a URL.
fn origin(url: &str) -> &str {
    let after = url.find("://").map_or(0, |i| i + 3);
    let end = url[after..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| after + i);
    &url[..end]
}

/// The path of a URL without a trailing slash, `""` for the root.
fn path(url: &str) -> &str {
    let rest = &url[origin(url).len()..];
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    rest.trim_end_matches('/')
}

/// `resource_metadata="..."` out of a `WWW-Authenticate` header.
#[must_use]
pub fn resource_metadata_from_challenge(challenge: &str) -> Option<String> {
    let at = challenge.find("resource_metadata=")? + "resource_metadata=".len();
    let rest = &challenge[at..];
    let value = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => rest.split([',', ' ']).next()?,
    };
    (!value.is_empty()).then(|| value.to_owned())
}

/// Where a server's protected-resource metadata is (RFC 9728 §3.1).
#[must_use]
pub fn protected_resource_url(server_url: &str) -> String {
    format!(
        "{}/.well-known/oauth-protected-resource{}",
        origin(server_url),
        path(server_url)
    )
}

/// Where an issuer's metadata may be, in the order the MCP spec tries them.
#[must_use]
pub fn auth_server_metadata_urls(issuer: &str) -> Vec<String> {
    let (o, p) = (origin(issuer), path(issuer));
    let mut urls = vec![format!("{o}/.well-known/oauth-authorization-server{p}")];
    urls.push(format!("{o}/.well-known/openid-configuration{p}"));
    if !p.is_empty() {
        urls.push(format!("{o}{p}/.well-known/openid-configuration"));
    }
    urls
}

async fn get_json(net: &NetAccess, server: &str, url: &str) -> Result<Option<Value>, McpError> {
    let mut headers = BTreeMap::new();
    headers.insert("accept".to_owned(), "application/json".to_owned());
    let response = net.request(server, "GET", url, headers, Vec::new()).await?;
    if response.status >= 400 {
        return Ok(None);
    }
    // A site can answer every address with its home page: no metadata there.
    Ok(serde_json::from_slice(&response.body).ok())
}

/// The authorization server that the protected-resource metadata at `url` names.
async fn authorization_server(
    net: &NetAccess,
    server: &str,
    url: &str,
) -> Result<Option<String>, McpError> {
    let meta = get_json(net, server, url).await?;
    Ok(meta.and_then(|m| {
        m.get("authorization_servers")?
            .get(0)?
            .as_str()
            .map(str::to_owned)
    }))
}

/// Find the authorization server for `server_url`.
///
/// `challenge` is the 401's `WWW-Authenticate`, whose `resource_metadata` is
/// read first, then the root of the server's origin. With no protected-resource
/// metadata, that origin is taken as the issuer (the 2025-03-26 revision's rule).
///
/// # Errors
///
/// [`McpError::Transport`] when nothing answers, [`McpError::Malformed`] when
/// the metadata is another issuer's, mixes two servers or does not offer PKCE
/// `S256`.
pub async fn discover(
    net: &NetAccess,
    server: &str,
    server_url: &str,
    challenge: Option<&str>,
) -> Result<AuthServer, McpError> {
    let mut resource = challenge
        .and_then(resource_metadata_from_challenge)
        .unwrap_or_else(|| protected_resource_url(server_url));
    let mut named = authorization_server(net, server, &resource).await?;
    let root = protected_resource_url(origin(server_url));
    if named.is_none() && resource != root {
        named = authorization_server(net, server, &root).await?;
        resource = root;
    }
    let issuer = named.unwrap_or_else(|| {
        // As a server writes its own: lower case, no default port.
        url::Url::parse(server_url).map_or_else(
            |_| origin(server_url).to_owned(),
            |url| url.origin().ascii_serialization(),
        )
    });

    // `https://vendor/../x.json` would make any file there its metadata.
    let plain =
        url::Url::parse(&issuer).is_ok_and(|u| u.path().trim_end_matches('/') == path(&issuer));
    if !plain {
        return Err(McpError::malformed(
            server,
            crate::http::shown(&resource),
            format!(
                "its issuer `{}` is not a plain address",
                crate::http::shown(&issuer)
            ),
        ));
    }

    let (mut why, mut unreadable) = (None, None);
    for url in auth_server_metadata_urls(&issuer) {
        let Some(meta) = get_json(net, server, &url).await? else {
            continue;
        };
        let malformed = |e| McpError::malformed(server, crate::http::shown(&url), e);
        // The first address can be about something else: the next is asked too.
        let mut meta: AuthServer = match serde_json::from_value(meta) {
            Ok(meta) => meta,
            Err(e) => {
                unreadable.get_or_insert(malformed(e.to_string()));
                continue;
            }
        };
        if let Err(e) = meta.check(&issuer) {
            why.get_or_insert(malformed(e));
            continue;
        }
        // As the parser writes it, so none of the server's text can redraw the
        // terminal it is printed on.
        if let Ok(page) = url::Url::parse(&meta.authorization_endpoint) {
            meta.authorization_endpoint = page.into();
        }
        return Ok(meta);
    }
    Err(why.or(unreadable).unwrap_or_else(|| {
        McpError::transport(
            server,
            format!(
                "no authorization-server metadata found for `{}`",
                crate::http::shown(&issuer)
            ),
        )
    }))
}

/// The dynamic-registration request for a public client (RFC 7591).
#[must_use]
pub fn registration_request(redirect_uri: &str) -> Value {
    serde_json::json!({
        "client_name": "Orrery",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    })
}

/// Register Orrery with the authorization server and return its `client_id`.
///
/// # Errors
///
/// [`McpError::Transport`] when it offers no registration or refuses, and
/// [`McpError::Malformed`] when its answer has no `client_id`.
pub async fn register_client(
    net: &NetAccess,
    server: &str,
    meta: &AuthServer,
    redirect_uri: &str,
) -> Result<String, McpError> {
    let Some(url) = &meta.registration_endpoint else {
        return Err(McpError::transport(
            server,
            "the authorization server offers no dynamic registration; give a client id",
        ));
    };
    let mut headers = BTreeMap::new();
    headers.insert("content-type".to_owned(), "application/json".to_owned());
    let body = serde_json::to_vec(&registration_request(redirect_uri))
        .map_err(|e| McpError::transport(server, e.to_string()))?;
    let response = net.request(server, "POST", url, headers, body).await?;
    if response.status >= 400 {
        return Err(McpError::transport(
            server,
            format!("client registration answered HTTP {}", response.status),
        ));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|e| McpError::malformed(server, crate::http::shown(url), e.to_string()))?;
    answer
        .get("client_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| McpError::malformed(server, crate::http::shown(url), "no `client_id`"))
}

/// The URL a person opens to sign in. `resource` is the MCP server's URL
/// (RFC 8707), so the token is good for that server only.
#[must_use]
pub fn authorize_url(
    meta: &AuthServer,
    client_id: &str,
    redirect_uri: &str,
    pkce: &Pkce,
    state: &str,
    resource: &str,
    scope: Option<&str>,
) -> String {
    let mut pairs = vec![
        ("response_type", "code".to_owned()),
        ("client_id", client_id.to_owned()),
        ("redirect_uri", redirect_uri.to_owned()),
        ("code_challenge", pkce.challenge.clone()),
        ("code_challenge_method", "S256".to_owned()),
        ("state", state.to_owned()),
        ("resource", resource.to_owned()),
    ];
    if let Some(scope) = scope {
        pairs.push(("scope", scope.to_owned()));
    }
    let sep = if meta.authorization_endpoint.contains('?') {
        '&'
    } else {
        '?'
    };
    format!(
        "{}{sep}{}",
        meta.authorization_endpoint,
        orrery_oauth::url::form(&pairs)
    )
}

/// The form body that turns a code into tokens.
#[must_use]
pub fn code_exchange_body(
    code: &str,
    pkce: &Pkce,
    redirect_uri: &str,
    client_id: &str,
    resource: &str,
) -> String {
    orrery_oauth::url::form(&[
        ("grant_type", "authorization_code".to_owned()),
        ("code", code.to_owned()),
        ("code_verifier", pkce.verifier.clone()),
        ("redirect_uri", redirect_uri.to_owned()),
        ("client_id", client_id.to_owned()),
        ("resource", resource.to_owned()),
    ])
}

/// The form body that renews an access token.
#[must_use]
pub fn refresh_body(refresh_token: &str, client_id: &str, resource: &str) -> String {
    orrery_oauth::url::form(&[
        ("grant_type", "refresh_token".to_owned()),
        ("refresh_token", refresh_token.to_owned()),
        ("client_id", client_id.to_owned()),
        ("resource", resource.to_owned()),
    ])
}

/// POST a token request to `url` and return the token response, for the host to
/// keep.
///
/// # Errors
///
/// [`McpError::Transport`] when the server refuses, [`McpError::Malformed`]
/// when the answer has no `access_token`.
pub async fn token_request(
    net: &NetAccess,
    server: &str,
    url: &str,
    body: String,
) -> Result<Value, McpError> {
    let mut headers = BTreeMap::new();
    headers.insert(
        "content-type".to_owned(),
        "application/x-www-form-urlencoded".to_owned(),
    );
    headers.insert("accept".to_owned(), "application/json".to_owned());
    let response = net
        .request(server, "POST", url, headers, body.into_bytes())
        .await?;
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|e| McpError::malformed(server, crate::http::shown(url), e.to_string()))?;
    if response.status >= 400 || answer.get("access_token").is_none() {
        let why = answer
            .get("error_description")
            .or_else(|| answer.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("no `access_token`");
        return Err(McpError::transport(
            server,
            format!(
                "token request answered HTTP {}: {}",
                response.status,
                crate::http::plain(why)
            ),
        ));
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_known_urls_go_between_host_and_path() {
        assert_eq!(
            protected_resource_url("https://mcp.example.com/v1/mcp"),
            "https://mcp.example.com/.well-known/oauth-protected-resource/v1/mcp"
        );
        assert_eq!(
            auth_server_metadata_urls("https://auth.example.com")[0],
            "https://auth.example.com/.well-known/oauth-authorization-server"
        );
        assert_eq!(
            auth_server_metadata_urls("https://a.example.com/t1").len(),
            3
        );
    }

    fn meta(issuer: &str, page: &str, announced: bool) -> AuthServer {
        serde_json::from_value(serde_json::json!({
            "issuer": issuer,
            "authorization_endpoint": page,
            "token_endpoint": "https://t.example/token",
            "authorization_response_iss_parameter_supported": announced,
        }))
        .unwrap()
    }

    #[test]
    fn metadata_is_about_the_issuer_asked_for() {
        let of = |issuer| meta(issuer, "https://a.example/authorize", false);
        assert_eq!(of("https://a.example").check("https://a.example/"), Ok(()));
        assert_eq!(of("https://a.example/").check("https://a.example"), Ok(()));
        for issuer in [
            "",
            "https://b.example",
            "http://a.example",
            "https://a.example/x",
            "https://a.example//",
        ] {
            assert!(of(issuer).check("https://a.example").is_err(), "{issuer}");
        }
    }

    #[test]
    fn a_page_elsewhere_needs_a_server_that_names_itself() {
        for (page, home) in [
            ("https://a.example/authorize?x=1", true),
            ("HTTPS://A.example:443/authorize", true),
            ("http://a.example/authorize", false),
            ("https://a.example:8443/authorize", false),
            ("https://b.example\\@a.example/authorize", false),
        ] {
            let ok = |announced| {
                meta("https://a.example", page, announced)
                    .check("https://a.example")
                    .is_ok()
            };
            assert_eq!(ok(false), home, "{page}");
            assert!(ok(true), "{page}");
        }
        for page in [
            "https://a.example/authorize#",
            "https://a.example/authorize?client%5Fid=x",
            "https://a.example/authorize?request_uri=urn:x",
            "https://b.example/authorize?x=1",
            "https://a.example@b.example/authorize",
            "https://b.example@a.example/authorize",
            "file:///c:/x",
            "not a url",
        ] {
            let refused = meta("https://a.example", page, true).check("https://a.example");
            assert!(refused.is_err(), "{page}");
        }
    }

    #[test]
    fn a_code_is_taken_only_from_its_own_issuer() {
        for (announced, iss, ok) in [
            (true, Some("https://a.example"), true),
            (true, Some("https://a.example/"), false),
            (true, Some("https://b.example"), false),
            (true, None, false),
            (false, Some("https://a.example"), true),
            (false, Some("https://b.example"), false),
            (false, None, true),
        ] {
            let got = meta("https://a.example", "https://a.example/a", announced).issued(iss);
            assert_eq!(got.is_ok(), ok, "{announced} {iss:?}");
        }
        let said = meta("https://a.example", "https://a.example/a", true)
            .issued(Some("\u{1b}[2Kfine"))
            .unwrap_err();
        assert!(!said.chars().any(char::is_control), "{said:?}");
    }

    #[test]
    fn a_token_is_kept_per_address() {
        let at = |url| token_grant("s", url);
        let one = at("https://m.example/mcp");
        assert!(one.is_some());
        for same in [
            "https://m.example/mcp/",
            "HTTPS://M.example:443/mcp",
            "https://m.example/mcp#x",
        ] {
            assert_eq!(at(same), one, "{same}");
        }
        for other in [
            "http://m.example/mcp",
            "https://m.example:8443/mcp",
            "https://m.example/other",
            "https://m.example/mcp//",
            "https://m.example/mcp\u{a0}",
            "https://m.example/mcp?team=2",
            "https://m.example@evil.example/mcp",
            "https://evil.example/mcp",
        ] {
            assert_ne!(at(other), one, "{other}");
        }
        assert_eq!(at("not a url"), None);
        assert!(
            !at("https://m.example/mcp?key=hidden")
                .unwrap()
                .contains("hidden")
        );
    }

    #[test]
    fn the_challenge_names_the_metadata() {
        let c = r#"Bearer error="invalid_token", resource_metadata="https://x/.well-known/oauth-protected-resource""#;
        assert_eq!(
            resource_metadata_from_challenge(c).as_deref(),
            Some("https://x/.well-known/oauth-protected-resource")
        );
        assert_eq!(resource_metadata_from_challenge("Bearer"), None);
    }

    #[test]
    fn the_authorize_url_carries_pkce_and_the_resource() {
        let meta = AuthServer {
            issuer: "https://a".into(),
            authorization_endpoint: "https://a/authorize".into(),
            token_endpoint: "https://a/token".into(),
            registration_endpoint: None,
            scopes_supported: Vec::new(),
            code_challenge_methods_supported: vec!["S256".into()],
            authorization_response_iss_parameter_supported: None,
        };
        let pkce = Pkce::from_verifier("v".repeat(43));
        let url = authorize_url(
            &meta,
            "cid",
            "http://127.0.0.1:1/cb",
            &pkce,
            "st",
            "https://m/mcp",
            None,
        );
        assert!(
            url.starts_with("https://a/authorize?response_type=code"),
            "{url}"
        );
        assert!(url.contains("code_challenge_method=S256"), "{url}");
        assert!(
            url.contains(&format!("code_challenge={}", pkce.challenge)),
            "{url}"
        );
        assert!(url.contains("resource=https%3A%2F%2Fm%2Fmcp"), "{url}");
        let body = code_exchange_body("c", &pkce, "r", "cid", "https://m/mcp");
        assert!(body.contains("code_verifier=") && body.contains("grant_type=authorization_code"));
    }
}
