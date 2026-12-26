//! One Docker container per session (platform decision 0006).
//!
//! [`Runner::start`] creates, for a session id:
//!
//! - a bridge network `orrery-<session>` of its own, its host interface
//!   `orr-<hash>` ([`bridge_name`], what the instance firewall matches):
//!   outbound allowed (decision 0008 §2), no route to another session's
//!   container. With `session.network = "trusted"` or a host list it has no
//!   route out, and the session's [`egress`] gate is the only way;
//! - the session container from the universal image (or this repo's cache
//!   layer), the workspace at `/work` (rw), the instance's package caches at
//!   `/caches/{pnpm,cargo-registry,m2,pip}` (ro by default), a hard memory
//!   limit with no swap, a CPU quota, a PID limit, a writable-layer size where
//!   the storage driver supports one, and **no Docker socket**;
//! - one sidecar per declared service, in the session container's network
//!   namespace (`--network container:<id>`), so `127.0.0.1:5432` is Postgres.
//!
//! Everything carries the label `orrery.session=<id>`, which is how
//! [`Runner::find`] rebuilds a handle after a node restart and how cleanup
//! finds what to remove.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use bollard::Docker;
use bollard::exec::StartExecResults;
use bollard::models::{
    ContainerConfig, ContainerCreateBody, EndpointSettings, ExecConfig, HostConfig, Mount,
    MountTypeEnum, NetworkConnectRequest, NetworkCreateRequest, PortBinding, ResourcesUlimits,
    RestartPolicy, RestartPolicyNameEnum,
};
use bollard::query_parameters::{
    CommitContainerOptionsBuilder, CreateContainerOptionsBuilder, CreateImageOptionsBuilder,
    InspectContainerOptions, InspectNetworkOptions, ListContainersOptionsBuilder,
    ListImagesOptionsBuilder, ListNetworksOptionsBuilder, LogsOptionsBuilder,
    RemoveContainerOptionsBuilder, RemoveImageOptionsBuilder, StartContainerOptions, StatsOptions,
    StopContainerOptionsBuilder,
};
use futures_util::StreamExt;
use serde::Serialize;

use crate::cache;
use crate::egress;
use crate::manifest::{EnvironmentManifest, Resources};
use orrery_config::session::NetworkPolicy;
use orrery_platform::{Os, Paths, Processes};

/// The universal image's repository.
pub const UNIVERSAL: &str = "ghcr.io/kouji-dev/orrery-universal";

/// Label: the session a container, network or cache image belongs to.
pub const LABEL_SESSION: &str = "orrery.session";
/// Label: `session` or `sidecar`.
pub const LABEL_ROLE: &str = "orrery.role";
/// Label: a sidecar's service name.
pub const LABEL_SERVICE: &str = "orrery.service";
/// Label: the base image a session started from.
pub const LABEL_BASE: &str = "orrery.base";
/// Label: the cache image this session's setup commits to.
pub const LABEL_CACHE: &str = "orrery.cache";
/// Label: `true` when the session started from its cache layer.
pub const LABEL_FROM_CACHE: &str = "orrery.from-cache";
/// Label: `true` when the writable-layer size was applied.
pub const LABEL_DISK_QUOTA: &str = "orrery.disk-quota";
/// Label: the session's `session.network` policy, as written.
pub const LABEL_NETWORK: &str = "orrery.network";

/// The package caches mounted under `/caches`.
pub const CACHES: &[&str] = &["pnpm", "cargo-registry", "m2", "pip"];

/// How long a cache commit may take before the runner gives up on it.
pub const COMMIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// How the runner is set up on this machine.
#[derive(Clone, Debug)]
pub struct RunnerConfig {
    /// The base image: `ghcr.io/kouji-dev/orrery-universal:2026.10`.
    pub image: String,
    /// The host directory holding the shared package caches
    /// (`<cache_root>/pnpm`, …). Created when missing.
    pub cache_root: PathBuf,
    /// Mount the caches read-write. Off by default (the image README's
    /// contract); see the README's open issues.
    pub writable_caches: bool,
    /// Pull an image that is not present.
    pub pull: bool,
    /// Extra labels on everything created (tests use one to clean up).
    pub labels: BTreeMap<String, String>,
    /// More bind mounts on every session container: the node mounts its own
    /// `orrery` binary read-only at `/opt/orrery` this way.
    pub mounts: Vec<ExtraMount>,
    /// Container ports published on the host's loopback, at a port Docker
    /// picks ([`Runner::host_port`] reads it back): how the node reaches the
    /// `orrery serve` inside.
    pub publish: Vec<u16>,
    /// More environment for every session container (`KEY=value`).
    pub env: Vec<String>,
    /// A host directory each session container gets its own subdirectory
    /// of (`<root>/<session>`), read-write at [`SESSION_STATE`]: where its
    /// `orrery serve` keeps the session store, so the node can replicate it
    /// (platform decision 0013). `None` mounts nothing.
    pub session_state: Option<PathBuf>,
    /// The program, as a path in the container, that is the egress gate when
    /// [`egress::GATE_ENV`] is set ([`egress::run`]): the node's own `orrery
    /// node run`. Empty: a filtered `session.network` is refused.
    pub gate: Vec<String>,
}

/// Where a session container's own state directory is mounted
/// ([`RunnerConfig::session_state`]).
pub const SESSION_STATE: &str = "/orrery-state";

/// One more bind mount on a session container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtraMount {
    /// On the host.
    pub source: PathBuf,
    /// In the container.
    pub target: String,
    /// Read-only (the default for anything the node lends a session).
    pub read_only: bool,
}

impl Default for RunnerConfig {
    fn default() -> Self {
        let home = Os::home().unwrap_or_else(|| PathBuf::from("."));
        Self {
            image: format!("{UNIVERSAL}:latest"),
            cache_root: std::env::var_os("ORRERY_HOME")
                .filter(|d| !d.is_empty())
                .map_or_else(|| home.join(".orrery"), PathBuf::from)
                .join("caches"),
            writable_caches: false,
            pull: true,
            labels: BTreeMap::new(),
            mounts: Vec::new(),
            publish: Vec::new(),
            env: Vec::new(),
            session_state: None,
            gate: Vec::new(),
        }
    }
}

/// Resource limits of one session container.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Limits {
    /// Hard memory limit, bytes. Swap is set equal: no swap.
    pub memory_bytes: i64,
    /// CPU quota in billionths of a CPU (`2_000_000_000` = 2 CPUs).
    pub nano_cpus: i64,
    /// Maximum processes.
    pub pids: i64,
    /// The session's share of disk (layer + workspace), bytes. Applied as the
    /// writable-layer size where the storage driver supports it; otherwise
    /// measured, not enforced (README, "Disk").
    pub disk_bytes: Option<i64>,
    /// `session.network`: what the session may reach (see
    /// [`Limits::from_config`]).
    pub network: NetworkPolicy,
}

impl Default for Limits {
    /// Decision 0009 §2 on a machine of unknown memory (the Medium row):
    /// 2 GiB, 2 CPUs, 4096 processes, 10 GiB of disk, network open. A node
    /// uses [`Limits::from_config`] instead.
    fn default() -> Self {
        Self {
            memory_bytes: 2 << 30,
            nano_cpus: 2_000_000_000,
            pids: 4096,
            disk_bytes: Some(10 << 30),
            network: NetworkPolicy::Open,
        }
    }
}

impl Limits {
    /// These limits with a repo's `[resources]` applied, each capped at `max`.
    /// A value that does not parse is ignored (the default stays).
    #[must_use]
    pub fn with(&self, r: &Resources, max: &Limits) -> Limits {
        let mut out = self.clone();
        if let Some(m) = r.memory.as_deref().and_then(parse_size) {
            out.memory_bytes = m.min(max.memory_bytes);
        }
        if let Some(c) = r.cpus.filter(|c| *c > 0.0) {
            #[allow(clippy::cast_possible_truncation)]
            let n = (c * 1e9) as i64;
            out.nano_cpus = n.min(max.nano_cpus);
        }
        if let Some(p) = r.pids.filter(|p| *p > 0) {
            out.pids = p.min(max.pids);
        }
        if let Some(d) = r.disk.as_deref().and_then(parse_size) {
            out.disk_bytes = Some(max.disk_bytes.map_or(d, |m| d.min(m)));
        }
        out
    }
}

/// `4g`, `512m`, `1.5G`, `1024k`, `2048` (bytes) → bytes.
#[must_use]
pub fn parse_size(s: &str) -> Option<i64> {
    let s = s.trim().to_ascii_lowercase();
    let s = s.trim_end_matches('b').trim_end_matches('i');
    let (num, mult) = match s.chars().last()? {
        'k' => (&s[..s.len() - 1], 1i64 << 10),
        'm' => (&s[..s.len() - 1], 1 << 20),
        'g' => (&s[..s.len() - 1], 1 << 30),
        't' => (&s[..s.len() - 1], 1 << 40),
        _ => (s, 1),
    };
    let n: f64 = num.trim().parse().ok()?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let v = (n * mult as f64) as i64;
    (v > 0).then_some(v)
}

