//! Decision 0089 through the host: a resident guest is never parked, config
//! overrides the manifest both ways, and an unload is announced. Each test
//! runs the stub runtime's real `node` guest and skips when there is no node.
//! A crash announcement is in `supervisor.rs`, against a fake guest.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::runtime::DeclaredRuntime;
use orrery_host::{ExtensionHost, LifeEvent};
use orrery_host_rpc::{RpcHost, SupervisorConfig, SupervisorState};
use orrery_proto::{ExtId, Grant, LoadOutcome};
use orrery_tools::ToolBudget;
use serde_json::json;

/// A `[runtime]` table, as a file holds one.
#[derive(serde::Deserialize)]
struct RuntimeTable {
    runtime: DeclaredRuntime,
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join("stub-runtime-ext")
}

fn program_or_skip(program: &str) -> bool {
    let found = std::process::Command::new(program)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !found {
        eprintln!("skipped: no `{program}` on PATH");
    }
    found
}

fn ctx() -> orrery_ext_api::CallCtx {
    orrery_ext_api::CallCtx::new(
        orrery_proto::CallId::new(),
        "stubext".parse::<ExtId>().unwrap(),
        "ping",
        orrery_host::ceiling_of(ToolBudget::new(30_000, 1 << 20)),
        tokio_util::sync::CancellationToken::new(),
        Arc::new(orrery_ext_api::DeniesEverything),
    )
}

/// A host whose guests park after `idle_after` of quiet, so a test can see the
/// difference in well under a second.
fn host(idle_after: Duration) -> RpcHost {
    let src = std::fs::read_to_string(fixture().join("runtime.toml")).expect("the runtime table");
    let table: RuntimeTable = toml::from_str(&src).expect("the [runtime] table parses");
    RpcHost::with(Arc::new(table.runtime.into_def("Stub"))).with_supervision(SupervisorConfig {
        idle_after: Some(idle_after),
        ..SupervisorConfig::default()
    })
}

/// Load the stub with `resident` as its manifest says; its id.
async fn load(host: &RpcHost, resident: bool) -> ExtId {
    let mut manifest =
        ExtensionManifest::from_path(fixture().join("orrery.toml")).expect("the manifest parses");
    manifest.resident = resident;
    let ext = manifest.name.clone();
    host.install(&ext, fixture());
    let outcome = host.load(Arc::new(manifest), Grant::nothing()).await;
    assert!(matches!(outcome, LoadOutcome::Ok { .. }), "{outcome:?}");
    ext
}

/// Where its process is after a quiet spell.
async fn settled_state(host: &RpcHost, ext: &ExtId) -> SupervisorState {
    tokio::time::sleep(Duration::from_millis(400)).await;
    host.status()
        .into_iter()
        .find(|s| &s.ext == ext)
        .expect("it is loaded")
        .state
}

#[tokio::test]
async fn a_resident_extension_is_never_parked() {
    if !program_or_skip("node") {
        return;
    }
    let host = host(Duration::from_millis(100));
    let ext = load(&host, true).await;
    assert_eq!(
        settled_state(&host, &ext).await,
        SupervisorState::Ready,
        "resident: kept up while idle"
    );
}

#[tokio::test]
async fn config_false_parks_an_extension_its_manifest_keeps_resident() {
    if !program_or_skip("node") {
        return;
    }
    let host = host(Duration::from_millis(100));
    host.set_resident([("stubext".to_owned(), false)].into());
    let ext = load(&host, true).await;
    assert_eq!(
        settled_state(&host, &ext).await,
        SupervisorState::Parked,
        "config false overrides manifest true"
    );
}

#[tokio::test]
async fn config_true_keeps_an_extension_its_manifest_lets_park() {
    if !program_or_skip("node") {
        return;
    }
    let host = host(Duration::from_millis(100));
    host.set_resident([("stubext".to_owned(), true)].into());
    let ext = load(&host, false).await;
    assert_eq!(
        settled_state(&host, &ext).await,
        SupervisorState::Ready,
        "config true overrides manifest false"
    );
}

#[tokio::test]
async fn an_unload_is_announced_once() {
    if !program_or_skip("node") {
        return;
    }
    let host = host(Duration::from_millis(100));
    let ext = load(&host, false).await;
    let mut heard = host
        .life_events()
        .expect("the RPC host announces its life events");

    host.unload(&ext).await.expect("it unloads");
    let event = tokio::time::timeout(Duration::from_secs(5), heard.recv())
        .await
        .expect("the unload is announced")
        .expect("the channel is open");
    assert_eq!(event, LifeEvent::Unloaded { ext: ext.clone() });
    assert!(heard.try_recv().is_err(), "one unload, one announcement");

    // The guest is gone with the unload: a call is refused as not loaded, not hung.
    let after = host.call(&ext, "ping", json!({}), ctx()).await;
    assert!(
        matches!(after, Err(orrery_ext_api::HostError::NotLoaded { .. })),
        "{after:?}"
    );
}
