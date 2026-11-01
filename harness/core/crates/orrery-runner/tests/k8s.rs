//! The k8s runner against a fake API server, in process: create, get, list
//! by label, merge patch (with the `resourceVersion` guard), replace,
//! delete and delete-collection over an in-memory store. A created pod runs
//! at once, with an IP. Exec is not faked (it is a WebSocket upgrade): the
//! workspaces here are empty, so nothing is copied in.

#![cfg(feature = "k8s")]

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use http::{Method, Request, Response, StatusCode};
use kube::client::Body;
use orrery_runner::k8s::spec::{self, ANNOTATION_HIBERNATED, ANNOTATION_POD};
use orrery_runner::k8s::{K8sConfig, K8sRunner};
use orrery_runner::{EnvironmentManifest, Limits, Service, SessionRunner, State};
use serde_json::{Value, json};

#[derive(Default)]
struct Store {
    objects: BTreeMap<(String, String), Value>,
    rv: u64,
}

type Shared = Arc<Mutex<Store>>;

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'?'));
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn matches(obj: &Value, selector: &str) -> bool {
    selector.split(',').filter(|s| !s.is_empty()).all(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        obj["metadata"]["labels"][k].as_str() == Some(v)
    })
}

fn merge(target: &mut Value, patch: &Value) {
    match (target.as_object_mut(), patch.as_object()) {
        (Some(t), Some(p)) => {
            for (k, v) in p {
                if v.is_null() {
                    t.remove(k);
                } else {
                    merge(t.entry(k.clone()).or_insert(Value::Null), v);
                }
            }
        }
        _ => *target = patch.clone(),
    }
}

fn status(code: StatusCode, reason: &str) -> (StatusCode, Value) {
    (
        code,
        json!({ "kind": "Status", "apiVersion": "v1", "metadata": {}, "status": "Failure",
                "message": reason, "reason": reason, "code": code.as_u16() }),
    )
}

/// `/api/v1/namespaces/<ns>/<kind>[/<name>]` or the networking group's.
fn route(path: &str) -> Option<(String, Option<String>)> {
    let rest = path
        .strip_prefix("/api/v1/namespaces/")
        .or_else(|| path.strip_prefix("/apis/networking.k8s.io/v1/namespaces/"))?;
    let mut parts = rest.split('/').skip(1);
    let kind = parts.next()?.to_owned();
    Some((kind, parts.next().map(str::to_owned)))
}

fn answer(
    store: &Shared,
    method: &Method,
    path: &str,
    query: &str,
    body: &[u8],
) -> (StatusCode, Value) {
    let mut st = store.lock().unwrap();
    if path == "/version" {
        return (
            StatusCode::OK,
            json!({ "major": "1", "minor": "33", "gitVersion": "v1.33.0", "gitCommit": "",
            "gitTreeState": "", "buildDate": "", "goVersion": "", "compiler": "", "platform": "" }),
        );
    }
    let Some((kind, name)) = route(path) else {
        return status(StatusCode::NOT_FOUND, "NotFound");
    };
    let selector = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("labelSelector="))
        .map(decode)
        .unwrap_or_default();
    let body: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    st.rv += 1;
    let rv = st.rv.to_string();
    match (method.clone(), name) {
        (Method::POST, None) => {
            let mut obj = body;
            let name = obj["metadata"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let key = (kind.clone(), name);
            if st.objects.contains_key(&key) {
                return status(StatusCode::CONFLICT, "AlreadyExists");
            }
            obj["metadata"]["resourceVersion"] = json!(rv);
            obj["metadata"]["uid"] = json!(format!("uid-{rv}"));
            if kind == "pods" {
                obj["status"] =
                    json!({ "phase": "Running", "podIP": format!("10.42.0.{}", st.rv % 250) });
            }
            st.objects.insert(key, obj.clone());
            (StatusCode::CREATED, obj)
        }
        (Method::GET, Some(n)) => match st.objects.get(&(kind, n)) {
            Some(o) => (StatusCode::OK, o.clone()),
            None => status(StatusCode::NOT_FOUND, "NotFound"),
        },
        (Method::GET, None) => {
            let items: Vec<Value> = st
                .objects
                .iter()
                .filter(|((k, _), o)| *k == kind && matches(o, &selector))
                .map(|(_, o)| o.clone())
                .collect();
            (
                StatusCode::OK,
                json!({ "apiVersion": "v1", "kind": "List", "metadata": { "resourceVersion": rv }, "items": items }),
            )
        }
        (Method::PATCH, Some(n)) => {
            let Some(obj) = st.objects.get_mut(&(kind, n)) else {
                return status(StatusCode::NOT_FOUND, "NotFound");
            };
            if let Some(want) = body["metadata"]["resourceVersion"].as_str()
                && obj["metadata"]["resourceVersion"].as_str() != Some(want)
            {
                return status(StatusCode::CONFLICT, "Conflict");
            }
            merge(obj, &body);
            obj["metadata"]["resourceVersion"] = json!(rv);
            (StatusCode::OK, obj.clone())
        }
        (Method::PUT, Some(n)) => {
            let key = (kind, n);
            if !st.objects.contains_key(&key) {
                return status(StatusCode::NOT_FOUND, "NotFound");
            }
            let mut obj = body;
            obj["metadata"]["resourceVersion"] = json!(rv);
            st.objects.insert(key, obj.clone());
            (StatusCode::OK, obj)
        }
        (Method::DELETE, Some(n)) => match st.objects.remove(&(kind, n)) {
            Some(o) => (StatusCode::OK, o),
            None => status(StatusCode::NOT_FOUND, "NotFound"),
        },
        (Method::DELETE, None) => {
            let gone: Vec<(String, String)> = st
                .objects
                .iter()
                .filter(|((k, _), o)| *k == kind && matches(o, &selector))
                .map(|(k, _)| k.clone())
                .collect();
            let items: Vec<Value> = gone.iter().filter_map(|k| st.objects.remove(k)).collect();
            (
                StatusCode::OK,
                json!({ "apiVersion": "v1", "kind": "List", "metadata": {}, "items": items }),
            )
        }
        _ => status(StatusCode::METHOD_NOT_ALLOWED, "MethodNotAllowed"),
    }
}

