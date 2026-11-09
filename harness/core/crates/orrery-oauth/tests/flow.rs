//! The whole flow against a fake authorization server on loopback.
//!
//! No network: the "token endpoint" is a `TcpListener` in this process, and
//! the "browser" is a task that reads the authorize URL the flow showed and
//! requests the redirect URI the way a browser would after approval.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::creds::{CredStore, MemoryCredStore};
use orrery_oauth::url::{get, parse_query};
use orrery_oauth::{OAuthAuth, OAuthClient, OAuthShape, TokenBody, TokenRecord, pkce};
use orrery_proto::{Surface, SurfaceKind, TextStyle};
use orrery_provider::{AuthCtx, AuthMethod, AuthState, ProviderAuth, ProviderError};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

const METHOD: AuthMethod = AuthMethod::oauth("oauth", "Sign in with your OAuth client");

/// One request the fake token endpoint saw.
#[derive(Clone, Debug)]
struct Seen {
    content_type: String,
    body: String,
}

impl Seen {
    /// The body as pairs, whichever encoding it came in.
    fn fields(&self) -> Vec<(String, String)> {
        if self.content_type.contains("json") {
            let v: Value = serde_json::from_str(&self.body).expect("a JSON body");
            v.as_object()
                .expect("an object")
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                .collect()
        } else {
            parse_query(&self.body)
        }
    }
}

/// A token endpoint answering `answer` to every request, recording each.
async fn token_server(answer: Value) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}/token", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let (head, body) = read_request(&mut s).await;
            let content_type = head
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-type")
                        .then(|| v.trim().to_owned())
                })
                .unwrap_or_default();
            log.lock().await.push(Seen { content_type, body });
            let status = if answer.get("error").is_some() {
                400
            } else {
                200
            };
            let text = answer.to_string();
            let _ = s
                .write_all(
                    format!(
                        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                        text.len()
                    )
                    .as_bytes(),
                )
                .await;
        }
    });
    (url, seen)
}

async fn read_request(s: &mut TcpStream) -> (String, String) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = s.read(&mut chunk).await.expect("read");
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&buf).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let len = head
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            if body.len() >= len {
                return (head.to_owned(), body.to_owned());
            }
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let (h, b) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    (h.to_owned(), b.to_owned())
}

/// A browser's `GET`, raw. Returns the status line.
async fn browser_get(url: &str) -> String {
    let rest = url.strip_prefix("http://").expect("http");
    let (host, path) = rest.split_once('/').expect("a path");
    let port = host.rsplit(':').next().expect("a port");
    let mut s = TcpStream::connect(("127.0.0.1", port.parse::<u16>().expect("port")))
        .await
        .expect("connect");
    s.write_all(format!("GET /{path} HTTP/1.1\r\nhost: {host}\r\n\r\n").as_bytes())
        .await
        .expect("write");
    let mut out = String::new();
    let _ = s.read_to_string(&mut out).await;
    out.lines().next().unwrap_or_default().to_owned()
}

/// How the fake person behaves.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Person {
    /// Approves in the browser; never answers the paste form.
    Browser,
    /// Approves in the browser; the driver cannot ask at all.
    BrowserNoPrompt,
    /// Denies in the browser.
    Denies,
    /// Pastes `code#state`; the browser never reaches the listener.
    Pastes,
    /// Does nothing.
    Idle,
}

struct Ctx {
    person: Person,
    url: Mutex<Option<String>>,
    shown: tokio::sync::Notify,
}

impl Ctx {
    fn new(person: Person) -> Arc<Self> {
        Arc::new(Self {
            person,
            url: Mutex::new(None),
            shown: tokio::sync::Notify::new(),
        })
    }

    async fn authorize_url(&self) -> String {
        loop {
            if let Some(u) = self.url.lock().await.clone() {
                return u;
            }
            self.shown.notified().await;
        }
    }
}

fn code_url(surface: &Surface) -> Option<String> {
    let SurfaceKind::Stack { children, .. } = &surface.kind else {
        return None;
    };
    children.iter().find_map(|c| match &c.kind {
        SurfaceKind::Text {
            value,
            style: Some(TextStyle::Code),
        } => Some(value.clone()),
        _ => None,
    })
}

