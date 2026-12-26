//! The objects a session is made of on a cluster, as pure functions of the
//! configuration: its pod, its workspace volume, its env Secret and its
//! NetworkPolicy. Written as the manifests they are (JSON read into the
//! typed objects), so a reader checks them against `kubectl explain`.

use std::collections::BTreeMap;

use k8s_openapi::api::core::v1::{PersistentVolumeClaim, Pod, Secret};
use k8s_openapi::api::networking::v1::NetworkPolicy;
use serde_json::{Value, json};

use super::K8sConfig;
use crate::manifest::Service;
use crate::runner::{
    CACHES, LABEL_ROLE, LABEL_SESSION, Limits, SESSION_STATE, SIDECAR_MEMORY, SIDECAR_NANO_CPUS,
    tmp_size,
};
use orrery_config::session::NetworkPolicy as Network;

/// Label: `warm` (a pool pod no session holds) or `claimed`.
pub const LABEL_POOL: &str = "orrery.pool";
/// Label: the hash of the limits a pool pod was made with ([`limits_hash`]).
pub const LABEL_LIMITS: &str = "orrery.limits";
/// Annotation: the session id as given (the label is cut to a label value).
pub const ANNOTATION_SESSION: &str = "orrery.session";
/// Annotation: `session.network`, as written.
pub const ANNOTATION_NETWORK: &str = "orrery.network";
/// Annotation: the services, `{"postgres": "svc-postgres"}` (service → container).
pub const ANNOTATION_SERVICES: &str = "orrery.services";
/// Annotation on the workspace volume: the session's pod, as JSON, which is
/// what [`super::K8sRunner::resume`] recreates.
pub const ANNOTATION_POD: &str = "orrery.pod";
/// Annotation on the workspace volume: when the session hibernated (Unix s).
pub const ANNOTATION_HIBERNATED: &str = "orrery.hibernated-at";
/// Annotation on the pod: the env Secret's revision `spawn` waits for.
pub const ANNOTATION_ENV_REV: &str = "orrery.env-rev";

/// The session's container in its pod.
pub const SESSION_CONTAINER: &str = "session";
/// What the init step runs (`node.k8s.orrery_image` has `sh`, `cp` and
/// `mkdir`): `orrery` and our extensions (the image keeps them in its user's
/// `~/.orrery/extensions`, decision 0069) copied in, the volume's `work` and
/// `state` made.
pub const INIT_SCRIPT: &str = "cp /usr/local/bin/orrery /opt/orrery/orrery \
    && cp -R /home/orrery/.orrery/extensions /opt/orrery/extensions \
    && mkdir -p /vol/work /vol/state";
/// Where the env Secret is mounted, one file per variable.
pub const ENV_DIR: &str = "/run/orrery/env";
/// The Secret key holding its revision.
pub const ENV_REV: &str = "ORRERY_ENV_REV";
/// Where the `orrery` binary is copied, read-only for the session.
pub const BINARY_DIR: &str = "/opt/orrery";
/// Where the extension and MCP cache volume is mounted, read-only.
pub const EXTENSION_CACHE_DIR: &str = "/opt/orrery-ext";
/// The `orrery serve` port inside every session pod.
pub const SERVE_PORT: u16 = 7700;
/// uid and gid the session runs as (the universal image's `orrery`).
pub const SESSION_UID: i64 = 1000;
/// A session's CPU request: CPU is overcommitted (decision 0009 §1), equal
/// shares for every session.
pub const CPU_REQUEST: &str = "250m";
/// Metadata address blocked for every session (security.md §2.5).
pub const METADATA_CIDR: &str = "169.254.169.254/32";

/// A Kubernetes label value from anything: `[a-z0-9A-Z._-]`, at most 63,
/// alphanumeric at both ends.
#[must_use]
pub fn label_value(s: &str) -> String {
    let v: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .take(63)
        .collect();
    v.trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_owned()
}

/// A DNS-1123 label, `<prefix>-<id>`, lowercase, at most 63.
#[must_use]
pub fn dns_name(prefix: &str, id: &str) -> String {
    let id: String = id
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s: String = format!("{prefix}-{id}").chars().take(63).collect();
    s.trim_end_matches('-').to_owned()
}