fn fake(cfg: K8sConfig) -> (K8sRunner, Shared) {
    let store: Shared = Arc::default();
    let s = store.clone();
    let svc = tower::service_fn(move |req: Request<Body>| {
        let s = s.clone();
        async move {
            let (parts, body) = req.into_parts();
            let bytes = body.collect_bytes().await.unwrap_or_default();
            let (code, value) = answer(
                &s,
                &parts.method,
                parts.uri.path(),
                parts.uri.query().unwrap_or(""),
                &bytes,
            );
            Ok::<_, Infallible>(
                Response::builder()
                    .status(code)
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_vec(&value).unwrap()))
                    .unwrap(),
            )
        }
    });
    let ns = cfg.namespace.clone();
    (
        K8sRunner::with_client(kube::Client::new(svc, ns), cfg),
        store,
    )
}

fn objects(store: &Shared, kind: &str, selector: &str) -> Vec<Value> {
    let st = store.lock().unwrap();
    st.objects
        .iter()
        .filter(|((k, _), o)| k == kind && matches(o, selector))
        .map(|(_, o)| o.clone())
        .collect()
}

fn cfg(pool: u32) -> K8sConfig {
    K8sConfig {
        pool_size: pool,
        runtime_class: Some("gvisor".into()),
        hibernate_hours: 1,
        ..K8sConfig::default()
    }
}

#[tokio::test]
async fn a_fresh_session_is_a_pod_a_volume_a_secret_and_a_policy() {
    let (r, store) = fake(cfg(0));
    r.ping().await.expect("ping");
    let ws = tempfile::tempdir().unwrap();
    let c = r
        .start(
            "s1",
            ws.path(),
            &EnvironmentManifest::default(),
            &Limits::default(),
        )
        .await
        .expect("start");
    assert_eq!(c.id, "orrery-s1");
    assert_eq!(c.network, "orrery-s1");
    let sel = "orrery.session=s1";
    let pods = objects(&store, "pods", sel);
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0]["spec"]["runtimeClassName"], "gvisor");
    assert_eq!(objects(&store, "persistentvolumeclaims", sel).len(), 1);
    assert_eq!(
        objects(&store, "secrets", sel)[0]["metadata"]["name"],
        "orrery-s1-env"
    );
    assert_eq!(objects(&store, "networkpolicies", sel).len(), 1);
    assert_eq!(r.state(&c).await.unwrap(), State::Running);
    let at = r
        .endpoint(&c, spec::SERVE_PORT)
        .await
        .unwrap()
        .expect("a pod IP");
    assert_eq!(at.port(), 7700);
    assert!(at.ip().to_string().starts_with("10.42."), "{at}");
    assert_eq!(r.find("s1").await.unwrap(), Some(c.clone()));
    assert_eq!(r.find("nobody").await.unwrap(), None);
}

