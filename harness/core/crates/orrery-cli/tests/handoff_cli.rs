//! `orrery handoff <session> --to <machine> [--json]` (platform decision
//! 0014 §9, non-interactive): Cloud is asked with this terminal's sign-in, the
//! move is followed step by step, and a refusal names its files and the flags
//! that answer it. Against a mock control plane; the move itself (node and
//! Cloud) is tested in `cmd/handoff/tests.rs` and `cloud/server/tests/handoffs.rs`.

mod common;

use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::{Path as UrlPath, State};
use axum::routing::post;
use common::{home_with, workspace};
use serde_json::{Value, json};

#[derive(Default)]
struct Cloud {
    asked: Vec<Value>,
    polls: usize,
}
type Shared = Arc<Mutex<Cloud>>;

fn job(session: &str, state: &str, step: &str) -> Value {
    json!({
        "id": "h-1", "session_id": session, "state": state, "step": step, "requested_by": "orrery",
        "source": { "machine_id": "m-pc", "name": "pc" }, "target": { "machine_id": "m-vps", "name": "vps" },
        "code": null, "error": null, "detail": null,
    })
}

async fn mock() -> (String, Shared) {
    let shared: Shared = Arc::default();
    let api =
        axum::Router::new()
            .route(
                "/sessions/:id/handoff",
                post(
                    |State(c): State<Shared>,
                     UrlPath(id): UrlPath<String>,
                     Json(b): Json<Value>| async move {
                        c.lock().unwrap().asked.push(b);
                        Json(job(&id, "asked", "asking pc"))
                    },
                )
                .get(
                    |State(c): State<Shared>, UrlPath(id): UrlPath<String>| async move {
                        let mut c = c.lock().unwrap();
                        c.polls += 1;
                        if id == "s-ask" {
                            let mut j = job(&id, "failed", "asking pc");
                            j["code"] = json!("untracked_ask");
                            j["error"] =
                                json!("1 untracked file here: move them too, or leave them");
                            j["detail"] = json!({ "files": ["notes.md"] });
                            return Json(j);
                        }
                        Json(match c.polls {
                            1 => job(&id, "ready", "snapshot: 2 files · 1.0 KB"),
                            2 => job(&id, "claimed", "vps is claiming it"),
                            _ => job(&id, "done", "attached on vps"),
                        })
                    },
                ),
            )
            .with_state(Arc::clone(&shared));
    let app = axum::Router::new().nest("/api/v1", api);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, shared)
}

/// Signed in, as `orrery login` leaves it: `~/.orrery/cloud.json`.
fn signed_in(home: &Path, cloud: &str) {
    std::fs::write(
        home.join(".orrery/cloud.json"),
        json!({ "cloud_url": cloud, "relay_url": "ws://127.0.0.1:1", "token": "occ_me" })
            .to_string(),
    )
    .unwrap();
}

async fn orrery(dir: &Path, home: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped());
    cmd.env("HOME", home)
        .env("USERPROFILE", home)
        .env_remove("ORRERY_ENDPOINT")
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null());
    tokio::task::spawn_blocking(move || cmd.output().expect("the orrery binary runs"))
        .await
        .unwrap()
}

fn said(out: &Output) -> String {
    format!(
        "status {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn handoff_json_prints_each_step_then_the_move() {
    let (cloud, shared) = mock().await;
    let (dir, home) = (workspace(), home_with(""));
    signed_in(home.path(), &cloud);
    let out = orrery(
        dir.path(),
        home.path(),
        &["handoff", "s-1", "--to", "vps", "--json"],
    )
    .await;
    assert!(out.status.success(), "{}", said(&out));
    let lines: Vec<Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let steps: Vec<&str> = lines
        .iter()
        .filter_map(|l| l["step"].as_str().filter(|_| l.get("state").is_none()))
        .collect();
    assert_eq!(
        steps,
        [
            "asking pc",
            "snapshot: 2 files · 1.0 KB",
            "vps is claiming it",
            "attached on vps"
        ],
        "{}",
        said(&out)
    );
    let last = lines.last().unwrap();
    assert_eq!(
        (last["state"].as_str(), last["target"]["name"].as_str()),
        (Some("done"), Some("vps"))
    );
    let asked = shared.lock().unwrap().asked[0].clone();
    assert_eq!(
        asked,
        json!({ "to": "vps", "untracked": null, "client": "orrery" })
    );

    // Without `--json`, for a person: the steps, then where to attach.
    shared.lock().unwrap().polls = 0;
    let out = orrery(
        dir.path(),
        home.path(),
        &["handoff", "s-1", "--to", "vps", "--skip-untracked"],
    )
    .await;
    assert!(out.status.success(), "{}", said(&out));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("vps is claiming it") && err.contains("orrery attach vps/s-1"),
        "{err}"
    );
    assert_eq!(shared.lock().unwrap().asked[1]["untracked"], "skip");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_handoff_names_the_files_and_the_flags_that_answer_it() {
    let (cloud, _shared) = mock().await;
    let (dir, home) = (workspace(), home_with(""));
    signed_in(home.path(), &cloud);
    let out = orrery(
        dir.path(),
        home.path(),
        &["handoff", "s-ask", "--to", "vps", "--json"],
    )
    .await;
    assert!(!out.status.success(), "{}", said(&out));
    let last: Value =
        serde_json::from_str(String::from_utf8_lossy(&out.stdout).lines().last().unwrap()).unwrap();
    assert_eq!(
        (last["state"].as_str(), last["code"].as_str()),
        (Some("failed"), Some("untracked_ask"))
    );
    let out = orrery(
        dir.path(),
        home.path(),
        &["handoff", "s-ask", "--to", "vps"],
    )
    .await;
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("notes.md")
            && err.contains("--include-untracked")
            && err.contains("--skip-untracked"),
        "{err}"
    );
    // Not signed in: says how.
    let other = home_with("");
    let out = orrery(dir.path(), other.path(), &["handoff", "s-1", "--to", "vps"]).await;
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("orrery login"),
        "{}",
        said(&out)
    );
}
