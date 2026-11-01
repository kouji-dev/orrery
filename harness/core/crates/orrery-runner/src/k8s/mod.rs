//! One pod per session on a Kubernetes cluster (platform decision 0015,
//! plan 13), behind the `k8s` feature.
//!
//! A session is, in [`K8sConfig::namespace`], all labelled
//! `orrery.session=<id>`:
//!
//! - a **pod** ([`spec::pod`]): the universal image running `sleep
//!   infinity`, `orrery` copied in by an init container, each service a
//!   native sidecar, limits from [`Limits`], the configured `runtimeClassName`
//!   (gVisor), hardened as the Docker container is;
//! - a **workspace volume** (PVC) at `/work`, kept while the session
//!   hibernates;
//! - an **env Secret** (`<pod>-env`) mounted at [`spec::ENV_DIR`]: what
//!   [`SessionRunner::spawn`] passes the profile and its keys through
//!   (`ORRERY_SESSION_CONFIG`, the provider keys), never through an exec's
//!   command line;
//! - a **NetworkPolicy** ([`spec::network_policy`]).
//!
//! Sessions come from a **warm pool** when one fits ([`pool`]): generic pods
//! with the image already pulled, each claimed by one session and destroyed
//! when it ends; the pool refills.
//!
//! **Hibernate** deletes the pod and keeps the volume, which carries the pod
//! as an annotation; **resume** recreates it from that (a fresh pod, maybe
//! on another machine: nothing of the old one is reused). A volume
//! hibernated longer than `node.k8s.hibernate_hours` is listed by
//! [`K8sRunner::due_for_snapshot`]: the node saves it as a handoff bundle
//! ([`SessionRunner::snapshot`], plan 12's bundle code) and destroys the
//! session.
//!
//! The node reaches `orrery serve` at the pod's IP ([`SessionRunner::endpoint`]),
//! from inside the cluster: a node outside it cannot.

pub mod pool;
pub mod spec;

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use k8s_openapi::api::core::v1::{PersistentVolumeClaim, Pod, Secret};
use k8s_openapi::api::networking::v1::NetworkPolicy;
use kube::api::{Api, AttachParams, DeleteParams, ListParams, Patch, PatchParams, PostParams};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::manifest::EnvironmentManifest;
use crate::runner::{
    Container, ContainerUsage, ExtraMount, LABEL_ROLE, LABEL_SESSION, Limits, LineBuf, OutputLine,
    Result, RunnerError, SESSION_STATE, SetupReport, State, Step, Stream, UNIVERSAL, setup_plan,
};
use crate::session_runner::SessionRunner;
use spec::{
    ANNOTATION_HIBERNATED, ANNOTATION_POD, ANNOTATION_SERVICES, SESSION_CONTAINER, label_value,
};

/// How the cluster runner is set up: the five `[node.k8s]` keys
/// ([`K8sConfig::from_settings`]) and what the chart sets around them.
#[derive(Clone, Debug)]
pub struct K8sConfig {
    /// `node.k8s.namespace`: where every session object goes.
    pub namespace: String,
    /// The universal image (`node.image`).
    pub image: String,
    /// An image holding `/usr/local/bin/orrery`, `sh`, `cp` and `mkdir`: copied into each
    /// pod at [`spec::BINARY_DIR`] (the node's own image, in the chart).
    pub orrery_image: String,
    /// `node.k8s.runtime_class`: gVisor's `gvisor`, or the cluster default.
    pub runtime_class: Option<String>,
    /// `node.k8s.storage_class`.
    pub storage_class: Option<String>,
    /// `node.k8s.pool_size`: warm pods. 0: every session starts a pod.
    pub pool_size: u32,
    /// `node.k8s.hibernate_hours`.
    pub hibernate_hours: u64,
    /// The limits pool pods are made with (the node's base limits): a
    /// session asking for others starts a pod of its own.
    pub pool_limits: Limits,
    /// Labels of the node's pods: the only ingress a session pod takes.
    pub node_pods: BTreeMap<String, String>,
    /// Egress denied beside the metadata address (the cluster's node and
    /// service ranges, say).
    pub deny_cidrs: Vec<String>,
    /// A read-only volume of extensions and MCP servers cached by profile
    /// hash, mounted at [`spec::EXTENSION_CACHE_DIR`]. `None`: none.
    pub extension_cache: Option<String>,
    /// `node.k8s.package_cache`: a volume of package caches mounted
    /// read-only at `/caches/<cache>`, as Docker's are. `None`: none.
    pub package_cache: Option<String>,
    /// Directories of the node copied into every pod at `target` when it
    /// starts or resumes (the fixture streams a node runs with): a session
    /// pod mounts no host path.
    pub copies: Vec<ExtraMount>,
    /// The node's copy of each session's `serve` state, `<dir>/<session>`:
    /// copied into a fresh volume when there (a session moved here), and
    /// out of the pod when it hibernates, so the node replicates its log.
    pub session_state: Option<PathBuf>,
    /// More labels on everything created.
    pub labels: BTreeMap<String, String>,
    /// More plain (not secret) environment on every session pod.
    pub env: Vec<String>,
    /// How long a pod may take to run (an image pull included).
    pub start_timeout: Duration,
}

