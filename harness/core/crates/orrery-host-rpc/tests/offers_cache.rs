//! What an extension offers is known before it runs (decision 0066 §8): the
//! first load captures its `ext/load` answer by executable hash, a later one
//! registers from it and leaves the start to the first call.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::offer::ExtRegistry;
use orrery_host::ExtensionTable;
use orrery_host_rpc::{RpcHost, SupervisorConfig, SupervisorState};
use orrery_proto::{ExtId, Grant, Layer, LoadOutcome};
use orrery_tools::{CallCtx, ToolBudget};

fn id() -> ExtId {
    "echo".parse().unwrap()
}

fn node_or_skip() -> bool {
    let found = std::process::Command::new("node")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !found {
        eprintln!("skipped: no `node` on PATH");
    }
    found
}

fn ctx() -> CallCtx {
    CallCtx::new(
        orrery_proto::CallId::new(),
        orrery_proto::Subject::Agent,
        orrery_proto::AgentScope {
            agent: "main".into(),
            branch: orrery_proto::BranchId::new(),
            tools: vec!["*".into()],
            grant: Grant::nothing(),
        },
        ToolBudget::new(30_000, 1 << 20),
    )
}

/// The echo fixture, copied so a test may change its executable.
fn package(tmp: &Path) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/echo-ext");
    let to = tmp.join("echo-ext");
    std::fs::create_dir_all(&to).unwrap();
    for file in ["index.mjs", "orrery.toml"] {
        std::fs::copy(from.join(file), to.join(file)).unwrap();
    }
    to
}

fn entries(cache: &Path) -> Vec<String> {
    std::fs::read_dir(cache)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("echo-") && n.ends_with(".json"))
                .collect()
        })
        .unwrap_or_default()
}

/// A fresh host and table, loaded once; the host's supervisor row for echo.
async fn load(
    root: &Path,
    cache: &Path,
    lazy: bool,
) -> (
    Arc<RpcHost>,
    Arc<ExtensionTable>,
    orrery_host_rpc::SupervisorStatus,
) {
    let host = Arc::new(
        RpcHost::node()
            .with_offers_cache(cache.to_path_buf())
            .with_supervision(SupervisorConfig {
                lazy,
                ..SupervisorConfig::default()
            }),
    );
    host.install(&id(), root);
    let table = ExtensionTable::new();
    let manifest = Arc::new(ExtensionManifest::from_path(root.join("orrery.toml")).unwrap());
    let outcome = table
        .load(host.clone(), manifest, Layer::Project, Grant::nothing())
        .await;
    assert!(matches!(outcome, LoadOutcome::Ok { .. }), "{outcome:?}");
    let row = host
        .status()
        .into_iter()
        .find(|s| s.ext == id())
        .expect("a row for echo");
    (host, table, row)
}

async fn unload(table: &ExtensionTable) {
    table.unload(&id(), Duration::from_secs(2)).await.unwrap();
}

/// `load`, with `[extensions.echo]` declared as `config`; the row after it.
async fn load_declared(
    root: &Path,
    cache: &Path,
    config: serde_json::Value,
) -> orrery_host_rpc::SupervisorStatus {
    let offers = ExtRegistry::new();
    offers.set_config("echo", config);
    let host = Arc::new(RpcHost::node().with_offers_cache(cache.to_path_buf()));
    host.set_offers(offers);
    host.install(&id(), root);
    let table = ExtensionTable::new();
    let manifest = Arc::new(ExtensionManifest::from_path(root.join("orrery.toml")).unwrap());
    let outcome = table
        .load(host.clone(), manifest, Layer::Project, Grant::nothing())
        .await;
    assert!(matches!(outcome, LoadOutcome::Ok { .. }), "{outcome:?}");
    let row = host
        .status()
        .into_iter()
        .find(|s| s.ext == id())
        .expect("a row for echo");
    unload(&table).await;
    row
}

#[tokio::test]
async fn a_cached_load_starts_nothing_and_the_first_call_starts_it() {
    if !node_or_skip() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = (package(tmp.path()), tmp.path().join("cache"));

    let (_host, table, first) = load(&root, &cache, true).await;
    assert!(
        first.pid.is_some(),
        "nothing cached: the load starts it once"
    );
    assert_eq!(entries(&cache).len(), 1, "and keeps what it said");
    unload(&table).await;

    let (host, table, second) = load(&root, &cache, true).await;
    assert_eq!(second.pid, None, "cached: no process at load");
    assert_eq!(second.state, SupervisorState::NotStarted);
    assert!(
        orrery_host::ExtensionHost::tools(host.as_ref(), &id())
            .iter()
            .any(|t| t.name == "say"),
        "its tools come from the cache"
    );

    table
        .call_tool(
            &"echo.say".parse().unwrap(),
            serde_json::json!({ "text": "hello" }),
            &ctx(),
        )
        .await
        .expect("the first call starts it");
    let after = host.status().into_iter().find(|s| s.ext == id()).unwrap();
    assert!(after.pid.is_some(), "{after:?}");
    assert_eq!(after.state, SupervisorState::Ready);
    unload(&table).await;
}