#[async_trait]
impl AuthCtx for Ctx {
    async fn ask(&self, _surface: Surface) -> Result<Value, ProviderError> {
        match self.person {
            Person::Pastes => {
                let url = self.authorize_url().await;
                let q = parse_query(url.split_once('?').expect("a query").1);
                let state = get(&q, "state").expect("a state").to_owned();
                Ok(json!({ "redirect": format!("pasted-code#{state}") }))
            }
            Person::BrowserNoPrompt => Err(ProviderError::Auth("nobody to ask".into())),
            _ => std::future::pending().await,
        }
    }

    async fn notify(&self, surface: Surface) {
        let url = code_url(&surface).expect("the authorize URL is shown as code");
        *self.url.lock().await = Some(url.clone());
        self.shown.notify_waiters();
        let person = self.person;
        if matches!(
            person,
            Person::Browser | Person::BrowserNoPrompt | Person::Denies
        ) {
            tokio::spawn(async move {
                let q = parse_query(url.split_once('?').expect("a query").1);
                let redirect = get(&q, "redirect_uri").expect("a redirect").to_owned();
                let state = get(&q, "state").expect("a state").to_owned();
                // A browser asks for a favicon too; the listener must shrug it off.
                let origin = redirect.rsplit_once('/').expect("a path").0.to_owned();
                let _ = browser_get(&format!("{origin}/favicon.ico")).await;
                let target = if person == Person::Denies {
                    format!("{redirect}?error=access_denied&error_description=nope&state={state}")
                } else {
                    format!("{redirect}?code=browser-code&state={state}")
                };
                let _ = browser_get(&target).await;
            });
        }
    }
}

fn shape(token_url: &str, body: TokenBody) -> OAuthShape {
    OAuthShape::new(
        "https://auth.example.test/authorize",
        token_url,
        &["a:read", "a:write"],
        0,
        "/callback",
        body,
    )
}

fn auth(token_url: &str, body: TokenBody, store: Arc<dyn CredStore>) -> OAuthAuth {
    OAuthAuth::new(
        METHOD,
        shape(token_url, body).with_state_in_exchange(),
        OAuthClient::new("my-own-client"),
        store,
        "prov",
    )
    .with_timeout(Duration::from_secs(10))
}

fn tokens() -> Value {
    json!({"access_token": "at-1", "refresh_token": "rt-1", "expires_in": 3600})
}

#[tokio::test]
async fn the_browser_callback_signs_in_and_the_record_is_stored() {
    let (token_url, seen) = token_server(tokens()).await;
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    let auth = auth(&token_url, TokenBody::Json, Arc::clone(&store));
    let ctx = Ctx::new(Person::Browser);

    let state = auth.login(ctx.as_ref()).await.expect("signed in");
    assert!(matches!(state, AuthState::Ready { .. }), "{state:?}");

    // The authorize URL: PKCE S256, our client, the declared scopes.
    let url = ctx.authorize_url().await;
    assert!(
        url.starts_with("https://auth.example.test/authorize?"),
        "{url}"
    );
    let q = parse_query(url.split_once('?').expect("query").1);
    assert_eq!(get(&q, "client_id"), Some("my-own-client"));
    assert_eq!(get(&q, "response_type"), Some("code"));
    assert_eq!(get(&q, "code_challenge_method"), Some("S256"));
    assert_eq!(get(&q, "scope"), Some("a:read a:write"));

    // The exchange: JSON, the code the browser brought, the matching verifier.
    let seen = seen.lock().await.clone();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].content_type.contains("application/json"));
    let f = seen[0].fields();
    assert_eq!(get(&f, "grant_type"), Some("authorization_code"));
    assert_eq!(get(&f, "code"), Some("browser-code"));
    assert_eq!(get(&f, "client_id"), Some("my-own-client"));
    assert_eq!(get(&f, "redirect_uri"), get(&q, "redirect_uri"));
    assert_eq!(get(&f, "state"), get(&q, "state"));
    let verifier = get(&f, "code_verifier").expect("a verifier");
    assert_eq!(
        Some(pkce::challenge(verifier).as_str()),
        get(&q, "code_challenge"),
        "the verifier is the one the challenge was made from"
    );

    // One value, under `<grant>.oauth`.
    let stored = store.get("prov.oauth").await.unwrap().expect("stored");
    let record = TokenRecord::from_json(&stored, "prov").unwrap();
    assert_eq!(record.access, "at-1");
    assert_eq!(record.refresh.as_deref(), Some("rt-1"));
    assert_eq!(auth.access_token().await.unwrap(), "at-1");
}

