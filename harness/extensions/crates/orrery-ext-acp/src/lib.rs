//! Other agents in Orrery: an ACP agent is a provider of kind `agent`
//! (decision 0126, plan 51 part B).
//!
//! Orrery is the ACP client here. One agent process per session: the first
//! request starts it (`initialize`, `session/new`), each later one sends only
//! the person's new input (`session/prompt`). One [`Provider::stream`] is the
//! agent's whole turn: its own model, its own tools, its own context. What it
//! says streams back as text and reasoning; what it does with its own tools
//! streams back as [`ModelEvent::AgentCall`] rows, drawn and never run here.
//!
//! What it hands to Orrery runs under Orrery's rules: a permission request is
//! asked of the person (`person/ask`), and `fs/read_text_file` and
//! `fs/write_text_file` go through the broker with this extension's grants.
//!
//! # One program, one package per agent
//!
//! `orrery install acp:<id>` writes a package for the agent: a copy of this
//! program, `agent.json` (how to start the agent), and an `orrery.toml` whose
//! `[provides] providers` is the agent's id. Started from there,
//! [`Acp::beside_exe`] reads both and serves that one provider.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod client;
pub mod map;
pub mod options;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use orrery_ext_api::def::{Endpoint, ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::{BrokerFacade, CallCtx, HostError, NativeExtension, ToolDef};
use orrery_provider::{
    AuthCtx, AuthMethod, AuthState, Capabilities, HeuristicCounter, ModelEvent, ModelRequest,
    Provider, ProviderAuth, ProviderError, TokenCounter,
};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// The manifest of the bare program, before any agent is installed with it.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The file beside the program that names the agent it serves.
pub const SPEC_FILE: &str = "agent.json";

/// The ACP version this speaks.
pub const PROTOCOL_VERSION: u64 = 1;

/// An agent's own process does its work: Orrery sends it no tools, and its
/// window is its own.
const CAPABILITIES: Capabilities = Capabilities {
    tools: false,
    images: true,
    cache: false,
    max_context: 1_000_000,
    max_output: 1_000_000,
};

/// How to start one agent: what `orrery install acp:<id>` wrote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSpec {
    /// The provider id: the registry's id.
    pub id: String,
    /// What a person calls it: `Claude Agent`, `Pi`.
    pub title: String,
    /// The program: `npx`, `uvx`, or a path.
    pub command: String,
    /// Its arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Environment it needs.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// This program, as the loader sees it.
#[derive(Clone, Debug)]
pub struct Acp {
    spec: Option<AgentSpec>,
    manifest: &'static str,
}

impl Acp {
    /// The agent named by `agent.json` beside this executable, with the
    /// package's own `orrery.toml`; without them, the bare `acp` extension.
    #[must_use]
    pub fn beside_exe() -> Self {
        // The host starts a process extension in its package folder; a
        // dev-linked one may run from a copy elsewhere, so the folder wins.
        let here = std::env::current_dir().unwrap_or_default();
        if here.join(SPEC_FILE).is_file() {
            return Self::in_dir(&here);
        }
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        Self::in_dir(&dir)
    }

    /// As [`Acp::beside_exe`], from `dir`.
    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        let spec = std::fs::read_to_string(dir.join(SPEC_FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<AgentSpec>(&text).ok());
        let manifest = spec
            .as_ref()
            .and_then(|_| std::fs::read_to_string(dir.join("orrery.toml")).ok())
            .map_or(MANIFEST, |m| &*Box::leak(m.into_boxed_str()));
        Self { spec, manifest }
    }

    /// One agent, with the manifest that provides it.
    #[must_use]
    pub fn with_spec(spec: AgentSpec, manifest: &'static str) -> Self {
        Self {
            spec: Some(spec),
            manifest,
        }
    }
}

#[async_trait]
impl NativeExtension for Acp {
    fn manifest(&self) -> &str {
        self.manifest
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-acp/orrery.toml"
    }

    /// None: an agent's tools are its own.
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn providers(&self) -> Vec<ProviderDef> {
        self.spec.iter().cloned().map(def).collect()
    }