/// A running (or hibernated) session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Container {
    /// The session id.
    pub session_id: String,
    /// Docker's container id.
    pub id: String,
    /// The container's name: `orrery-<session>`.
    pub name: String,
    /// The image it was created from (the cache layer or the base).
    pub image: String,
    /// The universal (or the manifest's) image under it.
    pub base_image: String,
    /// The session's network.
    pub network: String,
    /// Sidecars, by service name → container id.
    pub sidecars: BTreeMap<String, String>,
    /// Started from this repo's cache layer: setup has nothing to do.
    pub from_cache: bool,
    /// Where a successful setup is committed: `orrery-cache:<repo>-<lock>`.
    pub cache_image: String,
    /// Whether the writable-layer size limit was applied.
    pub disk_quota: bool,
}

/// Which stream a line came from.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// One line of a command's output, without its newline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OutputLine {
    /// Where it came from.
    pub stream: Stream,
    /// The text, lossily decoded.
    pub text: String,
}

/// One step of setup.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Step {
    /// The directory, relative to `/work`.
    pub dir: String,
    /// The command.
    pub cmd: String,
    /// Its exit code.
    pub exit_code: i64,
}

/// What setup did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SetupReport {
    /// Started from the cache layer: nothing ran.
    pub from_cache: bool,
    /// The steps run, in order; stops at the first failure.
    pub steps: Vec<Step>,
    /// Every step succeeded.
    pub ok: bool,
    /// The cache image committed after success.
    pub committed: Option<String>,
}

/// Whether a session's container exists and runs.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Running.
    Running,
    /// Created or stopped (hibernated).
    Stopped,
    /// Not there.
    Missing,
}

/// Why a runner call failed. Each message says what to do.
#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    /// The Docker daemon could not be reached or refused a call.
    #[error("docker: {context}: {source}\n  fix: is Docker running? `docker version` must answer")]
    Docker {
        /// What the runner was doing.
        context: String,
        /// The daemon's error.
        source: bollard::errors::Error,
    },
    /// The image is not present and pulling is off (or failed).
    #[error(
        "image {image} is not available: {detail}\n  fix: `docker pull {image}`, or build it from cloud/image"
    )]
    Image {
        /// The image.
        image: String,
        /// Why.
        detail: String,
    },
    /// The workspace does not exist.
    #[error("workspace {0} does not exist\n  fix: clone the repository there first")]
    Workspace(PathBuf),
    /// The session's limits cannot be applied as written; the message names
    /// the key and the fix.
    #[error("{0}")]
    Limits(String),
    /// The Kubernetes API refused a call or could not be reached.
    #[cfg(feature = "k8s")]
    #[error(
        "kubernetes: {context}: {source}
  fix: is the cluster reachable, and does the node's ServiceAccount hold the chart's Role? `kubectl auth can-i create pods -n <node.k8s.namespace>` must say yes"
    )]
    Kube {
        /// What the runner was doing.
        context: String,
        /// The API's error.
        source: Box<kube::Error>,
    },
    /// A session's pod did not come up or went away; the message says why
    /// and what to do.
    #[cfg(feature = "k8s")]
    #[error("{0}")]
    Pod(String),
}

pub(crate) type Result<T, E = RunnerError> = std::result::Result<T, E>;

pub(crate) fn ctx(
    context: impl Into<String>,
) -> impl FnOnce(bollard::errors::Error) -> RunnerError {
    let context = context.into();
    move |source| RunnerError::Docker { context, source }
}

fn is_not_found(e: &bollard::errors::Error) -> bool {
    matches!(
        e,
        bollard::errors::Error::DockerResponseServerError {
            status_code: 404,
            ..
        }
    )
}

fn is_storage_opt_unsupported(e: &bollard::errors::Error) -> bool {
    match e {
        bollard::errors::Error::DockerResponseServerError { message, .. } => {
            let m = message.to_ascii_lowercase();
            m.contains("storage-opt") || m.contains("storage opt") || m.contains("storageopt")
        }
        _ => false,
    }
}

/// The host interface of a session's bridge: `orr-` and 11 hex digits of the
/// network name's hash (Linux allows 15 bytes). The prefix is what the
/// instance firewall matches (`iptables -i orr+`, cloud-init's
/// `/etc/orrery/docker-user.sh`): Docker's own `br-<id>` names every bridge
/// alike. Stable per session, so a restart recreates the same interface.
#[must_use]
pub fn bridge_name(session_id: &str) -> String {
    let net = format!("orrery-{}", sanitize(session_id));
    let hex = blake3::hash(net.as_bytes()).to_hex();
    format!("orr-{}", &hex[..11])
}

/// Docker's driver option naming the bridge interface.
pub const BRIDGE_NAME_OPTION: &str = "com.docker.network.bridge.name";

/// A Docker name part: `[a-zA-Z0-9_.-]`, anything else becomes `-`.
#[must_use]
pub fn sanitize(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    s.trim_start_matches(['.', '-']).to_owned()
}

/// The session runner over one Docker daemon.
#[derive(Clone, Debug)]
pub struct Runner {
    docker: Docker,
    cfg: RunnerConfig,
}

impl Runner {
    /// Connect to the local daemon (the socket, or the named pipe on Windows).
    ///
    /// # Errors
    ///
    /// When no daemon address can be set up.
    pub fn connect(cfg: RunnerConfig) -> Result<Self> {
        let docker = Docker::connect_with_local_defaults().map_err(ctx("connect"))?;
        Ok(Self { docker, cfg })
    }

    /// Over an existing client.
    #[must_use]
    pub fn with_docker(docker: Docker, cfg: RunnerConfig) -> Self {
        Self { docker, cfg }
    }

    /// The configuration.
    #[must_use]
    pub fn config(&self) -> &RunnerConfig {
        &self.cfg
    }

    /// The Docker client, for calls this API does not wrap.
    #[must_use]
    pub fn docker(&self) -> &Docker {
        &self.docker
    }

    /// Check the daemon answers.
    ///
    /// # Errors
    ///
    /// When it does not.
    pub async fn ping(&self) -> Result<()> {
        self.docker.ping().await.map_err(ctx("ping"))?;
        Ok(())
    }

    fn labels(&self, session: &str, role: &str) -> HashMap<String, String> {
        let mut l: HashMap<String, String> = self.cfg.labels.clone().into_iter().collect();
        l.insert(LABEL_SESSION.to_owned(), session.to_owned());
        l.insert(LABEL_ROLE.to_owned(), role.to_owned());
        l
    }

    /// Whether an image is present locally.
    ///
    /// # Errors
    ///
    /// When the daemon fails for another reason than "not found".
    pub async fn has_image(&self, image: &str) -> Result<bool> {
        match self.docker.inspect_image(image).await {
            Ok(_) => Ok(true),
            Err(e) if is_not_found(&e) => Ok(false),
            Err(e) => Err(ctx(format!("inspect image {image}"))(e)),
        }
    }

    /// Make sure `image` is present, pulling it when allowed.
    ///
    /// # Errors
    ///
    /// When it is absent and cannot be pulled.
    pub async fn ensure_image(&self, image: &str) -> Result<()> {
        if self.has_image(image).await? {
            return Ok(());
        }
        if !self.cfg.pull {
            return Err(RunnerError::Image {
                image: image.to_owned(),
                detail: "not present, and pulling is off".to_owned(),
            });
        }
        let (repo, tag) = split_ref(image);
        let opts = CreateImageOptionsBuilder::new()
            .from_image(repo)
            .tag(tag)
            .build();
        let mut pull = self.docker.create_image(Some(opts), None, None);
        while let Some(step) = pull.next().await {
            step.map_err(|e| RunnerError::Image {
                image: image.to_owned(),
                detail: e.to_string(),
            })?;
        }
        Ok(())
    }

    /// The cache image a workspace + manifest maps to, and whether it exists.
    ///
    /// # Errors
    ///
    /// When the daemon fails.
    pub async fn cache_for(
        &self,
        workspace: &Path,
        manifest: &EnvironmentManifest,
    ) -> Result<(String, bool)> {
        let base = self.base_image(manifest);
        let image = cache::image_ref(
            &cache::repo_hash(&cache::repo_key(workspace)),
            &cache::lock_hash(workspace, manifest, &base),
        );
        let exists = self.has_image(&image).await?;
        Ok((image, exists))
    }

    fn base_image(&self, manifest: &EnvironmentManifest) -> String {
        manifest
            .image
            .clone()
            .unwrap_or_else(|| self.cfg.image.clone())
    }