#[tokio::test]
async fn a_missing_workspace_is_refused_before_anything_is_made() {
    let (r, store) = fake(cfg(0));
    let err = r
        .start(
            "s1",
            std::path::Path::new("/nowhere/at/all"),
            &EnvironmentManifest::default(),
            &Limits::default(),
        )
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "{err}");
    assert!(store.lock().unwrap().objects.is_empty());
}

#[tokio::test]
async fn hibernate_keeps_the_volume_and_resume_makes_a_fresh_pod() {
    let (r, store) = fake(cfg(0));
    let ws = tempfile::tempdir().unwrap();
    let c = r
        .start(
            "s1",
            ws.path(),
            &EnvironmentManifest::default(),
            &Limits::default(),
        )
        .await
        .unwrap();
    let first_uid = objects(&store, "pods", "orrery.session=s1")[0]["metadata"]["uid"].clone();

    r.hibernate(&c).await.expect("hibernate");
    assert!(
        objects(&store, "pods", "orrery.session=s1").is_empty(),
        "the pod goes"
    );
    let vol = &objects(&store, "persistentvolumeclaims", "orrery.session=s1")[0];
    assert!(vol["metadata"]["annotations"][ANNOTATION_HIBERNATED].is_string());
    assert!(
        vol["metadata"]["annotations"][ANNOTATION_POD].is_string(),
        "the pod is kept on its volume"
    );
    assert_eq!(r.state(&c).await.unwrap(), State::Stopped);
    assert_eq!(
        r.find("s1").await.unwrap().map(|f| f.id),
        Some(c.id.clone()),
        "found from the volume"
    );
    assert!(r.endpoint(&c, 7700).await.unwrap().is_none());

    // Kept `hibernate_hours` (1): due for its bundle an hour later, not before.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(r.due_for_snapshot(now).await.unwrap().is_empty());
    assert_eq!(
        r.due_for_snapshot(now + 3600).await.unwrap(),
        vec!["s1".to_owned()]
    );
    // The snapshot brings the session up to copy its volume out (by exec,
    // which this fake does not answer, so the copy itself fails here).
    let out = tempfile::tempdir().unwrap();
    assert!(r.snapshot(&c, out.path()).await.is_err());
    assert_eq!(
        r.state(&c).await.unwrap(),
        State::Running,
        "brought up for the copy"
    );

    r.resume(&c).await.expect("resume");
    let pods = objects(&store, "pods", "orrery.session=s1");
    assert_eq!(pods.len(), 1);
    assert_ne!(pods[0]["metadata"]["uid"], first_uid, "a fresh pod");
    assert!(pods[0]["spec"]["nodeName"].is_null(), "scheduled afresh");
    let vol = &objects(&store, "persistentvolumeclaims", "orrery.session=s1")[0];
    assert!(vol["metadata"]["annotations"][ANNOTATION_HIBERNATED].is_null());
    assert_eq!(r.state(&c).await.unwrap(), State::Running);
}

#[tokio::test]
async fn a_pod_killed_mid_session_resumes_from_its_volume() {
    let (r, store) = fake(cfg(0));
    let ws = tempfile::tempdir().unwrap();
    let c = r
        .start(
            "s1",
            ws.path(),
            &EnvironmentManifest::default(),
            &Limits::default(),
        )
        .await
        .unwrap();
    store
        .lock()
        .unwrap()
        .objects
        .remove(&("pods".to_owned(), c.id.clone()));
    assert_eq!(r.state(&c).await.unwrap(), State::Stopped);
    r.resume(&c).await.expect("resume");
    assert_eq!(r.state(&c).await.unwrap(), State::Running);
}

#[tokio::test]
async fn destroy_leaves_nothing_of_the_session() {
    let (r, store) = fake(cfg(0));
    let ws = tempfile::tempdir().unwrap();
    let a = r
        .start(
            "a",
            ws.path(),
            &EnvironmentManifest::default(),
            &Limits::default(),
        )
        .await
        .unwrap();
    let _b = r
        .start(
            "b",
            ws.path(),
            &EnvironmentManifest::default(),
            &Limits::default(),
        )
        .await
        .unwrap();
    r.destroy(&a).await.expect("destroy");
    for kind in [
        "pods",
        "persistentvolumeclaims",
        "secrets",
        "networkpolicies",
    ] {
        assert!(
            objects(&store, kind, "orrery.session=a").is_empty(),
            "{kind}"
        );
        assert_eq!(
            objects(&store, kind, "orrery.session=b").len(),
            1,
            "{kind} of b stays"
        );
    }
    assert_eq!(r.state(&a).await.unwrap(), State::Missing);
}

