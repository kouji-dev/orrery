//! What a machine Orrery Cloud provisions ends up with: its extensions before
//! its node, a filtered network for its sessions, and an upgrade to another
//! release. `cargo test -p orrery-cloud --test provider_machine`.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use orrery_cloud::auth::{Scope, account_for_email, issue_token};
use orrery_cloud::provider::{CloudInitParams, DOCKER_USER_SH, EXTENSIONS_SH, cloud_init};
use orrery_cloud::testing::TestApp;
use serde_json::{Value, json};
use tower::ServiceExt;

/// The user data's document, and one file it writes.
fn written(path: &str) -> String {
    let ud = cloud_init(&CloudInitParams {
        instance_id: "i1".into(),
        cloud_url: "https://cloud.test".into(),
        relay_url: "wss://relay.test".into(),
        join_token: "t".into(),
        install_url: "https://cloud.test/install.sh".into(),
        image: "img".into(),
        ssh_keys: vec![],
        size: "cx23".into(),
    });
    // Hetzner takes 32 KiB of user data.
    assert!(ud.len() < 32 * 1024, "{} bytes", ud.len());
    let doc: serde_yaml_ng::Value = serde_yaml_ng::from_str(&ud).expect("user data is YAML");
    doc["write_files"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|f| f["path"] == path)
        .unwrap_or_else(|| panic!("no {path}"))["content"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_new_machine_installs_its_extensions_before_its_node_starts() {
    assert_eq!(written("/etc/orrery/extensions.sh"), EXTENSIONS_SH);
    let unit = written("/etc/systemd/system/orrery-node@.service");
    let at = |line: &str| {
        unit.find(line)
            .unwrap_or_else(|| panic!("no {line}: {unit}"))
    };
    assert!(
        at("node join --env-file") < at("ExecStartPre=/etc/orrery/extensions.sh")
            && at("ExecStartPre=/etc/orrery/extensions.sh") < at("ExecStart=/usr/local/bin/orrery"),
        "{unit}"
    );
    // A download on a slow day is retried for as long as it takes.
    at("StartLimitIntervalSec=0");
    at("TimeoutStartSec=600");
}

#[test]
fn a_provisioned_machines_sessions_are_filtered_and_reach_their_gate() {
    let config: toml::Table = written("/var/lib/orrery/homes/default/.orrery/config.toml")
        .parse()
        .expect("the config is TOML");
    assert_eq!(config["session"]["network"].as_str(), Some("trusted"));
    assert_eq!(config["budget"]["maxUsd"].as_integer(), Some(10));
    // The metadata address first, then one bridge's own traffic, then the
    // drop of every other session's.
    let at = |line: &str| DOCKER_USER_SH.find(line).unwrap();
    assert!(
        at("-d 169.254.0.0/16 -j DROP") < at("--physdev-is-bridged -j RETURN")
            && at("--physdev-is-bridged -j RETURN") < at("-o \"$B\" -j DROP")
    );
}

/// The script against an `orrery` that logs its calls: `versions` are the
/// starts, `down` the ids it cannot install, `gone` one removed in between.
#[cfg(unix)]
fn starts(home: &std::path::Path, version: &str, down: &str) -> (bool, String) {
    use std::os::unix::fs::PermissionsExt as _;
    let bin = home.join("orrery-stub");
    std::fs::write(
        &bin,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo \"orrery $VERSION\"; exit; fi\necho \"$*\" >>\"$HOME/calls\"\ncase \" $DOWN \" in *\" $2 \"*) exit 1 ;; esac\nmkdir -p \"$HOME/.orrery/extensions/$2\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let script = home.join("extensions.sh");
    std::fs::write(&script, EXTENSIONS_SH).unwrap();
    std::fs::create_dir_all(home.join(".orrery")).unwrap();
    let _ = std::fs::remove_file(home.join("calls"));
    let ok = std::process::Command::new("/bin/sh")
        .arg(&script)
        .env("HOME", home)
        .env("ORRERY_BIN", &bin)
        .env("VERSION", version)
        .env("DOWN", down)
        .env("ORRERY_RETRY_WAIT", "0")
        .status()
        .unwrap()
        .success();
    let calls = std::fs::read_to_string(home.join("calls")).unwrap_or_default();
    (ok, calls)
}

#[cfg(unix)]
#[test]
fn extensions_are_installed_once_per_version_and_a_removed_one_stays_removed() {
    let home = tempfile::tempdir().unwrap();
    let (ok, calls) = starts(home.path(), "0.5.0", "");
    assert!(ok && calls.contains("install builtin --yes"), "{calls}");
    assert!(calls.contains("install anthropic --yes"), "{calls}");
    assert_eq!(starts(home.path(), "0.5.0", ""), (true, String::new()));

    std::fs::remove_dir_all(home.path().join(".orrery/extensions/gemini")).unwrap();
    let (ok, calls) = starts(home.path(), "0.6.0", "openai");
    assert!(ok, "a machine that has them starts anyway");
    assert!(!calls.contains("gemini"), "{calls}");
    let (ok, calls) = starts(home.path(), "0.6.0", "");
    assert_eq!(
        (ok, calls.as_str()),
        (true, "install openai --yes\n"),
        "only what is missing is tried again"
    );
    assert_eq!(starts(home.path(), "0.6.0", ""), (true, String::new()));

    // An upgrade that stopped halfway and was taken back: the old ones again.
    assert!(starts(home.path(), "0.7.0", "openai").0);
    let (ok, calls) = starts(home.path(), "0.6.0", "");
    assert!(ok && calls.contains("install builtin --yes"), "{calls}");
}

#[cfg(unix)]
#[test]
fn a_first_start_without_its_extensions_fails_so_systemd_retries_it() {
    let home = tempfile::tempdir().unwrap();
    assert!(!starts(home.path(), "0.5.0", "openai").0);
    let (ok, calls) = starts(home.path(), "0.5.0", "");
    assert!(ok && !calls.contains("install builtin"), "goes on: {calls}");
}

async fn call(
    app: &TestApp,
    method: Method,
    uri: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(format!("/api/v1{uri}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let r = app.router().oneshot(req).await.unwrap();
    let status = r.status();
    let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// A person with an instance `vps` and a computer `pc`: their client token and
/// the instance's node token.
async fn person(app: &TestApp) -> (String, String) {
    let now = app.state.now();
    app.state
        .db
        .call(move |c| {
            let acct = account_for_email(c, now, "ada@example.com")?;
            for (id, kind) in [("vps", "instance"), ("pc", "computer")] {
                c.execute(
                    "INSERT INTO machines (id, account_id, name, kind, created_at) VALUES (?1, ?2, ?1, ?3, 0)",
                    [id, acct.as_str(), kind],
                )?;
            }
            let client = issue_token(c, now, &acct, Scope::Client, None, Some("phone"), None)?.1;
            let node = issue_token(c, now, &acct, Scope::Node, Some("vps"), Some("vps"), None)?.1;
            Ok((client, node))
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn an_instance_is_upgraded_to_a_release_and_says_how_it_ended() {
    let app = TestApp::new();
    let (ada, node) = person(&app).await;
    let ask = |machine: &'static str, version: &'static str| {
        let body = json!({ "version": version });
        let uri = format!("/machines/{machine}/upgrade");
        let (app, ada) = (&app, &ada);
        async move { call(app, Method::POST, &uri, ada, body).await }
    };
    let (st, r) = ask("vps", "0.6.0").await;
    assert_eq!(
        (st, &r["error"]),
        (StatusCode::CONFLICT, &json!("machine_offline"))
    );
    let (st, r) = ask("pc", "0.6.0").await;
    assert_eq!(
        (st, &r["error"]),
        (StatusCode::BAD_REQUEST, &json!("not_an_instance"))
    );
    let (st, _) = call(
        &app,
        Method::POST,
        "/node/heartbeat",
        &node,
        json!({ "sessions": [] }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, r) = ask("vps", "../0.6.0").await;
    assert_eq!(
        (st, &r["error"]),
        (StatusCode::BAD_REQUEST, &json!("bad_version"))
    );

    let (st, r) = ask("vps", "0.6.0").await;
    assert_eq!(st, StatusCode::ACCEPTED, "{r}");
    let id = r["id"].as_str().unwrap().to_owned();
    let (st, r) = ask("vps", "0.6.1").await;
    assert_eq!(
        (st, &r["error"]),
        (StatusCode::CONFLICT, &json!("upgrade_running"))
    );
    let (_, r) = call(&app, Method::GET, "/node/commands", &node, Value::Null).await;
    assert_eq!(r["commands"][0]["kind"], "upgrade", "{r}");
    assert_eq!(r["commands"][0]["args"]["version"], "0.6.0", "{r}");

    // The node that runs after a failed swap says so; then it can be asked again.
    let ack =
        json!({ "ok": false, "error": "the new version did not stay up, so the old one is back" });
    let (st, _) = call(
        &app,
        Method::POST,
        &format!("/node/commands/{id}/ack"),
        &node,
        ack,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (_, r) = call(
        &app,
        Method::GET,
        &format!("/machines/vps/commands/{id}"),
        &ada,
        Value::Null,
    )
    .await;
    assert_eq!(r["state"], "failed", "{r}");
    assert!(r.to_string().contains("the old one is back"), "{r}");
    assert_eq!(ask("vps", "0.6.0").await.0, StatusCode::ACCEPTED);
}