/// The pod (and NetworkPolicy) name of a session started fresh.
#[must_use]
pub fn session_pod_name(session: &str) -> String {
    dns_name("orrery", session)
}

/// The env Secret of a pod.
#[must_use]
pub fn env_secret_name(pod: &str) -> String {
    format!("{pod}-env")
}

/// The container a service runs in.
#[must_use]
pub fn sidecar_name(service: &str) -> String {
    dns_name("svc", service)
}

/// The hash a pool pod's limits are labelled with: a claim takes only a pod
/// made with the limits the session asks for. The network is left out: the
/// session's NetworkPolicy applies it at the claim.
#[must_use]
pub fn limits_hash(l: &Limits) -> String {
    let key = format!(
        "{}/{}/{}/{:?}",
        l.memory_bytes, l.nano_cpus, l.pids, l.disk_bytes
    );
    blake3::hash(key.as_bytes()).to_hex()[..16].to_owned()
}

/// `2_000_000_000` nano-CPUs → `2000m`.
#[must_use]
pub fn cpu_quantity(nano: i64) -> String {
    format!("{}m", (nano / 1_000_000).max(1))
}

/// What a pod is made for.
#[derive(Clone, Copy, Debug)]
pub struct PodInput<'a> {
    /// Its name.
    pub name: &'a str,
    /// The session, or `None` for a warm pool pod.
    pub session: Option<&'a str>,
    /// The image (the manifest's, or the universal one).
    pub image: &'a str,
    /// Its limits.
    pub limits: &'a Limits,
    /// Sidecar services (a pool pod has none).
    pub services: &'a [Service],
    /// The workspace volume it mounts at `/work`.
    pub claim: &'a str,
}

fn labels(cfg: &K8sConfig, session: Option<&str>, limits: &Limits) -> BTreeMap<String, String> {
    let mut l = cfg.labels.clone();
    l.insert("app.kubernetes.io/managed-by".into(), "orrery".into());
    l.insert("app.kubernetes.io/component".into(), "session".into());
    match session {
        Some(s) => {
            l.insert(LABEL_SESSION.into(), label_value(s));
            l.insert(LABEL_ROLE.into(), "session".into());
        }
        None => {
            l.insert(LABEL_ROLE.into(), "pool".into());
            l.insert(LABEL_POOL.into(), "warm".into());
        }
    }
    l.insert(LABEL_LIMITS.into(), limits_hash(limits));
    l
}

/// The labels a claim puts on a pool pod and its volume.
#[must_use]
pub fn claimed_labels(session: &str) -> Value {
    json!({
        LABEL_ROLE: "session",
        LABEL_POOL: "claimed",
        LABEL_SESSION: label_value(session),
    })
}

fn hardened(uid: bool) -> Value {
    let mut sc = json!({
        "allowPrivilegeEscalation": false,
        "privileged": false,
        "capabilities": { "drop": ["ALL"] },
    });
    if uid {
        sc["runAsUser"] = json!(SESSION_UID);
        sc["runAsGroup"] = json!(SESSION_UID);
        sc["runAsNonRoot"] = json!(true);
    }
    sc
}

