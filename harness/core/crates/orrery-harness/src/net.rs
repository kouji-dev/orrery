//! The transport the broker dials with (decision 0066 open question 1, (b)):
//! the host makes every outgoing request, so an extension never holds a socket.
//!
//! `reqwest` on the workspace's rustls + ring stack, installed here rather than
//! by reqwest so the desktop app and the harness link one crypto provider. Proxies come
//! from `HTTPS_PROXY` / `HTTP_PROXY` / `NO_PROXY`, which reqwest reads itself.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt as _;
use orrery_broker::{BrokerError, NetResponse, NetStream, NetTransport};

/// How long a connection may take to open.
const CONNECT: Duration = Duration::from_secs(30);
/// How long a body may go quiet. A model thinking before its first token is
/// the longest honest silence; anything past this is a dead connection.
const IDLE: Duration = Duration::from_secs(300);

/// The production transport.
#[derive(Debug, Clone)]
pub struct HttpTransport {
    client: reqwest::Client,
}

impl HttpTransport {
    /// A client with the workspace's TLS, connect and idle timeouts.
    ///
    /// # Errors
    ///
    /// When the TLS stack cannot be set up.
    pub fn new() -> Result<Self, BrokerError> {
        static CRYPTO: std::sync::Once = std::sync::Once::new();
        // Failing means another crate installed it first, which is the outcome
        // wanted anyway.
        CRYPTO.call_once(|| {
            let _ = rustls::crypto::ring::default_provider().install_default();
        });
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT)
            .read_timeout(IDLE)
            .redirect(same_origin_redirects())
            .build()
            .map_err(|e| failed(&e))?;
        Ok(Self { client })
    }

    /// The transport as the broker holds it, or none when TLS cannot start:
    /// the broker then refuses the network by name instead of the harness
    /// failing to build.
    #[must_use]
    pub fn installed() -> Option<Arc<dyn NetTransport>> {
        match Self::new() {
            Ok(t) => Some(Arc::new(t)),
            Err(e) => {
                tracing::warn!(target: "orrery.net", error = %e, "no network transport");
                None
            }
        }
    }

    /// A GET of at most `ceiling` bytes: `(status, body, truncated)`, or why
    /// not (a JSON surface's feed, fetched by the node for the app).
    ///
    /// # Errors
    ///
    /// The request could not be made, in words without its query.
    pub async fn get(
        &self,
        url: &str,
        headers: &BTreeMap<String, String>,
        ceiling: u64,
    ) -> Result<(u16, Vec<u8>, bool), String> {
        let r = NetTransport::send(self, "GET", url, headers, &[], ceiling)
            .await
            .map_err(|e| e.to_string())?;
        Ok((r.status, r.body, r.truncated))
    }

    async fn open(
        &self,
        method: &str,
        url: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
    ) -> Result<reqwest::Response, BrokerError> {
        let method =
            reqwest::Method::from_bytes(method.as_bytes()).map_err(|_| BrokerError::Io {
                path: url.into(),
                source: std::io::Error::other(format!("`{method}` is not an HTTP method")),
            })?;
        let mut request = self.client.request(method, url).body(body.to_vec());
        for (name, value) in headers {
            request = request.header(name, value);
        }
        request.send().await.map_err(|e| failed(&e))
    }
}

/// Follow a redirect only within the origin that was checked: a key header
/// such as `x-api-key` is not one reqwest drops, so a hop to another host
/// would carry it there unchecked. Another origin's `Location` comes back
/// to the caller as the 3xx it is.
fn same_origin_redirects() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        let first = attempt.previous().first().map(reqwest::Url::origin);
        if attempt.previous().len() >= 10 {
            attempt.error("more than 10 redirects")
        } else if first == Some(attempt.url().origin()) {
            attempt.follow()
        } else {
            attempt.stop()
        }
    })
}

fn failed(e: &reqwest::Error) -> BrokerError {
    // The query can hold a `"$VAR"` a provider's setup put there, so neither
    // the path nor the message carries it.
    let (path, message) = match e.url() {
        Some(url) => {
            let mut bare = url.clone();
            bare.set_query(None);
            (
                bare.to_string(),
                e.to_string().replace(url.as_str(), bare.as_str()),
            )
        }
        None => (String::new(), e.to_string()),
    };
    BrokerError::Io {
        path: path.into(),
        source: std::io::Error::other(message),
    }
}

fn headers_of(response: &reqwest::Response) -> BTreeMap<String, String> {
    response
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_owned(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect()
}

#[async_trait]
impl NetTransport for HttpTransport {
    async fn send(
        &self,
        method: &str,
        url: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
        ceiling: u64,
    ) -> Result<NetResponse, BrokerError> {
        let mut answer = self.stream(method, url, headers, body).await?;
        let mut out = Vec::new();
        let mut truncated = false;
        while let Some(chunk) = answer.body.next().await {
            out.extend_from_slice(&chunk?);
            if out.len() as u64 > ceiling {
                out.truncate(usize::try_from(ceiling).unwrap_or(usize::MAX));
                truncated = true;
                break;
            }
        }
        Ok(NetResponse {
            status: answer.status,
            headers: answer.headers,
            body: out,
            truncated,
        })
    }

    async fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
    ) -> Result<NetStream, BrokerError> {
        let response = self.open(method, url, headers, body).await?;
        Ok(NetStream {
            status: response.status().as_u16(),
            headers: headers_of(&response),
            body: Box::pin(
                response
                    .bytes_stream()
                    .map(|chunk| chunk.map(|b| b.to_vec()).map_err(|e| failed(&e))),
            ),
        })
    }
}
