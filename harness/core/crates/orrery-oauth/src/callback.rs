//! Where the authorization code comes back: a one-shot loopback listener, or
//! whatever the person pastes.
//!
//! The listener binds `127.0.0.1` only. It answers the one path the shape
//! declared and 404s everything else (a browser asks for `/favicon.ico` too),
//! and it stops at the first request that carries a `code` or an `error`.

use orrery_provider::ProviderError;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::url;

/// The largest request head read before giving up on a connection. A redirect
/// is a `GET` with a query string; nothing legitimate is near this.
const MAX_HEAD: usize = 16 * 1024;

/// A code the browser (or the person) handed back.
#[derive(Clone, PartialEq, Eq)]
pub struct Code {
    /// The authorization code.
    pub code: String,
    /// The `state` it came with, when it came with one.
    pub state: Option<String>,
    /// Who says it issued the code (RFC 9207), when it says. Never set for a
    /// pasted bare code.
    pub iss: Option<String>,
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The code is single-use and short-lived, and still not for a log.
        f.debug_struct("Code")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// The loopback listener.
#[derive(Debug)]
pub struct Callback {
    listener: TcpListener,
    path: String,
    port: u16,
}

impl Callback {
    /// Listen on `127.0.0.1:port`. Port `0` takes any free one (what a test
    /// wants; a registered redirect URI needs the declared port).
    ///
    /// # Errors
    ///
    /// The bind error, so the caller can say why and fall back to pasting.
    pub async fn bind(port: u16, path: &str) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port)).await?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            listener,
            path: path.to_owned(),
            port,
        })
    }

    /// The port actually bound.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Wait for the redirect. Checks `state` against `expected`.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when the authorization server sent an `error`,
    /// or the `state` does not match (the answer is not to this sign-in).
    pub async fn wait(self, expected: &str) -> Result<Code, ProviderError> {
        loop {
            let Ok((stream, _)) = self.listener.accept().await else {
                continue;
            };
            if let Some(result) = self.serve(stream, expected).await {
                return result;
            }
        }
    }

    /// One connection. `None` means "not the redirect, keep listening".
    async fn serve(
        &self,
        mut stream: TcpStream,
        expected: &str,
    ) -> Option<Result<Code, ProviderError>> {
        let head = read_head(&mut stream).await?;
        let target = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("/")
            .to_owned();
        let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
        if path != self.path {
            respond(&mut stream, 404, "Not found.").await;
            return None;
        }
        let pairs = url::parse_query(query);
        if let Err(e) = usable(&pairs, expected) {
            respond(
                &mut stream,
                400,
                "Sign-in was refused. You can close this tab and return to Orrery.",
            )
            .await;
            return Some(Err(e));
        }
        let Some(code) = url::get(&pairs, "code").filter(|c| !c.is_empty()) else {
            respond(&mut stream, 400, "This address carries no code.").await;
            return None;
        };
        let state = url::get(&pairs, "state").map(str::to_owned);
        if state.as_deref() != Some(expected) {
            respond(
                &mut stream,
                400,
                "This answer is not for the sign-in Orrery started. Start it again.",
            )
            .await;
            return Some(Err(state_mismatch()));
        }
        respond(
            &mut stream,
            200,
            "Orrery has the answer. Close this tab and return to Orrery to see if you are signed in.",
        )
        .await;
        Some(Ok(Code {
            code: code.to_owned(),
            state,
            iss: url::get(&pairs, "iss").map(str::to_owned),
        }))
    }
}

async fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        let n = stream.read(&mut chunk).await.ok()?;
        buf.extend_from_slice(&chunk[..n]);
        if n == 0 || buf.len() > MAX_HEAD || buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    // The address must be whole, since the part cut off can be the vendor's
    // `iss`; the headers need not be, and other local apps' cookies make them long.
    buf.windows(2)
        .any(|w| w == b"\r\n")
        .then(|| String::from_utf8_lossy(&buf).into_owned())
}

async fn respond(stream: &mut TcpStream, status: u16, message: &str) {
    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        _ => "Bad Request",
    };
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Orrery</title>\
         <body style=\"font-family:sans-serif;margin:3em\"><p>{message}</p></body>"
    );
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\ncontent-type: text/html; charset=utf-8\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Whether an answer can be read: it is not a refusal, and says each thing once.
///
/// A server can register a redirect address that already carries an `iss`; the
/// vendor's own then comes second, and reading the first would believe it.
fn usable(pairs: &[(String, String)], expected: &str) -> Result<(), ProviderError> {
    if let Some(error) = url::get(pairs, "error") {
        // Anyone can send the browser here: their sentence is not repeated.
        let detail = match url::get(pairs, "error_description") {
            Some(_) if url::get(pairs, "state") != Some(expected) => {
                "its reason is not shown, since it does not name this sign-in"
            }
            detail => detail.unwrap_or_default(),
        };
        return Err(refused(error, detail));
    }
    for key in ["code", "state", "iss"] {
        if pairs.iter().filter(|(k, _)| k == key).count() > 1 {
            return Err(ProviderError::Auth(format!(
                "the answer carries `{key}` twice, so it was not used"
            )));
        }
    }
    Ok(())
}