    /// Start the session's container (and its sidecars). Starts from the
    /// repo's cache layer when one matches the lockfiles.
    ///
    /// # Errors
    ///
    /// When the workspace is missing, an image cannot be had, or Docker
    /// refuses a call. Whatever was created before the failure is removed.
    pub async fn start(
        &self,
        session_id: &str,
        workspace: &Path,
        manifest: &EnvironmentManifest,
        limits: &Limits,
    ) -> Result<Container> {
        if !workspace.is_dir() {
            return Err(RunnerError::Workspace(workspace.to_path_buf()));
        }
        let name = format!("orrery-{}", sanitize(session_id));
        let base = self.base_image(manifest);
        let (cache_image, cached) = self.cache_for(workspace, manifest).await?;
        let image = if cached {
            cache_image.clone()
        } else {
            base.clone()
        };
        let allow = egress::allowed(&limits.network);
        if limits.network == NetworkPolicy::None && !self.cfg.publish.is_empty() {
            return Err(RunnerError::Limits(
                "`session.network = \"none\"` leaves the model unreachable, so a node cannot run a session with it\n  fix: allow only its host, e.g. `session.network = [\"api.anthropic.com\"]`, or set \"trusted\"".to_owned(),
            ));
        }
        if allow.is_some() {
            if self.cfg.gate.is_empty() {
                return Err(RunnerError::Limits(format!(
                    "`session.network = \"{}\"` needs an egress gate, and this runner has none\n  fix: start the session through `orrery node`, or set `session.network = \"open\"`",
                    limits.network.as_key()
                )));
            }
            // Its container would take the gate's name.
            if let Some(svc) = manifest
                .services
                .iter()
                .find(|s| sanitize(&s.name) == egress::NAME)
            {
                return Err(RunnerError::Limits(format!(
                    "a service cannot be named `{}`: it is the egress gate's name\n  fix: rename it in .orrery/environment.toml",
                    svc.name
                )));
            }
        }
        let internal = allow.is_some() || limits.network == NetworkPolicy::None;
        self.ensure_image(&image).await?;

        // The session's own network: outbound yes when `open`, no other
        // session on it. Filtered, its only way out is its gate.
        let mut net_labels = self.labels(session_id, "network");
        net_labels.insert(LABEL_NETWORK.to_owned(), limits.network.as_key());
        let _ = self.docker.remove_network(&name).await;
        self.docker
            .create_network(NetworkCreateRequest {
                name: name.clone(),
                driver: Some("bridge".to_owned()),
                internal: Some(internal),
                labels: Some(net_labels),
                options: Some(HashMap::from([(
                    BRIDGE_NAME_OPTION.to_owned(),
                    bridge_name(session_id),
                )])),
                ..Default::default()
            })
            .await
            .map_err(ctx(format!("create network {name}")))?;

        let result = self
            .create_session_container(
                session_id,
                &name,
                workspace,
                &image,
                &base,
                &cache_image,
                cached,
                limits,
            )
            .await;
        let (id, disk_quota) = match result {
            Ok(v) => v,
            Err(e) => {
                let _ = self.docker.remove_network(&name).await;
                return Err(e);
            }
        };
        let mut container = Container {
            session_id: session_id.to_owned(),
            id,
            name: name.clone(),
            image,
            base_image: base,
            network: name,
            sidecars: BTreeMap::new(),
            from_cache: cached,
            cache_image,
            disk_quota,
        };
        if let Err(e) = self
            .docker
            .start_container(&container.id, None::<StartContainerOptions>)
            .await
        {
            let _ = self.destroy(&container).await;
            return Err(ctx(format!("start {}", container.name))(e));
        }
        if let Some(allow) = allow {
            match self.start_gate(&container, allow).await {
                Ok(id) => {
                    container.sidecars.insert(egress::NAME.to_owned(), id);
                }
                Err(e) => {
                    let _ = self.destroy(&container).await;
                    return Err(e);
                }
            }
        }
        for svc in &manifest.services {
            match self.start_sidecar(&container, svc).await {
                Ok(id) => {
                    container.sidecars.insert(svc.name.clone(), id);
                }
                Err(e) => {
                    let _ = self.destroy(&container).await;
                    return Err(e);
                }
            }
        }
        Ok(container)
    }

    #[allow(clippy::too_many_arguments)]
    async fn create_session_container(
        &self,
        session_id: &str,
        name: &str,
        workspace: &Path,
        image: &str,
        base: &str,
        cache_image: &str,
        cached: bool,
        limits: &Limits,
    ) -> Result<(String, bool)> {
        let mut mounts = vec![Mount {
            target: Some("/work".to_owned()),
            source: Some(host_path(workspace)),
            typ: Some(MountTypeEnum::BIND),
            read_only: Some(false),
            ..Default::default()
        }];
        if let Some(root) = &self.cfg.session_state {
            let dir = root.join(session_id);
            let _ = std::fs::create_dir_all(&dir);
            // The session user writes it; a node that is not root cannot
            // hand it over, and the serve then keeps its state in its home.
            Os::chown_session(&dir);
            mounts.push(Mount {
                target: Some(SESSION_STATE.to_owned()),
                source: Some(host_path(&dir)),
                typ: Some(MountTypeEnum::BIND),
                read_only: Some(false),
                ..Default::default()
            });
        }
        for c in CACHES {
            let dir = self.cfg.cache_root.join(c);
            let _ = std::fs::create_dir_all(&dir);
            mounts.push(Mount {
                target: Some(format!("/caches/{c}")),
                source: Some(host_path(&dir)),
                typ: Some(MountTypeEnum::BIND),
                read_only: Some(!self.cfg.writable_caches),
                ..Default::default()
            });
        }
        for m in &self.cfg.mounts {
            if exposes_docker_socket(&m.source) || is_docker_socket(Path::new(&m.target)) {
                return Err(RunnerError::Limits(format!(
                    "a session container never gets the Docker socket ({} -> {}): it is root on the instance\n  fix: remove that mount from the node's configuration",
                    m.source.display(),
                    m.target
                )));
            }
            mounts.push(Mount {
                target: Some(m.target.clone()),
                source: Some(host_path(&m.source)),
                typ: Some(MountTypeEnum::BIND),
                read_only: Some(m.read_only),
                ..Default::default()
            });
        }
        // Filtered: the gate publishes the ports, and the programs are sent
        // to it (one that ignores the variables reaches nothing).
        let gated = egress::allowed(&limits.network).is_some();
        let (port_bindings, exposed) = if gated {
            (HashMap::new(), HashMap::new())
        } else {
            self.published()
        };
        let mut env = vec![format!("ORRERY_SESSION={session_id}")];
        env.extend(self.cfg.env.iter().cloned());
        if gated {
            env.extend(egress::session_env());
        }
        let mut labels = self.labels(session_id, "session");
        labels.insert(LABEL_BASE.to_owned(), base.to_owned());
        labels.insert(LABEL_CACHE.to_owned(), cache_image.to_owned());
        labels.insert(LABEL_FROM_CACHE.to_owned(), cached.to_string());
        let host = session_host(mounts, limits, name, port_bindings);
        let body = |host: HostConfig, disk: bool| {
            let mut labels = labels.clone();
            labels.insert(LABEL_DISK_QUOTA.to_owned(), disk.to_string());
            ContainerCreateBody {
                image: Some(image.to_owned()),
                // uid 1000 whatever the image says (the universal image's
                // `orrery`): a changed or third-party image never runs as root.
                user: Some(SESSION_USER.to_owned()),
                hostname: Some(session_hostname(session_id)),
                cmd: Some(vec!["sleep".to_owned(), "infinity".to_owned()]),
                working_dir: Some("/work".to_owned()),
                env: Some(env.clone()),
                exposed_ports: (!exposed.is_empty()).then(|| exposed.clone()),
                labels: Some(labels),
                host_config: Some(host),
                ..Default::default()
            }
        };
        let opts = || CreateContainerOptionsBuilder::new().name(name).build();
        let _ = self
            .docker
            .remove_container(
                name,
                Some(RemoveContainerOptionsBuilder::new().force(true).build()),
            )
            .await;
        let wants_disk = host.storage_opt.is_some();
        match self
            .docker
            .create_container(Some(opts()), body(host.clone(), wants_disk))
            .await
        {
            Ok(r) => Ok((r.id, wants_disk)),
            Err(e) if wants_disk && is_storage_opt_unsupported(&e) => {
                // overlay2 on ext4 (Docker Desktop, most VPSes) has no
                // per-container size: create without it, and say so.
                let host = HostConfig {
                    storage_opt: None,
                    ..host
                };
                let r = self
                    .docker
                    .create_container(Some(opts()), body(host, false))
                    .await
                    .map_err(ctx(format!("create {name}")))?;
                Ok((r.id, false))
            }
            Err(e) => Err(ctx(format!("create {name}"))(e)),
        }
    }

    /// [`RunnerConfig::publish`] as Docker takes it: the bindings on the
    /// host's loopback, and the exposed ports.
    #[allow(clippy::type_complexity)]
    fn published(
        &self,
    ) -> (
        HashMap<String, Option<Vec<PortBinding>>>,
        HashMap<String, HashMap<(), ()>>,
    ) {
        let ports = || self.cfg.publish.iter().map(|p| format!("{p}/tcp"));
        let bindings = ports()
            .map(|p| {
                (
                    p,
                    Some(vec![PortBinding {
                        host_ip: Some("127.0.0.1".to_owned()),
                        host_port: Some(String::new()),
                    }]),
                )
            })
            .collect();
        (bindings, ports().map(|p| (p, HashMap::new())).collect())
    }

