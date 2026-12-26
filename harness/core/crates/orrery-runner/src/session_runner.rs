//! The session runner as a trait (platform decision 0015 §1): what the node
//! asks of whatever runs its sessions. [`Runner`] (Docker, one container per
//! session) is one implementation; `k8s::K8sRunner` (behind the `k8s`
//! feature, one pod per session) is the other.
//!
//! A session's handle is a [`Container`] for both: on Kubernetes its `id` and
//! `name` are the pod's name, `network` its NetworkPolicy, `sidecars` the
//! service names → their containers in the pod. What only Docker has (the
//! cache layer commit, the daemon client, cache-image pruning) stays on
//! [`Runner`] itself.

use std::net::SocketAddr;
use std::path::Path;

use async_trait::async_trait;

use crate::manifest::EnvironmentManifest;
use crate::runner::{
    Container, ContainerUsage, Limits, OutputLine, Result, Runner, SetupReport, State,
};

/// What runs a node's sessions: Docker on one machine, or a cluster.
#[async_trait]
pub trait SessionRunner: Send + Sync {
    /// The base image sessions start from (the `starting` report names it).
    fn image(&self) -> String;

    /// Check the backend answers (the daemon, the API server).
    async fn ping(&self) -> Result<()>;

    /// The memory of the machine sessions share, when there is one: Docker's
    /// host. `None` on a cluster, where limits come from configuration alone.
    async fn machine_memory(&self) -> Result<Option<u64>> {
        Ok(None)
    }

    /// Start the session (and its sidecars) on `workspace` under `limits`.
    async fn start(
        &self,
        session_id: &str,
        workspace: &Path,
        manifest: &EnvironmentManifest,
        limits: &Limits,
    ) -> Result<Container>;

    /// Run the manifest's toolchains and installs, in order.
    async fn setup(
        &self,
        c: &Container,
        manifest: &EnvironmentManifest,
        on_line: &mut (dyn FnMut(OutputLine) + Send),
    ) -> Result<SetupReport>;

    /// Run `cmd` with `sh -lc` in `/work/<dir>`; the exit code.
    async fn exec(
        &self,
        c: &Container,
        cmd: &str,
        dir: Option<&str>,
        on_line: &mut (dyn FnMut(OutputLine) + Send),
    ) -> Result<i64>;

    /// Start `argv` with `env` (`KEY=value`) and leave it running.
    async fn spawn(&self, c: &Container, argv: &[String], env: &[String]) -> Result<()>;

    /// Where the node reaches `port` of the session now: Docker's loopback
    /// binding, or the pod's IP. `None` while it has none.
    async fn endpoint(&self, c: &Container, port: u16) -> Result<Option<SocketAddr>>;

    /// Stop the session, keeping its workspace.
    async fn hibernate(&self, c: &Container) -> Result<()>;

    /// Bring a hibernated session back.
    async fn resume(&self, c: &Container) -> Result<()>;

    /// Remove the session and everything it holds but the workspace on the
    /// node (Docker) or everything (a cluster: the volume too).
    async fn destroy(&self, c: &Container) -> Result<()>;

    /// CPU and memory now.
    async fn stats(&self, c: &Container) -> Result<ContainerUsage>;

    /// Whether the session runs.
    async fn state(&self, c: &Container) -> Result<State>;

