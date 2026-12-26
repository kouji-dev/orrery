//! Who may attach to a node: its key pair, the tokens it issues, and the rule.
//!
//! # The rule (platform plan 01, harness decision 0044)
//!
//! - A client that presents a token is held to it, wherever it connects
//!   from: a token the node did not sign is refused.
//! - A client on this machine with no token is let in. That is the local TUI
//!   (`orrery`, `orrery attach`), which has always reached its own kernel
//!   without ceremony. A named pipe is on this machine by construction; an
//!   HTTP request is when its peer is a loopback address.
//! - Anything else with no token is refused, and the refusal says how to get
//!   one: `orrery node token` on the node's machine.
//!
//! # Browsers are not the local user (security review H1)
//!
//! A page in a browser on this machine reaches loopback too, so a loopback
//! peer alone does not make a request the local user's. [`Peer::classify`]
//! applies three more checks before a socket listener counts a peer as local:
//!
//! - A request carrying `Origin` is a browser's. It is refused outright
//!   unless the origin is on `[node] allowed_origins` (default: none), and an
//!   allowed one is still held to a token: it is never local.
//! - A request carrying `Sec-Fetch-Site` (every current browser sends it, a
//!   navigation included) is never local either: no token, no entry.
//! - `Host` must name loopback (`127.0.0.1`, `[::1]`, `localhost`) or the
//!   address the listener is bound to; anything else (DNS rebinding) is
//!   never local.
//!
//! The local TUI, `orrery attach` and the desktop app's Rust side send none of these
//! headers and name the loopback address, so they keep coming in without a
//! token (harness decision 0045). A named pipe has no headers and is local
//! by construction.
//!
//! # The key and the token
//!
//! The node's identity is an Ed25519 key pair under `~/.orrery/node/`
//! (`node.key`, PKCS#8 in base64url, and `node.pub`), made the first time the
//! node needs it. A token is `orrery1.<claims>.<signature>`, both base64url:
//! the claims are JSON (`sub`, `iat`, `node`) and the signature is the node
//! key's over `orrery1.<claims>`. A token names the node that issued it, so
//! one node's token is refused by another.
//!
//! **Limitations, recorded rather than dressed up:** a token does not expire
//! and cannot be revoked one by one. Rotating the key (deleting `node.key`)
//! revokes every token at once. Expiry and revocation come with the relay
//! (platform plan 02), which is where a token first leaves this machine.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use orrery_platform::{Files, Os};
use ring::rand::SystemRandom;
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use serde::{Deserialize, Serialize};

/// The prefix every token this build issues starts with.
pub const TOKEN_PREFIX: &str = "orrery1";

/// How to get a token, said in every refusal.
pub const HOW_TO_GET_ONE: &str = "get one on the node's machine with `orrery node token --name <client>`, then pass it as `--token <token>` or `ORRERY_NODE_TOKEN`";

/// What a token says about its bearer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    /// Who it was issued to, as the person named it.
    pub sub: String,
    /// When, in Unix milliseconds.
    pub iat: u64,
    /// The node that signed it: its key's fingerprint.
    pub node: String,
}

/// Checks a token. The node's key implements it; a test can stand in.
pub trait Authenticator: Send + Sync + std::fmt::Debug {
    /// The claims, if the token is good.
    ///
    /// # Errors
    ///
    /// Why it is not, in words a refusal can quote.
    fn verify(&self, token: &str) -> Result<Claims, String>;
}

/// Apply the rule (module docs) to one connection.
///
/// `auth` is `None` for a listener built without a key (a test, or `serve`
/// before the node has one): it takes this machine's clients only, so
/// `--listen 0.0.0.0` never opens a session to the network. `local` is
/// whether the peer is on this machine.
///
/// # Errors
///
/// The refusal, naming how to get a token.
pub fn admit(
    auth: Option<&dyn Authenticator>,
    token: Option<&str>,
    local: bool,
) -> Result<(), String> {
    let Some(auth) = auth else {
        return if local {
            Ok(())
        } else {
            Err(format!(
                "refused: this listener has no node key, so it takes clients from its own machine only; to take this one, {HOW_TO_GET_ONE}, and restart it"
            ))
        };
    };
    match token.filter(|t| !t.is_empty()) {
        Some(token) => auth.verify(token).map(|_| ()).map_err(|why| {
            format!("refused: the token was not accepted ({why}); {HOW_TO_GET_ONE}")
        }),
        None if local => Ok(()),
        None => Err(format!(
            "refused: this node takes clients from other machines only with a token; {HOW_TO_GET_ONE}"
        )),
    }
}