    /// Start the session's egress gate: on the network with a way out and on
    /// the session's, from the node's own image (never the repository's).
    async fn start_gate(&self, c: &Container, allow: Vec<String>) -> Result<String> {
        self.ensure_image(&self.cfg.image).await?;
        // Shared by every gate and kept; a second session making it at the
        // same moment is refused by name, which is as good.
        if let Err(e) = self
            .docker
            .inspect_network(egress::NAME, None::<InspectNetworkOptions>)
            .await
        {
            if !is_not_found(&e) {
                return Err(ctx("inspect the egress network")(e));
            }
            match self.docker.create_network(gate_network(&self.cfg)).await {
                Ok(_) => {}
                Err(bollard::errors::Error::DockerResponseServerError {
                    status_code: 409, ..
                }) => {}
                Err(e) => return Err(ctx("create the egress network")(e)),
            }
        }
        let name = format!("{}-{}", c.name, egress::NAME);
        let gate = egress::Gate {
            allow,
            session: c.name.clone(),
            ports: self.cfg.publish.clone(),
        };
        let mut labels = self.labels(&c.session_id, "sidecar");
        labels.insert(LABEL_SERVICE.to_owned(), egress::NAME.to_owned());
        let (bindings, exposed) = self.published();
        let _ = self
            .docker
            .remove_container(
                &name,
                Some(RemoveContainerOptionsBuilder::new().force(true).build()),
            )
            .await;
        let r = self
            .docker
            .create_container(
                Some(CreateContainerOptionsBuilder::new().name(&name).build()),
                ContainerCreateBody {
                    image: Some(self.cfg.image.clone()),
                    user: Some(SESSION_USER.to_owned()),
                    entrypoint: Some(self.cfg.gate.clone()),
                    cmd: Some(Vec::new()),
                    working_dir: Some("/".to_owned()),
                    env: Some(vec![
                        "HOME=/tmp".to_owned(),
                        format!(
                            "{}={}",
                            egress::GATE_ENV,
                            serde_json::to_string(&gate).unwrap_or_default()
                        ),
                    ]),
                    exposed_ports: Some(exposed),
                    labels: Some(labels),
                    host_config: Some(gate_host(&self.cfg, bindings)),
                    ..Default::default()
                },
            )
            .await
            .map_err(ctx(format!("create {name}")))?;
        let started = async {
            self.docker
                .connect_network(
                    &c.network,
                    NetworkConnectRequest {
                        container: Some(r.id.clone()),
                        endpoint_config: Some(EndpointSettings {
                            aliases: Some(vec![egress::NAME.to_owned()]),
                            ..Default::default()
                        }),
                    },
                )
                .await
                .map_err(ctx(format!("connect {name} to {}", c.network)))?;
            self.docker
                .start_container(&r.id, None::<StartContainerOptions>)
                .await
                .map_err(ctx(format!("start {name}")))
        }
        .await;
        if let Err(e) = started {
            // Not in the handle yet, so `destroy` would leave it behind.
            let _ = self
                .docker
                .remove_container(
                    &r.id,
                    Some(RemoveContainerOptionsBuilder::new().force(true).build()),
                )
                .await;
            return Err(e);
        }
        Ok(r.id)
    }

    /// The hosts the session's egress gate refused since it was made, each
    /// once. Empty for a session without one.
    ///
    /// # Errors
    ///
    /// When Docker fails.
    pub async fn refused(&self, c: &Container) -> Result<Vec<String>> {
        let Some(gate) = c.sidecars.get(egress::NAME) else {
            return Ok(Vec::new());
        };
        let mut out = String::new();
        let mut log = self
            .docker
            .logs(gate, Some(LogsOptionsBuilder::new().stdout(true).build()));
        while let Some(chunk) = log.next().await {
            let chunk = chunk.map_err(ctx("read the egress gate's log"))?;
            out.push_str(&String::from_utf8_lossy(&chunk.into_bytes()));
        }
        Ok(egress::refused_in(&out))
    }

    async fn start_sidecar(&self, c: &Container, svc: &crate::manifest::Service) -> Result<String> {
        self.ensure_image(&svc.image).await?;
        let name = format!("{}-{}", c.name, sanitize(&svc.name));
        let mut labels = self.labels(&c.session_id, "sidecar");
        labels.insert(LABEL_SERVICE.to_owned(), svc.name.clone());
        let _ = self
            .docker
            .remove_container(
                &name,
                Some(RemoveContainerOptionsBuilder::new().force(true).build()),
            )
            .await;
        let r = self
            .docker
            .create_container(
                Some(CreateContainerOptionsBuilder::new().name(&name).build()),
                ContainerCreateBody {
                    image: Some(svc.image.clone()),
                    env: Some(svc.env.iter().map(|(k, v)| format!("{k}={v}")).collect()),
                    labels: Some(labels),
                    host_config: Some(sidecar_host(&c.id)),
                    ..Default::default()
                },
            )
            .await
            .map_err(ctx(format!("create sidecar {name}")))?;
        self.docker
            .start_container(&r.id, None::<StartContainerOptions>)
            .await
            .map_err(ctx(format!("start sidecar {name}")))?;
        Ok(r.id)
    }

    /// Run `cmd` with `sh -lc` in `/work/<dir>` (or `/work`), calling
    /// `on_line` for every output line as it arrives. Returns the exit code.
    ///
    /// # Errors
    ///
    /// When Docker refuses the exec.
    pub async fn exec(
        &self,
        c: &Container,
        cmd: &str,
        dir: Option<&str>,
        on_line: &mut (dyn FnMut(OutputLine) + Send),
    ) -> Result<i64> {
        let workdir = match dir {
            None | Some(".") | Some("") => "/work".to_owned(),
            Some(d) => format!("/work/{}", d.trim_start_matches("./")),
        };
        let exec = self
            .docker
            .create_exec(
                &c.id,
                ExecConfig {
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    cmd: Some(vec!["sh".to_owned(), "-lc".to_owned(), cmd.to_owned()]),
                    working_dir: Some(workdir),
                    ..Default::default()
                },
            )
            .await
            .map_err(ctx(format!("exec in {}", c.name)))?;
        let started = self
            .docker
            .start_exec(&exec.id, None)
            .await
            .map_err(ctx(format!("start exec in {}", c.name)))?;
        if let StartExecResults::Attached { mut output, .. } = started {
            let mut out = LineBuf::default();
            let mut err = LineBuf::default();
            while let Some(chunk) = output.next().await {
                match chunk.map_err(ctx("read exec output"))? {
                    bollard::container::LogOutput::StdOut { message }
                    | bollard::container::LogOutput::Console { message } => {
                        out.push(&message, Stream::Stdout, on_line);
                    }
                    bollard::container::LogOutput::StdErr { message } => {
                        err.push(&message, Stream::Stderr, on_line);
                    }
                    bollard::container::LogOutput::StdIn { .. } => {}
                }
            }
            out.finish(Stream::Stdout, on_line);
            err.finish(Stream::Stderr, on_line);
        }
        let inspect = self
            .docker
            .inspect_exec(&exec.id)
            .await
            .map_err(ctx("inspect exec"))?;
        Ok(inspect.exit_code.unwrap_or(-1))
    }

    /// Start `argv` in the container and leave it running: what keeps the
    /// session's `orrery serve` up. Its output goes nowhere; it is the
    /// process's own business to log.
    ///
    /// # Errors
    ///
    /// When Docker refuses the exec.
    pub async fn spawn(&self, c: &Container, argv: &[String], env: &[String]) -> Result<()> {
        let exec = self
            .docker
            .create_exec(
                &c.id,
                ExecConfig {
                    attach_stdout: Some(false),
                    attach_stderr: Some(false),
                    cmd: Some(argv.to_vec()),
                    env: (!env.is_empty()).then(|| env.to_vec()),
                    working_dir: Some("/work".to_owned()),
                    ..Default::default()
                },
            )
            .await
            .map_err(ctx(format!("exec in {}", c.name)))?;
        self.docker
            .start_exec(
                &exec.id,
                Some(bollard::exec::StartExecOptions {
                    detach: true,
                    tty: false,
                    output_capacity: None,
                }),
            )
            .await
            .map_err(ctx(format!("start exec in {}", c.name)))?;
        Ok(())
    }

