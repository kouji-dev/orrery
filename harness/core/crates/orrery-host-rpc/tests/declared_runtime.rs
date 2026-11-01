//! **The acceptance test for task D**: a runtime core has never heard of loads
//! an extension and answers a tool call, with no core edit.
//!
//! Nothing under `harness/core` contains the string `stub`. The runtime is a
//! `[runtime]` table in `tests/fixtures/stub-runtime-ext/runtime.toml`, parsed
//! into a [`DeclaredRuntime`], registered as a [`RuntimeDef`] and handed to
//! [`RpcHost::with`] — which is the same call `node` and `python` go through.
//! If this passes and `tests/runtimes.rs` still passes, first-party and
//! third-party reach the kernel by the same path, which is the rule.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task D.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::manifest::RuntimeKind;
use orrery_ext_api::runtime::{DeclaredRuntime, LaunchCtx, RuntimeDef};
use orrery_host::ExtensionTable;
use orrery_host_rpc::RpcHost;
use orrery_proto::{ExtId, Grant, Layer, LoadOutcome, Outcome};
use orrery_tools::{CallCtx, ToolBudget};

/// A `[runtime]` table, as a file holds one.
#[derive(serde::Deserialize)]
struct RuntimeTable {
    runtime: DeclaredRuntime,
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn id(s: &str) -> ExtId {
    s.parse().unwrap()
}

/// A red bar that means "you do not have node" helps nobody.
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

/// The runtime, read from the table a stranger wrote.
fn declared() -> DeclaredRuntime {
    let path = fixture("stub-runtime-ext").join("runtime.toml");
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table: RuntimeTable = toml::from_str(&src).expect("the [runtime] table parses");
    table.runtime
}

/// The whole of task D in one test: `runtime = "stub"` is a name core carries,
/// a `[runtime]` table is the argv, and the extension answers.
#[tokio::test]
async fn a_runtime_core_never_heard_of_loads_and_answers() {
    if !program_or_skip("node") {
        return;
    }

    let declared = declared();
    assert_eq!(
        declared.id,
        RuntimeKind::Custom("stub".to_owned()),
        "core carries the name and knows nothing else about it"
    );
    let def: RuntimeDef = declared.into_def("Stub");

    let host = Arc::new(RpcHost::with(Arc::new(def)));
    host.install(&id("stubext"), fixture("stub-runtime-ext"));
    let table = ExtensionTable::new();
    let manifest = Arc::new(
        ExtensionManifest::from_path(fixture("stub-runtime-ext").join("orrery.toml"))
            .expect("the manifest parses"),
    );
    assert_eq!(manifest.runtime, RuntimeKind::Custom("stub".to_owned()));

    let outcome = table
        .load(host.clone(), manifest, Layer::Project, Grant::nothing())
        .await;
    assert!(
        matches!(outcome, LoadOutcome::Ok { .. }),
        "the stub runtime started the guest and it declared its tools: {outcome:?} \
         (stderr: {:?})",
        host.stderr_tail(&id("stubext"))
    );

    let answered = table
        .call_tool(
            &"stubext.ping".parse().unwrap(),
            serde_json::json!({}),
            &ctx(),
        )
        .await
        .unwrap();

    match answered {
        Outcome::Ok { value, .. } => {
            let value = value.unwrap();
            assert_eq!(value["tool"], "ping");
            assert_eq!(
                value["said"], "pong",
                "[runtime.env] reached the child, so a runtime configures every \
                 extension it starts"
            );
            assert_eq!(
                value["cwd_is_extension_root"], true,
                "a guest runs in its own directory, whatever the harness's is"
            );
        }
        other => panic!("expected Ok, got {other:?}"),
    }

    table
        .unload(&id("stubext"), Duration::from_secs(2))
        .await
        .unwrap();
}

/// The host reports the id it was registered under, so the ledger and `ext
/// list` name the runtime the manifest asked for rather than a variant core
/// picked.
#[test]
fn the_host_answers_to_the_registered_id() {
    use orrery_host::ExtensionHost;

    let host = RpcHost::with(Arc::new(declared().into_def("Stub")));
    assert_eq!(host.runtime(), RuntimeKind::Custom("stub".to_owned()));
    assert_eq!(host.runtime().to_string(), "stub");
}

/// The first-party defs are the same kind of thing, built the same way. This is
/// the half that makes "no shortcut for ours" checkable rather than asserted.
#[test]
fn the_first_party_runtimes_go_through_the_same_door() {
    let manifest = ExtensionManifest::from_toml_str(
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n\
         [extension]\nid = \"hello\"\nversion = \"0.1.0\"\n\n\
         [provides]\ntools = [\"greet\"]\n",
        "hello/orrery.toml",
    )
    .expect("it parses");
    let root = Path::new("/ext/hello");

    let node = orrery_host_rpc::first_party::node();
    assert_eq!(node.id, RuntimeKind::Node);
    let launch = node
        .launch
        .launch(LaunchCtx::new(&manifest.name, root, &manifest))
        .expect("it launches");
    assert_eq!(launch.program, "node");
    assert_eq!(
        launch.args,
        vec![root.join("index.mjs").display().to_string()],
        "`node index.mjs` — the convention, now a row rather than a match arm"
    );

    let python = orrery_host_rpc::first_party::python();
    assert_eq!(python.id, RuntimeKind::Python);
    let launch = python
        .launch
        .launch(LaunchCtx::new(&manifest.name, root, &manifest))
        .expect("it launches");
    assert_eq!(launch.program, "python");
    assert_eq!(
        launch.args,
        vec![root.join("main.py").display().to_string()]
    );

    // `process` implies nothing, and says so.
    let process = orrery_host_rpc::first_party::process();
    assert_eq!(process.id, RuntimeKind::Process);
    let message = process
        .launch
        .launch(LaunchCtx::new(&manifest.name, root, &manifest))
        .expect_err("a process runtime has no argv of its own");
    assert!(message.contains("[process]"), "{message}");
}
