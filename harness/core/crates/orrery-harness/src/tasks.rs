//! How a process task starts (decision 0027): through the broker, like any
//! spawn, but kept.
//!
//! [`orrery_agents::Tasks`] is core's registry and knows nothing of processes;
//! this is its [`Launcher`]. The command goes to a shell, exactly as
//! `builtin.bash` hands it over, and [`PolicyBroker::spawn_background`] checks
//! it against the rules and starts it contained (a job object on Windows, a
//! process group elsewhere), with no wall clock. Its stdout and stderr are
//! copied into the task's log file as they come; the child is owned by one
//! task that waits for it, and killing it is telling that task.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_agents::{LaunchRequest, Launched, Launcher, Process};
use orrery_ext_api::SpawnRequest;
use orrery_proto::{AgentScope, CallId, Subject};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use crate::broker::PolicyBroker;

/// The most a task's log grows to. Past it, output is still read — a child
/// writing into a full pipe would stall — and dropped.
const LOG_CEILING: u64 = 64 << 20;

/// Starts process tasks through the session's broker.
pub struct PolicyLauncher {
    broker: Arc<PolicyBroker>,
}

impl std::fmt::Debug for PolicyLauncher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PolicyLauncher").finish_non_exhaustive()
    }
}

impl PolicyLauncher {
    /// A launcher over the session's broker.
    #[must_use]
    pub fn new(broker: Arc<PolicyBroker>) -> Arc<Self> {
        Arc::new(Self { broker })
    }
}

/// Killing a process task: the task that owns the child ends its tree.
struct Owned(CancellationToken);

impl Process for Owned {
    fn kill(&self) {
        self.0.cancel();
    }
}

/// Copy one pipe into the log, up to the ceiling, then drain it.
async fn pump(
    mut from: impl AsyncRead + Unpin,
    log: Arc<tokio::sync::Mutex<Option<tokio::fs::File>>>,
    written: Arc<std::sync::atomic::AtomicU64>,
) {
    use std::sync::atomic::Ordering;
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = match from.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        let before = written.fetch_add(n as u64, Ordering::SeqCst);
        if before >= LOG_CEILING {
            continue;
        }
        let mut file = log.lock().await;
        if let Some(f) = file.as_mut() {
            if f.write_all(&buf[..n]).await.is_err() {
                *file = None;
                continue;
            }
            let _ = f.flush().await;
        }
    }
}

#[async_trait]
impl Launcher for PolicyLauncher {
    async fn launch(
        &self,
        request: &LaunchRequest,
        subject: &Subject,
        scope: &AgentScope,
        call: CallId,
        cancel: CancellationToken,
    ) -> Result<Launched, String> {
        // The line reaches the shell as written, like `builtin.bash`'s.
        let mut spawn = SpawnRequest::shell(request.command.clone());
        if let Some(cwd) = &request.cwd {
            spawn = spawn.in_dir(cwd);
        }
        if let Some(dir) = request.log.parent() {
            tokio::fs::create_dir_all(dir)
                .await
                .map_err(|e| format!("could not create the log directory {}: {e}", dir.display()))?;
        }
        let file = tokio::fs::File::create(&request.log)
            .await
            .map_err(|e| format!("could not create the log {}: {e}", request.log.display()))?;
        let mut child = self
            .broker
            .for_call(call, cancel)
            .spawn_background(&spawn, subject, scope)
            .await
            .map_err(|e| e.to_string())?;
        let pid = child.process_id();
        let log = Arc::new(tokio::sync::Mutex::new(Some(file)));
        let written = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let (out, err) = child.take_output();
        let mut pumps = Vec::new();
        if let Some(out) = out {
            pumps.push(tokio::spawn(pump(out, log.clone(), written.clone())));
        }
        if let Some(err) = err {
            pumps.push(tokio::spawn(pump(err, log.clone(), written.clone())));
        }
        let kill = CancellationToken::new();
        let (done, exited) = tokio::sync::oneshot::channel();
        {
            let kill = kill.clone();
            tokio::spawn(async move {
                let ended = tokio::select! {
                    code = child.wait_exit() => Some(code),
                    () = kill.cancelled() => None,
                };
                let code = match ended {
                    Some(code) => code.ok().flatten(),
                    None => {
                        child.kill_tree();
                        child.wait_exit().await.ok().flatten()
                    }
                };
                // The last lines reach the log before it counts as ended.
                for p in pumps {
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), p).await;
                }
                let _ = done.send(code);
            });
        }
        Ok(Launched {
            pid,
            process: Arc::new(Owned(kill)),
            exit: Box::pin(async move { exited.await.ok().flatten() }),
        })
    }
}