    /// The host port a published container port is bound to now (it changes
    /// when the container is stopped and started again). `None` when it is
    /// not published or the container does not run. A session behind an egress
    /// gate is reached through it.
    ///
    /// # Errors
    ///
    /// When Docker fails.
    pub async fn host_port(&self, c: &Container, port: u16) -> Result<Option<u16>> {
        let publisher = c.sidecars.get(egress::NAME).unwrap_or(&c.id);
        let inspect = self
            .docker
            .inspect_container(publisher, None::<InspectContainerOptions>)
            .await
            .map_err(ctx("inspect"))?;
        Ok(inspect
            .network_settings
            .and_then(|n| n.ports)
            .and_then(|mut ports| ports.remove(&format!("{port}/tcp")))
            .flatten()
            .and_then(|bindings| {
                bindings
                    .into_iter()
                    .find_map(|b| b.host_port.and_then(|p| p.parse().ok()))
            }))
    }

    /// The setup phase: make the manifest's toolchains present (when the
    /// image has `mise`), run every install in order, stop at the first
    /// failure, and on success commit the container as this repo's cache
    /// layer. Nothing runs when the session started from the cache.
    ///
    /// # Errors
    ///
    /// When Docker refuses a call. A failing install is not an error: it is
    /// in the report, with its exit code.
    pub async fn setup(
        &self,
        c: &Container,
        manifest: &EnvironmentManifest,
        on_line: &mut (dyn FnMut(OutputLine) + Send),
    ) -> Result<SetupReport> {
        if c.from_cache {
            return Ok(SetupReport {
                from_cache: true,
                steps: Vec::new(),
                ok: true,
                committed: None,
            });
        }
        let mut steps = Vec::new();
        let mut silent = |_: OutputLine| {};
        let has_mise = self.exec(c, "command -v mise", None, &mut silent).await? == 0;
        let mut ok = true;
        for (dir, cmd) in setup_plan(manifest, has_mise) {
            let code = self.exec(c, &cmd, Some(&dir), on_line).await?;
            steps.push(Step {
                dir,
                cmd,
                exit_code: code,
            });
            if code != 0 {
                ok = false;
                break;
            }
        }
        // Nothing ran: the layer holds nothing worth caching, and a commit is
        // not free (on the containerd image store it walks the whole image:
        // ~2 min for orrery-universal). A commit that fails costs the cache,
        // never the session: said on the setup stream, and the next session
        // runs setup again.
        let committed = if ok && !steps.is_empty() {
            match self.commit_cache(c).await {
                Ok(image) => Some(image),
                Err(e) => {
                    on_line(OutputLine {
                        stream: Stream::Stderr,
                        text: format!(
                            "orrery: the cache layer was not saved ({e}); the next session runs setup again"
                        ),
                    });
                    None
                }
            }
        } else {
            None
        };
        Ok(SetupReport {
            from_cache: false,
            steps,
            ok,
            committed,
        })
    }

    /// Commit the container's writable layer to its cache image. `/work` and
    /// `/caches` are bind mounts and are not in it.
    ///
    /// # Errors
    ///
    /// When Docker refuses the commit.
    pub async fn commit_cache(&self, c: &Container) -> Result<String> {
        let (repo, tag) = split_ref(&c.cache_image);
        let mut labels: HashMap<String, String> = self.cfg.labels.clone().into_iter().collect();
        labels.insert(LABEL_CACHE.to_owned(), c.cache_image.clone());
        labels.insert(LABEL_BASE.to_owned(), c.base_image.clone());
        // bollard's 120 s default is shorter than a commit of the universal
        // image on the containerd store (~2 min measured): the client gave up
        // while the daemon still held the container paused, and the next exec
        // was refused. The commit gets its own, longer deadline.
        self.docker
            .clone()
            .with_timeout(COMMIT_TIMEOUT)
            .commit_container(
                CommitContainerOptionsBuilder::new()
                    .container(&c.id)
                    .repo(repo)
                    .tag(tag)
                    .pause(true)
                    .comment("orrery session cache layer")
                    .build(),
                ContainerConfig {
                    labels: Some(labels),
                    env: c
                        .sidecars
                        .contains_key(egress::NAME)
                        .then(egress::cleared_env),
                    cmd: Some(vec!["sleep".to_owned(), "infinity".to_owned()]),
                    working_dir: Some("/work".to_owned()),
                    ..Default::default()
                },
            )
            .await
            .map_err(ctx(format!("commit {}", c.name)))?;
        Ok(c.cache_image.clone())
    }

    /// Stop the session (sidecars first), keeping the container, its
    /// writable layer and the workspace.
    ///
    /// # Errors
    ///
    /// When Docker refuses a stop.
    pub async fn hibernate(&self, c: &Container) -> Result<()> {
        for id in c.sidecars.values() {
            self.stop(id).await?;
        }
        self.stop(&c.id).await
    }

    async fn stop(&self, id: &str) -> Result<()> {
        match self
            .docker
            .stop_container(id, Some(StopContainerOptionsBuilder::new().t(5).build()))
            .await
        {
            Ok(()) => Ok(()),
            Err(bollard::errors::Error::DockerResponseServerError {
                status_code: 304, ..
            }) => Ok(()),
            Err(e) => Err(ctx(format!("stop {id}"))(e)),
        }
    }

    /// Start a hibernated session again (the session first, then sidecars,
    /// which live in its network namespace).
    ///
    /// # Errors
    ///
    /// When Docker refuses a start.
    pub async fn resume(&self, c: &Container) -> Result<()> {
        for id in std::iter::once(&c.id).chain(c.sidecars.values()) {
            match self
                .docker
                .start_container(id, None::<StartContainerOptions>)
                .await
            {
                Ok(())
                | Err(bollard::errors::Error::DockerResponseServerError {
                    status_code: 304, ..
                }) => {}
                Err(e) => return Err(ctx(format!("resume {id}"))(e)),
            }
        }
        Ok(())
    }

    /// Remove the sidecars, the container and the network. The workspace
    /// and the cache image stay.
    ///
    /// # Errors
    ///
    /// When Docker refuses a removal of something that exists.
    pub async fn destroy(&self, c: &Container) -> Result<()> {
        let rm = RemoveContainerOptionsBuilder::new()
            .force(true)
            .v(true)
            .build();
        for id in c.sidecars.values().chain(std::iter::once(&c.id)) {
            match self.docker.remove_container(id, Some(rm.clone())).await {
                Ok(()) => {}
                Err(e) if is_not_found(&e) => {}
                Err(e) => return Err(ctx(format!("remove {id}"))(e)),
            }
        }
        match self.docker.remove_network(&c.network).await {
            Ok(()) => Ok(()),
            Err(e) if is_not_found(&e) => Ok(()),
            Err(e) => Err(ctx(format!("remove network {}", c.network))(e)),
        }
    }

    /// The container's CPU and memory now (`docker stats --no-stream`): a
    /// sample about a second long, so CPU is a rate. Memory leaves out the
    /// page cache, as `docker stats` does.
    ///
    /// # Errors
    ///
    /// When Docker fails.
    pub async fn stats(&self, c: &Container) -> Result<ContainerUsage> {
        let mut stream = self.docker.stats(
            &c.id,
            Some(StatsOptions {
                stream: false,
                one_shot: false,
            }),
        );
        match stream.next().await {
            Some(r) => Ok(usage_of(&r.map_err(ctx("stats"))?)),
            None => Ok(ContainerUsage::default()),
        }
    }

    /// Whether the session's container runs.
    ///
    /// # Errors
    ///
    /// When Docker fails for another reason than "not found".
    pub async fn state(&self, c: &Container) -> Result<State> {
        match self
            .docker
            .inspect_container(&c.id, None::<InspectContainerOptions>)
            .await
        {
            Ok(i) => Ok(if i.state.and_then(|s| s.running).unwrap_or(false) {
                State::Running
            } else {
                State::Stopped
            }),
            Err(e) if is_not_found(&e) => Ok(State::Missing),
            Err(e) => Err(ctx("inspect")(e)),
        }
    }

    /// Rebuild a session's handle from its labels (after a node restart).
    ///
    /// # Errors
    ///
    /// When Docker fails.
    pub async fn find(&self, session_id: &str) -> Result<Option<Container>> {
        let filters = HashMap::from([(
            "label".to_owned(),
            vec![format!("{LABEL_SESSION}={session_id}")],
        )]);
        let list = self
            .docker
            .list_containers(Some(
                ListContainersOptionsBuilder::new()
                    .all(true)
                    .filters(&filters)
                    .build(),
            ))
            .await
            .map_err(ctx("list containers"))?;
        let mut session = None;
        let mut sidecars = BTreeMap::new();
        for s in list {
            let labels = s.labels.unwrap_or_default();
            let id = s.id.unwrap_or_default();
            match labels.get(LABEL_ROLE).map(String::as_str) {
                Some("session") => {
                    session = Some((id, labels, s.image.unwrap_or_default(), s.names))
                }
                Some("sidecar") => {
                    if let Some(svc) = labels.get(LABEL_SERVICE) {
                        sidecars.insert(svc.clone(), id);
                    }
                }
                _ => {}
            }
        }
        let Some((id, labels, image, names)) = session else {
            return Ok(None);
        };
        let name = names.and_then(|n| n.first().cloned()).map_or_else(
            || format!("orrery-{}", sanitize(session_id)),
            |n| n.trim_start_matches('/').to_owned(),
        );
        let get = |k: &str| labels.get(k).cloned().unwrap_or_default();
        Ok(Some(Container {
            session_id: session_id.to_owned(),
            id,
            network: name.clone(),
            name,
            image,
            base_image: get(LABEL_BASE),
            sidecars,
            from_cache: get(LABEL_FROM_CACHE) == "true",
            cache_image: get(LABEL_CACHE),
            disk_quota: get(LABEL_DISK_QUOTA) == "true",
        }))
    }