    /// Remove what is cached but unused (Docker's cache-layer images);
    /// what went. Nothing on a cluster.
    async fn prune(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// The node's reconcile tick: refill the warm pool (a cluster).
    async fn reconcile(&self) -> Result<()> {
        Ok(())
    }

    /// Hibernated sessions kept long enough that the node snapshots them
    /// and lets their volume go (`node.k8s.hibernate_hours`). None on Docker,
    /// whose workspaces are the node's own.
    async fn due_for_snapshot(&self, _now_unix: u64) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// The hosts the session asked for and was refused (`session.network`),
    /// each once. Empty where nothing filters.
    async fn refused(&self, _c: &Container) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// Rebuild a session's handle from its labels.
    async fn find(&self, session_id: &str) -> Result<Option<Container>>;

    /// The session's writable layer in bytes, where there is one.
    async fn layer_size(&self, _c: &Container) -> Result<Option<u64>> {
        Ok(None)
    }

    /// Bring a session's workspace and its `serve`'s state onto the node,
    /// at `into/work` and `into/state`, so the node can build a handoff
    /// bundle of it (decision 0014 §3, `cmd/handoff.rs`) and replicate its
    /// log. A hibernated session is brought up for the copy, and left so.
    /// `false`: they live on the node already (Docker's bind mounts), at the
    /// session's workspace and its state directory.
    async fn snapshot(&self, _c: &Container, _into: &Path) -> Result<bool> {
        Ok(false)
    }

    /// Bring only the `serve`'s state onto the node, at `into`: what a
    /// session's end saves before its volume goes, so rows its pod never
    /// pushed still reach Cloud. `false`: the state lives on the node already.
    async fn save_state(&self, _c: &Container, _into: &Path) -> Result<bool> {
        Ok(false)
    }
}

#[async_trait]
impl SessionRunner for Runner {
    fn image(&self) -> String {
        self.config().image.clone()
    }
    async fn ping(&self) -> Result<()> {
        Runner::ping(self).await
    }
    async fn machine_memory(&self) -> Result<Option<u64>> {
        Runner::machine_memory(self).await
    }
    async fn start(
        &self,
        session_id: &str,
        workspace: &Path,
        manifest: &EnvironmentManifest,
        limits: &Limits,
    ) -> Result<Container> {
        Runner::start(self, session_id, workspace, manifest, limits).await
    }
    async fn setup(
        &self,
        c: &Container,
        manifest: &EnvironmentManifest,
        on_line: &mut (dyn FnMut(OutputLine) + Send),
    ) -> Result<SetupReport> {
        Runner::setup(self, c, manifest, on_line).await
    }
    async fn exec(
        &self,
        c: &Container,
        cmd: &str,
        dir: Option<&str>,
        on_line: &mut (dyn FnMut(OutputLine) + Send),
    ) -> Result<i64> {
        Runner::exec(self, c, cmd, dir, on_line).await
    }
    async fn spawn(&self, c: &Container, argv: &[String], env: &[String]) -> Result<()> {
        Runner::spawn(self, c, argv, env).await
    }
    async fn endpoint(&self, c: &Container, port: u16) -> Result<Option<SocketAddr>> {
        Ok(Runner::host_port(self, c, port)
            .await?
            .map(|p| SocketAddr::from(([127, 0, 0, 1], p))))
    }
    async fn hibernate(&self, c: &Container) -> Result<()> {
        Runner::hibernate(self, c).await
    }
    async fn resume(&self, c: &Container) -> Result<()> {
        Runner::resume(self, c).await
    }
    async fn destroy(&self, c: &Container) -> Result<()> {
        Runner::destroy(self, c).await
    }
    async fn stats(&self, c: &Container) -> Result<ContainerUsage> {
        Runner::stats(self, c).await
    }
    async fn state(&self, c: &Container) -> Result<State> {
        Runner::state(self, c).await
    }
    async fn refused(&self, c: &Container) -> Result<Vec<String>> {
        Runner::refused(self, c).await
    }
    async fn find(&self, session_id: &str) -> Result<Option<Container>> {
        Runner::find(self, session_id).await
    }
    async fn layer_size(&self, c: &Container) -> Result<Option<u64>> {
        Runner::layer_size(self, c).await
    }
    async fn prune(&self) -> Result<Vec<String>> {
        Runner::prune_cache_images(self, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_docker_runner_is_a_session_runner() {
        fn object_safe(_: Option<&dyn SessionRunner>) {}
        fn shared<T: SessionRunner + Clone + 'static>() {}
        object_safe(None);
        shared::<Runner>();
    }
}