impl Default for K8sConfig {
    fn default() -> Self {
        Self::from_settings(
            &orrery_config::node::K8sSettings::default(),
            Limits::default(),
        )
    }
}

impl K8sConfig {
    /// From `[node.k8s]` and the node's base limits.
    #[must_use]
    pub fn from_settings(s: &orrery_config::node::K8sSettings, pool_limits: Limits) -> Self {
        Self {
            namespace: s.namespace.clone(),
            image: format!("{UNIVERSAL}:latest"),
            orrery_image: s
                .orrery_image
                .clone()
                .unwrap_or_else(|| ORRERY_IMAGE.to_owned()),
            runtime_class: s.runtime_class.clone(),
            storage_class: s.storage_class.clone(),
            pool_size: s.pool_size,
            hibernate_hours: s.hibernate_hours,
            pool_limits,
            node_pods: BTreeMap::from([
                ("app.kubernetes.io/name".to_owned(), "orrery".to_owned()),
                ("app.kubernetes.io/component".to_owned(), "node".to_owned()),
            ]),
            deny_cidrs: Vec::new(),
            extension_cache: s.extension_cache.clone(),
            package_cache: s.package_cache.clone(),
            copies: Vec::new(),
            session_state: None,
            labels: BTreeMap::new(),
            env: Vec::new(),
            start_timeout: Duration::from_secs(300),
        }
    }
}

/// The image `orrery` is copied from when `node.k8s.orrery_image` is unset
/// (`deploy/node.Dockerfile`).
pub const ORRERY_IMAGE: &str = "ghcr.io/kouji-dev/orrery:latest";

pub(crate) fn kerr(context: impl Into<String>) -> impl FnOnce(kube::Error) -> RunnerError {
    let context = context.into();
    move |source| RunnerError::Kube {
        context,
        source: Box::new(source),
    }
}

pub(crate) fn is_status(e: &kube::Error, code: u16) -> bool {
    matches!(e, kube::Error::Api(s) if s.code == code)
}

/// A label selector naming one session.
pub(crate) fn session_selector(session: &str) -> String {
    format!("{LABEL_SESSION}={}", label_value(session))
}

/// Sessions on a cluster, through its API server.
#[derive(Clone)]
pub struct K8sRunner {
    client: kube::Client,
    cfg: K8sConfig,
}

impl std::fmt::Debug for K8sRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("K8sRunner")
            .field("cfg", &self.cfg)
            .finish_non_exhaustive()
    }
}

impl K8sRunner {
    /// Connect as the pod's ServiceAccount (in the cluster) or the
    /// kubeconfig (outside).
    ///
    /// # Errors
    ///
    /// When neither can be read.
    pub async fn connect(cfg: K8sConfig) -> Result<Self> {
        let client = kube::Client::try_default().await.map_err(kerr("connect"))?;
        Ok(Self { client, cfg })
    }

    /// Over an existing client (tests hand one over a fake API server).
    #[must_use]
    pub fn with_client(client: kube::Client, cfg: K8sConfig) -> Self {
        Self { client, cfg }
    }

    /// The configuration.
    #[must_use]
    pub fn config(&self) -> &K8sConfig {
        &self.cfg
    }

    pub(crate) fn pods(&self) -> Api<Pod> {
        Api::namespaced(self.client.clone(), &self.cfg.namespace)
    }
    pub(crate) fn claims(&self) -> Api<PersistentVolumeClaim> {
        Api::namespaced(self.client.clone(), &self.cfg.namespace)
    }
    pub(crate) fn secrets(&self) -> Api<Secret> {
        Api::namespaced(self.client.clone(), &self.cfg.namespace)
    }
    pub(crate) fn policies(&self) -> Api<NetworkPolicy> {
        Api::namespaced(self.client.clone(), &self.cfg.namespace)
    }

    /// Create `pod`, waiting out a pod of the same name still terminating.
    pub(crate) async fn create_pod(&self, pod: &Pod) -> Result<()> {
        let name = pod.metadata.name.clone().unwrap_or_default();
        let deadline = tokio::time::Instant::now() + self.cfg.start_timeout;
        loop {
            match self.pods().create(&PostParams::default(), pod).await {
                Ok(_) => return Ok(()),
                Err(e) if is_status(&e, 409) && tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Err(e) => return Err(kerr(format!("create pod {name}"))(e)),
            }
        }
    }