/// A session's pod: one session container from the image, `orrery` copied
/// in by an init container, each service a native sidecar (an init
/// container with `restartPolicy: Always`), the workspace volume at `/work`,
/// the env Secret at [`ENV_DIR`], `/tmp` in memory.
///
/// Hardened as the Docker runner's container is: uid 1000, no privilege
/// escalation, every capability dropped, `RuntimeDefault` seccomp, no
/// service-account token, no host namespace, **no hostPath at all** (so no
/// Docker socket). The process namespace is shared so the pause container,
/// PID 1, reaps orphans (Docker's `--init`). Not expressible per pod: `nofile`
/// (the runtime's default) and the PID limit (the kubelet's `podPidsLimit`,
/// which the chart's README asks to set to `session.pids`).
#[must_use]
pub fn pod(cfg: &K8sConfig, i: &PodInput<'_>) -> Pod {
    let l = i.limits;
    let mut limits = json!({
        "memory": l.memory_bytes.to_string(),
        "cpu": cpu_quantity(l.nano_cpus),
    });
    if let Some(d) = l.disk_bytes {
        limits["ephemeral-storage"] = json!(d.to_string());
    }
    let mut annotations = json!({});
    if let Some(s) = i.session {
        annotations[ANNOTATION_SESSION] = json!(s);
        annotations[ANNOTATION_NETWORK] = json!(l.network.as_key());
    }
    let services: BTreeMap<&str, String> = i
        .services
        .iter()
        .map(|s| (s.name.as_str(), sidecar_name(&s.name)))
        .collect();
    if !services.is_empty() {
        annotations[ANNOTATION_SERVICES] =
            json!(serde_json::to_string(&services).unwrap_or_default());
    }
    let mut init = vec![json!({
        "name": "orrery",
        "image": cfg.orrery_image,
        "imagePullPolicy": "IfNotPresent",
        // The volume's two directories are made here, as the session user:
        // made by the kubelet for a subPath they would be root's, and git
        // (and the watcher's gitoxide) refuse a worktree another user owns.
        "command": ["sh", "-c", INIT_SCRIPT],
        "securityContext": hardened(true),
        "resources": { "limits": { "memory": "64Mi", "cpu": "100m" } },
        "volumeMounts": [
            { "name": "orrery", "mountPath": BINARY_DIR },
            { "name": "work", "mountPath": "/vol" },
        ],
    })];
    for s in i.services {
        init.push(json!({
            "name": sidecar_name(&s.name),
            "image": s.image,
            "imagePullPolicy": "IfNotPresent",
            "restartPolicy": "Always",
            "env": s.env.iter().map(|(k, v)| json!({ "name": k, "value": v })).collect::<Vec<_>>(),
            // A database image starts as root and drops to its own user:
            // Docker's default capabilities less the ones no service needs.
            "securityContext": {
                "allowPrivilegeEscalation": false,
                "privileged": false,
                "capabilities": { "drop": ["NET_RAW", "MKNOD", "SYS_CHROOT", "AUDIT_WRITE", "SETFCAP"] },
            },
            "resources": {
                "limits": { "memory": SIDECAR_MEMORY.to_string(), "cpu": cpu_quantity(SIDECAR_NANO_CPUS) },
                "requests": { "memory": SIDECAR_MEMORY.to_string(), "cpu": "50m" },
            },
        }));
    }
    let mut env: Vec<Value> = cfg
        .env
        .iter()
        .filter_map(|e| e.split_once('='))
        .map(|(k, v)| json!({ "name": k, "value": v }))
        .collect();
    // One volume, two directories: the workspace, and the `serve`'s state
    // beside it (not in it: a session store is no change of the session's).
    let mut mounts = vec![
        json!({ "name": "work", "mountPath": "/work", "subPath": "work" }),
        json!({ "name": "work", "mountPath": SESSION_STATE, "subPath": "state" }),
        json!({ "name": "tmp", "mountPath": "/tmp" }),
        json!({ "name": "orrery", "mountPath": BINARY_DIR, "readOnly": true }),
        json!({ "name": "env", "mountPath": ENV_DIR, "readOnly": true }),
    ];
    let mut volumes = vec![
        json!({ "name": "work", "persistentVolumeClaim": { "claimName": i.claim } }),
        json!({ "name": "tmp", "emptyDir": { "medium": "Memory", "sizeLimit": tmp_size(l.memory_bytes).to_string() } }),
        json!({ "name": "orrery", "emptyDir": { "sizeLimit": "512Mi" } }),
        // Optional: a pool pod is made before its session's Secret exists.
        json!({ "name": "env", "secret": { "secretName": env_secret_name(i.name), "optional": true, "defaultMode": 0o440 } }),
    ];
    if let Some(claim) = &cfg.extension_cache {
        mounts.push(
            json!({ "name": "extensions", "mountPath": EXTENSION_CACHE_DIR, "readOnly": true }),
        );
        volumes.push(json!({ "name": "extensions", "persistentVolumeClaim": { "claimName": claim, "readOnly": true } }));
        env.push(json!({ "name": "ORRERY_EXTENSION_CACHE", "value": EXTENSION_CACHE_DIR }));
    }
    if let Some(claim) = &cfg.package_cache {
        for c in CACHES {
            mounts.push(json!({ "name": "caches", "mountPath": format!("/caches/{c}"), "subPath": c, "readOnly": true }));
        }
        volumes.push(json!({ "name": "caches", "persistentVolumeClaim": { "claimName": claim, "readOnly": true } }));
    }
    // Directories of the node's copied in at each start (fixture streams):
    // a pod has no host path.
    for (n, m) in cfg.copies.iter().enumerate() {
        let name = format!("copy-{n}");
        mounts.push(json!({ "name": name, "mountPath": m.target }));
        volumes.push(json!({ "name": name, "emptyDir": { "sizeLimit": "256Mi" } }));
    }
    let mut spec = json!({
        "restartPolicy": "Never",
        "automountServiceAccountToken": false,
        "enableServiceLinks": false,
        "shareProcessNamespace": true,
        "terminationGracePeriodSeconds": 5,
        "hostname": dns_name("s", i.session.unwrap_or(i.name)),
        "securityContext": {
            "fsGroup": SESSION_UID,
            "fsGroupChangePolicy": "OnRootMismatch",
            "seccompProfile": { "type": "RuntimeDefault" },
        },
        "initContainers": init,
        "containers": [{
            "name": SESSION_CONTAINER,
            "image": i.image,
            "imagePullPolicy": "IfNotPresent",
            "command": ["sleep", "infinity"],
            "workingDir": "/work",
            "env": env,
            "ports": [{ "name": "serve", "containerPort": SERVE_PORT, "protocol": "TCP" }],
            // Memory is never overcommitted (decision 0009 §1): requested
            // as it is limited. CPU is, with equal shares.
            "resources": {
                "limits": limits,
                "requests": { "memory": l.memory_bytes.to_string(), "cpu": CPU_REQUEST },
            },
            "securityContext": hardened(true),
            "volumeMounts": mounts,
        }],
        "volumes": volumes,
    });
    if let Some(rc) = &cfg.runtime_class {
        spec["runtimeClassName"] = json!(rc);
    }
    from_json(json!({
        "apiVersion": "v1",
        "kind": "Pod",
        "metadata": {
            "name": i.name,
            "namespace": cfg.namespace,
            "labels": labels(cfg, i.session, l),
            "annotations": annotations,
        },
        "spec": spec,
    }))
}

