//! Finding `claude`, and reading `claude auth status`. The login is Claude
//! Code's: this never reads, stores, forwards or refreshes a credential, and it
//! keeps nothing but the method (decision 0114 §2). Never an email.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::{BrokerError, BrokerFacade, SpawnRequest};
use orrery_platform::{Os, Shell};
use orrery_proto::{Surface, SurfaceKind};
use orrery_provider::{AuthCtx, AuthMethod, AuthState, ProviderAuth, ProviderError};
use serde_json::Value;

use crate::launch;

/// How long the status check may take.
const STATUS_MS: u64 = 20_000;

/// What the person runs to log in.
pub const LOGIN_COMMAND: &str = "claude auth login";
/// What the consent screen warns of.
pub const LOGIN_WARNING: &str = "Not made or supported by Anthropic. A Claude Code update can break it, and Anthropic can change how this use is billed.";
/// The consent screen's last line.
pub const LOGIN_FOOT: &str = "If a response draws on usage credits, Orrery stops and tells you.";

/// What `/model` shows beside a group that is not logged in.
pub const NOT_LOGGED_IN_SHORT: &str = "not logged in · run claude auth login";
/// What `/model` shows beside a group whose program is missing.
pub const NOT_FOUND_SHORT: &str = "Claude Code not found · /providers";
/// What a turn says when it is not logged in.
pub const NOT_LOGGED_IN: &str = "Not logged in to Claude Code. Run `claude auth login` in any terminal, then send your message again.";
/// What a turn says when the program is missing.
pub const NOT_FOUND: &str = "Claude Code is not on this machine's search path. Install it from https://code.claude.com/docs, log in with `claude auth login`, or set `providers.claude-code.command`.";

/// The way in, as it is listed.
const METHODS: &[AuthMethod] = &[AuthMethod::new(
    "claude-code",
    "Your Claude Code login",
    "external",
    &[],
)];

/// `command`, else the search path. A name with no folder is searched for.
#[must_use]
pub fn find(command: Option<&str>) -> Option<PathBuf> {
    let name = command.map_or("claude", str::trim);
    let path = Path::new(name);
    if path.components().count() > 1 {
        return candidates(path).into_iter().find(|p| p.is_file());
    }
    let dirs = std::env::var_os("PATH")?;
    std::env::split_paths(&dirs)
        .flat_map(|dir| candidates(&dir.join(name)))
        .find(|p| p.is_file())
}

fn candidates(base: &Path) -> Vec<PathBuf> {
    <Os as Shell>::exe_extensions()
        .into_iter()
        .map(|ext| {
            let mut text = base.as_os_str().to_owned();
            text.push(ext);
            PathBuf::from(text)
        })
        .collect()
}

/// Where the login stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// No `claude` to ask.
    Missing,
    /// `claude` answered: not logged in.
    LoggedOut,
    /// `claude` answered: logged in, this way.
    LoggedIn {
        /// `authMethod`, in words.
        method: String,
        /// `loginExpiresAt`, in Unix seconds.
        expires_at: Option<u64>,
    },
}

/// A refusal says how to allow it; anything else is the transport.
fn from_broker(e: BrokerError) -> ProviderError {
    match e {
        BrokerError::Denied { reason, .. } => ProviderError::Auth(format!(
            "Orrery may not start `claude` ({reason}): allow `spawn(*)` under [permissions.\"ext:claude-code\"]"
        )),
        other => ProviderError::Connection(other.to_string()),
    }
}