    /// Wait until the pod runs, its session container started.
    pub(crate) async fn wait_running(&self, name: &str) -> Result<Pod> {
        let deadline = tokio::time::Instant::now() + self.cfg.start_timeout;
        loop {
            let pod = self
                .pods()
                .get(name)
                .await
                .map_err(kerr(format!("get pod {name}")))?;
            let status = pod.status.as_ref();
            match status.and_then(|s| s.phase.as_deref()) {
                Some("Running") => return Ok(pod),
                Some(phase @ ("Failed" | "Succeeded")) => {
                    let why = status.and_then(|s| s.message.clone()).unwrap_or_default();
                    return Err(RunnerError::Pod(format!(
                        "the session's pod {name} stopped ({phase}) before it ran: {why}\n  fix: `kubectl -n {} describe pod {name}`",
                        self.cfg.namespace
                    )));
                }
                _ => {}
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(RunnerError::Pod(format!(
                    "the session's pod {name} did not run within {}s (an image still pulling, or no room on any machine)\n  fix: `kubectl -n {} describe pod {name}`",
                    self.cfg.start_timeout.as_secs(),
                    self.cfg.namespace
                )));
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// The session's workspace volume, by label.
    pub(crate) async fn session_claim(
        &self,
        session: &str,
    ) -> Result<Option<PersistentVolumeClaim>> {
        let list = self
            .claims()
            .list(&ListParams::default().labels(&session_selector(session)))
            .await
            .map_err(kerr("list volumes"))?;
        Ok(list.items.into_iter().next())
    }

    /// Record `pod` on the session's volume: what resume recreates.
    pub(crate) async fn remember_pod(&self, claim: &str, pod: &Pod) -> Result<()> {
        let mut p = pod.clone();
        p.status = None;
        let m = &mut p.metadata;
        m.uid = None;
        m.resource_version = None;
        m.creation_timestamp = None;
        m.managed_fields = None;
        m.generation = None;
        if let Some(spec) = p.spec.as_mut() {
            // Scheduled afresh on resume, maybe on another machine.
            spec.node_name = None;
        }
        let text = serde_json::to_string(&p).unwrap_or_default();
        self.claims()
            .patch(
                claim,
                &PatchParams::default(),
                &Patch::Merge(
                    serde_json::json!({ "metadata": { "annotations": { ANNOTATION_POD: text } } }),
                ),
            )
            .await
            .map_err(kerr(format!("annotate volume {claim}")))?;
        Ok(())
    }

    /// Start a session in a pod of its own (no pool pod fits, or there is no
    /// pool).
    async fn start_fresh(
        &self,
        session_id: &str,
        manifest: &EnvironmentManifest,
        limits: &Limits,
    ) -> Result<Container> {
        let name = spec::session_pod_name(session_id);
        let image = manifest
            .image
            .clone()
            .unwrap_or_else(|| self.cfg.image.clone());
        // A fresh volume name each start: one being deleted keeps its name a while.
        let claim = format!("{name}-{}", &nonce()[..6]);
        let pvc = spec::volume_claim(&self.cfg, &claim, Some(session_id), limits);
        self.claims()
            .create(&PostParams::default(), &pvc)
            .await
            .map_err(kerr(format!("create volume {claim}")))?;
        let pod = spec::pod(
            &self.cfg,
            &spec::PodInput {
                name: &name,
                session: Some(session_id),
                image: &image,
                limits,
                services: &manifest.services,
                claim: &claim,
            },
        );
        self.create_pod(&pod).await?;
        self.remember_pod(&claim, &pod).await?;
        Ok(handle(session_id, &pod))
    }

    /// What every session gets once it has a pod: its env Secret (empty
    /// but for its id until `spawn`) and its NetworkPolicy.
    pub(crate) async fn attach_session_objects(
        &self,
        session_id: &str,
        pod: &str,
        limits: &Limits,
    ) -> Result<()> {
        let secret =
            spec::env_secret(&self.cfg, pod, session_id, &[], "0").map_err(RunnerError::Pod)?;
        replace_or_create(&self.secrets(), &secret).await?;
        let policy = spec::network_policy(&self.cfg, session_id, &limits.network);
        replace_or_create(&self.policies(), &policy).await?;
        Ok(())
    }

    /// Copy a directory of the node into the pod at `to` (a `tar` stream
    /// over an exec): the checkout into `/work`, a fixture directory, a
    /// session's state. Nothing when the directory is empty or missing.
    async fn copy_in(&self, pod: &str, from: &Path, to: &str) -> Result<()> {
        // Its entries, not `.`: the target is a directory the session does
        // not own (a volume's subPath), whose mode and times it cannot set.
        let names: Vec<std::ffi::OsString> = std::fs::read_dir(from)
            .map(|d| d.flatten().map(|e| e.file_name()).collect())
            .unwrap_or_default();
        if names.is_empty() {
            return Ok(());
        }
        let mut tar = tokio::process::Command::new("tar")
            .arg("-C")
            .arg(from)
            .args(["-cf", "-", "--"])
            .args(&names)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| {
                RunnerError::Pod(format!(
                    "`tar` did not start ({e}): the node needs it to copy a workspace into a pod"
                ))
            })?;
        let mut attached = self
            .pods()
            .exec(
                pod,
                ["tar", "-x", "-C", to, "-f", "-"],
                &AttachParams::default()
                    .container(SESSION_CONTAINER)
                    .stdin(true)
                    .stdout(false)
                    .stderr(true),
            )
            .await
            .map_err(kerr(format!("exec in {pod}")))?;
        let status = attached.take_status();
        if let (Some(mut from), Some(mut to)) = (tar.stdout.take(), attached.stdin()) {
            let _ = tokio::io::copy(&mut from, &mut to).await;
            let _ = to.shutdown().await;
        }
        let mut err = String::new();
        if let Some(mut e) = attached.stderr() {
            let _ = e.read_to_string(&mut err).await;
        }
        let code = match status {
            Some(s) => exit_code(s.await.as_ref()),
            None => -1,
        };
        let _ = tar.wait().await;
        if code != 0 {
            return Err(RunnerError::Pod(format!(
                "{} was not copied into {pod}:{to} (exit {code}): {}",
                from.display(),
                err.trim()
            )));
        }
        Ok(())
    }

    /// Copy `from` in the pod onto the node at `to` (made when missing).
    async fn copy_out(&self, pod: &str, from: &str, to: &Path) -> Result<()> {
        std::fs::create_dir_all(to)
            .map_err(|e| RunnerError::Pod(format!("{}: {e}", to.display())))?;
        let mut attached = self
            .pods()
            .exec(
                pod,
                ["tar", "-C", from, "-cf", "-", "."],
                &AttachParams::default()
                    .container(SESSION_CONTAINER)
                    .stdout(true)
                    .stderr(false),
            )
            .await
            .map_err(kerr(format!("exec in {pod}")))?;
        let mut tar = tokio::process::Command::new("tar")
            .arg("-C")
            .arg(to)
            .args(["-xf", "-"])
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| {
                RunnerError::Pod(format!(
                    "`tar` did not start ({e}): the node needs it to copy a workspace out of a pod"
                ))
            })?;
        let status = attached.take_status();
        if let (Some(mut out), Some(mut into)) = (attached.stdout(), tar.stdin.take()) {
            let _ = tokio::io::copy(&mut out, &mut into).await;
            let _ = into.shutdown().await;
        }
        let code = match status {
            Some(s) => exit_code(s.await.as_ref()),
            None => -1,
        };
        let local = tar
            .wait_with_output()
            .await
            .map_err(|e| RunnerError::Pod(e.to_string()))?;
        if code != 0 || !local.status.success() {
            return Err(RunnerError::Pod(format!(
                "{pod}:{from} was not copied out (exit {code}): {}",
                String::from_utf8_lossy(&local.stderr).trim()
            )));
        }
        Ok(())
    }

    /// What a fresh pod of a session gets from the node: the fixture
    /// directories and, into a fresh volume, the session's state when the
    /// node holds it (a session that moved here).
    async fn copy_node_dirs(&self, pod: &str, session: &str, fresh_volume: bool) -> Result<()> {
        for m in &self.cfg.copies {
            self.copy_in(pod, &m.source, &m.target).await?;
        }
        if fresh_volume && let Some(root) = &self.cfg.session_state {
            self.copy_in(pod, &root.join(session), SESSION_STATE)
                .await?;
        }
        Ok(())
    }

    /// Stop the `serve` in the pod, so its store is still.
    async fn quiesce(&self, c: &Container) {
        let mut quiet = |_: OutputLine| {};
        let _ = self.exec(c, STOP_SERVE, None, &mut quiet).await;
    }

    /// Hibernated sessions whose volume has been kept `hibernate_hours`:
    /// the node saves each as a bundle ([`SessionRunner::snapshot`]) and
    /// destroys it.
    ///
    /// # Errors
    ///
    /// When the API fails.
    pub async fn due_for_snapshot(&self, now_unix: u64) -> Result<Vec<String>> {
        let list = self
            .claims()
            .list(&ListParams::default().labels(&format!("{LABEL_ROLE}=session")))
            .await
            .map_err(kerr("list volumes"))?;
        let horizon = self.cfg.hibernate_hours.saturating_mul(3600);
        Ok(list
            .items
            .into_iter()
            .filter_map(|c| {
                let a = c.metadata.annotations?;
                let at: u64 = a.get(ANNOTATION_HIBERNATED)?.parse().ok()?;
                (now_unix.saturating_sub(at) >= horizon)
                    .then(|| a.get(spec::ANNOTATION_SESSION).cloned())
                    .flatten()
            })
            .collect())
    }

    /// Remove everything of a session, by label.
    async fn remove_session(&self, session: &str) -> Result<()> {
        let lp = ListParams::default().labels(&session_selector(session));
        let dp = DeleteParams {
            grace_period_seconds: Some(5),
            ..DeleteParams::default()
        };
        self.pods()
            .delete_collection(&dp, &lp)
            .await
            .map_err(kerr("delete pods"))?;
        self.secrets()
            .delete_collection(&dp, &lp)
            .await
            .map_err(kerr("delete secrets"))?;
        self.policies()
            .delete_collection(&dp, &lp)
            .await
            .map_err(kerr("delete network policies"))?;
        self.claims()
            .delete_collection(&dp, &lp)
            .await
            .map_err(kerr("delete volumes"))?;
        Ok(())
    }
}

async fn replace_or_create<K>(api: &Api<K>, obj: &K) -> Result<()>
where
    K: kube::Resource + Clone + serde::Serialize + serde::de::DeserializeOwned + std::fmt::Debug,
{
    let name = obj.meta().name.clone().unwrap_or_default();
    match api.replace(&name, &PostParams::default(), obj).await {
        Ok(_) => Ok(()),
        Err(e) if is_status(&e, 404) => api
            .create(&PostParams::default(), obj)
            .await
            .map(|_| ())
            .map_err(kerr(format!("create {name}"))),
        Err(e) => Err(kerr(format!("replace {name}"))(e)),
    }
}

/// A session's handle from its pod.
pub(crate) fn handle(session_id: &str, pod: &Pod) -> Container {
    let name = pod.metadata.name.clone().unwrap_or_default();
    let image = pod
        .spec
        .as_ref()
        .and_then(|s| s.containers.iter().find(|c| c.name == SESSION_CONTAINER))
        .and_then(|c| c.image.clone())
        .unwrap_or_default();
    let sidecars: BTreeMap<String, String> = pod
        .metadata
        .annotations
        .as_ref()
        .and_then(|a| a.get(ANNOTATION_SERVICES))
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    Container {
        session_id: session_id.to_owned(),
        id: name.clone(),
        name,
        base_image: image.clone(),
        image,
        network: spec::session_pod_name(session_id),
        sidecars,
        from_cache: false,
        cache_image: String::new(),
        disk_quota: true,
    }
}

/// A random-enough hex string (pool names, revisions): the clock and a
/// counter, hashed.
pub(crate) fn nonce() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = N.fetch_add(1, Ordering::Relaxed);
    blake3::hash(format!("{t}/{n}/{}", std::process::id()).as_bytes()).to_hex()[..16].to_owned()
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// An exec's exit code from its final status: `Success` is 0, a
/// `NonZeroExitCode` carries it in its causes.
#[must_use]
pub fn exit_code(status: Option<&ExecStatus>) -> i64 {
    let Some(s) = status else { return -1 };
    if s.status.as_deref() == Some("Success") {
        return 0;
    }
    s.details
        .as_ref()
        .and_then(|d| d.causes.as_ref())
        .and_then(|cs| cs.iter().find(|c| c.reason.as_deref() == Some("ExitCode")))
        .and_then(|c| c.message.as_deref()?.parse().ok())
        .unwrap_or(-1)
}

/// What an exec ends with.
pub type ExecStatus = k8s_openapi::apimachinery::pkg::apis::meta::v1::Status;

/// The shell `spawn` runs: wait for the env Secret's revision `$1` to reach
/// the pod, export each of its keys, start the rest of the arguments in
/// their own session, detached. 120 s covers the kubelet's sync period, for
/// when the pod update did not wake it.
pub const SPAWN_SCRIPT: &str = r#"rev="$1"; shift; d=/run/orrery/env; n=0
until [ "$(cat "$d/ORRERY_ENV_REV" 2>/dev/null)" = "$rev" ]; do
  n=$((n+1)); if [ "$n" -gt 1200 ]; then echo "orrery: the session's env Secret did not reach the pod within 120s" >&2; exit 70; fi
  sleep 0.1
done
for f in "$d"/*; do k="${f##*/}"; [ "$k" = ORRERY_ENV_REV ] && continue; export "$k=$(cat "$f")"; done
cd /work && setsid "$@" </dev/null >/dev/null 2>&1 &"#;

