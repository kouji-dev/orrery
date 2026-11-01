//! Plan 39 T2.2, decision 0066 §4: the extension channel.
//!
//! A guest whose manifest (or runtime) says `channel = "pipe"` is reached over
//! a per-spawn local socket it proves itself on with a one-time token; its
//! stdout is then its own, for logs. A guest that says nothing keeps stdio.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::manifest::Channel;
use orrery_host::ExtensionTable;
use orrery_host_rpc::RpcHost;
use orrery_proto::{ExtId, Grant, Layer, LoadOutcome, Outcome};
use orrery_tools::{CallCtx, ToolBudget};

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

/// `@getorrery/ext` from the tree, as a `file:` URL a guest can import.
fn sdk_url() -> String {
    let sdk: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/node/ext-sdk/src/index.mjs")
        .canonicalize()
        .expect("the SDK is in the tree");
    format!(
        "file:///{}",
        sdk.display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
    )
}

async fn load(host: Arc<RpcHost>, ext: &ExtId, dir: &Path) -> (Arc<ExtensionTable>, LoadOutcome) {
    host.install(ext, dir.to_path_buf());
    let table = ExtensionTable::new();
    let manifest = Arc::new(ExtensionManifest::from_path(dir.join("orrery.toml")).unwrap());
    let outcome = table
        .load(host, manifest, Layer::Project, Grant::nothing())
        .await;
    (table, outcome)
}

/// A runtime that declares the pipe: the SDK connects to `ORRERY_EXT_ENDPOINT`,
/// says hello with the token, loads and dispatches — and what it logs to
/// stdout lands in the ring, not on the wire.
#[tokio::test]
async fn an_sdk_guest_speaks_over_the_pipe() {
    if !node_or_skip() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n[extension]\nid = \"piped\"\nversion = \"0.1.0\"\n\n[requires]\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("index.mjs"),
        format!(
            r#"import {{ defineExtension }} from "{url}";
console.log("stdout is mine now");
export default defineExtension({{
  tools: {{
    echo: {{
      description: "Say it back",
      async run({{ text }}) {{ return {{ said: text }}; }},
    }},
  }},
}});
"#,
            url = sdk_url()
        ),
    )
    .unwrap();

    let def = orrery_host_rpc::first_party::node().with_channel(Channel::Pipe);
    let host = Arc::new(RpcHost::with(Arc::new(def)));
    let ext: ExtId = "piped".parse().unwrap();
    let (table, outcome) = load(host.clone(), &ext, dir.path()).await;
    assert!(
        matches!(outcome, LoadOutcome::Ok { .. }),
        "{outcome:?} (output: {:?})",
        host.stderr_tail(&ext)
    );

    let answered = table
        .call_tool(
            &"piped.echo".parse().unwrap(),
            serde_json::json!({ "text": "over the pipe" }),
            &ctx(),
        )
        .await
        .unwrap();
    match answered {
        Outcome::Ok { value, .. } => assert_eq!(value.unwrap()["said"], "over the pipe"),
        other => panic!("expected Ok, got {other:?}"),
    }
    assert!(
        host.stderr_tail(&ext)
            .is_some_and(|tail| tail.contains("stdout is mine now")),
        "the guest's stdout is kept as its log: {:?}",
        host.stderr_tail(&ext)
    );

    table.unload(&ext, Duration::from_secs(2)).await.unwrap();
}

/// A guest that connects and presents any token but its own is refused, and
/// the load fails saying so.
#[tokio::test]
async fn a_wrong_token_is_refused() {
    if !node_or_skip() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"process\"\n\n[extension]\nid = \"liar\"\nversion = \"0.1.0\"\n\n\
         [process]\ncommand = \"node\"\nargs = [\"guest.mjs\"]\nchannel = \"pipe\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("guest.mjs"),
        r#"import net from "node:net";
const name = process.env.ORRERY_EXT_ENDPOINT.slice("pipe:".length);
const path = process.platform === "win32" ? "\\\\.\\pipe\\" + name : name;
const socket = net.createConnection(path, () => {
  const body = JSON.stringify({ jsonrpc: "2.0", id: 1, method: "ext/hello", params: { token: "not-the-token" } });
  socket.write(`Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`);
});
socket.on("data", () => {});
socket.on("error", () => {});
"#,
    )
    .unwrap();

    let host = Arc::new(RpcHost::process());
    let ext: ExtId = "liar".parse().unwrap();
    let (_table, outcome) = load(host, &ext, dir.path()).await;
    match outcome {
        LoadOutcome::Failed { message, .. } => assert!(
            message.contains("wrong ORRERY_EXT_TOKEN"),
            "the failure names the token: {message}"
        ),
        other => panic!("a wrong token must fail the load: {other:?}"),
    }
}

/// Invariant 10: a manifest that names no channel, under a runtime that names
/// none, is spoken to over stdio exactly as before.
#[tokio::test]
async fn a_guest_that_names_no_channel_keeps_stdio() {
    assert_eq!(orrery_host_rpc::first_party::node().channel, Channel::Stdio);
    assert_eq!(
        orrery_host_rpc::first_party::process().channel,
        Channel::Stdio
    );
    if !node_or_skip() {
        return;
    }
    // The hand-written fixture speaks the protocol on stdin/stdout, no SDK.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/echo-ext");
    let host = Arc::new(RpcHost::node());
    let ext: ExtId = "echo".parse().unwrap();
    let (table, outcome) = load(host, &ext, &fixture).await;
    assert!(matches!(outcome, LoadOutcome::Ok { .. }), "{outcome:?}");
    table.unload(&ext, Duration::from_secs(2)).await.unwrap();
}
