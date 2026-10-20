//! The warm pool (platform decision 0015 §2): `pool_size` generic pods, the
//! image pulled, each with an empty workspace volume, waiting unclaimed.
//!
//! - **Claim** ([`K8sRunner::claim`]): the first running warm pod made with
//!   the session's limits is relabelled to the session, guarded by its
//!   `resourceVersion`: two nodes claiming at once get two pods, or one gets
//!   none and starts a pod of its own. Its volume follows. The profile and
//!   its keys arrive through the session's env Secret, written before
//!   `orrery serve` starts (`spawn`).
//! - **Never reused**: a claimed pod is destroyed with its session.
//! - **Refill** ([`K8sRunner::refill`]): after each claim, and on the node's
//!   reconcile tick. Failed warm pods and pods made with other limits go.
//!
//! A session with services, another image or other limits does not fit a
//! pool pod ([`fits`]) and starts its own.

use k8s_openapi::api::core::v1::Pod;
use kube::api::{DeleteParams, ListParams, Patch, PatchParams, PostParams};
use serde_json::json;

use super::spec::{self, LABEL_LIMITS, LABEL_POOL, claimed_labels, limits_hash};
use super::{K8sConfig, K8sRunner, handle, is_status, kerr, nonce};
use crate::manifest::EnvironmentManifest;
use crate::runner::{Container, LABEL_ROLE, Limits, Result};

/// Whether a session can take a pool pod: there is a pool, it asks for no
/// service, the pool's image and the pool's limits.
#[must_use]
pub fn fits(cfg: &K8sConfig, manifest: &EnvironmentManifest, limits: &Limits) -> bool {
    cfg.pool_size > 0
        && manifest.services.is_empty()
        && manifest.image.as_deref().is_none_or(|i| i == cfg.image)
        && limits_hash(limits) == limits_hash(&cfg.pool_limits)
}

/// The selector of warm pool pods made with `limits`.
#[must_use]
pub fn warm_selector(limits: &Limits) -> String {
    format!(
        "{LABEL_ROLE}=pool,{LABEL_POOL}=warm,{LABEL_LIMITS}={}",
        limits_hash(limits)
    )
}

/// What a refill does with the warm pods it found: how many to make, and
/// which to remove (failed, or made with other limits).
#[must_use]
pub fn plan(cfg: &K8sConfig, warm: &[Pod]) -> (usize, Vec<String>) {
    let want = limits_hash(&cfg.pool_limits);
    let size = usize::try_from(cfg.pool_size).unwrap_or(usize::MAX);
    let mut keep = 0usize;
    let mut remove = Vec::new();
    for p in warm {
        let name = p.metadata.name.clone().unwrap_or_default();
        let gone = p.metadata.deletion_timestamp.is_some();
        let phase = p.status.as_ref().and_then(|s| s.phase.as_deref());
        let stale = p.metadata.labels.as_ref().and_then(|l| l.get(LABEL_LIMITS)) != Some(&want);
        if gone {
            continue;
        }
        // Over size too: two refills at once both made the one missing.
        if stale || matches!(phase, Some("Failed" | "Succeeded")) || keep >= size {
            remove.push(name);
        } else {
            keep += 1;
        }
    }
    (size.saturating_sub(keep), remove)
}

fn volume_of(pod: &Pod) -> Option<String> {
    pod.spec
        .as_ref()?
        .volumes
        .as_ref()?
        .iter()
        .find(|v| v.name == "work")?
        .persistent_volume_claim
        .as_ref()
        .map(|c| c.claim_name.clone())
}

impl K8sRunner {
    /// Bring the pool to `pool_size` warm pods. Returns how many were made.
    ///
    /// # Errors
    ///
    /// When the API fails.
    pub async fn refill(&self) -> Result<usize> {
        let cfg = self.config();
        let all = self
            .pods()
            .list(&ListParams::default().labels(&format!("{LABEL_ROLE}=pool,{LABEL_POOL}=warm")))
            .await
            .map_err(kerr("list pool pods"))?;
        let (make, remove) = plan(cfg, &all.items);
        for name in remove {
            let pod = all
                .items
                .iter()
                .find(|p| p.metadata.name.as_deref() == Some(&name));
            let _ = self.pods().delete(&name, &DeleteParams::default()).await;
            if let Some(v) = pod.and_then(volume_of) {
                let _ = self.claims().delete(&v, &DeleteParams::default()).await;
            }
        }
        for _ in 0..make {
            let name = format!("orrery-pool-{}", &nonce()[..10]);
            let limits = &cfg.pool_limits;
            let pvc = spec::volume_claim(cfg, &name, None, limits);
            self.claims()
                .create(&PostParams::default(), &pvc)
                .await
                .map_err(kerr(format!("create volume {name}")))?;
            let pod = spec::pod(
                cfg,
                &spec::PodInput {
                    name: &name,
                    session: None,
                    image: &cfg.image,
                    limits,
                    services: &[],
                    claim: &name,
                },
            );
            self.create_pod(&pod).await?;
        }
        Ok(make)
    }