/// A session's workspace volume, the size of its disk share.
#[must_use]
pub fn volume_claim(
    cfg: &K8sConfig,
    name: &str,
    session: Option<&str>,
    limits: &Limits,
) -> PersistentVolumeClaim {
    let size = limits.disk_bytes.unwrap_or(10 << 30);
    let mut spec = json!({
        "accessModes": ["ReadWriteOnce"],
        "resources": { "requests": { "storage": size.to_string() } },
    });
    if let Some(sc) = &cfg.storage_class {
        spec["storageClassName"] = json!(sc);
    }
    let mut annotations = json!({});
    if let Some(s) = session {
        annotations[ANNOTATION_SESSION] = json!(s);
    }
    from_json(json!({
        "apiVersion": "v1",
        "kind": "PersistentVolumeClaim",
        "metadata": {
            "name": name,
            "namespace": cfg.namespace,
            "labels": labels(cfg, session, limits),
            "annotations": annotations,
        },
        "spec": spec,
    }))
}

/// A pod's env Secret: one key per variable of `env` (`KEY=value`), and
/// [`ENV_REV`]. What `spawn` waits for before it starts anything.
///
/// # Errors
///
/// A variable whose name is not a Secret key (`[-._a-zA-Z0-9]+`).
pub fn env_secret(
    cfg: &K8sConfig,
    pod: &str,
    session: &str,
    env: &[String],
    rev: &str,
) -> Result<Secret, String> {
    let mut data = BTreeMap::new();
    for e in env {
        let (k, v) = e.split_once('=').unwrap_or((e.as_str(), ""));
        if k.is_empty()
            || !k
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        {
            return Err(format!(
                "`{k}` cannot be a variable of a session pod: a name is letters, digits, `_`, `-` and `.`"
            ));
        }
        data.insert(k.to_owned(), v.to_owned());
    }
    data.insert("ORRERY_SESSION".into(), session.to_owned());
    data.insert(ENV_REV.into(), rev.to_owned());
    let mut l = cfg.labels.clone();
    l.insert("app.kubernetes.io/managed-by".into(), "orrery".into());
    l.insert(LABEL_SESSION.into(), label_value(session));
    l.insert(LABEL_ROLE.into(), "session".into());
    Ok(from_json(json!({
        "apiVersion": "v1",
        "kind": "Secret",
        "type": "Opaque",
        "metadata": { "name": env_secret_name(pod), "namespace": cfg.namespace, "labels": l },
        "stringData": data,
    })))
}

