//! Which sessions a joined node replicates, and the loop that drives
//! [`crate::sync`] for them (the `cloud` feature, harness decision 0059).

pub use crate::sync::*;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The sessions this node replicates, beside `host-sessions.json`.
const TRACKED: &str = "cloud-sync.json";

/// The container sessions whose store the node can read: each one's own
/// state mount (`container-state/<id>/sessions.db`), once its `serve` named
/// the session inside.
fn containers(dir: &Path) -> Vec<Tracked> {
    use crate::cmd::node_sessions::{CONTAINER_SESSIONS, CONTAINER_STATE, Remembered};
    let rows: Vec<Remembered> = std::fs::read_to_string(dir.join(CONTAINER_SESSIONS))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    rows.into_iter()
        .filter_map(|r| {
            let db = dir.join(CONTAINER_STATE).join(&r.id).join("sessions.db");
            Some(Tracked {
                kernel: r.inner?,
                remote: r.id,
                db,
            })
            .filter(|t| t.db.exists())
        })
        .collect()
}

/// The sessions to replicate: those the node holds now, host and container,
/// and those it held and has not finished pushing.
fn tracked(dir: &Path) -> Vec<Tracked> {
    let mut all: Vec<Tracked> = std::fs::read_to_string(dir.join(TRACKED))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let held = crate::cmd::node_sessions::HostLedger::read(
        &dir.join(crate::cmd::node_sessions::HOST_SESSIONS),
    );
    for r in held {
        let db = r.store.join("sessions.db");
        if !all.iter().any(|t| t.remote == r.id) && db.exists() {
            all.push(Tracked {
                remote: r.id,
                kernel: r.kernel,
                db,
            });
        }
    }
    for t in containers(dir).into_iter().chain(live_pods(dir)) {
        if !all.iter().any(|a| a.remote == t.remote) {
            all.push(t);
        }
    }
    all
}

/// The pod sessions whose `serve` is up: replicated over the bridge, a copy
/// of their store on this machine or not.
fn live_pods(dir: &Path) -> Vec<Tracked> {
    use crate::cmd::node_sessions::CONTAINER_STATE;
    crate::cmd::node_sessions::live_pods()
        .into_iter()
        .map(|(remote, kernel)| Tracked {
            db: dir.join(CONTAINER_STATE).join(&remote).join("sessions.db"),
            remote,
            kernel,
        })
        .collect()
}

/// Where `t`'s outbox is this tick: `None` to wait, `Some(None)` to stop
/// tracking it.
fn via_of(t: &Tracked, dir: &Path) -> Option<Option<Via>> {
    use crate::cmd::node_sessions::{CONTAINER_STATE, POD_ENDED, PodStore, pod_store, runs_pods};
    match pod_store(&t.remote) {
        Some(PodStore::Live(link)) => Some(Some(Via::Bridge(link))),
        Some(PodStore::Copy) => Some(Some(Via::File(t.db.clone()))),
        Some(PodStore::Wait) => None,
        // An ended pod session: its store copied off the volume at the end is
        // the latest (`Boxed::save_pod_state`); any other copy is older than
        // what reached Cloud.
        None if runs_pods() && t.db.starts_with(dir.join(CONTAINER_STATE)) => Some(
            t.db.with_file_name(POD_ENDED)
                .exists()
                .then(|| Via::File(t.db.clone())),
        ),
        None => Some(Some(Via::File(t.db.clone()))),
    }
}

fn save(dir: &Path, rows: &[Tracked]) {
    if let Ok(text) = serde_json::to_string_pretty(rows) {
        let tmp = dir.join(format!("{TRACKED}.tmp"));
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join(TRACKED));
        }
    }
}