    /// Take a warm pool pod for `session_id`: `None` when none is free.
    ///
    /// # Errors
    ///
    /// When the API fails after a pod was taken (it is then destroyed).
    pub async fn claim(&self, session_id: &str) -> Result<Option<Container>> {
        let cfg = self.config();
        let mut warm = self
            .pods()
            .list(&ListParams::default().labels(&warm_selector(&cfg.pool_limits)))
            .await
            .map_err(kerr("list pool pods"))?
            .items;
        warm.retain(|p| {
            p.metadata.deletion_timestamp.is_none()
                && p.status.as_ref().and_then(|s| s.phase.as_deref()) == Some("Running")
        });
        warm.sort_by(|a, b| a.metadata.name.cmp(&b.metadata.name));
        for p in warm {
            let Some(name) = p.metadata.name.clone() else {
                continue;
            };
            let patch = json!({ "metadata": {
                // The guard: a pod another claim relabelled first is not ours.
                "resourceVersion": p.metadata.resource_version,
                "labels": claimed_labels(session_id),
                "annotations": {
                    spec::ANNOTATION_SESSION: session_id,
                    spec::ANNOTATION_NETWORK: cfg.pool_limits.network.as_key(),
                },
            } });
            let pod = match self
                .pods()
                .patch(&name, &PatchParams::default(), &Patch::Merge(&patch))
                .await
            {
                Ok(pod) => pod,
                Err(e) if is_status(&e, 409) || is_status(&e, 404) => continue,
                Err(e) => return Err(kerr(format!("claim pod {name}"))(e)),
            };
            let c = handle(session_id, &pod);
            let taken = async {
                if let Some(v) = volume_of(&pod) {
                    self.claims()
                        .patch(
                            &v,
                            &PatchParams::default(),
                            &Patch::Merge(json!({ "metadata": {
                                "labels": claimed_labels(session_id),
                                "annotations": { spec::ANNOTATION_SESSION: session_id },
                            } })),
                        )
                        .await
                        .map_err(kerr(format!("claim volume {v}")))?;
                    self.remember_pod(&v, &pod).await?;
                }
                Ok::<_, crate::RunnerError>(())
            };
            if let Err(e) = taken.await {
                use crate::SessionRunner as _;
                let _ = self.destroy(&c).await;
                return Err(e);
            }
            return Ok(Some(c));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool_pod(name: &str, phase: &str, limits: &Limits) -> Pod {
        let cfg = K8sConfig::default();
        let mut p = spec::pod(
            &cfg,
            &spec::PodInput {
                name,
                session: None,
                image: &cfg.image,
                limits,
                services: &[],
                claim: name,
            },
        );
        p.status = Some(serde_json::from_value(json!({ "phase": phase })).unwrap());
        p
    }

    #[test]
    fn a_refill_makes_what_is_missing_and_drops_what_cannot_serve() {
        let cfg = K8sConfig {
            pool_size: 3,
            ..K8sConfig::default()
        };
        let base = cfg.pool_limits.clone();
        let other = Limits {
            pids: 1,
            ..base.clone()
        };
        let warm = vec![
            pool_pod("a", "Running", &base),
            pool_pod("b", "Pending", &base),
            pool_pod("c", "Failed", &base),
            pool_pod("d", "Running", &other),
        ];
        let (make, remove) = plan(&cfg, &warm);
        assert_eq!(make, 1, "a and b count, c and d do not");
        assert_eq!(remove, vec!["c".to_owned(), "d".to_owned()]);
        assert_eq!(
            plan(
                &K8sConfig {
                    pool_size: 0,
                    ..cfg.clone()
                },
                &[]
            )
            .0,
            0
        );
        assert_eq!(plan(&cfg, &[]).0, 3);
        let over = vec![
            pool_pod("x", "Running", &base),
            pool_pod("y", "Running", &base),
        ];
        let one = K8sConfig {
            pool_size: 1,
            ..cfg.clone()
        };
        assert_eq!(
            plan(&one, &over),
            (0, vec!["y".to_owned()]),
            "an extra one goes"
        );
    }

    #[test]
    fn only_a_plain_session_fits_a_pool_pod() {
        let cfg = K8sConfig::default();
        let plain = EnvironmentManifest::default();
        assert!(fits(&cfg, &plain, &cfg.pool_limits));
        let services = EnvironmentManifest {
            services: vec![crate::Service {
                name: "pg".into(),
                image: "postgres:16".into(),
                env: Default::default(),
            }],
            ..EnvironmentManifest::default()
        };
        assert!(
            !fits(&cfg, &services, &cfg.pool_limits),
            "a sidecar cannot join a running pod"
        );
        let image = EnvironmentManifest {
            image: Some("other:1".into()),
            ..EnvironmentManifest::default()
        };
        assert!(!fits(&cfg, &image, &cfg.pool_limits));
        let bigger = Limits {
            memory_bytes: 4 << 30,
            ..cfg.pool_limits.clone()
        };
        assert!(!fits(&cfg, &plain, &bigger));
        assert!(!fits(
            &K8sConfig {
                pool_size: 0,
                ..cfg.clone()
            },
            &plain,
            &cfg.pool_limits
        ));
    }
}
