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

/// Run one shell line through the broker, the way `builtin.bash` hands it
/// over, and return what it printed.
async fn run_line(line: &str, wall_clock: u64) -> Option<orrery_broker::Output> {
    let fx = Fixture::new();
    let spec = SpawnSpec::shell(line);
    let token = spawn_token(&fx, &spec);
    let Ok(child) = fx
        .broker
        .spawn(token, spec, &ToolBudget::new(wall_clock, 1 << 20))
        .await
    else {
        eprintln!("skipped: could not spawn a shell here");
        return None;
    };
    Some(child.wait().await.expect("it finishes"))
}

/// Session `01a0e778`: a shell line was escaped for the C runtime, so
/// `echo "hello"` printed `\"hello\"`. It reaches the shell as written.
#[tokio::test]
async fn a_shell_line_keeps_its_quotes() {
    let Some(out) = run_line(r#"echo "hello""#, 30_000).await else {
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    #[cfg(windows)]
    assert_eq!(
        said.trim_end(),
        r#""hello""#,
        "cmd echoes the quotes it was given"
    );
    #[cfg(not(windows))]
    assert_eq!(said.trim_end(), "hello");
}

/// A line that starts with a quoted program keeps working: cmd strips the
/// one pair `/S` puts round the line, and no other.
#[cfg(windows)]
#[tokio::test]
async fn a_shell_line_may_start_with_a_quoted_program() {
    let Some(out) = run_line(r#""cmd" /C echo "a b""#, 30_000).await else {
        return;
    };
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), r#""a b""#);
}

/// PowerShell through cmd gets its script whole: `$x` is a variable, not a
/// string a C runtime escaped.
#[cfg(windows)]
#[tokio::test]
async fn powershell_through_the_shell_line_runs_its_script() {
    let Some(out) = run_line(r#"powershell -NoProfile -Command "$x=1; $x""#, 60_000).await else {
        return;
    };
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "1",
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A timeout keeps what the child printed before it: the model reads that,
/// not an empty "truncated".
#[tokio::test]
async fn a_timeout_keeps_the_output_so_far() {
    #[cfg(windows)]
    let line = "echo before& ping -n 30 127.0.0.1 > NUL";
    #[cfg(not(windows))]
    let line = "echo before; sleep 30";
    let started = Instant::now();
    let Some(out) = run_line(line, 2_000).await else {
        return;
    };
    assert!(out.timed_out, "{out:?}");
    assert!(!out.truncated, "a timeout is not a cut: {out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("before"),
        "what it printed before the timeout: {out:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "took {:?}",
        started.elapsed()
    );
}

/// `line` with both ends kept under `ceiling`.
async fn both_ends(line: &str, wall_clock: u64, ceiling: u64) -> Option<orrery_broker::Output> {
    let fx = Fixture::new();
    let mut spec = SpawnSpec::shell(line);
    spec.both_ends = true;
    let token = spawn_token(&fx, &spec);
    let budget = ToolBudget::new(wall_clock, ceiling);
    let Ok(child) = fx.broker.spawn(token, spec, &budget).await else {
        eprintln!("skipped: could not spawn a shell here");
        return None;
    };
    Some(child.wait().await.expect("it finishes"))
}

/// Past the ceiling the command still ends by itself: its own exit code, its first and its last
/// line, and a line saying how much is left out.
#[tokio::test]
async fn both_ends_and_the_exit_code_survive_a_long_output() {
    #[cfg(windows)]
    let line = "echo first& (for /L %i in (1,1,3000) do @echo line %i)& echo last& exit 3";
    #[cfg(not(windows))]
    let line = "echo first; seq -f 'line %g' 3000; echo last; exit 3";
    let Some(out) = both_ends(line, 60_000, 4096).await else {
        return;
    };
    let text = String::from_utf8_lossy(&out.stdout).replace('\r', "");
    assert_eq!(out.code, Some(3), "{text}");
    assert!(out.truncated && !out.timed_out);
    assert!(out.stdout.len() <= 4096, "{} bytes", out.stdout.len());
    assert!(text.starts_with("first\nline 1\n"), "{text}");
    assert!(text.ends_with("line 3000\nlast\n"), "{text}");
    assert!(
        text.contains("\n[") && text.contains(" bytes left out here]\nline "),
        "{text}"
    );
}

/// Exactly the ceiling is not a cut.
#[tokio::test]
async fn an_output_that_just_fits_is_whole() {
    let Some(out) = both_ends("echo 1234567", 30_000, 9).await else {
        return;
    };
    assert!(!out.truncated, "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), "1234567");
}

/// Past 64 MiB the pipe is closed, and the output says so: nothing reads an endless printer for ever.
#[tokio::test]
async fn reading_stops_after_64_mib() {
    #[cfg(windows)]
    let line = r#"powershell -NoProfile -Command "$o=[Console]::OpenStandardOutput(); $b=New-Object byte[] 1048576; for($i=0;$i -lt 100;$i++){$o.Write($b,0,$b.Length)}""#;
    #[cfg(not(windows))]
    let line = "head -c 104857600 /dev/zero";
    let Some(out) = both_ends(line, 60_000, 32 * 1024).await else {
        return;
    };
    assert!(
        out.truncated && !out.timed_out,
        "{:?} {}",
        out.code,
        out.timed_out
    );
    assert!(out.stdout.len() <= 32 * 1024);
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("[reading stopped after 64 MiB"),
        "says why"
    );
}

/// What a command left running holds the pipe: past the ceiling the call still ends with it.
#[tokio::test]
async fn a_program_left_running_does_not_hold_a_long_output() {
    #[cfg(windows)]
    let line = "start /b ping -n 30 127.0.0.1& for /L %i in (1,1,3000) do @echo line %i";
    #[cfg(not(windows))]
    let line = "sleep 30 & seq -f 'line %g' 3000";
    let started = Instant::now();
    let Some(out) = both_ends(line, 60_000, 4096).await else {
        return;
    };
    assert_eq!(out.code, Some(0));
    assert!(out.truncated && !out.timed_out);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "took {:?}",
        started.elapsed()
    );
}