/// Where a request on a socket listener came from, after the browser checks
/// (module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peer {
    /// This machine, and not a browser page: no token needed.
    Local,
    /// Anywhere else, an allowed browser origin included: a token or nothing.
    Remote,
}

impl Peer {
    /// Classify a request from `peer` with `headers`, on a listener bound to
    /// `bound`, with `allowed` the origins `[node] allowed_origins` lets in.
    ///
    /// # Errors
    ///
    /// The refusal (a `403`) when the request carries an `Origin` that is not
    /// allowed, naming the key that would allow it.
    pub fn classify(
        peer: std::net::SocketAddr,
        headers: &axum::http::HeaderMap,
        bound: Option<std::net::SocketAddr>,
        allowed: &[String],
    ) -> Result<Self, String> {
        let header = |name: &str| {
            headers
                .get(name)
                .map(|v| v.to_str().unwrap_or("<not text>").trim().to_owned())
        };
        let origin = header("origin");
        if let Some(origin) = &origin
            && !allowed
                .iter()
                .any(|a| a.trim_end_matches('/').eq_ignore_ascii_case(origin))
        {
            return Err(format!(
                "refused: a browser page (Origin `{origin}`) may not reach this node; to let it, add the origin to `node.allowed_origins` in config.toml and give the page a token ({HOW_TO_GET_ONE})"
            ));
        }
        let browser = origin.is_some() || header("sec-fetch-site").is_some();
        let host_ok = header("host").is_none_or(|h| host_is_local(&h, bound));
        Ok(if peer.ip().is_loopback() && !browser && host_ok {
            Self::Local
        } else {
            Self::Remote
        })
    }

    /// Whether this is [`Peer::Local`].
    #[must_use]
    pub fn is_local(self) -> bool {
        self == Self::Local
    }
}

/// Whether a `Host` header names loopback or the address the listener is
/// bound to. The port is not compared: loopback is loopback.
fn host_is_local(host: &str, bound: Option<std::net::SocketAddr>) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        host.rsplit_once(':').map_or(host, |(h, _)| h)
    };
    if name.eq_ignore_ascii_case("localhost") {
        return true;
    }
    match name.parse::<std::net::IpAddr>() {
        Ok(ip) => {
            ip.is_loopback() || bound.is_some_and(|b| !b.ip().is_unspecified() && b.ip() == ip)
        }
        Err(_) => false,
    }
}

/// A node's Ed25519 key pair.
pub struct NodeKey {
    pair: Ed25519KeyPair,
}

impl std::fmt::Debug for NodeKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeKey")
            .field("fingerprint", &self.fingerprint())
            .finish_non_exhaustive()
    }
}

/// Why a key could not be had.
#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    /// The file could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// Which file.
        path: PathBuf,
        /// What the system said.
        source: std::io::Error,
    },
    /// The file is not a key.
    #[error(
        "{path} is not an Ed25519 key ({why}); delete it to make a new one, which revokes every token issued so far"
    )]
    Malformed {
        /// Which file.
        path: PathBuf,
        /// What was wrong.
        why: String,
    },
    /// The system's random source failed.
    #[error("could not make a key: {0}")]
    Generate(String),
}

impl NodeKey {
    /// The private key's file in `dir`.
    #[must_use]
    pub fn key_file(dir: &Path) -> PathBuf {
        dir.join("node.key")
    }

    /// Make a new key pair, in memory.
    ///
    /// # Errors
    ///
    /// [`KeyError::Generate`] when the random source fails.
    pub fn generate() -> Result<Self, KeyError> {
        Self::generate_pkcs8().map(|(key, _)| key)
    }

    fn generate_pkcs8() -> Result<(Self, Vec<u8>), KeyError> {
        let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
            .map_err(|e| KeyError::Generate(e.to_string()))?;
        let bytes = doc.as_ref().to_vec();
        let pair =
            Ed25519KeyPair::from_pkcs8(&bytes).map_err(|e| KeyError::Generate(e.to_string()))?;
        Ok((Self { pair }, bytes))
    }