/// The broker runs `claude --version`, so a denied grant stops the route (decision
/// 0114 §8). `claude auth status` then runs here, on the live process's
/// environment: a broker's child inherits the host's, where `ANTHROPIC_API_KEY`
/// would read as logged in when the live process is not.
///
/// # Errors
///
/// The broker refused, or `claude` printed what this build cannot read.
pub async fn status(
    broker: &Arc<dyn BrokerFacade>,
    command: Option<&str>,
) -> Result<(Status, Option<PathBuf>), ProviderError> {
    let Some(program) = find(command) else {
        return Ok((Status::Missing, None));
    };
    let mut req = launch::brokered(&program, &["--version"]);
    req.timeout_ms = Some(STATUS_MS);
    req.output_bytes = Some(4 * 1024);
    broker.spawn(req).await.map_err(from_broker)?;
    let cwd = workspace(broker).await?;
    let args = ["auth".to_owned(), "status".to_owned()];
    let out = tokio::time::timeout(
        std::time::Duration::from_millis(STATUS_MS),
        launch::command(&program, &args, &cwd)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| ProviderError::Timeout {
        elapsed_ms: STATUS_MS,
    })?
    .map_err(|e| ProviderError::Connection(format!("`claude auth status` did not run: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok((read_status(out.status.code(), &text)?, Some(program)))
}

/// What `claude auth status` printed: JSON, exit 0 when logged in, 1 when not.
///
/// # Errors
///
/// It is not that shape.
pub fn read_status(code: Option<i32>, stdout: &str) -> Result<Status, ProviderError> {
    let value: Value = serde_json::from_str(stdout.trim()).map_err(|e| {
        ProviderError::BadRequest(format!(
            "`claude auth status` printed something this build cannot read ({e}): update Orrery, or use another provider"
        ))
    })?;
    if code != Some(0) || value["loggedIn"] != Value::Bool(true) {
        return Ok(Status::LoggedOut);
    }
    let method = match value["authMethod"].as_str().unwrap_or_default() {
        "claude.ai" | "oauth_token" | "subscription" => "a Claude subscription".to_owned(),
        "api_key" => "an API key".to_owned(),
        "" => "Claude Code".to_owned(),
        other => other.to_owned(),
    };
    let expires_at = value["loginExpiresAt"]
        .as_u64()
        .map(|t| if t > 100_000_000_000 { t / 1000 } else { t });
    Ok(Status::LoggedIn { method, expires_at })
}

/// The program, once the login is good.
///
/// # Errors
///
/// [`ProviderError::Auth`] with the fix: missing, logged out, or refused.
pub async fn ready(
    broker: &Arc<dyn BrokerFacade>,
    command: Option<&str>,
) -> Result<PathBuf, ProviderError> {
    match status(broker, command).await? {
        (Status::LoggedIn { .. }, Some(program)) => Ok(program),
        (Status::LoggedOut, _) => Err(ProviderError::Auth(NOT_LOGGED_IN.to_owned())),
        _ => Err(ProviderError::Auth(NOT_FOUND.to_owned())),
    }
}

/// The folder the broker runs things in: the session's workspace, which a
/// provider is not told and which `claude`'s environment note names.
///
/// shortcut: one brokered `cd`/`pwd` per fresh process; upgrade when a provider
/// stream is given its workspace.
///
/// # Errors
///
/// The broker refused.
pub async fn workspace(broker: &Arc<dyn BrokerFacade>) -> Result<PathBuf, ProviderError> {
    let line = if cfg!(windows) { "cd" } else { "pwd" };
    let out = broker
        .spawn(SpawnRequest::shell(line))
        .await
        .map_err(from_broker)?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if text.is_empty() {
        return Err(ProviderError::Connection(
            "the broker named no workspace".to_owned(),
        ));
    }
    Ok(PathBuf::from(text))
}

/// [`ProviderAuth`] over `claude auth status`.
///
/// Only a caller holding the provider itself reaches this: over the wire the
/// host runs the declared login command's flow, reading the same status
/// through `models`.
pub struct ClaudeAuth {
    broker: Option<Arc<dyn BrokerFacade>>,
    command: Option<String>,
}

impl ClaudeAuth {
    /// Over this broker, for this `command` setting.
    #[must_use]
    pub fn new(broker: Option<Arc<dyn BrokerFacade>>, command: Option<String>) -> Self {
        Self { broker, command }
    }
}

#[async_trait]
impl ProviderAuth for ClaudeAuth {
    fn methods(&self) -> &[AuthMethod] {
        METHODS
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        let Some(broker) = &self.broker else {
            return Err(ProviderError::Auth(crate::NEEDS_BROKER.to_owned()));
        };
        Ok(match status(broker, self.command.as_deref()).await?.0 {
            Status::Missing => AuthState::NeedsLogin {
                reason: NOT_FOUND.to_owned(),
            },
            Status::LoggedOut => AuthState::NeedsLogin {
                reason: NOT_LOGGED_IN.to_owned(),
            },
            Status::LoggedIn { method, expires_at } => AuthState::Ready {
                account: Some(method),
                expires_at,
            },
        })
    }

    async fn login(&self, ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        ctx.notify(Surface::new(SurfaceKind::Text {
            value: "Run this in any terminal, then come back: claude auth login".to_owned(),
            style: None,
        }))
        .await;
        self.state().await
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        self.state().await
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        Err(ProviderError::Auth(
            "Orrery does not hold this login: run `claude auth logout`".to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logged_out_is_exit_one() {
        let out = r#"{"loggedIn":false,"authMethod":"none","apiProvider":"firstParty","loginExpiresAt":null}"#;
        assert_eq!(read_status(Some(1), out).unwrap(), Status::LoggedOut);
    }

    #[test]
    fn logged_in_shows_the_method_and_never_an_email() {
        let out = r#"{"loggedIn":true,"authMethod":"claude.ai","email":"a@b.c","loginExpiresAt":1900000000000}"#;
        let status = read_status(Some(0), out).unwrap();
        assert_eq!(
            status,
            Status::LoggedIn {
                method: "a Claude subscription".to_owned(),
                expires_at: Some(1_900_000_000),
            }
        );
        assert!(!format!("{status:?}").contains("a@b.c"));
    }

    #[test]
    fn a_status_it_cannot_read_says_so() {
        let e = read_status(Some(0), "not json").unwrap_err().to_string();
        assert!(e.contains("cannot read"), "{e}");
    }
}