/// A session's NetworkPolicy: in, only the node's pods on the `serve` port
/// (so no session reaches another: every session pod takes nothing else);
/// out, what `session.network` allows. `open`, `trusted` and a host list are
/// all the internet less the metadata address and `deny_cidrs` (a
/// NetworkPolicy has no host names: the Docker runner filters by name with a
/// gate, a cluster does not, and the node warns), plus DNS; `none` is nothing
/// out.
#[must_use]
pub fn network_policy(cfg: &K8sConfig, session: &str, network: &Network) -> NetworkPolicy {
    let mut except = vec![METADATA_CIDR.to_owned()];
    except.extend(cfg.deny_cidrs.iter().cloned());
    let egress = if *network == Network::None {
        json!([])
    } else {
        json!([
            { "to": [
                { "ipBlock": { "cidr": "0.0.0.0/0", "except": except } },
                { "ipBlock": { "cidr": "::/0" } },
            ] },
            { "to": [{ "namespaceSelector": {}, "podSelector": { "matchLabels": { "k8s-app": "kube-dns" } } }],
              "ports": [{ "protocol": "UDP", "port": 53 }, { "protocol": "TCP", "port": 53 }] },
        ])
    };
    let mut l = cfg.labels.clone();
    l.insert("app.kubernetes.io/managed-by".into(), "orrery".into());
    l.insert(LABEL_SESSION.into(), label_value(session));
    l.insert(LABEL_ROLE.into(), "session".into());
    from_json(json!({
        "apiVersion": "networking.k8s.io/v1",
        "kind": "NetworkPolicy",
        "metadata": {
            "name": session_pod_name(session),
            "namespace": cfg.namespace,
            "labels": l,
            "annotations": { ANNOTATION_NETWORK: network.as_key() },
        },
        "spec": {
            "podSelector": { "matchLabels": { LABEL_SESSION: label_value(session) } },
            "policyTypes": ["Ingress", "Egress"],
            "ingress": [{
                "from": [{ "namespaceSelector": {}, "podSelector": { "matchLabels": cfg.node_pods } }],
                "ports": [{ "protocol": "TCP", "port": SERVE_PORT }],
            }],
            "egress": egress,
        },
    }))
}