    /// Remove every container, network and image carrying `key=value`
    /// (containers first). For tests and for `orrery node` cleanup.
    ///
    /// # Errors
    ///
    /// When a listing fails; individual removals are best-effort.
    pub async fn remove_labelled(&self, key: &str, value: &str) -> Result<()> {
        let filters = HashMap::from([("label".to_owned(), vec![format!("{key}={value}")])]);
        let containers = self
            .docker
            .list_containers(Some(
                ListContainersOptionsBuilder::new()
                    .all(true)
                    .filters(&filters)
                    .build(),
            ))
            .await
            .map_err(ctx("list containers"))?;
        // Sidecars first: they hold the session's network namespace.
        let (side, rest): (Vec<_>, Vec<_>) = containers.into_iter().partition(|c| {
            c.labels
                .as_ref()
                .and_then(|l| l.get(LABEL_ROLE))
                .is_some_and(|r| r == "sidecar")
        });
        let rm = RemoveContainerOptionsBuilder::new()
            .force(true)
            .v(true)
            .build();
        for c in side.into_iter().chain(rest) {
            if let Some(id) = c.id {
                let _ = self.docker.remove_container(&id, Some(rm.clone())).await;
            }
        }
        let nets = self
            .docker
            .list_networks(Some(
                ListNetworksOptionsBuilder::new().filters(&filters).build(),
            ))
            .await
            .map_err(ctx("list networks"))?;
        for n in nets {
            if let Some(name) = n.name {
                let _ = self.docker.remove_network(&name).await;
            }
        }
        let images = self
            .docker
            .list_images(Some(
                ListImagesOptionsBuilder::new()
                    .all(true)
                    .filters(&filters)
                    .build(),
            ))
            .await
            .map_err(ctx("list images"))?;
        for i in images {
            let _ = self
                .docker
                .remove_image(
                    &i.id,
                    Some(RemoveImageOptionsBuilder::new().force(true).build()),
                    None,
                )
                .await;
        }
        Ok(())
    }
}

/// Setup's steps, `(dir, command)` in order: the toolchains through `mise`
/// (when the image has it), then every install.
pub(crate) fn setup_plan(manifest: &EnvironmentManifest, has_mise: bool) -> Vec<(String, String)> {
    let mut plan: Vec<(String, String)> = Vec::new();
    if has_mise {
        for t in &manifest.toolchains {
            plan.push((
                t.dir.clone(),
                format!("mise install {}@{}", t.tool, t.version),
            ));
        }
    }
    for i in &manifest.installs {
        plan.push((i.dir.clone(), i.cmd.clone()));
    }
    plan
}

/// `repo:tag` → (`repo`, `tag`); no tag → `latest`. A registry port
/// (`host:5000/x`) is not a tag.
fn split_ref(image: &str) -> (&str, &str) {
    match image.rsplit_once(':') {
        Some((repo, tag)) if !tag.contains('/') => (repo, tag),
        _ => (image, "latest"),
    }
}

/// A host path as Docker's bind mount wants it.
fn host_path(p: &Path) -> String {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().map_or_else(|_| p.to_path_buf(), |d| d.join(p))
    };
    let s = abs.to_string_lossy().into_owned();
    s.strip_prefix(r"\\?\").map_or(s.clone(), str::to_owned)
}

#[derive(Default)]
pub(crate) struct LineBuf(Vec<u8>);

impl LineBuf {
    pub(crate) fn push(
        &mut self,
        bytes: &[u8],
        stream: Stream,
        on_line: &mut (dyn FnMut(OutputLine) + Send),
    ) {
        self.0.extend_from_slice(bytes);
        while let Some(i) = self.0.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.0.drain(..=i).collect();
            let text = String::from_utf8_lossy(&line[..line.len() - 1])
                .trim_end_matches('\r')
                .to_owned();
            on_line(OutputLine { stream, text });
        }
    }
    pub(crate) fn finish(&mut self, stream: Stream, on_line: &mut (dyn FnMut(OutputLine) + Send)) {
        if !self.0.is_empty() {
            let text = String::from_utf8_lossy(&self.0).into_owned();
            self.0.clear();
            on_line(OutputLine { stream, text });
        }
    }
}

/// A session container's host side: its mounts, limits and network. Its
/// PID 1 is Docker's init (`--init`), which reaps orphans: with `sleep
/// infinity` as PID 1, every process whose parent exited (a tool's
/// backgrounded job, a daemon) stayed a zombie holding a PID for the life of
/// the container — found live, a session hit `session.pids` once and its
/// zombies kept it there, every later fork refused.
///
/// Hardened (security.md §2.5, README "Hardening"): every capability
/// dropped and none added (the session runs as uid 1000, for which
/// capabilities do nothing: every toolchain of the universal image builds
/// without one), `no-new-privileges` (no `sudo`, no setuid binary gains
/// root), Docker's default seccomp profile (never `unconfined`), not
/// privileged, the OOM killer on, `nofile` 65536, `/tmp` a tmpfs (exec
/// allowed: builds run from it) of half the memory limit, which it is
/// charged to. The root filesystem stays writable: `mise` installs
/// toolchains into it.
fn session_host(
    mounts: Vec<Mount>,
    limits: &Limits,
    network: &str,
    port_bindings: HashMap<String, Option<Vec<PortBinding>>>,
) -> HostConfig {
    HostConfig {
        mounts: Some(mounts),
        init: Some(true),
        memory: Some(limits.memory_bytes),
        memory_swap: Some(limits.memory_bytes),
        nano_cpus: Some(limits.nano_cpus),
        pids_limit: Some(limits.pids),
        network_mode: Some(network.to_owned()),
        port_bindings: (!port_bindings.is_empty()).then_some(port_bindings),
        storage_opt: limits
            .disk_bytes
            .map(|d| HashMap::from([("size".to_owned(), d.to_string())])),
        cap_drop: Some(vec!["ALL".to_owned()]),
        cap_add: None,
        security_opt: Some(vec![NO_NEW_PRIVILEGES.to_owned()]),
        privileged: Some(false),
        oom_kill_disable: Some(false),
        ulimits: Some(vec![nofile()]),
        tmpfs: Some(HashMap::from([(
            "/tmp".to_owned(),
            format!(
                "rw,exec,nosuid,nodev,mode=1777,size={}",
                tmp_size(limits.memory_bytes)
            ),
        )])),
        extra_hosts: None,
        // Filtered: no name but the gate's resolves (an old Docker forwards
        // lookups even from an internal network). A documentation address,
        // which nothing answers.
        dns: egress::allowed(&limits.network).map(|_| vec!["192.0.2.1".to_owned()]),
        ..Default::default()
    }
}

/// The network every egress gate reaches the internet from. Gates cannot
/// reach each other on it.
fn gate_network(cfg: &RunnerConfig) -> NetworkCreateRequest {
    NetworkCreateRequest {
        name: egress::NAME.to_owned(),
        driver: Some("bridge".to_owned()),
        labels: Some(cfg.labels.clone().into_iter().collect()),
        options: Some(HashMap::from([
            (BRIDGE_NAME_OPTION.to_owned(), egress::BRIDGE.to_owned()),
            (
                "com.docker.network.bridge.enable_icc".to_owned(),
                "false".to_owned(),
            ),
        ])),
        ..Default::default()
    }
}

/// An egress gate's memory, with no swap.
pub const GATE_MEMORY: i64 = 128 << 20;

/// An egress gate's host side: the program's mount and nothing else of the
/// session's or the node's, and as few rights as a container can have.
fn gate_host(
    cfg: &RunnerConfig,
    port_bindings: HashMap<String, Option<Vec<PortBinding>>>,
) -> HostConfig {
    let program = Path::new(cfg.gate.first().map_or("", String::as_str));
    HostConfig {
        mounts: Some(
            cfg.mounts
                .iter()
                .filter(|m| program.starts_with(&m.target))
                .map(|m| Mount {
                    target: Some(m.target.clone()),
                    source: Some(host_path(&m.source)),
                    typ: Some(MountTypeEnum::BIND),
                    read_only: Some(true),
                    ..Default::default()
                })
                .collect(),
        ),
        init: Some(true),
        memory: Some(GATE_MEMORY),
        memory_swap: Some(GATE_MEMORY),
        nano_cpus: Some(SIDECAR_NANO_CPUS),
        pids_limit: Some(64),
        network_mode: Some(egress::NAME.to_owned()),
        port_bindings: Some(port_bindings),
        readonly_rootfs: Some(true),
        tmpfs: Some(HashMap::from([(
            "/tmp".to_owned(),
            "rw,noexec,nosuid,nodev,mode=1777,size=16m".to_owned(),
        )])),
        cap_drop: Some(vec!["ALL".to_owned()]),
        security_opt: Some(vec![NO_NEW_PRIVILEGES.to_owned()]),
        privileged: Some(false),
        ulimits: Some(vec![nofile()]),
        restart_policy: Some(RestartPolicy {
            name: Some(RestartPolicyNameEnum::ON_FAILURE),
            maximum_retry_count: Some(10),
        }),
        ..Default::default()
    }
}