/// A Kubernetes quantity (`250m`, `1.5Gi`, `123456n`, `2`) as a number.
#[must_use]
pub fn parse_quantity(q: &str) -> Option<f64> {
    let q = q.trim();
    let split = q.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(q.len());
    let (num, unit) = q.split_at(split);
    let n: f64 = num.parse().ok()?;
    let mult = match unit {
        "" => 1.0,
        "n" => 1e-9,
        "u" => 1e-6,
        "m" => 1e-3,
        "k" => 1e3,
        "M" => 1e6,
        "G" => 1e9,
        "T" => 1e12,
        "Ki" => 1024.0,
        "Mi" => 1024.0 * 1024.0,
        "Gi" => 1024.0 * 1024.0 * 1024.0,
        "Ti" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some(n * mult)
}

/// `metrics.k8s.io`'s pod metrics → the session container's usage.
#[must_use]
pub fn usage_of_metrics(metrics: &serde_json::Value, mem_limit: Option<u64>) -> ContainerUsage {
    let c = metrics["containers"]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["name"] == SESSION_CONTAINER));
    let q = |k: &str| {
        c.and_then(|c| c["usage"][k].as_str())
            .and_then(parse_quantity)
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    ContainerUsage {
        cpu_pct: q("cpu").map(|cores| (cores * 1000.0).round() / 10.0),
        mem_bytes: q("memory").map(|b| b as u64),
        mem_limit_bytes: mem_limit,
        pids: None,
        pids_limit: None,
    }
}