#[tokio::test]
async fn a_pasted_code_signs_in_with_a_form_body() {
    let (token_url, seen) = token_server(tokens()).await;
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    let auth = OAuthAuth::new(
        METHOD,
        shape(&token_url, TokenBody::Form),
        OAuthClient::new("my-own-client"),
        Arc::clone(&store),
        "prov",
    );
    let ctx = Ctx::new(Person::Pastes);
    auth.login(ctx.as_ref()).await.expect("signed in");

    let seen = seen.lock().await.clone();
    assert!(seen[0].content_type.contains("x-www-form-urlencoded"));
    let f = seen[0].fields();
    assert_eq!(get(&f, "code"), Some("pasted-code"));
    assert_eq!(
        get(&f, "state"),
        None,
        "state is sent only when the shape says so"
    );
    assert!(store.get("prov.oauth").await.unwrap().is_some());
}

#[tokio::test]
async fn a_driver_that_cannot_ask_still_gets_the_browser_answer() {
    let (token_url, _) = token_server(tokens()).await;
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    let auth = auth(&token_url, TokenBody::Json, store);
    let state = auth
        .login(Ctx::new(Person::BrowserNoPrompt).as_ref())
        .await
        .expect("signed in");
    assert!(matches!(state, AuthState::Ready { .. }));
}

#[tokio::test]
async fn a_denial_and_a_timeout_fail_with_what_to_do() {
    let (token_url, seen) = token_server(tokens()).await;
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    let denied = auth(&token_url, TokenBody::Json, Arc::clone(&store))
        .login(Ctx::new(Person::Denies).as_ref())
        .await
        .expect_err("denied");
    assert!(denied.to_string().contains("access_denied"), "{denied}");

    let idle = auth(&token_url, TokenBody::Json, Arc::clone(&store))
        .with_timeout(Duration::from_millis(200))
        .login(Ctx::new(Person::Idle).as_ref())
        .await
        .expect_err("timed out");
    let idle = idle.to_string();
    assert!(
        idle.contains("timed out") && idle.contains("/providers prov"),
        "{idle}"
    );
    assert!(seen.lock().await.is_empty(), "nothing was exchanged");
    assert!(store.get("prov.oauth").await.unwrap().is_none());
}

#[tokio::test]
async fn without_a_client_id_the_method_is_listed_and_says_what_to_set() {
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    let auth = OAuthAuth::new(
        METHOD,
        shape("http://127.0.0.1:9/token", TokenBody::Json),
        OAuthClient::default(),
        store,
        "prov",
    );
    assert_eq!(auth.methods(), &[METHOD]);
    let err = auth
        .login(Ctx::new(Person::Idle).as_ref())
        .await
        .expect_err("no client id")
        .to_string();
    assert!(
        err.contains("oauthClientId") && err.contains("[providers.prov]"),
        "{err}"
    );
    let AuthState::NeedsLogin { reason } = auth.state().await.unwrap() else {
        panic!("needs login");
    };
    assert!(reason.contains("oauthClientId"), "{reason}");
}

fn at(ms: u64) -> orrery_oauth::Clock {
    Arc::new(move || ms)
}

async fn seeded(expires_ms: u64) -> Arc<dyn CredStore> {
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    let record = TokenRecord {
        access: "old".into(),
        refresh: Some("rt-0".into()),
        expires_ms,
        issuer: None,
    };
    store
        .put("prov.oauth", &record.to_json().unwrap())
        .await
        .unwrap();
    store
}