/// The user a session container runs as: the universal image's `orrery`.
pub const SESSION_USER: &str = "1000:1000";

const NO_NEW_PRIVILEGES: &str = "no-new-privileges:true";

/// Open files per process in a session or a sidecar, soft and hard.
pub const NOFILE: i64 = 65_536;

fn nofile() -> ResourcesUlimits {
    ResourcesUlimits {
        name: Some("nofile".to_owned()),
        soft: Some(NOFILE),
        hard: Some(NOFILE),
    }
}

/// `/tmp`'s size: half the memory limit, which tmpfs pages are charged to.
/// A full `/tmp` then fails a write (`ENOSPC`) before it can starve the
/// session's processes into the OOM killer.
#[must_use]
pub fn tmp_size(memory_bytes: i64) -> i64 {
    (memory_bytes / 2).max(64 << 20)
}

/// The session container's hostname: its id, cut to a DNS label.
#[must_use]
pub fn session_hostname(session_id: &str) -> String {
    let s: String = sanitize(session_id)
        .chars()
        .map(|c| if c == '_' || c == '.' { '-' } else { c })
        .take(63)
        .collect();
    let s = s.trim_matches('-');
    if s.is_empty() {
        "session".to_owned()
    } else {
        s.to_owned()
    }
}

fn is_docker_socket(p: &Path) -> bool {
    let s = p.to_string_lossy().to_ascii_lowercase();
    s.ends_with("docker.sock") || s.contains("docker_engine")
}

/// Where the daemon's socket lives on a host: the usual places and
/// `DOCKER_HOST`'s `unix://` path.
fn docker_socket_paths() -> Vec<PathBuf> {
    let mut out = vec![
        PathBuf::from("/var/run/docker.sock"),
        PathBuf::from("/run/docker.sock"),
        PathBuf::from("/run/docker"),
        PathBuf::from("/var/run/docker"),
    ];
    if let Some(p) = std::env::var("DOCKER_HOST")
        .ok()
        .and_then(|h| h.strip_prefix("unix://").map(PathBuf::from))
    {
        out.push(p);
    }
    out
}

/// Whether bind-mounting `source` hands a session the daemon socket: the
/// socket itself by any spelling, a symlink to it, or any directory whose
/// tree holds it (`/`, `/run`, `/var/run`, …) (security review L6).
fn exposes_docker_socket(source: &Path) -> bool {
    exposes_socket_among(source, &docker_socket_paths())
}

fn exposes_socket_among(source: &Path, sockets: &[PathBuf]) -> bool {
    let canonical = std::fs::canonicalize(source).ok();
    let spellings: Vec<&Path> = std::iter::once(source)
        .chain(canonical.as_deref())
        .collect();
    if spellings.iter().any(|p| is_docker_socket(p)) {
        return true;
    }
    for sock in sockets {
        let real = std::fs::canonicalize(sock).ok();
        for s in std::iter::once(sock.as_path()).chain(real.as_deref()) {
            if spellings.iter().any(|p| s.starts_with(p)) {
                return true;
            }
        }
    }
    // A directory that holds a socket by that name, wherever it is.
    spellings
        .iter()
        .any(|p| p.is_dir() && p.join("docker.sock").exists())
}

/// A sidecar's memory (decision 0009 §2), with no swap: 512 MiB.
pub const SIDECAR_MEMORY: i64 = 512 << 20;
/// A sidecar's CPU quota: half a CPU.
pub const SIDECAR_NANO_CPUS: i64 = 500_000_000;
/// A sidecar's process limit.
pub const SIDECAR_PIDS: i64 = 256;

/// A sidecar's host side: decision 0009's limits and `no-new-privileges`.
/// It keeps Docker's default capabilities less the ones no service needs (a
/// database image starts as root and drops to its own user).
fn sidecar_host(session_container: &str) -> HostConfig {
    HostConfig {
        network_mode: Some(format!("container:{session_container}")),
        memory: Some(SIDECAR_MEMORY),
        memory_swap: Some(SIDECAR_MEMORY),
        nano_cpus: Some(SIDECAR_NANO_CPUS),
        pids_limit: Some(SIDECAR_PIDS),
        cap_drop: Some(
            ["NET_RAW", "MKNOD", "SYS_CHROOT", "AUDIT_WRITE", "SETFCAP"]
                .map(str::to_owned)
                .to_vec(),
        ),
        security_opt: Some(vec![NO_NEW_PRIVILEGES.to_owned()]),
        privileged: Some(false),
        oom_kill_disable: Some(false),
        ulimits: Some(vec![nofile()]),
        ..Default::default()
    }
}

/// A container's CPU and memory, as [`Runner::stats`] reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContainerUsage {
    /// Percent of one core (200 is two cores busy).
    pub cpu_pct: Option<f64>,
    /// Memory in use, page cache left out.
    pub mem_bytes: Option<u64>,
    /// The hard memory limit.
    pub mem_limit_bytes: Option<u64>,
    /// Processes and threads in the container's cgroup (`pids.current`).
    pub pids: Option<u64>,
    /// Their limit (`pids.max`); `None` when there is none.
    pub pids_limit: Option<u64>,
}

impl ContainerUsage {
    /// Whether the container is at (or within `margin` of) its process
    /// limit, read from Docker's stats rather than from inside: an exec into
    /// a container with no PID left fails, and each failed exec leaves a
    /// stuck process holding one more PID (found live: a container whose
    /// limit was reached once stayed full forever under the node's own
    /// periodic execs). Nothing is exec'd into it while this holds.
    #[must_use]
    pub fn pids_full(&self, margin: u64) -> bool {
        matches!((self.pids, self.pids_limit), (Some(n), Some(max)) if n.saturating_add(margin) >= max)
    }
}