    /// The key in `dir`, made (with `node.pub` beside it) when there is none.
    ///
    /// # Errors
    ///
    /// [`KeyError`] when the file cannot be read or written, or is not a key.
    pub fn load_or_create(dir: &Path) -> Result<Self, KeyError> {
        let path = Self::key_file(dir);
        let io = |source| KeyError::Io {
            path: path.clone(),
            source,
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let malformed = |why: String| KeyError::Malformed {
                    path: path.clone(),
                    why,
                };
                let bytes = B64
                    .decode(text.trim())
                    .map_err(|e| malformed(e.to_string()))?;
                let pair =
                    Ed25519KeyPair::from_pkcs8(&bytes).map_err(|e| malformed(e.to_string()))?;
                Ok(Self { pair })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir_all(dir).map_err(io)?;
                let (key, pkcs8) = Self::generate_pkcs8()?;
                Os::create_private(&path, &B64.encode(pkcs8)).map_err(io)?;
                let public = dir.join("node.pub");
                std::fs::write(&public, B64.encode(key.public())).map_err(|source| {
                    KeyError::Io {
                        path: public.clone(),
                        source,
                    }
                })?;
                Ok(key)
            }
            Err(e) => Err(io(e)),
        }
    }

    /// The public half, raw.
    #[must_use]
    pub fn public(&self) -> Vec<u8> {
        self.pair.public_key().as_ref().to_vec()
    }

    /// A short name for this key: the first twelve characters of the public
    /// key in base64url. What a token's `node` claim carries.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        fingerprint_of(&self.public())
    }

    /// Issue a token to `name`.
    #[must_use]
    pub fn issue(&self, name: &str, now_ms: u64) -> String {
        let claims = Claims {
            sub: name.to_owned(),
            iat: now_ms,
            node: self.fingerprint(),
        };
        let body = B64.encode(serde_json::to_vec(&claims).unwrap_or_default());
        let signed = format!("{TOKEN_PREFIX}.{body}");
        let sig = B64.encode(self.pair.sign(signed.as_bytes()).as_ref());
        format!("{signed}.{sig}")
    }

    /// Sign `message` with the private half: how the node proves itself to
    /// the relay and to Orrery Cloud (`/node/auth`), harness decision 0045.
    #[must_use]
    pub fn sign(&self, message: &[u8]) -> Vec<u8> {
        self.pair.sign(message).as_ref().to_vec()
    }

    /// What checks this key's tokens; holds only the public half.
    #[must_use]
    pub fn verifier(&self) -> TokenVerifier {
        TokenVerifier {
            public: self.public(),
        }
    }
}

fn fingerprint_of(public: &[u8]) -> String {
    B64.encode(public).chars().take(12).collect()
}

/// Checks tokens against one node's public key.
#[derive(Clone, Debug)]
pub struct TokenVerifier {
    public: Vec<u8>,
}

