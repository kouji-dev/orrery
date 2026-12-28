//! The command a person named to say when the work is done (decision 0201):
//! run once, its exit code and the end of its output kept.

use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::{BrokerError, SpawnRequest};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_util::sync::CancellationToken;

use crate::broker::PolicyBroker;

/// How long one check may take, unless `[budget] toolTimeoutMs` is longer: a
/// whole suite is slower than one tool call.
const LONGEST: Duration = Duration::from_secs(30 * 60);
/// How much of the end of the output the model gets.
const KEPT_CHARS: usize = 4_000;
/// The same in bytes, at the most a character takes.
const KEPT_BYTES: usize = KEPT_CHARS * 4;
/// How long the last lines may take once the command has ended: a process it
/// left behind can hold the pipes open for ever.
const LAST_LINES: Duration = Duration::from_millis(500);

/// How a check went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// Whether it exited 0.
    pub passed: bool,
    /// How it ended: `exit 101`, `stopped after 30 min`.
    pub how: String,
    /// Whether its time ran out.
    pub timed_out: bool,
    /// The end of what it printed, both streams as they came.
    pub output: String,
}

type Tail = Arc<parking_lot::Mutex<Vec<u8>>>;

/// How long a check may take where a tool call may take `tool`.
pub(crate) fn limit(tool: Duration) -> Duration {
    LONGEST.max(tool)
}

/// Run `line` in the platform's shell, as the person's own command, at most
/// `limit`. `None` when `leave` ended it.
///
/// # Errors
///
/// A rule refused it, or it could not be started.
pub(crate) async fn check(
    broker: &PolicyBroker,
    line: &str,
    limit: Duration,
    leave: &CancellationToken,
) -> Result<Option<Checked>, BrokerError> {
    let mut child = broker.spawn_typed(&SpawnRequest::shell(line)).await?;
    let tail = Tail::default();
    let (out, err) = child.take_output();
    let pumps = async {
        tokio::join!(keep_end(out, &tail), keep_end(err, &tail));
    };
    tokio::pin!(pumps);
    let mut read = false;
    let deadline = tokio::time::sleep(limit);
    tokio::pin!(deadline);
    let ended = loop {
        tokio::select! {
            biased;
            () = leave.cancelled() => return Ok(None),
            code = child.wait_exit() => break Some(code.map_err(|e| BrokerError::Io { message: e.to_string() })?),
            () = &mut deadline => break None,
            () = &mut pumps, if !read => read = true,
        }
    };
    if ended.is_some() && !read {
        let _ = tokio::time::timeout(LAST_LINES, pumps).await;
    }
    // Its whole tree ends here, a server it left behind included.
    child.kill_tree();
    let how = match ended {
        Some(Some(code)) => format!("exit {code}"),
        Some(None) => "ended by a signal".to_owned(),
        None => format!("stopped after {} min", limit.as_secs() / 60),
    };
    Ok(Some(Checked {
        passed: ended == Some(Some(0)),
        how,
        timed_out: ended.is_none(),
        output: end_of(&tail.lock()),
    }))
}

/// Read a pipe to its end, keeping only the last [`KEPT_BYTES`].
async fn keep_end(from: Option<impl AsyncRead + Unpin>, tail: &Tail) {
    let Some(mut from) = from else { return };
    let mut buf = vec![0u8; 16 * 1024];
    while let Ok(n @ 1..) = from.read(&mut buf).await {
        let mut tail = tail.lock();
        tail.extend_from_slice(&buf[..n]);
        // Twice the size before it is cut, so a byte is moved once, not per read.
        if tail.len() > KEPT_BYTES * 2 {
            let cut = tail.len() - KEPT_BYTES;
            tail.drain(..cut);
        }
    }
}