/// CPU as `docker stats` computes it; memory less `inactive_file` (cgroup
/// v2) or `cache` (v1).
#[must_use]
pub fn usage_of(r: &bollard::models::ContainerStatsResponse) -> ContainerUsage {
    let total = |s: &Option<bollard::models::ContainerCpuStats>| {
        s.as_ref()
            .and_then(|c| c.cpu_usage.as_ref())
            .and_then(|u| u.total_usage)
    };
    let system = |s: &Option<bollard::models::ContainerCpuStats>| {
        s.as_ref().and_then(|c| c.system_cpu_usage)
    };
    let cpus = r
        .cpu_stats
        .as_ref()
        .and_then(|c| c.online_cpus)
        .filter(|n| *n > 0)
        .unwrap_or(1);
    let cpu_pct = match (
        total(&r.cpu_stats),
        total(&r.precpu_stats),
        system(&r.cpu_stats),
        system(&r.precpu_stats),
    ) {
        (Some(t), Some(pt), Some(s), Some(ps)) if s > ps => {
            #[allow(clippy::cast_precision_loss)]
            let pct = t.saturating_sub(pt) as f64 / (s - ps) as f64 * f64::from(cpus) * 100.0;
            Some((pct * 10.0).round() / 10.0)
        }
        _ => None,
    };
    let mem = r.memory_stats.as_ref();
    let cache = mem
        .and_then(|m| m.stats.as_ref())
        .and_then(|s| s.get("inactive_file").or_else(|| s.get("cache")).copied())
        .unwrap_or(0);
    ContainerUsage {
        cpu_pct,
        mem_bytes: mem.and_then(|m| m.usage).map(|u| u.saturating_sub(cache)),
        mem_limit_bytes: mem.and_then(|m| m.limit),
        pids: r.pids_stats.as_ref().and_then(|p| p.current),
        pids_limit: r
            .pids_stats
            .as_ref()
            .and_then(|p| p.limit)
            .filter(|l| *l > 0 && *l < u64::from(u32::MAX)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_container_reaps_orphans_under_its_limits() {
        let limits = Limits {
            pids: 128,
            ..Limits::default()
        };
        let host = session_host(Vec::new(), &limits, "net", HashMap::new());
        assert_eq!(host.init, Some(true), "PID 1 must reap orphans");
        assert_eq!(host.pids_limit, Some(128));
        assert_eq!(host.memory_swap, host.memory, "no swap");
        assert!(host.port_bindings.is_none());
    }

    #[test]
    fn a_session_container_is_hardened() {
        let limits = Limits {
            memory_bytes: 1 << 30,
            ..Limits::default()
        };
        let host = session_host(Vec::new(), &limits, "net", HashMap::new());
        assert_eq!(host.cap_drop, Some(vec!["ALL".to_owned()]));
        assert_eq!(host.cap_add, None, "no capability added back");
        let opts = host.security_opt.unwrap();
        assert_eq!(opts, vec!["no-new-privileges:true".to_owned()]);
        assert!(
            !opts.iter().any(|o| o.contains("unconfined")),
            "default seccomp"
        );
        assert_eq!(host.privileged, Some(false));
        assert_eq!(host.oom_kill_disable, Some(false));
        assert_eq!(host.extra_hosts, None);
        let n = &host.ulimits.unwrap()[0];
        assert_eq!(
            (n.name.as_deref(), n.soft, n.hard),
            (Some("nofile"), Some(NOFILE), Some(NOFILE))
        );
        let tmp = &host.tmpfs.unwrap()["/tmp"];
        assert!(
            tmp.contains("size=536870912") && !tmp.contains("noexec"),
            "{tmp}"
        );
        assert!(tmp.contains("nosuid"), "{tmp}");
        assert_eq!(tmp_size(64 << 20), 64 << 20, "a floor");
    }

    #[test]
    fn a_sidecar_has_its_own_limits() {
        let host = sidecar_host("abc");
        assert_eq!(host.network_mode.as_deref(), Some("container:abc"));
        assert_eq!(host.memory, Some(512 << 20));
        assert_eq!(host.memory_swap, host.memory);
        assert_eq!(host.nano_cpus, Some(500_000_000));
        assert_eq!(host.pids_limit, Some(256));
        assert_eq!(
            host.security_opt,
            Some(vec!["no-new-privileges:true".to_owned()])
        );
    }

    #[test]
    fn a_filtered_session_resolves_nothing_itself() {
        for (network, dns) in [
            (NetworkPolicy::Open, None),
            (NetworkPolicy::Trusted, Some(vec!["192.0.2.1".to_owned()])),
        ] {
            let limits = Limits {
                network,
                ..Limits::default()
            };
            let host = session_host(Vec::new(), &limits, "net", HashMap::new());
            assert_eq!(host.dns, dns);
        }
    }

    #[test]
    fn an_egress_gate_gets_its_program_and_nothing_else() {
        let mount = |source: &str, target: &str| ExtraMount {
            source: source.into(),
            target: target.to_owned(),
            read_only: true,
        };
        let cfg = RunnerConfig {
            mounts: vec![
                mount("/n/bin", "/opt/orrery"),
                mount("/n/ext", "/opt/orrery-ext"),
                mount("/n/shipped", "/opt/orrery/extensions"),
            ],
            gate: vec!["/opt/orrery/orrery".into(), "node".into(), "run".into()],
            ..RunnerConfig::default()
        };
        let host = gate_host(&cfg, HashMap::new());
        let targets: Vec<_> = host.mounts.unwrap().into_iter().map(|m| m.target).collect();
        assert_eq!(targets, [Some("/opt/orrery".to_owned())]);
        assert_eq!(host.readonly_rootfs, Some(true));
        assert_eq!(host.cap_drop, Some(vec!["ALL".to_owned()]));
        assert_eq!(host.memory_swap, host.memory);
        let net = gate_network(&cfg);
        assert_ne!(net.internal, Some(true), "the gate has a way out");
        // The instance firewall matches `orr+` (cloud-init's docker-user.sh).
        assert_eq!(net.options.unwrap()[BRIDGE_NAME_OPTION], "orr-egress");
    }

    #[test]
    fn a_session_hostname_is_its_id_as_a_dns_label() {
        assert_eq!(
            session_hostname("0199e0c1-1111-7222-8333-944455556666"),
            "0199e0c1-1111-7222-8333-944455556666"
        );
        assert_eq!(session_hostname("a_b.c"), "a-b-c");
        assert_eq!(session_hostname(&"x".repeat(80)).len(), 63);
        assert_eq!(session_hostname("--"), "session");
    }

    #[test]
    fn a_session_bridge_is_named_for_the_instance_firewall() {
        let a = bridge_name("0199e0c1-1111-7222-8333-944455556666");
        // `iptables -i orr+` in cloud-init's docker-user.sh; Linux's 15 bytes.
        assert!(a.starts_with("orr-"), "{a}");
        assert_eq!(a.len(), 15, "{a}");
        assert!(a[4..].chars().all(|c| c.is_ascii_hexdigit()), "{a}");
        assert_eq!(a, bridge_name("0199e0c1-1111-7222-8333-944455556666"));
        assert_ne!(a, bridge_name("0199e0c1-1111-7222-8333-944455556667"));
        // Same network name, same bridge: `a/b` and `a-b` share `orrery-a-b`.
        assert_eq!(bridge_name("a/b"), bridge_name("a-b"));
        assert_eq!(BRIDGE_NAME_OPTION, "com.docker.network.bridge.name");
    }

    #[test]
    fn the_docker_socket_is_known_whatever_its_spelling() {
        assert!(is_docker_socket(Path::new("/var/run/docker.sock")));
        assert!(is_docker_socket(Path::new("//./pipe/docker_engine")));
        assert!(!is_docker_socket(Path::new("/opt/orrery-fixture/0")));
    }

    #[test]
    fn a_parent_of_the_docker_socket_is_refused_too() {
        let sockets = [PathBuf::from("/var/run/docker.sock")];
        for parent in ["/", "/var", "/var/run", "/var/run/docker.sock"] {
            assert!(
                exposes_socket_among(Path::new(parent), &sockets),
                "{parent}"
            );
        }
        assert!(!exposes_socket_among(
            Path::new("/opt/orrery-fixture/0"),
            &sockets
        ));
        assert!(!exposes_socket_among(Path::new("/var/lib/x"), &sockets));
        // A directory holding a `docker.sock`, and a symlink to the socket.
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("docker.sock");
        std::fs::write(&sock, "").unwrap();
        assert!(exposes_socket_among(dir.path(), &[]));
        let other = tempfile::tempdir().unwrap();
        assert!(!exposes_socket_among(other.path(), &[]));
        #[cfg(unix)]
        {
            let link = other.path().join("innocent");
            std::os::unix::fs::symlink(&sock, &link).unwrap();
            assert!(exposes_socket_among(&link, &[]));
        }
    }

    #[test]
    fn a_container_at_its_process_limit_is_read_from_the_stats() {
        let stats = |current: u64, limit: u64| -> bollard::models::ContainerStatsResponse {
            serde_json::from_value(serde_json::json!({
                "pids_stats": { "current": current, "limit": limit }
            }))
            .expect("stats")
        };
        let full = usage_of(&stats(128, 128));
        assert_eq!((full.pids, full.pids_limit), (Some(128), Some(128)));
        assert!(full.pids_full(0));
        assert!(usage_of(&stats(125, 128)).pids_full(4), "within the margin");
        assert!(!usage_of(&stats(20, 128)).pids_full(4));
        // No limit (0, or cgroup v1's "max" as u64::MAX): never full.
        assert!(!usage_of(&stats(500, 0)).pids_full(4));
        assert!(!usage_of(&stats(500, u64::MAX)).pids_full(4));
    }

    #[test]
    fn sizes_parse() {
        assert_eq!(parse_size("4g"), Some(4 << 30));
        assert_eq!(parse_size("512M"), Some(512 << 20));
        assert_eq!(parse_size("1.5GiB"), Some(3 << 29));
        assert_eq!(parse_size("2048"), Some(2048));
        assert_eq!(parse_size("lots"), None);
    }

    #[test]
    fn overrides_are_capped() {
        let max = Limits {
            memory_bytes: 8 << 30,
            nano_cpus: 4_000_000_000,
            pids: 4096,
            disk_bytes: Some(50 << 30),
            network: NetworkPolicy::Open,
        };
        let r = Resources {
            memory: Some("16g".into()),
            cpus: Some(1.5),
            pids: None,
            disk: Some("10g".into()),
        };
        let l = Limits::default().with(&r, &max);
        assert_eq!(l.memory_bytes, 8 << 30, "capped");
        assert_eq!(l.nano_cpus, 1_500_000_000);
        assert_eq!(l.pids, 4096, "default kept");
        assert_eq!(l.disk_bytes, Some(10 << 30));
    }

    #[test]
    fn refs_split() {
        assert_eq!(split_ref("a/b:1"), ("a/b", "1"));
        assert_eq!(split_ref("host:5000/x"), ("host:5000/x", "latest"));
        assert_eq!(sanitize("s/1 x"), "s-1-x");
    }

    #[test]
    fn lines_split_across_chunks() {
        let mut got = Vec::new();
        let mut sink = |l: OutputLine| got.push(l.text);
        let mut b = LineBuf::default();
        b.push(b"he", Stream::Stdout, &mut sink);
        b.push(b"llo\r\nwor", Stream::Stdout, &mut sink);
        b.finish(Stream::Stdout, &mut sink);
        assert_eq!(got, vec!["hello", "wor"]);
    }
}
