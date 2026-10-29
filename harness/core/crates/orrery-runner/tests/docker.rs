//! The runner against a real Docker daemon. Ignored unless the crate was
//! built with `ORRERY_RUNNER_DOCKER=1`:
//!
//! ```text
//! ORRERY_RUNNER_DOCKER=1 cargo test -p orrery-runner docker
//! ```
//!
//! Uses `ghcr.io/kouji-dev/orrery-universal:latest` when present, else builds
//! the alpine stand-in in `tests/docker/`. Everything it creates carries a
//! per-run label and is removed at the end, pass or fail.

use std::collections::BTreeMap;
use std::process::Command;
use std::time::Duration;

use bollard::query_parameters::InspectContainerOptions;
use orrery_runner::runner::{LABEL_SESSION, Stream};
use orrery_runner::{
    EnvironmentManifest, Install, Limits, OutputLine, Runner, RunnerConfig, Service, State,
};

const TEST_LABEL: &str = "orrery.runner.test";
const STANDIN: &str = "orrery-universal:runner-test";

fn base_image() -> String {
    let universal = "ghcr.io/kouji-dev/orrery-universal:latest";
    let present = Command::new("docker")
        .args(["image", "inspect", universal])
        .output()
        .is_ok_and(|o| o.status.success());
    if present {
        return universal.to_owned();
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/docker");
    let ok = Command::new("docker")
        .args(["build", "-q", "-t", STANDIN, dir])
        .status()
        .unwrap()
        .success();
    assert!(ok, "building the stand-in image");
    STANDIN.to_owned()
}

async fn collect(
    runner: &Runner,
    c: &orrery_runner::Container,
    cmd: &str,
) -> (i64, Vec<OutputLine>) {
    let mut lines = Vec::new();
    let code = runner
        .exec(c, cmd, None, &mut |l| lines.push(l))
        .await
        .unwrap();
    (code, lines)
}

fn text(lines: &[OutputLine]) -> String {
    lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test(flavor = "multi_thread")]
#[cfg_attr(
    not(runner_docker),
    ignore = "needs Docker: build with ORRERY_RUNNER_DOCKER=1"
)]
async fn docker_session_lifecycle() {
    let run_id = format!("run-{}", std::process::id());
    let image = base_image();
    let caches = tempfile::tempdir().unwrap();
    let mut labels = BTreeMap::new();
    labels.insert(TEST_LABEL.to_owned(), run_id.clone());
    let cfg = RunnerConfig {
        image: image.clone(),
        cache_root: caches.path().to_path_buf(),
        writable_caches: false,
        pull: true,
        labels,
        ..RunnerConfig::default()
    };
    let runner = Runner::connect(cfg).unwrap();
    runner.ping().await.expect("docker answers");

    let body = {
        let runner = runner.clone();
        tokio::spawn(async move { lifecycle(runner).await })
    };
    let outcome = body.await;

    // Cleanup, pass or fail: everything with this run's label, then the stand-in.
    runner.remove_labelled(TEST_LABEL, &run_id).await.unwrap();
    if image == STANDIN {
        let _ = Command::new("docker")
            .args(["image", "rm", "-f", STANDIN])
            .output();
    }
    if let Err(e) = outcome {
        std::panic::resume_unwind(e.into_panic());
    }
}