#[async_trait]
impl SessionRunner for K8sRunner {
    fn image(&self) -> String {
        self.cfg.image.clone()
    }

    async fn ping(&self) -> Result<()> {
        self.client
            .apiserver_version()
            .await
            .map_err(kerr("version"))?;
        Ok(())
    }

    async fn start(
        &self,
        session_id: &str,
        workspace: &Path,
        manifest: &EnvironmentManifest,
        limits: &Limits,
    ) -> Result<Container> {
        if !workspace.is_dir() {
            return Err(RunnerError::Workspace(workspace.to_path_buf()));
        }
        let claimed = if pool::fits(&self.cfg, manifest, limits) {
            self.claim(session_id).await?
        } else {
            None
        };
        let c = match claimed {
            Some(c) => {
                // The pool gives one pod away: make the next one now.
                let me = self.clone();
                tokio::spawn(async move {
                    let _ = me.refill().await;
                });
                c
            }
            None => {
                let _ = self.remove_session(session_id).await;
                match self.start_fresh(session_id, manifest, limits).await {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = self.remove_session(session_id).await;
                        return Err(e);
                    }
                }
            }
        };
        let up = async {
            self.attach_session_objects(session_id, &c.id, limits)
                .await?;
            self.wait_running(&c.id).await?;
            self.copy_in(&c.id, workspace, "/work").await?;
            self.copy_node_dirs(&c.id, session_id, true).await
        };
        if let Err(e) = up.await {
            let _ = self.destroy(&c).await;
            return Err(e);
        }
        Ok(c)
    }

    async fn setup(
        &self,
        c: &Container,
        manifest: &EnvironmentManifest,
        on_line: &mut (dyn FnMut(OutputLine) + Send),
    ) -> Result<SetupReport> {
        let mut silent = |_: OutputLine| {};
        let has_mise = self.exec(c, "command -v mise", None, &mut silent).await? == 0;
        let mut steps = Vec::new();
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
        // No layer to commit: extensions and MCP servers come from the
        // cache volume by profile hash, toolchains from the image.
        Ok(SetupReport {
            from_cache: false,
            steps,
            ok,
            committed: None,
        })
    }

    async fn exec(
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
        let line = format!("cd {} && {cmd}", shell_quote(&workdir));
        let mut attached = self
            .pods()
            .exec(
                &c.id,
                ["sh".to_owned(), "-lc".to_owned(), line],
                &AttachParams::default()
                    .container(SESSION_CONTAINER)
                    .stdout(true)
                    .stderr(true),
            )
            .await
            .map_err(kerr(format!("exec in {}", c.name)))?;
        let status = attached.take_status();
        let (mut so, mut se) = (attached.stdout(), attached.stderr());
        let (mut out, mut err) = (LineBuf::default(), LineBuf::default());
        let (mut b1, mut b2) = ([0u8; 8192], [0u8; 8192]);
        while so.is_some() || se.is_some() {
            tokio::select! {
                n = async { so.as_mut().expect("guarded").read(&mut b1).await }, if so.is_some() => match n {
                    Ok(0) | Err(_) => so = None,
                    Ok(n) => out.push(&b1[..n], Stream::Stdout, on_line),
                },
                n = async { se.as_mut().expect("guarded").read(&mut b2).await }, if se.is_some() => match n {
                    Ok(0) | Err(_) => se = None,
                    Ok(n) => err.push(&b2[..n], Stream::Stderr, on_line),
                },
            }
        }
        out.finish(Stream::Stdout, on_line);
        err.finish(Stream::Stderr, on_line);
        Ok(match status {
            Some(s) => exit_code(s.await.as_ref()),
            None => -1,
        })
    }

    async fn spawn(&self, c: &Container, argv: &[String], env: &[String]) -> Result<()> {
        let rev = nonce();
        let secret = spec::env_secret(&self.cfg, &c.id, &c.session_id, env, &rev)
            .map_err(RunnerError::Pod)?;
        replace_or_create(&self.secrets(), &secret).await?;
        // A pod update makes the kubelet sync its volumes now, not at its
        // next period.
        self.pods()
            .patch(
                &c.id,
                &PatchParams::default(),
                &Patch::Merge(serde_json::json!({ "metadata": { "annotations": { spec::ANNOTATION_ENV_REV: rev } } })),
            )
            .await
            .map_err(kerr(format!("annotate pod {}", c.id)))?;
        let mut cmd = vec![
            "sh".to_owned(),
            "-c".to_owned(),
            SPAWN_SCRIPT.to_owned(),
            "orrery-spawn".to_owned(),
            rev,
        ];
        cmd.extend(argv.iter().cloned());
        let mut attached = self
            .pods()
            .exec(
                &c.id,
                cmd,
                &AttachParams::default()
                    .container(SESSION_CONTAINER)
                    .stdout(false)
                    .stderr(true),
            )
            .await
            .map_err(kerr(format!("exec in {}", c.name)))?;
        let status = attached.take_status();
        let mut err = String::new();
        if let Some(mut e) = attached.stderr() {
            let _ = e.read_to_string(&mut err).await;
        }
        let code = match status {
            Some(s) => exit_code(s.await.as_ref()),
            None => -1,
        };
        if code != 0 {
            return Err(RunnerError::Pod(format!(
                "{} did not start in {} (exit {code}): {}",
                argv.join(" "),
                c.name,
                err.trim()
            )));
        }
        Ok(())
    }

    async fn endpoint(&self, c: &Container, port: u16) -> Result<Option<SocketAddr>> {
        let pod = self.pods().get_opt(&c.id).await.map_err(kerr("get pod"))?;
        Ok(pod
            .and_then(|p| p.status)
            .filter(|s| s.phase.as_deref() == Some("Running"))
            .and_then(|s| s.pod_ip)
            .and_then(|ip| ip.parse::<IpAddr>().ok())
            .map(|ip| SocketAddr::new(ip, port)))
    }

    async fn hibernate(&self, c: &Container) -> Result<()> {
        // The state out first, best effort (a pod already gone keeps the
        // node's last copy): the node replicates the log from it.
        if let Some(root) = &self.cfg.session_state
            && self.state(c).await? == State::Running
        {
            self.quiesce(c).await;
            let _ = self
                .copy_out(&c.id, SESSION_STATE, &root.join(&c.session_id))
                .await;
        }
        if let Some(claim) = self.session_claim(&c.session_id).await?
            && let Some(name) = claim.metadata.name
        {
            self.claims()
                .patch(
                    &name,
                    &PatchParams::default(),
                    &Patch::Merge(serde_json::json!({ "metadata": { "annotations": { ANNOTATION_HIBERNATED: now_unix().to_string() } } })),
                )
                .await
                .map_err(kerr(format!("annotate volume {name}")))?;
        }
        match self
            .pods()
            .delete(
                &c.id,
                &DeleteParams {
                    grace_period_seconds: Some(5),
                    ..DeleteParams::default()
                },
            )
            .await
        {
            Ok(_) => Ok(()),
            Err(e) if is_status(&e, 404) => Ok(()),
            Err(e) => Err(kerr(format!("delete pod {}", c.id))(e)),
        }
    }

    async fn resume(&self, c: &Container) -> Result<()> {
        if self.state(c).await? == State::Running {
            return Ok(());
        }
        let claim = self.session_claim(&c.session_id).await?;
        let saved = claim
            .as_ref()
            .and_then(|v| v.metadata.annotations.as_ref())
            .and_then(|a| a.get(ANNOTATION_POD))
            .and_then(|t| serde_json::from_str::<Pod>(t).ok());
        let (Some(claim), Some(pod)) = (claim, saved) else {
            return Err(RunnerError::Pod(format!(
                "session {} has no volume holding its pod, so it cannot resume\n  fix: end it and start it again (Cloud keeps its log)",
                c.session_id
            )));
        };
        if self
            .pods()
            .get_opt(&c.id)
            .await
            .map_err(kerr("get pod"))?
            .is_some()
        {
            // Stopped but there (`Failed`): replaced by a fresh one.
            let _ = self.pods().delete(&c.id, &DeleteParams::default()).await;
        }
        self.create_pod(&pod).await?;
        if let Some(name) = claim.metadata.name {
            let _ = self
                .claims()
                .patch(
                    &name,
                    &PatchParams::default(),
                    &Patch::Merge(serde_json::json!({ "metadata": { "annotations": { ANNOTATION_HIBERNATED: null } } })),
                )
                .await;
        }
        self.wait_running(&c.id).await?;
        // A fresh pod: its emptyDirs are, too.
        self.copy_node_dirs(&c.id, &c.session_id, false).await
    }

    async fn reconcile(&self) -> Result<()> {
        self.refill().await.map(|_| ())
    }

    async fn due_for_snapshot(&self, now_unix: u64) -> Result<Vec<String>> {
        K8sRunner::due_for_snapshot(self, now_unix).await
    }

    async fn snapshot(&self, c: &Container, into: &Path) -> Result<bool> {
        if self.state(c).await? != State::Running {
            self.resume(c).await?;
        }
        self.quiesce(c).await;
        self.copy_out(&c.id, "/work", &into.join("work")).await?;
        self.copy_out(&c.id, SESSION_STATE, &into.join("state"))
            .await?;
        Ok(true)
    }

    async fn save_state(&self, c: &Container, into: &Path) -> Result<bool> {
        if self.state(c).await? != State::Running {
            self.resume(c).await?;
        }
        self.quiesce(c).await;
        self.copy_out(&c.id, SESSION_STATE, into).await?;
        Ok(true)
    }

    async fn destroy(&self, c: &Container) -> Result<()> {
        // A claimed pool pod is labelled with its session too: it goes, and
        // is never handed to another session.
        let _ = self
            .pods()
            .delete(
                &c.id,
                &DeleteParams {
                    grace_period_seconds: Some(5),
                    ..DeleteParams::default()
                },
            )
            .await;
        self.remove_session(&c.session_id).await
    }

    async fn stats(&self, c: &Container) -> Result<ContainerUsage> {
        let pod = self.pods().get_opt(&c.id).await.map_err(kerr("get pod"))?;
        let limit = pod
            .as_ref()
            .and_then(|p| p.spec.as_ref())
            .and_then(|s| s.containers.iter().find(|c| c.name == SESSION_CONTAINER))
            .and_then(|c| c.resources.as_ref())
            .and_then(|r| r.limits.as_ref())
            .and_then(|l| l.get("memory"))
            .and_then(|q| parse_quantity(&q.0))
            .map(|b| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let b = b as u64;
                b
            });
        let url = format!(
            "/apis/metrics.k8s.io/v1beta1/namespaces/{}/pods/{}",
            self.cfg.namespace, c.id
        );
        let req = http::Request::get(url)
            .body(Vec::new())
            .map_err(|e| RunnerError::Pod(format!("metrics request: {e}")))?;
        match self.client.request::<serde_json::Value>(req).await {
            Ok(m) => Ok(usage_of_metrics(&m, limit)),
            // No metrics-server, or no sample yet: nothing to say.
            Err(e) if is_status(&e, 404) || is_status(&e, 503) => Ok(ContainerUsage {
                mem_limit_bytes: limit,
                ..ContainerUsage::default()
            }),
            Err(e) => Err(kerr("pod metrics")(e)),
        }
    }

    async fn state(&self, c: &Container) -> Result<State> {
        if let Some(p) = self.pods().get_opt(&c.id).await.map_err(kerr("get pod"))? {
            let running = p.status.and_then(|s| s.phase).as_deref() == Some("Running");
            return Ok(if running {
                State::Running
            } else {
                State::Stopped
            });
        }
        Ok(if self.session_claim(&c.session_id).await?.is_some() {
            State::Stopped
        } else {
            State::Missing
        })
    }

    async fn find(&self, session_id: &str) -> Result<Option<Container>> {
        let lp = ListParams::default().labels(&session_selector(session_id));
        let pods = self.pods().list(&lp).await.map_err(kerr("list pods"))?;
        if let Some(p) = pods.items.first() {
            return Ok(Some(handle(session_id, p)));
        }
        // Hibernated: the pod is on its volume.
        Ok(self
            .session_claim(session_id)
            .await?
            .and_then(|v| v.metadata.annotations)
            .and_then(|a| a.get(ANNOTATION_POD).cloned())
            .and_then(|t| serde_json::from_str::<Pod>(&t).ok())
            .map(|p| handle(session_id, &p)))
    }
}

