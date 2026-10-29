//! `commit`, `push`, `pr`: the argv they spawn, the refusal when `spawn` is not
//! granted, and one real commit in a temp repository (system `git`, no network).

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::testing::{BrokerCall, load_for_test};
use orrery_ext_api::{BrokerFacade, BrokerResult, NativeExtension, SpawnOutput, SpawnRequest};
use orrery_ext_git::{GitTools, MANIFEST};
use orrery_proto::Outcome;
use serde_json::{Value, json};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A broker that really runs what it is asked to spawn.
struct RealSpawn;

#[async_trait]
impl BrokerFacade for RealSpawn {
    async fn spawn(&self, req: SpawnRequest) -> BrokerResult<SpawnOutput> {
        let mut cmd = Command::new(&req.program);
        cmd.args(&req.args);
        if let Some(dir) = &req.cwd {
            cmd.current_dir(dir);
        }
        let out = cmd.output().expect("spawn");
        Ok(SpawnOutput {
            status: out.status.code(),
            stdout: out.stdout,
            stderr: out.stderr,
            truncated: false,
            timed_out: false,
        })
    }
}

#[tokio::test]
async fn commit_in_a_real_repo_keeps_the_message_literal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let p = dir.path();
    git(p, &["init", "--initial-branch=main"]);
    git(p, &["config", "user.email", "t@example.test"]);
    git(p, &["config", "user.name", "T"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    std::fs::write(p.join("new.txt"), "hello\n").unwrap();
    std::fs::write(p.join("other.txt"), "left alone\n").unwrap();

    let harness = load_for_test(MANIFEST, &["read", "spawn"]).expect("loads");
    let mut ctx = harness.ctx("commit");
    ctx.broker = Arc::new(RealSpawn);
    let message = "add \"new\" $(echo pwned)";
    let out = GitTools::new()
        .call(
            "commit",
            json!({ "repo": p, "message": message, "paths": ["new.txt"] }),
            &ctx,
        )
        .await
        .expect("carried");
    assert!(matches!(out, Outcome::Ok { .. }), "{out:?}");
    assert_eq!(git(p, &["log", "-1", "--format=%s"]), message);
    assert_eq!(
        git(p, &["show", "--name-only", "--format=", "HEAD"]),
        "new.txt"
    );
    assert!(git(p, &["status", "--porcelain"]).contains("other.txt"));
}

#[tokio::test]
async fn a_failing_git_is_a_failed_outcome_with_its_words() {
    let dir = tempfile::tempdir().expect("temp dir");
    let harness = load_for_test(MANIFEST, &["spawn"]).expect("loads");
    let mut ctx = harness.ctx("commit");
    ctx.broker = Arc::new(RealSpawn);
    let out = GitTools::new()
        .call(
            "commit",
            json!({ "repo": dir.path(), "message": "x" }),
            &ctx,
        )
        .await
        .expect("carried");
    match out {
        Outcome::Failed { code, message } => {
            assert_eq!(code, "git");
            assert!(message.contains("exited"), "{message}");
        }
        other => panic!("{other:?}"),
    }
}

fn spawned(harness: &orrery_ext_api::testing::TestHarness) -> Vec<(String, Vec<String>)> {
    harness
        .broker
        .recorded()
        .into_iter()
        .filter_map(|c| match c {
            BrokerCall::Spawn { program, args, .. } => Some((program, args)),
            _ => None,
        })
        .collect()
}

async fn mock_call(tool: &str, input: Value) -> (Outcome, Vec<(String, Vec<String>)>) {
    let harness = load_for_test(MANIFEST, &["spawn"]).expect("loads");
    harness.broker.add_spawn_response("git", "ok");
    harness
        .broker
        .add_spawn_response("gh", "https://example.test/pull/1");
    let ctx = harness.ctx(tool);
    let out = GitTools::new()
        .call(tool, input, &ctx)
        .await
        .expect("carried");
    let calls = spawned(&harness);
    (out, calls)
}

#[tokio::test]
async fn push_and_pr_spawn_the_expected_argv() {
    let (out, calls) = mock_call("push", json!({ "branch": "feat" })).await;
    assert!(matches!(out, Outcome::Ok { .. }), "{out:?}");
    assert_eq!(
        calls,
        [(
            "git".to_owned(),
            vec!["push".into(), "origin".into(), "feat".into()]
        )]
    );

    let (out, calls) = mock_call("pr", json!({ "title": "T; rm -rf /", "base": "main" })).await;
    assert!(matches!(out, Outcome::Ok { .. }), "{out:?}");
    assert_eq!(calls[0].0, "gh");
    assert_eq!(
        calls[0].1,
        [
            "pr",
            "create",
            "--title",
            "T; rm -rf /",
            "--body",
            "",
            "--base",
            "main"
        ]
    );
}

#[tokio::test]
async fn without_a_spawn_grant_the_write_verbs_are_denied() {
    let harness = load_for_test(MANIFEST, &["read"]).expect("loads");
    let ctx = harness.ctx("push");
    let out = GitTools::new()
        .call("push", json!({}), &ctx)
        .await
        .expect("carried");
    assert!(matches!(out, Outcome::Denied { .. }), "{out:?}");
}

#[tokio::test]
async fn commit_without_a_message_is_a_bad_request() {
    let (out, calls) = mock_call("commit", json!({})).await;
    assert!(
        matches!(out, Outcome::Failed { ref code, .. } if code == "bad_request"),
        "{out:?}"
    );
    assert!(calls.is_empty());
}