/// The last [`KEPT_CHARS`] characters, saying so when there was more.
fn end_of(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_end();
    match text.char_indices().rev().nth(KEPT_CHARS) {
        Some((at, c)) => format!("[only the end is shown]\n{}", &text[at + c.len_utf8()..]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use orrery_ext_api::BrokerError;
    use orrery_policy::{PolicyBuilder, PolicyEngine};
    use orrery_proto::{AgentScope, BranchId, Grant, Layer, Subject};
    use tokio_util::sync::CancellationToken;

    use super::{Checked, KEPT_CHARS, check, end_of};
    use crate::broker::PolicyBroker;

    /// The session's broker in `dir`, its main agent granted nothing.
    fn broker(dir: &std::path::Path, rules: &str) -> Arc<PolicyBroker> {
        let rules = PolicyBuilder::new(dir)
            .homes([dir.join("own")])
            .layer_toml(rules, "orrery.toml", Layer::Project, true)
            .unwrap()
            .build()
            .unwrap();
        let engine = Arc::new(PolicyEngine::new(rules));
        PolicyBroker::new(
            engine.clone(),
            Arc::new(orrery_broker::LocalBroker::new(engine.ledger().clone())),
            dir,
            Subject::Agent,
            AgentScope {
                agent: "main".to_owned(),
                branch: BranchId::new(),
                tools: vec!["*".to_owned()],
                grant: Grant::nothing(),
            },
            crate::default_tool_budget(),
        )
    }

    const LONG: Duration = Duration::from_secs(60);
    /// A command that would run for half a minute.
    const SLOW: &str = if cfg!(windows) {
        "ping -n 30 127.0.0.1"
    } else {
        "echo up; sleep 30"
    };

    async fn run(line: &str, limit: Duration) -> Checked {
        let dir = tempfile::tempdir().unwrap();
        check(
            &broker(dir.path(), ""),
            line,
            limit,
            &CancellationToken::new(),
        )
        .await
        .expect("it starts")
        .expect("nobody left")
    }

    #[tokio::test]
    async fn the_exit_code_decides_and_both_streams_are_kept() {
        let ok = run("echo fine", LONG).await;
        assert!(ok.passed && ok.output == "fine", "{ok:?}");
        let bad = run("echo out&& echo err 1>&2 && exit 3", LONG).await;
        assert!(!bad.passed && bad.how == "exit 3", "{bad:?}");
        assert!(
            bad.output.contains("out") && bad.output.contains("err"),
            "{bad:?}"
        );
    }

    #[tokio::test]
    async fn a_command_past_its_time_is_stopped_and_has_failed() {
        let started = Instant::now();
        let slow = run(SLOW, Duration::from_secs(2)).await;
        assert!(started.elapsed() < Duration::from_secs(15));
        assert!(
            !slow.passed && slow.timed_out && slow.how.starts_with("stopped after"),
            "{slow:?}"
        );
        assert!(!slow.output.is_empty(), "what it printed before is kept");
    }

    #[tokio::test]
    async fn leaving_ends_it_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let leave = CancellationToken::new();
        let soon = leave.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            soon.cancel();
        });
        let started = Instant::now();
        let left = check(&broker(dir.path(), ""), SLOW, LONG, &leave).await;
        assert!(matches!(left, Ok(None)), "{left:?}");
        assert!(started.elapsed() < Duration::from_secs(15));
    }

    /// What it leaves running holds its output open: the check does not wait.
    #[tokio::test]
    async fn a_server_it_left_running_does_not_hold_it() {
        let started = Instant::now();
        let line = if cfg!(windows) {
            "start /b ping -n 30 127.0.0.1"
        } else {
            "sleep 30 & echo up"
        };
        let done = run(line, LONG).await;
        assert!(done.passed, "{done:?}");
        assert!(started.elapsed() < Duration::from_secs(15));
    }

    /// Without a rule it runs, also for an agent granted nothing; a rule that
    /// names it decides.
    #[tokio::test]
    async fn only_a_rule_that_names_it_refuses_it() {
        let dir = tempfile::tempdir().unwrap();
        let line = orrery_ext_api::SpawnRequest::shell("echo hi");
        assert!(broker(dir.path(), "").allows_typed(&line).is_ok());
        let denies = broker(dir.path(), "[permissions]\ndeny = [\"spawn(*echo hi*)\"]\n");
        assert!(matches!(
            denies.allows_typed(&line),
            Err(BrokerError::Denied { .. })
        ));
        let ran = check(&denies, "echo hi", LONG, &CancellationToken::new()).await;
        assert!(matches!(ran, Err(BrokerError::Denied { .. })), "{ran:?}");
    }

    #[test]
    fn the_end_is_kept_and_a_cut_is_said() {
        assert_eq!(end_of(b"one\ntwo\n\n"), "one\ntwo");
        let long = format!("start{}end", "é".repeat(KEPT_CHARS));
        let kept = end_of(long.as_bytes());
        assert!(kept.starts_with("[only the end is shown]\né"));
        assert!(kept.ends_with("éend") && !kept.contains("start"));
        assert_eq!(kept.lines().last().unwrap().chars().count(), KEPT_CHARS);
        assert!(end_of(&[b'a', 0xff, b'b']).starts_with('a'), "not UTF-8");
    }
}