    async fn call(
        &self,
        tool: &str,
        _input: serde_json::Value,
        _ctx: &CallCtx,
    ) -> Result<orrery_proto::Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: orrery_proto::ExtId::new("acp").expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

/// The provider an installed agent contributes.
#[must_use]
pub fn def(spec: AgentSpec) -> ProviderDef {
    let spec = Arc::new(spec);
    let built = Arc::clone(&spec);
    ProviderDef::new(
        spec.id.clone(),
        spec.title.clone(),
        Arc::new(move |_settings: &ProviderSettings, ctx: &ProviderCtx| {
            Ok(Arc::new(AgentProvider::new(Arc::clone(&built), ctx.broker())) as Arc<dyn Provider>)
        }),
    )
    // The agent picks its own model: `<id>:default` keeps it.
    .with_form("default")
    .with_endpoint(Endpoint::Fixed(format!(
        "the {} program ({})",
        spec.title,
        program_line(&spec)
    )))
    .with_capabilities(CAPABILITIES)
}

/// `npx -y pi-acp@0.0.34`, for messages.
#[must_use]
pub fn program_line(spec: &AgentSpec) -> String {
    std::iter::once(spec.command.as_str())
        .chain(spec.args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// One installed agent as a provider.
pub struct AgentProvider {
    spec: Arc<AgentSpec>,
    broker: Option<Arc<dyn BrokerFacade>>,
}

impl AgentProvider {
    /// For `spec`, over `broker` (none in a unit test: files and the
    /// workspace are then refused).
    #[must_use]
    pub fn new(spec: Arc<AgentSpec>, broker: Option<Arc<dyn BrokerFacade>>) -> Self {
        Self { spec, broker }
    }
}

type Events = mpsc::Sender<Result<ModelEvent, ProviderError>>;

impl Provider for AgentProvider {
    fn id(&self) -> &str {
        &self.spec.id
    }

    fn capabilities(&self) -> &Capabilities {
        &CAPABILITIES
    }

    /// One whole turn of the agent. Cancelling sends `session/cancel`; the
    /// agent's process is kept for the next turn.
    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let (tx, rx) = mpsc::channel(64);
        let (spec, broker) = (Arc::clone(&self.spec), self.broker.clone());
        tokio::spawn(async move {
            if let Err(e) = client::turn(spec, broker, req, cancel, &tx).await {
                let _ = tx.send(Err(e)).await;
            }
        });
        Box::pin(futures_util::stream::unfold(rx, |mut rx| async move {
            rx.recv().await.map(|item| (item, rx))
        }))
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        Arc::new(HeuristicCounter::new())
    }

    /// Orrery holds no credential: the agent signs in its own way, and a
    /// turn that needs it says how (plan 51 B6).
    fn auth(&self) -> Arc<dyn ProviderAuth> {
        Arc::new(OwnSignIn)
    }

    /// `default` (the agent's own choice), then the models the agent offers:
    /// what its last session said, else what a short-lived one says.
    fn models(&self) -> orrery_provider::ModelList {
        let spec = Arc::clone(&self.spec);
        Box::pin(async move {
            let mut all = vec![orrery_provider::ModelInfo {
                id: "default".to_owned(),
                label: Some("the agent's own choice".to_owned()),
                context_window: None,
                max_output: None,
            }];
            all.extend(client::models(&spec).await?);
            Ok(Some(all))
        })
    }
}

/// Where a bare program name is found on `PATH`, with the platform's
/// executable extensions (`npx.cmd` on Windows).
#[must_use]
pub fn find(command: &str) -> Option<PathBuf> {
    use orrery_platform::{Os, Shell};
    let candidates = |base: &Path| -> Vec<PathBuf> {
        <Os as Shell>::exe_extensions()
            .into_iter()
            .map(|ext| {
                let mut text = base.as_os_str().to_owned();
                text.push(ext);
                PathBuf::from(text)
            })
            .collect()
    };
    let path = Path::new(command.trim());
    if path.components().count() > 1 {
        // Relative to the package folder the host starts this program in,
        // made absolute: the agent itself starts in the session's folder.
        let base = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(path)
        };
        return candidates(&base).into_iter().find(|p| p.is_file());
    }
    let dirs = std::env::var_os("PATH")?;
    std::env::split_paths(&dirs)
        .flat_map(|dir| candidates(&dir.join(path)))
        .find(|p| p.is_file())
}

/// An agent keeps its own login; Orrery holds nothing for it.
#[derive(Debug, Default, Clone, Copy)]
pub struct OwnSignIn;

#[async_trait]
impl ProviderAuth for OwnSignIn {
    fn methods(&self) -> &[AuthMethod] {
        &[]
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }

    async fn login(&self, _ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        Ok(())
    }
}