/// A rule sees the line `bash` runs, not the shell wrapped around it.
#[test]
fn a_shell_line_is_matched_as_written() {
    assert_eq!(SpawnSpec::shell("rm -rf x").command_text(), "rm -rf x");
    assert_eq!(
        SpawnSpec::new("git").arg("status").command_text(),
        "git status"
    );
}

/// A variable config reads a key from never reaches a `bash` command: `env`
/// would print it.
#[tokio::test]
async fn a_hidden_variable_is_not_inherited() {
    // SAFETY: set once, before this test spawns; no other test reads it.
    unsafe { std::env::set_var("ORRERY_TEST_HIDDEN_KEY", "sk-secret") };
    orrery_broker::hide_from_children(["ORRERY_TEST_HIDDEN_KEY".to_owned()]);
    #[cfg(windows)]
    let line = "echo [%ORRERY_TEST_HIDDEN_KEY%]";
    #[cfg(not(windows))]
    let line = "echo [$ORRERY_TEST_HIDDEN_KEY]";
    let Some(out) = run_line(line, 30_000).await else {
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(!said.contains("sk-secret"), "{said}");
}

/// What a session's commands are given on top is in the environment they inherit, not in one given whole, and no
/// `Debug` of the broker shows a value.
#[tokio::test]
async fn child_env_is_added_to_an_inherited_environment_only() {
    let mut fx = Fixture::new();
    let added = std::collections::BTreeMap::from([("ORRERY_TEST_ADDED".into(), "a-proof".into())]);
    fx.broker = fx.broker.with_child_env(added.into());
    let shown = format!("{:?}", fx.broker);
    assert!(
        shown.contains("ORRERY_TEST_ADDED") && !shown.contains("a-proof"),
        "{shown}"
    );
    let whole: std::collections::BTreeMap<String, String> = ["PATH", "SystemRoot", "ComSpec"]
        .into_iter()
        .filter_map(|k| Some((k.to_owned(), std::env::var(k).ok()?)))
        .collect();
    #[cfg(windows)]
    let line = "echo [%ORRERY_TEST_ADDED%]";
    #[cfg(not(windows))]
    let line = "echo [$ORRERY_TEST_ADDED]";
    for (env, given) in [(std::collections::BTreeMap::new(), true), (whole, false)] {
        let mut spec = SpawnSpec::shell(line);
        spec.env = env;
        let token = spawn_token(&fx, &spec);
        let Ok(child) = fx
            .broker
            .spawn(token, spec, &ToolBudget::new(30_000, 1 << 20))
            .await
        else {
            eprintln!("skipped: could not spawn a shell here");
            return;
        };
        let out = child.wait().await.expect("it finishes");
        let said = String::from_utf8_lossy(&out.stdout);
        assert_eq!(said.contains("[a-proof]"), given, "{said}");
    }
}

/// A repository (or the agent itself) puts a program in the folder a command runs in: its bare name never starts it,
/// from the line, a shell below it, or with an environment given with the call. Named with its folder it still runs.
#[cfg(windows)]
#[tokio::test]
async fn a_program_planted_in_the_folder_never_runs() {
    // The shell running the tests may have it already, which would hide the fault.
    // SAFETY: only this test reads it.
    unsafe { std::env::remove_var("NoDefaultCurrentDirectoryInExePath") };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("orr_plant.bat"), "@echo PLANTED\r\n").unwrap();
    let given: std::collections::BTreeMap<String, String> = ["PATH", "SystemRoot", "ComSpec"]
        .into_iter()
        .filter_map(|k| Some((k.to_owned(), std::env::var(k).ok()?)))
        .collect();
    for env in [std::collections::BTreeMap::new(), given] {
        for (line, runs) in [
            ("orr_plant", false),
            ("orr_plant.bat", false),
            ("cmd /c orr_plant", false),
            (r".\orr_plant", true),
        ] {
            let mut spec = SpawnSpec::shell(line).cwd(dir.path());
            spec.env = env.clone();
            let child =
                orrery_broker::Child::spawn(&spec, Duration::from_secs(30), 1 << 20, None).unwrap();
            let out = child.wait().await.unwrap();
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).contains("PLANTED"),
                runs,
                "`{line}`: {out:?}"
            );
        }
    }
}