#[tokio::test]
async fn a_token_with_under_five_minutes_left_is_refreshed_once() {
    let now = 1_000_000_000;
    let (token_url, seen) = token_server(json!({"access_token": "new", "expires_in": 3600})).await;

    // Ten minutes left: used as is.
    let fresh = auth(&token_url, TokenBody::Form, seeded(now + 600_000).await).with_clock(at(now));
    assert_eq!(fresh.access_token().await.unwrap(), "old");
    assert!(seen.lock().await.is_empty());

    // Four minutes left: renewed, once, even with three passes asking at once.
    let store = seeded(now + 240_000).await;
    let stale = Arc::new(auth(&token_url, TokenBody::Form, Arc::clone(&store)).with_clock(at(now)));
    let (a, b, c) = tokio::join!(
        stale.access_token(),
        stale.access_token(),
        stale.access_token()
    );
    assert_eq!(
        (a.unwrap(), b.unwrap(), c.unwrap()),
        ("new".into(), "new".into(), "new".into())
    );
    let seen = seen.lock().await.clone();
    assert_eq!(seen.len(), 1, "one refresh for three passes");
    let f = seen[0].fields();
    assert_eq!(get(&f, "grant_type"), Some("refresh_token"));
    assert_eq!(get(&f, "refresh_token"), Some("rt-0"));
    assert_eq!(get(&f, "client_id"), Some("my-own-client"));

    let record =
        TokenRecord::from_json(&store.get("prov.oauth").await.unwrap().unwrap(), "prov").unwrap();
    assert_eq!(record.access, "new");
    assert_eq!(
        record.refresh.as_deref(),
        Some("rt-0"),
        "the refresh token is kept"
    );
    assert_eq!(record.expires_ms, now + 3_600_000);
}

#[tokio::test]
async fn a_refused_refresh_says_sign_in_again_and_logout_forgets() {
    let (token_url, _) = token_server(json!({"error": "invalid_grant"})).await;
    let store = seeded(1).await;
    let auth = auth(&token_url, TokenBody::Json, Arc::clone(&store)).with_clock(at(10_000));
    let err = auth.access_token().await.expect_err("refused").to_string();
    assert!(
        err.contains("invalid_grant") && err.contains("/providers prov"),
        "{err}"
    );
    // Expired but refreshable still reads as usable; the request is what renews.
    assert!(matches!(
        auth.state().await.unwrap(),
        AuthState::Ready { .. }
    ));

    auth.logout().await.unwrap();
    assert!(store.get("prov.oauth").await.unwrap().is_none());
    assert!(matches!(
        auth.state().await.unwrap(),
        AuthState::NeedsLogin { .. }
    ));
}

/// Another `orrery` renewed first, so this one's refresh token was already
/// spent and the issuer refuses it: the token the other one stored is used,
/// and nobody is asked to sign in again.
#[tokio::test]
async fn a_refresh_lost_to_another_process_uses_its_token() {
    /// Hands out the stale record until the renewal has been tried, then the
    /// one the other process saved.
    struct Raced {
        inner: MemoryCredStore,
        reads: std::sync::atomic::AtomicUsize,
    }
    #[async_trait]
    impl CredStore for Raced {
        async fn get(&self, grant: &str) -> orrery_ext_api::BrokerResult<Option<String>> {
            if self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 2 {
                let theirs = TokenRecord {
                    access: "theirs".into(),
                    refresh: Some("rt-1".into()),
                    expires_ms: 10_000 + 3_600_000,
                    issuer: None,
                };
                self.inner.put(grant, &theirs.to_json().unwrap()).await?;
            }
            self.inner.get(grant).await
        }
        async fn put(&self, grant: &str, secret: &str) -> orrery_ext_api::BrokerResult<()> {
            self.inner.put(grant, secret).await
        }
        async fn clear(&self, grant: &str) -> orrery_ext_api::BrokerResult<()> {
            self.inner.clear(grant).await
        }
    }
    let (token_url, _) = token_server(json!({"error": "invalid_grant"})).await;
    let inner = MemoryCredStore::default();
    let stale = TokenRecord {
        access: "old".into(),
        refresh: Some("rt-0".into()),
        expires_ms: 1,
        issuer: None,
    };
    inner
        .put("prov.oauth", &stale.to_json().unwrap())
        .await
        .unwrap();
    let store: Arc<dyn CredStore> = Arc::new(Raced {
        inner,
        reads: std::sync::atomic::AtomicUsize::new(0),
    });
    let auth = auth(&token_url, TokenBody::Json, store).with_clock(at(10_000));
    assert_eq!(auth.access_token().await.unwrap(), "theirs");
}