fn from_json<T: serde::de::DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).expect("a manifest written here reads as its type")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> K8sConfig {
        K8sConfig {
            runtime_class: Some("gvisor".into()),
            storage_class: Some("hcloud-volumes".into()),
            ..K8sConfig::default()
        }
    }

    fn limits() -> Limits {
        Limits {
            memory_bytes: 2 << 30,
            nano_cpus: 2_000_000_000,
            pids: 4096,
            disk_bytes: Some(10 << 30),
            network: Network::Open,
        }
    }

    fn postgres() -> Vec<Service> {
        vec![Service {
            name: "postgres".into(),
            image: "postgres:16".into(),
            env: BTreeMap::from([("POSTGRES_PASSWORD".into(), "dev".into())]),
        }]
    }

    fn session_pod() -> Value {
        let l = limits();
        let services = postgres();
        let p = pod(
            &cfg(),
            &PodInput {
                name: "orrery-s1",
                session: Some("s1"),
                image: "ghcr.io/kouji-dev/orrery-universal:2026.10",
                limits: &l,
                services: &services,
                claim: "orrery-s1-work",
            },
        );
        serde_json::to_value(p).unwrap()
    }

    #[test]
    fn a_session_pod_is_drawn_as_written() {
        insta::assert_snapshot!(
            "session_pod",
            serde_json::to_string_pretty(&session_pod()).unwrap()
        );
    }

    #[test]
    fn a_session_pod_holds_its_limits_runtime_and_user() {
        let p = session_pod();
        let spec = &p["spec"];
        assert_eq!(spec["runtimeClassName"], "gvisor");
        let main = &spec["containers"][0];
        assert_eq!(main["name"], SESSION_CONTAINER);
        let res = &main["resources"];
        assert_eq!(res["limits"]["memory"], (2i64 << 30).to_string());
        assert_eq!(
            res["requests"]["memory"], res["limits"]["memory"],
            "memory is never overcommitted"
        );
        assert_eq!(res["limits"]["cpu"], "2000m");
        assert_eq!(
            res["limits"]["ephemeral-storage"],
            (10i64 << 30).to_string()
        );
        let sc = &main["securityContext"];
        assert_eq!(
            (sc["runAsUser"].as_i64(), sc["runAsGroup"].as_i64()),
            (Some(1000), Some(1000))
        );
        assert_eq!(sc["runAsNonRoot"], true);
        assert_eq!(sc["allowPrivilegeEscalation"], false);
        assert_eq!(sc["capabilities"]["drop"], json!(["ALL"]));
        assert_eq!(
            spec["securityContext"]["seccompProfile"]["type"],
            "RuntimeDefault"
        );
        assert_eq!(spec["automountServiceAccountToken"], false);
        assert_eq!(spec["shareProcessNamespace"], true, "PID 1 reaps orphans");
        assert_eq!(spec["restartPolicy"], "Never");
        assert!(spec.get("hostNetwork").is_none() && spec.get("hostPID").is_none());
    }

    #[test]
    fn a_session_pod_never_gets_the_docker_socket_or_any_host_path() {
        let text = serde_json::to_string(&session_pod()).unwrap();
        assert!(!text.contains("hostPath"), "{text}");
        assert!(!text.contains("docker.sock"), "{text}");
    }

    #[test]
    fn services_are_native_sidecars_with_their_own_limits() {
        let p = session_pod();
        let init = p["spec"]["initContainers"].as_array().unwrap();
        assert_eq!(init[0]["name"], "orrery", "orrery is copied in first");
        assert!(init[0].get("restartPolicy").is_none(), "a plain init step");
        let pg = &init[1];
        assert_eq!(pg["name"], "svc-postgres");
        assert_eq!(pg["restartPolicy"], "Always", "a native sidecar");
        assert_eq!(
            pg["resources"]["limits"]["memory"],
            (512i64 << 20).to_string()
        );
        assert_eq!(pg["resources"]["limits"]["cpu"], "500m");
        assert_eq!(
            p["metadata"]["annotations"][ANNOTATION_SERVICES],
            r#"{"postgres":"svc-postgres"}"#
        );
    }

    #[test]
    fn a_pool_pod_names_no_session() {
        let l = limits();
        let p = serde_json::to_value(pod(
            &cfg(),
            &PodInput {
                name: "orrery-pool-ab",
                session: None,
                image: "img",
                limits: &l,
                services: &[],
                claim: "orrery-pool-ab",
            },
        ))
        .unwrap();
        let labels = &p["metadata"]["labels"];
        assert_eq!(labels[LABEL_ROLE], "pool");
        assert_eq!(labels[LABEL_POOL], "warm");
        assert!(labels.get(LABEL_SESSION).is_none());
        assert_eq!(labels[LABEL_LIMITS], limits_hash(&l));
        // Its env Secret is the one a claim writes, optional until then.
        let env = p["spec"]["volumes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "env")
            .unwrap();
        assert_eq!(env["secret"]["secretName"], "orrery-pool-ab-env");
        assert_eq!(env["secret"]["optional"], true);
        assert_eq!(
            p["spec"]["initContainers"].as_array().unwrap().len(),
            1,
            "no sidecars"
        );
    }

    #[test]
    fn a_session_network_policy_lets_only_the_node_in() {
        let open = serde_json::to_value(network_policy(&cfg(), "s1", &Network::Open)).unwrap();
        insta::assert_snapshot!(
            "network_policy_open",
            serde_json::to_string_pretty(&open).unwrap()
        );
        let spec = &open["spec"];
        assert_eq!(spec["podSelector"]["matchLabels"][LABEL_SESSION], "s1");
        assert_eq!(spec["ingress"][0]["ports"][0]["port"], 7700);
        assert_eq!(
            spec["ingress"][0]["from"][0]["podSelector"]["matchLabels"]["app.kubernetes.io/component"],
            "node"
        );
        assert_eq!(
            spec["egress"][0]["to"][0]["ipBlock"]["except"][0],
            METADATA_CIDR
        );
        let none = serde_json::to_value(network_policy(&cfg(), "s1", &Network::None)).unwrap();
        assert_eq!(none["spec"]["egress"], json!([]), "nothing out");
        assert_eq!(none["spec"]["policyTypes"], json!(["Ingress", "Egress"]));
    }

    #[test]
    fn caches_copies_and_the_state_are_mounted_as_configured() {
        let l = limits();
        let cfg = K8sConfig {
            package_cache: Some("orrery-caches".into()),
            copies: vec![crate::runner::ExtraMount {
                source: "/srv/fixtures".into(),
                target: "/opt/orrery-fixture/0".into(),
                read_only: true,
            }],
            ..cfg()
        };
        let p = serde_json::to_value(pod(
            &cfg,
            &PodInput {
                name: "orrery-s1",
                session: Some("s1"),
                image: "img",
                limits: &l,
                services: &[],
                claim: "w",
            },
        ))
        .unwrap();
        let mounts = p["spec"]["containers"][0]["volumeMounts"]
            .as_array()
            .unwrap()
            .clone();
        let at = |path: &str| mounts.iter().find(|m| m["mountPath"] == path).cloned();
        assert_eq!(at("/work").unwrap()["subPath"], "work");
        assert_eq!(
            at(SESSION_STATE).unwrap()["subPath"],
            "state",
            "the store beside the workspace, not in it"
        );
        let pnpm = at("/caches/pnpm").unwrap();
        assert_eq!(
            (pnpm["subPath"].as_str(), pnpm["readOnly"].as_bool()),
            (Some("pnpm"), Some(true))
        );
        assert!(at("/opt/orrery-fixture/0").is_some());
        let text = serde_json::to_string(&p).unwrap();
        assert!(
            !text.contains("hostPath") && !text.contains("/srv/fixtures"),
            "copied, never mounted from the host"
        );
        let vols = p["spec"]["volumes"].as_array().unwrap();
        assert!(vols.iter().any(
            |v| v["persistentVolumeClaim"]["claimName"] == "orrery-caches"
                && v["persistentVolumeClaim"]["readOnly"] == true
        ));
    }

    #[test]
    fn a_volume_claim_is_the_disk_share() {
        let v = serde_json::to_value(volume_claim(&cfg(), "w", Some("s1"), &limits())).unwrap();
        assert_eq!(
            v["spec"]["resources"]["requests"]["storage"],
            (10i64 << 30).to_string()
        );
        assert_eq!(v["spec"]["storageClassName"], "hcloud-volumes");
        assert_eq!(v["metadata"]["labels"][LABEL_SESSION], "s1");
    }

    #[test]
    fn an_env_secret_holds_each_variable_and_its_revision() {
        let s = serde_json::to_value(
            env_secret(
                &cfg(),
                "orrery-s1",
                "s1",
                &["ORRERY_SESSION_CONFIG=[a]\nb = 1".into(), "K=v=w".into()],
                "7",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(s["metadata"]["name"], "orrery-s1-env");
        assert_eq!(s["stringData"]["ORRERY_SESSION_CONFIG"], "[a]\nb = 1");
        assert_eq!(s["stringData"]["K"], "v=w");
        assert_eq!(s["stringData"][ENV_REV], "7");
        assert_eq!(s["stringData"]["ORRERY_SESSION"], "s1");
        let why = env_secret(&cfg(), "p", "s", &["BAD NAME=x".into()], "1").unwrap_err();
        assert!(why.contains("BAD NAME"), "{why}");
    }

    #[test]
    fn names_are_what_the_api_accepts() {
        assert_eq!(
            label_value("0199e0c1-1111_7222.8333"),
            "0199e0c1-1111_7222.8333"
        );
        assert_eq!(label_value("a/b c"), "a-b-c");
        assert_eq!(label_value(&"x".repeat(80)).len(), 63);
        assert_eq!(dns_name("orrery", "S_1.x"), "orrery-s-1-x");
        assert_eq!(dns_name("orrery", &"y".repeat(80)).len(), 63);
        assert_eq!(cpu_quantity(1_500_000_000), "1500m");
        assert_ne!(
            limits_hash(&limits()),
            limits_hash(&Limits {
                pids: 1,
                ..limits()
            })
        );
        assert_eq!(
            limits_hash(&limits()),
            limits_hash(&Limits {
                network: Network::None,
                ..limits()
            }),
            "the network is the claim's, not the pod's"
        );
    }
}