async fn warm(store: &Shared, n: usize) {
    for _ in 0..200 {
        if objects(store, "pods", "orrery.pool=warm").len() == n {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the pool never had {n} warm pods");
}

#[tokio::test]
async fn the_pool_refills_and_a_claimed_pod_is_never_reused() {
    let (r, store) = fake(cfg(2));
    assert_eq!(r.refill().await.unwrap(), 2);
    assert_eq!(r.refill().await.unwrap(), 0, "full");
    let warm_pods = objects(&store, "pods", "orrery.pool=warm");
    assert!(
        warm_pods
            .iter()
            .all(|p| p["metadata"]["labels"]["orrery.session"].is_null()),
        "no tenant in a warm pod"
    );

    let ws = tempfile::tempdir().unwrap();
    let c = r
        .start(
            "s1",
            ws.path(),
            &EnvironmentManifest::default(),
            &Limits::default(),
        )
        .await
        .unwrap();
    assert!(c.id.starts_with("orrery-pool-"), "{}", c.id);
    let pod = &objects(&store, "pods", "orrery.session=s1")[0];
    assert_eq!(pod["metadata"]["labels"]["orrery.pool"], "claimed");
    assert_eq!(pod["metadata"]["labels"]["orrery.role"], "session");
    assert_eq!(pod["metadata"]["annotations"]["orrery.session"], "s1");
    assert_eq!(
        objects(&store, "persistentvolumeclaims", "orrery.session=s1").len(),
        1,
        "its volume follows"
    );
    assert_eq!(
        objects(&store, "secrets", "orrery.session=s1")[0]["metadata"]["name"],
        format!("{}-env", c.id),
        "the Secret the pool pod mounts"
    );
    warm(&store, 2).await; // the claim's own refill

    r.destroy(&c).await.unwrap();
    assert!(
        !store
            .lock()
            .unwrap()
            .objects
            .contains_key(&("pods".to_owned(), c.id.clone())),
        "destroyed, not returned"
    );
    assert_eq!(objects(&store, "pods", "orrery.pool=warm").len(), 2);
    assert_eq!(r.refill().await.unwrap(), 0);
}

#[tokio::test]
async fn two_claims_never_share_a_pod() {
    let (r, store) = fake(cfg(1));
    r.refill().await.unwrap();
    let (a, b) = tokio::join!(r.claim("a"), r.claim("b"));
    let got: Vec<_> = [a.unwrap(), b.unwrap()].into_iter().flatten().collect();
    assert_eq!(got.len(), 1, "one pod, one session: {got:?}");
    assert!(objects(&store, "pods", "orrery.pool=warm").is_empty());
}

#[tokio::test]
async fn a_session_that_does_not_fit_the_pool_starts_its_own_pod() {
    let (r, store) = fake(cfg(1));
    r.refill().await.unwrap();
    let ws = tempfile::tempdir().unwrap();
    let manifest = EnvironmentManifest {
        services: vec![Service {
            name: "postgres".into(),
            image: "postgres:16".into(),
            env: BTreeMap::new(),
        }],
        ..EnvironmentManifest::default()
    };
    let c = r
        .start("s2", ws.path(), &manifest, &Limits::default())
        .await
        .unwrap();
    assert_eq!(c.id, "orrery-s2");
    assert_eq!(
        c.sidecars.get("postgres").map(String::as_str),
        Some("svc-postgres")
    );
    let pod = &objects(&store, "pods", "orrery.session=s2")[0];
    assert_eq!(pod["spec"]["initContainers"][1]["restartPolicy"], "Always");
    assert_eq!(
        objects(&store, "pods", "orrery.pool=warm").len(),
        1,
        "the pool is untouched"
    );

    let bigger = Limits {
        memory_bytes: 4 << 30,
        ..Limits::default()
    };
    let d = r
        .start("s3", ws.path(), &EnvironmentManifest::default(), &bigger)
        .await
        .unwrap();
    assert_eq!(d.id, "orrery-s3", "other limits: a pod of its own");
}