/// Run the replication for a joined node until the task is aborted.
pub fn spawn(
    cloud_url: &str,
    token: Arc<Mutex<String>>,
    dir: PathBuf,
) -> tokio::task::JoinHandle<()> {
    let mut sync = Sync::new(cloud_url, token);
    tokio::spawn(async move {
        let mut saved: Option<Vec<Tracked>> = None;
        loop {
            let held: HashSet<String> = crate::cmd::node_sessions::HostLedger::read(
                &dir.join(crate::cmd::node_sessions::HOST_SESSIONS),
            )
            .into_iter()
            .map(|r| r.id)
            .chain(containers(&dir).into_iter().map(|t| t.remote))
            .chain(live_pods(&dir).into_iter().map(|t| t.remote))
            .collect();
            let mut keep = Vec::new();
            for t in tracked(&dir) {
                let via = match via_of(&t, &dir) {
                    Some(Some(via)) => via,
                    Some(None) => continue,
                    None => {
                        keep.push(t);
                        continue;
                    }
                };
                match sync.step_via(&t, &via).await {
                    // A session the node let go of stays tracked until it is all in Cloud.
                    Ok(Step::Idle) if !held.contains(&t.remote) => {}
                    Ok(Step::Gone) => {}
                    Ok(_) => keep.push(t),
                    Err(e) => {
                        tracing::debug!(session = %t.remote, error = %e, "replication step failed");
                        if t.db.exists() {
                            keep.push(t);
                        }
                    }
                }
            }
            if saved.as_ref() != Some(&keep) {
                save(&dir, &keep);
                saved = Some(keep);
            }
            tokio::time::sleep(TICK).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::testing::*;
    use orrery_harness::session_store::outbox::Outbox;
    use orrery_session::SessionStore;
    use serde_json::json;

    #[tokio::test]
    async fn a_container_sessions_store_in_its_state_mount_is_replicated_too() {
        let (url, cloud) = control_plane().await;
        let node = tempfile::tempdir().unwrap();
        let mount = node
            .path()
            .join(crate::cmd::node_sessions::CONTAINER_STATE)
            .join("box-1");
        std::fs::create_dir_all(&mount).unwrap();
        // What the `serve` inside wrote, under the id it gave the session.
        let (store, inner, lease) = session(&mount).await;
        store
            .append(&lease, user("from the container"))
            .await
            .unwrap();
        std::fs::write(
            node.path().join(crate::cmd::node_sessions::CONTAINER_SESSIONS),
            serde_json::to_string(&json!([
                { "id": "box-1", "inner": inner.kernel, "prepared": { "workspace": "/w", "source": null, "repo": null, "made": false } },
                { "id": "box-2", "inner": null, "prepared": { "workspace": "/w", "source": null, "repo": null, "made": false } },
            ]))
            .unwrap(),
        )
        .unwrap();
        let found = tracked(node.path());
        assert_eq!(
            found.len(),
            1,
            "a session not named inside yet waits: {found:?}"
        );
        assert_eq!(
            (found[0].remote.as_str(), &found[0].db),
            ("box-1", &mount.join("sessions.db"))
        );
        let mut sync = Sync::new(&url, token("A"));
        drain(&mut sync, &found[0]).await;
        assert!(
            cloud
                .lock()
                .unwrap()
                .log
                .iter()
                .any(|e| e.3.contains("from the container"))
        );
    }

    /// A pod session's store is on its volume (decision 0064): its log
    /// reaches Cloud turn by turn over the bridge, numbered in its own store;
    /// only the bridge may drive it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_pod_sessions_store_replicates_over_its_bridge() {
        let (url, cloud) = control_plane().await;
        let pod = tempfile::tempdir().unwrap();
        let (store, t, lease) = session(pod.path()).await;
        let t = Tracked {
            remote: "pod-session-1".into(),
            // Not on this machine: only the bridge reaches it.
            db: PathBuf::from("/nowhere/sessions.db"),
            ..t
        };
        store.append(&lease, user("from the pod")).await.unwrap();
        let inner = crate::cmd::node_sessions::inner_serve::Inner {
            hub: orrery_transport::Hub::new("inner-1"),
            ops: Some(Arc::new(crate::cmd::serve::InnerBridge {
                db: pod.path().join("sessions.db"),
                home: pod.path().join("home"),
                cache: pod.path().join("cache"),
            })),
            work: None,
        };
        let at = inner.serve("s3cret").await;
        // A stranger is not even let in (G80): only the node's bridge connects.
        let Err(refused) = orrery_transport::listener::ws::connect(
            &format!("ws://{at}{}", orrery_transport::listener::ws::PATH),
            orrery_transport::frame::Hello {
                bridge: Some("guess".to_owned()),
                ..orrery_transport::frame::Hello::default()
            },
            None,
        )
        .await
        else {
            panic!("a wrong secret got in");
        };
        assert!(
            refused.to_string().contains("only that node's bridge"),
            "{refused}"
        );

        let via = Via::Bridge(crate::cmd::node_sessions::inner_serve::connect(at, "s3cret").await);
        let mut sync = Sync::new(&url, token("A"));
        let mut idle = false;
        for _ in 0..20 {
            if sync.step_via(&t, &via).await.unwrap() == Step::Idle {
                idle = true;
                break;
            }
        }
        assert!(idle, "the outbox never drained");
        assert!(
            cloud
                .lock()
                .unwrap()
                .log
                .iter()
                .any(|e| e.3.contains("from the pod"))
        );
        // The next turn follows, numbered after the first, in the pod's own store.
        store.append(&lease, user("and the next")).await.unwrap();
        assert_eq!(sync.step_via(&t, &via).await.unwrap(), Step::Idle);
        let log = cloud.lock().unwrap().log.clone();
        assert!(log.iter().any(|e| e.3.contains("and the next")));
        let seqs: Vec<i64> = log.iter().map(|e| e.1).collect();
        assert_eq!(
            seqs,
            (1..=i64::try_from(seqs.len()).unwrap()).collect::<Vec<_>>()
        );
        let o = Outbox::open(&pod.path().join("sessions.db")).unwrap();
        let st = o.state(&t.kernel).unwrap().unwrap();
        assert_eq!((st.acked, st.epoch.is_some()), (st.assigned, true));
    }
}