/// Stops a pod's `orrery serve` (the binary at `/opt/orrery`), and waits a
/// moment for its store to close.
pub const STOP_SERVE: &str = "pkill -TERM -f /opt/orrery/orrery 2>/dev/null; sleep 1; true";

/// `'…'` for `sh`.
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use spec::{ENV_DIR, ENV_REV};

    #[test]
    fn quantities_read() {
        assert_eq!(parse_quantity("250m"), Some(0.25));
        assert_eq!(parse_quantity("1500000000n"), Some(1.5));
        assert_eq!(parse_quantity("2"), Some(2.0));
        assert_eq!(parse_quantity("512Mi"), Some(512.0 * 1024.0 * 1024.0));
        assert_eq!(parse_quantity("1k"), Some(1000.0));
        assert_eq!(parse_quantity("lots"), None);
    }

    #[test]
    fn pod_metrics_read_as_docker_stats_do() {
        let m = serde_json::json!({ "containers": [
            { "name": "svc-postgres", "usage": { "cpu": "1", "memory": "1Gi" } },
            { "name": "session", "usage": { "cpu": "1500m", "memory": "256Mi" } },
        ] });
        let u = usage_of_metrics(&m, Some(2 << 30));
        assert_eq!(u.cpu_pct, Some(150.0), "percent of one core");
        assert_eq!(u.mem_bytes, Some(256 << 20));
        assert_eq!(u.mem_limit_bytes, Some(2 << 30));
        assert_eq!(
            usage_of_metrics(&serde_json::json!({}), None),
            ContainerUsage::default()
        );
    }

    #[test]
    fn exit_codes_come_from_the_status() {
        let s = |v: serde_json::Value| serde_json::from_value::<ExecStatus>(v).unwrap();
        assert_eq!(
            exit_code(Some(&s(serde_json::json!({ "status": "Success" })))),
            0
        );
        let failed = s(serde_json::json!({
            "status": "Failure", "reason": "NonZeroExitCode",
            "details": { "causes": [{ "reason": "ExitCode", "message": "3" }] },
        }));
        assert_eq!(exit_code(Some(&failed)), 3);
        assert_eq!(exit_code(None), -1);
    }

    #[test]
    fn spawn_waits_for_its_revision_and_never_puts_a_secret_on_the_command_line() {
        assert!(SPAWN_SCRIPT.contains(ENV_DIR) && SPAWN_SCRIPT.contains(ENV_REV));
        assert!(
            SPAWN_SCRIPT.contains("setsid \"$@\""),
            "argv is passed as arguments, unquoted by nobody"
        );
    }
}