async fn lifecycle(runner: Runner) {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("README.md"), "hello\n").unwrap();
    let manifest = EnvironmentManifest {
        installs: vec![Install {
            dir: ".".into(),
            cmd: "echo installed > ~/setup-marker && echo setup done".into(),
        }],
        services: vec![Service {
            name: "cache".into(),
            image: "redis:7-alpine".into(),
            env: BTreeMap::new(),
        }],
        ..Default::default()
    };
    let limits = Limits {
        memory_bytes: 256 << 20,
        nano_cpus: 500_000_000,
        pids: 128,
        disk_bytes: Some(1 << 30),
        ..Limits::default()
    };

    // ── start ──────────────────────────────────────────────────────────
    let c = runner
        .start("t-session-1", workspace.path(), &manifest, &limits)
        .await
        .unwrap();
    assert!(!c.from_cache, "first start is fresh");
    assert_eq!(c.sidecars.len(), 1);
    println!("disk quota applied: {}", c.disk_quota);

    // Limits, mounts, labels as inspect sees them.
    let info = runner
        .docker()
        .inspect_container(&c.id, None::<InspectContainerOptions>)
        .await
        .unwrap();
    let host = info.host_config.clone().unwrap();
    assert_eq!(host.memory, Some(256 << 20));
    assert_eq!(host.memory_swap, Some(256 << 20), "no swap");
    assert_eq!(host.nano_cpus, Some(500_000_000));
    assert_eq!(host.pids_limit, Some(128));
    assert_eq!(host.network_mode.as_deref(), Some(c.network.as_str()));
    // The bridge's host interface is `orr-…`, what the instance firewall
    // matches (cloud-init's docker-user.sh, `iptables -i orr+`).
    let net = runner
        .docker()
        .inspect_network(
            &c.network,
            None::<bollard::query_parameters::InspectNetworkOptions>,
        )
        .await
        .unwrap();
    assert_eq!(
        net.options
            .unwrap_or_default()
            .get(orrery_runner::runner::BRIDGE_NAME_OPTION)
            .map(String::as_str),
        Some(orrery_runner::runner::bridge_name("t-session-1").as_str())
    );
    let mounts = info.mounts.clone().unwrap();
    let work = mounts
        .iter()
        .find(|m| m.destination.as_deref() == Some("/work"))
        .unwrap();
    assert_eq!(work.rw, Some(true));
    let pnpm = mounts
        .iter()
        .find(|m| m.destination.as_deref() == Some("/caches/pnpm"))
        .unwrap();
    assert_eq!(pnpm.rw, Some(false), "caches are read-only");
    assert!(
        mounts.iter().all(
            |m| !m.source.as_deref().unwrap_or("").contains("docker.sock")
                && !m.source.as_deref().unwrap_or("").contains("docker_engine")
        ),
        "no docker socket in the container"
    );
    // Hardening (README "Hardening"), as Docker applied it.
    assert_eq!(host.cap_drop, Some(vec!["ALL".to_owned()]));
    assert!(host.cap_add.unwrap_or_default().is_empty());
    assert_eq!(
        host.security_opt,
        Some(vec!["no-new-privileges:true".to_owned()])
    );
    assert_ne!(host.privileged, Some(true));
    assert!(host.tmpfs.unwrap().contains_key("/tmp"));
    let config = info.config.clone().unwrap();
    assert_eq!(config.user.as_deref(), Some("1000:1000"));
    assert_eq!(config.hostname.as_deref(), Some("t-session-1"));
    let (code, lines) = collect(
        &runner,
        &c,
        "id -u; grep -E '^(CapEff|NoNewPrivs)' /proc/self/status; \
         printf '#!/bin/sh\necho ran-from-tmp\n' > /tmp/x.sh && chmod +x /tmp/x.sh && /tmp/x.sh; \
         ulimit -n; hostname",
    )
    .await;
    let out = text(&lines);
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("1000\n"), "uid 1000: {out}");
    assert!(out.contains("CapEff:\t0000000000000000"), "{out}");
    assert!(out.contains("NoNewPrivs:\t1"), "{out}");
    assert!(out.contains("ran-from-tmp"), "/tmp allows exec: {out}");
    assert!(out.contains("\n65536\n"), "nofile: {out}");
    let sidecar = runner
        .docker()
        .inspect_container(&c.sidecars["cache"], None::<InspectContainerOptions>)
        .await
        .unwrap()
        .host_config
        .unwrap();
    assert_eq!(sidecar.memory, Some(512 << 20));
    assert_eq!(sidecar.pids_limit, Some(256));
    let labels = config.labels.unwrap();
    assert_eq!(
        labels.get(LABEL_SESSION).map(String::as_str),
        Some("t-session-1")
    );

    // ── exec: streamed lines, both streams, the exit code ──────────────
    let (code, lines) = collect(&runner, &c, "echo hello; echo oops >&2; echo world; exit 3").await;
    assert_eq!(code, 3);
    let out: Vec<_> = lines
        .iter()
        .filter(|l| l.stream == Stream::Stdout)
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(out, vec!["hello", "world"]);
    assert!(
        lines
            .iter()
            .any(|l| l.stream == Stream::Stderr && l.text == "oops")
    );

    // The workspace is the host's directory.
    let (code, _) = collect(
        &runner,
        &c,
        "cat README.md && echo from-container > out.txt",
    )
    .await;
    assert_eq!(code, 0);
    assert_eq!(
        std::fs::read_to_string(workspace.path().join("out.txt"))
            .unwrap()
            .trim(),
        "from-container"
    );
    // Caches are read-only from inside.
    let (code, _) = collect(&runner, &c, "touch /caches/pnpm/x").await;
    assert_ne!(code, 0, "writing a read-only cache fails");

    // ── sidecar on 127.0.0.1 ───────────────────────────────────────────
    let ping = "if command -v redis-cli >/dev/null; then redis-cli -h 127.0.0.1 ping; \
                else printf 'PING\\r\\n' | nc -w 2 127.0.0.1 6379; fi";
    let mut pong = false;
    for _ in 0..20 {
        let (_, lines) = collect(&runner, &c, ping).await;
        if text(&lines).contains("PONG") {
            pong = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(pong, "the redis sidecar answers on 127.0.0.1");

    // ── setup + cache commit ───────────────────────────────────────────
    let mut setup_lines = Vec::new();
    let report = runner
        .setup(&c, &manifest, &mut |l| setup_lines.push(l))
        .await
        .unwrap();
    assert!(report.ok, "{report:?}");
    assert_eq!(report.committed.as_deref(), Some(c.cache_image.as_str()));
    assert!(text(&setup_lines).contains("setup done"));
    assert!(runner.has_image(&c.cache_image).await.unwrap());

    // ── hibernate / resume keep the writable layer ─────────────────────
    runner.hibernate(&c).await.unwrap();
    assert_eq!(runner.state(&c).await.unwrap(), State::Stopped);
    let found = runner.find("t-session-1").await.unwrap().unwrap();
    assert_eq!(found.id, c.id);
    assert_eq!(found.sidecars, c.sidecars);
    assert_eq!(found.cache_image, c.cache_image);
    runner.resume(&found).await.unwrap();
    assert_eq!(runner.state(&c).await.unwrap(), State::Running);
    let (code, lines) = collect(&runner, &c, "cat ~/setup-marker").await;
    assert_eq!((code, text(&lines).as_str()), (0, "installed"));

    // ── destroy ────────────────────────────────────────────────────────
    runner.destroy(&c).await.unwrap();
    assert_eq!(runner.state(&c).await.unwrap(), State::Missing);
    assert!(runner.find("t-session-1").await.unwrap().is_none());

    // ── the next session starts from the cache layer ───────────────────
    let c2 = runner
        .start("t-session-2", workspace.path(), &manifest, &limits)
        .await
        .unwrap();
    assert!(c2.from_cache, "same lockfiles, same manifest: cache hit");
    assert_eq!(c2.image, c.cache_image);
    let (code, lines) = collect(&runner, &c2, "cat ~/setup-marker").await;
    assert_eq!(
        (code, text(&lines).as_str()),
        (0, "installed"),
        "setup's work is in the layer"
    );
    let report = runner.setup(&c2, &manifest, &mut |_| {}).await.unwrap();
    assert!(report.from_cache && report.steps.is_empty());
    runner.destroy(&c2).await.unwrap();
}

/// A setup with nothing to run commits nothing: no cache image, so a session
/// on a repo with no installs never waits on a commit (minutes on the
/// containerd store with orrery-universal).
#[tokio::test(flavor = "multi_thread")]
#[cfg_attr(
    not(runner_docker),
    ignore = "needs Docker: build with ORRERY_RUNNER_DOCKER=1"
)]
async fn docker_setup_with_nothing_to_run_commits_nothing() {
    let run_id = format!("empty-{}", std::process::id());
    let image = base_image();
    let caches = tempfile::tempdir().unwrap();
    let mut labels = BTreeMap::new();
    labels.insert(TEST_LABEL.to_owned(), run_id.clone());
    let runner = Runner::connect(RunnerConfig {
        image: image.clone(),
        cache_root: caches.path().to_path_buf(),
        pull: true,
        labels,
        ..RunnerConfig::default()
    })
    .unwrap();
    let body = {
        let runner = runner.clone();
        tokio::spawn(async move {
            let workspace = tempfile::tempdir().unwrap();
            std::fs::write(workspace.path().join("README.md"), "hello\n").unwrap();
            let manifest = EnvironmentManifest::default();
            let c = runner
                .start(
                    "t-empty-setup",
                    workspace.path(),
                    &manifest,
                    &Limits::default(),
                )
                .await
                .unwrap();
            let report = runner.setup(&c, &manifest, &mut |_| {}).await.unwrap();
            assert!(report.ok && report.steps.is_empty());
            assert_eq!(report.committed, None, "nothing ran, nothing committed");
            assert!(
                !runner.has_image(&c.cache_image).await.unwrap(),
                "no cache image"
            );
            let (code, _) = collect(&runner, &c, "true").await;
            assert_eq!(
                code, 0,
                "the container still takes an exec (not left paused)"
            );
            runner.destroy(&c).await.unwrap();
        })
    };
    let outcome = body.await;
    runner.remove_labelled(TEST_LABEL, &run_id).await.unwrap();
    if let Err(e) = outcome {
        std::panic::resume_unwind(e.into_panic());
    }
}