impl Authenticator for TokenVerifier {
    fn verify(&self, token: &str) -> Result<Claims, String> {
        let mut parts = token.trim().splitn(3, '.');
        let (Some(prefix), Some(body), Some(sig)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err("not an orrery token".to_owned());
        };
        if prefix != TOKEN_PREFIX {
            return Err(format!("not an `{TOKEN_PREFIX}` token"));
        }
        let sig = B64
            .decode(sig)
            .map_err(|_| "its signature is not base64url".to_owned())?;
        UnparsedPublicKey::new(&ED25519, &self.public)
            .verify(format!("{prefix}.{body}").as_bytes(), &sig)
            .map_err(|_| "it was not signed by this node".to_owned())?;
        let claims: Claims = B64
            .decode(body)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(|| "its claims do not read".to_owned())?;
        if claims.node != fingerprint_of(&self.public) {
            return Err(format!("it was issued by node `{}`", claims.node));
        }
        Ok(claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_the_node_issued_is_accepted() {
        let key = NodeKey::generate().unwrap();
        let token = key.issue("phone", 1);
        let claims = key.verifier().verify(&token).unwrap();
        assert_eq!(claims.sub, "phone");
        assert_eq!(claims.node, key.fingerprint());
    }

    #[test]
    fn another_nodes_token_is_refused() {
        let ours = NodeKey::generate().unwrap();
        let theirs = NodeKey::generate().unwrap();
        let why = ours.verifier().verify(&theirs.issue("x", 1)).unwrap_err();
        assert!(why.contains("not signed by this node"), "{why}");
    }

    #[test]
    fn a_tampered_token_is_refused() {
        let key = NodeKey::generate().unwrap();
        let token = key.issue("x", 1);
        let forged = token.replacen(TOKEN_PREFIX, "orrery2", 1);
        assert!(key.verifier().verify(&forged).is_err());
        let mut chars: Vec<char> = token.chars().collect();
        let mid = TOKEN_PREFIX.len() + 3;
        chars[mid] = if chars[mid] == 'A' { 'B' } else { 'A' };
        let tampered: String = chars.into_iter().collect();
        assert!(key.verifier().verify(&tampered).is_err());
    }

    #[test]
    fn token_rule_local_without_one_remote_needs_one() {
        let key = NodeKey::generate().unwrap();
        let v = key.verifier();
        assert!(
            admit(Some(&v), None, true).is_ok(),
            "the local TUI needs no token"
        );
        let why = admit(Some(&v), None, false).unwrap_err();
        assert!(
            why.contains("orrery node token"),
            "the refusal says how to get one: {why}"
        );
        let why = admit(Some(&v), Some("nonsense"), true).unwrap_err();
        assert!(why.contains("orrery node token"), "{why}");
        assert!(admit(Some(&v), Some(&key.issue("c", 1)), false).is_ok());
        assert!(
            admit(None, None, true).is_ok(),
            "a listener with no key takes this machine's clients"
        );
        let why = admit(None, Some("anything"), false).unwrap_err();
        assert!(
            why.contains("no node key") && why.contains("orrery node token"),
            "a listener with no key refuses the network, with the fix: {why}"
        );
    }

    fn headers(pairs: &[(&'static str, &str)]) -> axum::http::HeaderMap {
        let mut h = axum::http::HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, v.parse().unwrap());
        }
        h
    }

    #[test]
    fn a_browser_on_loopback_is_not_the_local_user() {
        let lo: std::net::SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let far: std::net::SocketAddr = "10.0.0.2:5000".parse().unwrap();
        let none: &[String] = &[];
        let tui = headers(&[("host", "127.0.0.1:7420")]);
        assert_eq!(Peer::classify(lo, &tui, None, none), Ok(Peer::Local));
        assert_eq!(
            Peer::classify(lo, &headers(&[("host", "[::1]:1")]), None, none),
            Ok(Peer::Local)
        );
        assert_eq!(
            Peer::classify(lo, &headers(&[("host", "localhost")]), None, none),
            Ok(Peer::Local)
        );
        assert_eq!(Peer::classify(far, &tui, None, none), Ok(Peer::Remote));
        // A page on any site: refused, naming the key.
        let page = headers(&[
            ("host", "127.0.0.1:7420"),
            ("origin", "https://evil.example"),
        ]);
        let why = Peer::classify(lo, &page, None, none).unwrap_err();
        assert!(why.contains("node.allowed_origins"), "{why}");
        // Allowed: let past the listener, but held to a token.
        let allowed = vec!["https://evil.example/".to_owned()];
        assert_eq!(Peer::classify(lo, &page, None, &allowed), Ok(Peer::Remote));
        // A navigation carries no Origin, but Sec-Fetch-Site gives it away.
        let nav = headers(&[("host", "127.0.0.1:7420"), ("sec-fetch-site", "none")]);
        assert_eq!(Peer::classify(lo, &nav, None, none), Ok(Peer::Remote));
        // DNS rebinding: a loopback peer naming another host.
        let rebind = headers(&[("host", "attacker.example:7420")]);
        assert_eq!(Peer::classify(lo, &rebind, None, none), Ok(Peer::Remote));
        // The bound address counts; an unspecified bind does not widen it.
        let bound: std::net::SocketAddr = "192.168.1.5:7420".parse().unwrap();
        let named = headers(&[("host", "192.168.1.5:7420")]);
        assert_eq!(
            Peer::classify(lo, &named, Some(bound), none),
            Ok(Peer::Local)
        );
        let any: std::net::SocketAddr = "0.0.0.0:7420".parse().unwrap();
        assert_eq!(
            Peer::classify(lo, &named, Some(any), none),
            Ok(Peer::Remote)
        );
    }

    #[test]
    fn the_key_is_kept_on_disk_and_reused() {
        let dir = std::env::temp_dir().join(format!("orrery-node-key-{}", uuid::Uuid::new_v4()));
        let first = NodeKey::load_or_create(&dir).unwrap();
        let second = NodeKey::load_or_create(&dir).unwrap();
        assert_eq!(first.public(), second.public());
        assert!(dir.join("node.pub").is_file());
        let token = first.issue("c", 1);
        assert!(second.verifier().verify(&token).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