#[tokio::test]
async fn a_changed_executable_is_captured_again() {
    if !node_or_skip() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = (package(tmp.path()), tmp.path().join("cache"));

    let (_host, table, _) = load(&root, &cache, true).await;
    unload(&table).await;
    let before = entries(&cache);
    assert_eq!(before.len(), 1);

    let script = root.join("index.mjs");
    let mut text = std::fs::read_to_string(&script).unwrap();
    text.push_str("\n// changed\n");
    std::fs::write(&script, text).unwrap();

    let (_host, table, row) = load(&root, &cache, true).await;
    assert!(row.pid.is_some(), "a stale hash starts it to capture again");
    let after = entries(&cache);
    assert_eq!(after.len(), 1, "the stale entry is dropped: {after:?}");
    assert_ne!(after, before);
    unload(&table).await;
}

#[tokio::test]
async fn a_changed_file_in_the_package_is_captured_again() {
    if !node_or_skip() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = (package(tmp.path()), tmp.path().join("cache"));
    // A module the entry never imports: the whole package is the key.
    std::fs::write(root.join("helper.mjs"), "export const one = 1;\n").unwrap();

    let (_host, table, _) = load(&root, &cache, true).await;
    unload(&table).await;
    let before = entries(&cache);
    assert_eq!(before.len(), 1);

    std::fs::write(root.join("helper.mjs"), "export const one = 2;\n").unwrap();
    let (_host, table, row) = load(&root, &cache, true).await;
    assert!(
        row.pid.is_some(),
        "a changed file in the package starts it to capture again"
    );
    let after = entries(&cache);
    assert_eq!(after.len(), 1, "the stale entry is dropped: {after:?}");
    assert_ne!(after, before);
    unload(&table).await;
}

#[tokio::test]
async fn a_changed_config_is_a_cache_miss() {
    if !node_or_skip() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = (package(tmp.path()), tmp.path().join("cache"));

    let first = load_declared(&root, &cache, serde_json::json!({ "maxTurns": 10 })).await;
    assert!(
        first.pid.is_some(),
        "nothing cached: the load starts it once"
    );
    let same = load_declared(&root, &cache, serde_json::json!({ "maxTurns": 10 })).await;
    assert_eq!(same.pid, None, "the same config: answered from the cache");
    let changed = load_declared(&root, &cache, serde_json::json!({ "maxTurns": 11 })).await;
    assert!(
        changed.pid.is_some(),
        "a changed config starts it to ask again"
    );
    assert_eq!(entries(&cache).len(), 1);
}

#[tokio::test]
async fn cache_offers_false_starts_at_every_load() {
    if !node_or_skip() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = (package(tmp.path()), tmp.path().join("cache"));
    // The offers read files outside the package: the cache must not answer.
    let mut manifest = std::fs::read_to_string(root.join("orrery.toml")).unwrap();
    manifest.push_str(
        "\n[process]\ncommand = \"node\"\nargs = [\"index.mjs\"]\ncache_offers = false\n",
    );
    std::fs::write(root.join("orrery.toml"), manifest).unwrap();

    let (_host, table, first) = load(&root, &cache, true).await;
    assert!(first.pid.is_some(), "the first load starts it");
    unload(&table).await;
    assert!(entries(&cache).is_empty(), "and nothing is kept");

    let (_host, table, second) = load(&root, &cache, true).await;
    assert!(second.pid.is_some(), "every load starts it, lazy or not");
    unload(&table).await;
}

#[tokio::test]
async fn lazy_off_starts_it_at_every_load() {
    if !node_or_skip() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = (package(tmp.path()), tmp.path().join("cache"));

    let (_host, table, _) = load(&root, &cache, false).await;
    unload(&table).await;
    let (_host, table, row) = load(&root, &cache, false).await;
    assert!(row.pid.is_some(), "lazy = false ignores the cache");
    unload(&table).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cached_engine_and_graders_are_reachable_through_the_table_unstarted() {
    if !node_or_skip() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = (package(tmp.path()), tmp.path().join("cache"));

    let (_host, table, _) = load(&root, &cache, true).await;
    unload(&table).await;
    // The kept answer, as a guest serving an engine and a grader writes it.
    let entry = cache.join(&entries(&cache)[0]);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&entry).unwrap()).unwrap();
    kept["workflow_engine"] = serde_json::json!(true);
    kept["graders"] = serde_json::json!([{ "id": "command", "label": "Command" }]);
    std::fs::write(&entry, kept.to_string()).unwrap();

    let (_host, table, row) = load(&root, &cache, true).await;
    assert_eq!(row.pid, None, "cached: no process at load");
    // What the harness asks: the instance's own host, by id.
    let instance = table.get(&id()).expect("loaded");
    let host = instance.host_ref();
    assert!(
        host.workflow_engine(&id()).is_some(),
        "the engine comes from the cache"
    );
    let graders: Vec<String> = host.graders(&id()).into_iter().map(|g| g.id).collect();
    assert_eq!(graders, vec!["command".to_owned()]);
    let other: ExtId = "other".parse().unwrap();
    assert!(host.workflow_engine(&other).is_none() && host.graders(&other).is_empty());
    unload(&table).await;
}
