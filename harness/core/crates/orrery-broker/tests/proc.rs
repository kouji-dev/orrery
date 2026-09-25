//! Decision 0005 · a stopped call stops at once, and nothing it started lives on.
//!
//! These tests really spawn, like `contain.rs`: where a platform cannot run the
//! shell they need, they say so and skip.

mod common;

use std::time::{Duration, Instant};

use common::Fixture;
use orrery_broker::{Broker, SpawnSpec};
use orrery_policy::PendingCall;
use orrery_tools::ToolBudget;
use tokio_util::sync::CancellationToken;

fn shell(script: &str) -> SpawnSpec {
    #[cfg(windows)]
    {
        SpawnSpec::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", script])
    }
    #[cfg(not(windows))]
    {
        SpawnSpec::new("/bin/sh").args(["-c", script])
    }
}

fn spawn_token(fx: &Fixture, spec: &SpawnSpec) -> orrery_policy::CapabilityToken {
    fx.token(&PendingCall::spawn(spec.command_text()))
}

async fn size_of(path: &std::path::Path) -> u64 {
    tokio::fs::metadata(path)
        .await
        .map(|m| m.len())
        .unwrap_or(0)
}

/// A child that floods stderr before it writes stdout finishes promptly: both
/// pipes are read at once, so the stderr pipe never fills and blocks it.
#[tokio::test]
async fn a_stderr_flood_does_not_stall() {
    let fx = Fixture::new();
    #[cfg(windows)]
    let script = "$s = 'e' * 1024; for ($i = 0; $i -lt 2000; $i++) { [Console]::Error.WriteLine($s) }; Write-Output done";
    #[cfg(not(windows))]
    let script = "head -c 2000000 /dev/zero | tr '\\0' e >&2; echo done";

    let spec = shell(script);
    let token = spawn_token(&fx, &spec);
    let wall_clock = 30_000;
    let Ok(child) = fx
        .broker
        .spawn(token, spec, &ToolBudget::new(wall_clock, 8 << 20))
        .await
    else {
        eprintln!("skipped: could not spawn a shell here");
        return;
    };

    let started = Instant::now();
    let out = child.wait().await.expect("it finishes");
    assert!(
        !out.timed_out,
        "the child stalled on a full stderr pipe until the watchdog ended it"
    );
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "took {:?}",
        started.elapsed()
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("done"),
        "stdout after the flood arrived: {:?}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        out.stderr.len() > 1_000_000,
        "the flood was read, not lost: {} bytes",
        out.stderr.len()
    );
}

/// Stopping the wait is stopping the call: the child and its grandchild die
/// with the dropped future, with no explicit kill.
#[tokio::test]
async fn cancel_kills_the_tree() {
    let fx = Fixture::new();
    let beat = fx.path("heartbeat.txt");
    let beat_s = beat.display().to_string().replace('\\', "/");

    #[cfg(windows)]
    let script = format!(
        "Start-Process -NoNewWindow -FilePath powershell.exe -ArgumentList '-NoProfile','-Command','while($true){{ Add-Content -LiteralPath \"{beat_s}\" -Value 1; Start-Sleep -Milliseconds 50 }}'; Start-Sleep -Seconds 30"
    );
    #[cfg(not(windows))]
    let script = format!("( while true; do echo 1 >> '{beat_s}'; sleep 0.05; done ) & sleep 30");

    let spec = shell(&script);
    let token = spawn_token(&fx, &spec);
    let Ok(child) = fx
        .broker
        .spawn(token, spec, &ToolBudget::new(60_000, 1 << 20))
        .await
    else {
        eprintln!("skipped: could not spawn a shell here");
        return;
    };

    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    let watch = beat.clone();
    tokio::spawn(async move {
        // Stop once the grandchild has proved it is alive.
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if size_of(&watch).await > 0 {
                break;
            }
        }
        stopper.cancel();
    });

    let started = Instant::now();
    tokio::select! {
        _ = child.wait() => panic!("a 30-second child finished before it was stopped"),
        () = cancel.cancelled() => {}
    }
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "the stop was not prompt"
    );
    if size_of(&beat).await == 0 {
        eprintln!("skipped: the grandchild never started here");
        return;
    }

    tokio::time::sleep(Duration::from_millis(600)).await;
    let after = size_of(&beat).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let later = size_of(&beat).await;
    assert_eq!(
        after, later,
        "the grandchild outlived the cancelled call: the heartbeat kept growing"
    );
}