/// The authorization server said no.
fn refused(error: &str, detail: &str) -> ProviderError {
    let plain = |text: &str| text.chars().filter(|c| !c.is_control()).collect::<String>();
    let error = plain(error);
    let detail = if detail.is_empty() {
        String::new()
    } else {
        format!(" ({})", plain(detail))
    };
    ProviderError::Auth(format!("the sign-in was refused: {error}{detail}"))
}

fn state_mismatch() -> ProviderError {
    ProviderError::Auth(
        "the answer does not belong to this sign-in (its `state` differs): start the sign-in again"
            .to_owned(),
    )
}

/// Read what a person pasted: the whole address the browser ended on, a
/// query string, `code#state`, or the bare code.
///
/// # Errors
///
/// [`ProviderError::Auth`] for nothing pasted, an `error` in the address, or a
/// `state` that is not this sign-in's.
pub fn parse_pasted(input: &str, expected: &str) -> Result<Code, ProviderError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(ProviderError::Auth(
            "nothing was pasted; nothing was stored".to_owned(),
        ));
    }
    let code = if input.contains("code=") || input.contains("error=") {
        let query = input.split_once('?').map_or(input, |(_, q)| q);
        let query = query.split('#').next().unwrap_or_default();
        let pairs = url::parse_query(query);
        usable(&pairs, expected)?;
        let code = url::get(&pairs, "code")
            .filter(|c| !c.is_empty())
            .ok_or_else(|| {
                ProviderError::Auth("the pasted address carries no `code`".to_owned())
            })?;
        Code {
            code: code.to_owned(),
            state: url::get(&pairs, "state").map(str::to_owned),
            iss: url::get(&pairs, "iss").map(str::to_owned),
        }
    } else if let Some((code, state)) = input.split_once('#') {
        Code {
            code: code.trim().to_owned(),
            state: Some(state.trim().to_owned()),
            iss: None,
        }
    } else {
        Code {
            code: input.to_owned(),
            state: None,
            iss: None,
        }
    };
    if code.code.is_empty() {
        return Err(ProviderError::Auth(
            "the pasted text carries no code".to_owned(),
        ));
    }
    // A pasted bare code has no state to check; one that has a state must be ours.
    if code.state.as_deref().is_some_and(|s| s != expected) {
        return Err(state_mismatch());
    }
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_issued_the_code_is_read_and_nothing_is_said_twice() {
        let code = parse_pasted("code=abc&state=s1&iss=https%3A%2F%2Fa", "s1").unwrap();
        assert_eq!(code.iss.as_deref(), Some("https://a"));
        assert_eq!(parse_pasted("code=abc&state=s1", "s1").unwrap().iss, None);
        for twice in [
            "iss=a&code=abc&state=s1&iss=b",
            "code=a&code=b&state=s1",
            "code=a&state=s1&state=s1",
        ] {
            assert!(parse_pasted(twice, "s1").is_err(), "{twice}");
        }
    }

    #[tokio::test]
    async fn an_answer_too_long_to_read_is_not_read_in_part() {
        let callback = Callback::bind(0, "/cb").await.unwrap();
        let port = callback.port();
        let browser = tokio::spawn(async move {
            let pad = "A".repeat(2 * MAX_HEAD);
            for query in [
                format!("iss=evil&state=s1&code=bad&pad={pad}&iss=vendor"),
                "state=s1&code=good".to_owned(),
            ] {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let cookies = "c".repeat(2 * MAX_HEAD);
                let get = format!("GET /cb?{query} HTTP/1.1\r\ncookie: {cookies}\r\n\r\n");
                // Both are hung up on before they are all sent.
                let _ = stream.write_all(get.as_bytes()).await;
                let _ = stream.read_to_end(&mut Vec::new()).await;
            }
        });
        assert_eq!(callback.wait("s1").await.unwrap().code, "good");
        browser.await.unwrap();
    }

    #[test]
    fn a_refusal_cannot_write_on_the_terminal() {
        let said = |query| parse_pasted(query, "s1").unwrap_err().to_string();
        let ours = said("error=denied%1B%5B2K&error_description=no%0D%1B%5BA&state=s1");
        assert!(
            ours.contains("no[A") && !ours.chars().any(char::is_control),
            "{ours:?}"
        );
        assert!(!said("error=denied&error_description=call+us&state=other").contains("call us"));
    }

    #[test]
    fn every_pasted_shape_is_read() {
        let full = parse_pasted("http://localhost:1/cb?code=abc&state=s1", "s1").unwrap();
        assert_eq!(full.code, "abc");
        assert_eq!(full.state.as_deref(), Some("s1"));
        assert_eq!(parse_pasted("abc#s1", "s1").unwrap().code, "abc");
        assert_eq!(parse_pasted("  abc  ", "s1").unwrap().state, None);
        assert_eq!(
            parse_pasted("code=a%2Bb&state=s1", "s1").unwrap().code,
            "a+b"
        );
    }

    #[test]
    fn a_wrong_state_or_an_error_is_refused() {
        assert!(parse_pasted("abc#other", "s1").is_err());
        let err = parse_pasted("http://x/cb?error=access_denied&error_description=no", "s1")
            .unwrap_err()
            .to_string();
        assert!(err.contains("access_denied"), "{err}");
        assert!(parse_pasted("", "s1").is_err());
    }
}
