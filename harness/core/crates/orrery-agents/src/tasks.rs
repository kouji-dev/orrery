//! The session's tasks (decision 0027): what runs beside the main thread, and
//! what the main thread waits on.
//!
//! ```text
//!  TASKS  (one registry per session, never emptied)
//!  ├─ t1  agent    code-reviewer-1   attached   running
//!  ├─ t2  agent    sub-1             background done
//!  └─ t3  process  pnpm dev :5173    background running   log t3.log
//! ```
//!
//! - **An agent task** is an agent of the tree, registered when it spawns. Its
//!   state follows the agent's; when the run it belonged to ends while it
//!   still worked, it is marked `stopped` and kept — a stopped sub-agent is
//!   part of the session, never erased.
//! - **A process task** is a command started through the broker (a
//!   [`Launcher`] the harness provides), with its output in a log file. It
//!   belongs to the **session**, not to a run: cancelling a run does not stop
//!   it, and it is not a hold. It ends when stopped (`tasks.stop`), when the
//!   session exits ([`Tasks::kill_all`]), or by itself. A continued session
//!   reports one that was running as `lost`, and never restarts it.
//!
//! The tools `tasks.start`, `tasks.list` and `tasks.stop` (decision 0020) are
//! how the model and a person reach it; `/tasks` is `tasks.list`'s command.

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, OnceLock, Weak};

use async_trait::async_trait;
use orrery_proto::{
    AgentScope, AgentStatus, CallId, Outcome, Subject, TaskInfo, TaskKind, TaskState, ToolRef,
};
use orrery_tools::{CallCtx, ToolError, ToolHost, ToolSpec};
use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};
use tokio::sync::{broadcast, watch};
use tokio_util::sync::CancellationToken;

use crate::{AgentEvent, Agents, MAIN};

/// The extension id the task tools are registered under.
pub const EXT: &str = "tasks";

/// What happened to a task.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum TaskEvent {
    /// It began.
    Started(TaskInfo),
    /// Its state changed.
    Changed(TaskInfo),
}

impl TaskEvent {
    /// The task, as it is now.
    #[must_use]
    pub fn task(&self) -> &TaskInfo {
        match self {
            TaskEvent::Started(t) | TaskEvent::Changed(t) => t,
        }
    }
}

/// Told of every task event, in order, synchronously: what the session log is
/// written from.
pub type TaskSink = Arc<dyn Fn(&TaskEvent) + Send + Sync>;

/// A process a [`Launcher`] started, which the registry can end.
pub trait Process: Send + Sync {
    /// End it and everything it started.
    fn kill(&self);
}

/// What a [`Launcher`] hands back.
pub struct Launched {
    /// Its process id.
    pub pid: Option<u32>,
    /// The grip on it.
    pub process: Arc<dyn Process>,
    /// Resolves with its exit code once it has ended, whichever way.
    pub exit: Pin<Box<dyn Future<Output = Option<i32>> + Send>>,
}

impl std::fmt::Debug for Launched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Launched")
            .field("pid", &self.pid)
            .finish_non_exhaustive()
    }
}

/// What to start.
#[derive(Clone, Debug)]
pub struct LaunchRequest {
    /// The command, as a shell takes it.
    pub command: String,
    /// Where to run it; the workspace when `None`.
    pub cwd: Option<String>,
    /// Where its output goes.
    pub log: PathBuf,
}

/// Starts a process for a task: the broker checks the command (decision
/// 0009), exactly as it does for any tool's spawn.
#[async_trait]
pub trait Launcher: Send + Sync {
    /// Start it, as `subject` in `scope`, for the call `call`.
    ///
    /// # Errors
    ///
    /// The refusal or the failure, in words.
    async fn launch(
        &self,
        request: &LaunchRequest,
        subject: &Subject,
        scope: &AgentScope,
        call: CallId,
        cancel: CancellationToken,
    ) -> Result<Launched, String>;
}

struct Entry {
    info: TaskInfo,
    process: Option<Arc<dyn Process>>,
    /// The process is still there: its exit has not been seen.
    alive: bool,
    /// The agent whose call started it, for a process task: its report
    /// names it while it runs on (decision 0032 §5).
    by: Option<String>,
}

#[derive(Default)]
struct State {
    entries: Vec<Entry>,
    next: u32,
    /// The task each agent id is, newest: agent ids repeat across runs.
    by_agent: HashMap<String, String>,
}

/// The registry.
pub struct Tasks {
    state: Mutex<State>,
    sink: RwLock<Option<TaskSink>>,
    events: broadcast::Sender<TaskEvent>,
    changed: watch::Sender<u64>,
    log_dir: RwLock<Option<PathBuf>>,
    launcher: OnceLock<Arc<dyn Launcher>>,
    agents: OnceLock<Weak<Agents>>,
    me: Weak<Tasks>,
}

impl std::fmt::Debug for Tasks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tasks")
            .field("count", &self.state.lock().entries.len())
            .finish_non_exhaustive()
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// An agent's task label: its id, and its task's first line.
fn task_label(agent: &str, task: &str) -> String {
    match first_line(task) {
        t if t.is_empty() => agent.to_owned(),
        t => format!("{agent} · {t}"),
    }
}

/// An agent's task label while its brief is written.
fn briefing_label(agent: &str) -> String {
    format!("{agent} · {}", crate::BRIEFING)
}

fn first_line(text: &str) -> String {
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default()
        .trim();
    if line.chars().count() > 60 {
        format!("{}…", line.chars().take(59).collect::<String>())
    } else {
        line.to_owned()
    }
}

/// What an agent's status is as a task.
fn agent_state(status: &AgentStatus) -> TaskState {
    match status {
        AgentStatus::Idle | AgentStatus::Parked => TaskState::Done,
        AgentStatus::Stopped { reason } => match reason.as_str() {
            "completed" => TaskState::Done,
            "cancelled" | "closed" | "interrupted" | "stopped" => TaskState::Stopped,
            "forced" | "killed" => TaskState::Killed,
            _ => TaskState::Failed,
        },
        _ => TaskState::Running,
    }
}

impl Tasks {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            state: Mutex::new(State {
                next: 1,
                ..State::default()
            }),
            sink: RwLock::new(None),
            events: broadcast::channel(256).0,
            changed: watch::channel(0).0,
            log_dir: RwLock::new(None),
            launcher: OnceLock::new(),
            agents: OnceLock::new(),
            me: me.clone(),
        })
    }

    /// Where the session log is written from.
    pub fn set_sink(&self, sink: TaskSink) {
        *self.sink.write() = Some(sink);
    }

    /// What starts a process task. Once.
    pub fn set_launcher(&self, launcher: Arc<dyn Launcher>) {
        let _ = self.launcher.set(launcher);
    }

    /// Where process logs go: one file per task.
    pub fn set_log_dir(&self, dir: PathBuf) {
        *self.log_dir.write() = Some(dir);
    }

    /// The folder of [`Self::set_log_dir`].
    #[must_use]
    pub fn log_dir(&self) -> Option<PathBuf> {
        self.log_dir.read().clone()
    }

    /// The agent tree, to stop an agent task. Once. The tree is told of this
    /// registry in turn, so a report can name what an agent left running.
    pub fn attach(&self, agents: &Arc<Agents>) {
        let _ = self.agents.set(Arc::downgrade(agents));
        let _ = agents.tasks.set(self.me.clone());
    }

    /// The background processes `agent` started that still run, oldest
    /// first (decision 0032 §5).
    #[must_use]
    pub fn left_running(&self, agent: &str) -> Vec<crate::report::LeftRunning> {
        self.state
            .lock()
            .entries
            .iter()
            .filter(|e| e.info.kind == TaskKind::Process && e.info.state.is_live())
            .filter(|e| e.by.as_deref() == Some(agent))
            .map(|e| crate::report::LeftRunning {
                id: e.info.id.clone(),
                command: e.info.label.clone(),
                log: e.info.log.clone(),
            })
            .collect()
    }

    /// Every event, from now on.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<TaskEvent> {
        self.events.subscribe()
    }

    /// Bumped on every change.
    #[must_use]
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// Every task of the session, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<TaskInfo> {
        self.state
            .lock()
            .entries
            .iter()
            .map(|e| e.info.clone())
            .collect()
    }

    /// One task.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<TaskInfo> {
        self.state
            .lock()
            .entries
            .iter()
            .find(|e| e.info.id == id)
            .map(|e| e.info.clone())
    }

    /// How many background tasks run now: the status line's count.
    #[must_use]
    pub fn running_background(&self) -> u32 {
        let n = self
            .state
            .lock()
            .entries
            .iter()
            .filter(|e| !e.info.attached && e.info.state.is_live())
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    fn emit(&self, event: TaskEvent) {
        let sink = self.sink.read().clone();
        if let Some(sink) = sink {
            sink(&event);
        }
        self.changed.send_modify(|g| *g += 1);
        let _ = self.events.send(event);
    }

    fn next_id(state: &mut State) -> String {
        let id = format!("t{}", state.next);
        state.next += 1;
        id
    }

    /// Change a task's state; the event, when it changed.
    fn set(&self, id: &str, next: TaskState, exit: Option<i32>) -> Option<TaskInfo> {
        let info = {
            let mut state = self.state.lock();
            let e = state.entries.iter_mut().find(|e| e.info.id == id)?;
            if e.info.state == next && (exit.is_none() || e.info.exit == exit) {
                return None;
            }
            e.info.state = next;
            if exit.is_some() {
                e.info.exit = exit;
            }
            e.info.clone()
        };
        self.emit(TaskEvent::Changed(info.clone()));
        Some(info)
    }

    /// An agent's task, running from now.
    fn agent_task(&self, agent: &str, label: String, attached: bool) {
        let task = {
            let mut state = self.state.lock();
            let id = Self::next_id(&mut state);
            state.by_agent.insert(agent.to_owned(), id.clone());
            let task = TaskInfo {
                id,
                kind: TaskKind::Agent,
                label,
                state: TaskState::Running,
                started_ms: now_ms(),
                attached,
                agent: Some(agent.to_owned()),
                port: None,
                log: None,
                pid: None,
                exit: None,
            };
            state.entries.push(Entry {
                info: task.clone(),
                process: None,
                alive: false,
                by: None,
            });
            task
        };
        self.emit(TaskEvent::Started(task));
    }

    /// What the tree did, as tasks: an agent spawned is a task, its status
    /// is the task's state, and the run ending with it still working stops
    /// it (decision 0027 §3). The main agent is not a task.
    pub fn on_agent_event(&self, event: &AgentEvent) {
        match event {
            AgentEvent::Spawned { info, task, .. } if info.id != MAIN => {
                let attached = self
                    .agents
                    .get()
                    .and_then(Weak::upgrade)
                    .is_some_and(|a| a.is_attached(&info.id))
                    || crate::SPAWN_ATTACHED.try_with(|a| *a).unwrap_or(false);
                // Its brief being written (decision 0034 §1): it says so
                // until it starts.
                let briefing =
                    matches!(&info.status, AgentStatus::Busy { task } if task == crate::BRIEFING);
                let label = if briefing {
                    briefing_label(&info.id)
                } else {
                    task_label(&info.id, task)
                };
                self.agent_task(&info.id, label, attached);
            }
            AgentEvent::Briefed { id, task, .. } if id != MAIN => {
                let changed = {
                    let mut state = self.state.lock();
                    let tid = state.by_agent.get(id).cloned();
                    tid.and_then(|tid| state.entries.iter_mut().find(|e| e.info.id == tid))
                        .map(|e| {
                            e.info.label = task_label(id, task);
                            e.info.clone()
                        })
                };
                if let Some(info) = changed {
                    self.emit(TaskEvent::Changed(info));
                }
            }
            AgentEvent::Changed { info } if info.id != MAIN => {
                let id = self.state.lock().by_agent.get(&info.id).cloned();
                if let Some(id) = id {
                    self.set(&id, agent_state(&info.status), None);
                }
            }
            AgentEvent::RunEnded => {
                let working: Vec<String> = self
                    .state
                    .lock()
                    .entries
                    .iter()
                    .filter(|e| e.info.kind == TaskKind::Agent && e.info.state.is_live())
                    .map(|e| e.info.id.clone())
                    .collect();
                for id in working {
                    self.set(&id, TaskState::Stopped, None);
                }
            }
            _ => {}
        }
    }

    /// Start a process task: the broker checks the command, the output goes
    /// to `<log dir>/<id>.log`, and a watcher records how it ends.
    ///
    /// # Errors
    ///
    /// No launcher, or the broker refused, in words.
    pub async fn start_process(
        &self,
        command: &str,
        cwd: Option<String>,
        port: Option<u16>,
        ctx: &CallCtx,
    ) -> Result<TaskInfo, String> {
        let launcher = self.launcher.get().cloned().ok_or_else(|| {
            "this harness cannot start processes: no launcher is installed".to_owned()
        })?;
        let dir = self
            .log_dir
            .read()
            .clone()
            .unwrap_or_else(std::env::temp_dir);
        let id = Self::next_id(&mut self.state.lock());
        let log = dir.join(format!("{id}.log"));
        let request = LaunchRequest {
            command: command.to_owned(),
            cwd,
            log: log.clone(),
        };
        let launched = launcher
            .launch(
                &request,
                &ctx.subject,
                &ctx.scope,
                ctx.call,
                ctx.cancel().clone(),
            )
            .await?;
        let task = TaskInfo {
            id: id.clone(),
            kind: TaskKind::Process,
            label: command.to_owned(),
            state: TaskState::Running,
            started_ms: now_ms(),
            attached: false,
            agent: None,
            port,
            log: Some(log.display().to_string()),
            pid: launched.pid,
            exit: None,
        };
        self.state.lock().entries.push(Entry {
            info: task.clone(),
            process: Some(launched.process),
            alive: true,
            by: Some(ctx.scope.agent.clone()),
        });
        self.emit(TaskEvent::Started(task.clone()));
        let me = self.me.clone();
        let exit = launched.exit;
        tokio::spawn(async move {
            let code = exit.await;
            if let Some(me) = me.upgrade() {
                me.exited(&id, code);
            }
        });
        Ok(task)
    }

    /// A process ended. Still marked running, it ended by itself; otherwise
    /// it was stopped or killed, and that is what it stays.
    fn exited(&self, id: &str, code: Option<i32>) {
        let running = {
            let mut state = self.state.lock();
            let Some(e) = state.entries.iter_mut().find(|e| e.info.id == id) else {
                return;
            };
            e.alive = false;
            e.process = None;
            e.info.state.is_live()
        };
        if running {
            let state = if code == Some(0) {
                TaskState::Exited
            } else {
                TaskState::Failed
            };
            self.set(id, state, code);
        } else {
            self.changed.send_modify(|g| *g += 1);
        }
    }

    /// Stop a task: a process is killed with its tree, an agent is cancelled
    /// with its subtree. Kept in the list, `stopped`.
    ///
    /// # Errors
    ///
    /// No such task, or it is not running, in words.
    pub fn stop(&self, id: &str) -> Result<TaskInfo, String> {
        let (info, process) = {
            let state = self.state.lock();
            let e = state
                .entries
                .iter()
                .find(|e| e.info.id == id)
                .ok_or_else(|| {
                    let known: Vec<&str> =
                        state.entries.iter().map(|e| e.info.id.as_str()).collect();
                    if known.is_empty() {
                        format!("no task `{id}`: there are none")
                    } else {
                        format!("no task `{id}`; there are: {}", known.join(", "))
                    }
                })?;
            (e.info.clone(), e.process.clone())
        };
        if !info.state.is_live() {
            return Err(format!(
                "`{id}` is not running: it is {}",
                info.state.word()
            ));
        }
        match info.kind {
            TaskKind::Process => {
                if let Some(p) = process {
                    p.kill();
                }
            }
            _ => {
                if let (Some(agents), Some(agent)) =
                    (self.agents.get().and_then(Weak::upgrade), &info.agent)
                {
                    // Named, so its producer is told — and woken, when idle
                    // (decision 0032 §1): a stop nobody names is a cascade.
                    agents.cancel_by(agent, Some("a stop from the task list"));
                }
            }
        }
        Ok(self.set(id, TaskState::Stopped, None).unwrap_or(info))
    }

    /// The session is exiting: every running process is killed, and marked
    /// so. Returns how many.
    pub fn kill_all(&self) -> usize {
        let running: Vec<(String, Arc<dyn Process>)> = self
            .state
            .lock()
            .entries
            .iter()
            .filter(|e| e.info.kind == TaskKind::Process && e.info.state.is_live())
            .filter_map(|e| e.process.clone().map(|p| (e.info.id.clone(), p)))
            .collect();
        for (id, process) in &running {
            process.kill();
            self.set(id, TaskState::Killed, None);
        }
        running.len()
    }

    /// Wait, at most `within`, until every process killed or stopped has
    /// actually gone.
    pub async fn settle(&self, within: std::time::Duration) {
        let mut changes = self.changes();
        let _ = tokio::time::timeout(within, async {
            loop {
                if !self
                    .state
                    .lock()
                    .entries
                    .iter()
                    .any(|e| e.alive && !e.info.state.is_live())
                {
                    return;
                }
                if changes.changed().await.is_err() {
                    return;
                }
            }
        })
        .await;
    }

    /// Put back the tasks a continued session recorded (decision 0027): a
    /// process that was running is `lost` — its pid is gone, and it is never
    /// restarted — and an agent that was working is `stopped` until the tree
    /// brings it back, when its status says `running` again.
    pub fn restore(&self, tasks: Vec<TaskInfo>) {
        let mut changed = Vec::new();
        {
            let mut state = self.state.lock();
            for mut task in tasks {
                if let Some(n) = task
                    .id
                    .strip_prefix('t')
                    .and_then(|n| n.parse::<u32>().ok())
                {
                    state.next = state.next.max(n + 1);
                }
                if let Some(agent) = &task.agent {
                    state.by_agent.insert(agent.clone(), task.id.clone());
                }
                if task.state.is_live() {
                    task.state = match task.kind {
                        TaskKind::Process => TaskState::Lost,
                        _ => TaskState::Stopped,
                    };
                    changed.push(task.clone());
                }
                state.entries.push(Entry {
                    info: task,
                    process: None,
                    alive: false,
                    by: None,
                });
            }
        }
        for task in changed {
            self.emit(TaskEvent::Changed(task));
        }
    }
}

// ── The tools ─────────────────────────────────────────────────────────────

/// One task tool: its name, what it tells the model, its arguments, and the
/// command a person types for it.
struct Def {
    name: &'static str,
    description: &'static str,
    schema: fn() -> Value,
    command: Option<&'static str>,
}

const DEFS: &[Def] = &[
    Def {
        name: "start",
        description: "Start a command in the background, e.g. a dev server: it keeps running after this call and after the run, until stopped or the session ends. Its output goes to a log file. Returns the task's id.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "The command, as bash takes it: one line for the platform's shell (cmd.exe on Windows, /bin/sh elsewhere), passed as written." },
                    "cwd": { "type": "string", "description": "Where to run it; the workspace by default." },
                    "port": { "type": "integer", "minimum": 1, "maximum": 65535, "description": "The port it serves on, to show beside it." }
                },
                "required": ["command"]
            })
        },
        command: None,
    },
    Def {
        name: "list",
        description: "The session's tasks: background processes and agents, with id, state, age and port, and where to look: a process's log file (read it with builtin.read), an agent's thread (agent_inspect with its id).",
        schema: || json!({ "type": "object", "properties": {} }),
        command: Some("tasks"),
    },
    Def {
        name: "stop",
        description: "Stop a task by id: a process is killed with everything it started, an agent is cancelled with its sub-agents.",
        schema: || {
            json!({
                "type": "object",
                "properties": { "id": { "type": "string", "description": "The task's id, from tasks.list: t1, t2, …" } },
                "required": ["id"]
            })
        },
        command: Some("tasks stop"),
    },
];

/// Every task tool, to register under [`EXT`].
#[must_use]
pub fn specs() -> Vec<ToolSpec> {
    DEFS.iter()
        .map(|d| {
            let mut spec = ToolSpec::new(d.name).with_command(d.command.map(str::to_owned));
            spec.description = d.description.to_owned();
            spec.input_schema = (d.schema)();
            spec
        })
        .collect()
}

/// The generated reference's section on them.
#[must_use]
pub fn reference_markdown() -> String {
    let mut out = String::from(concat!(
        "## Task tools\n\n",
        "Decision [0027](../decisions/0027-attached-and-background-tasks.md). Core's, registered under ",
        "`tasks`, offered to every agent, and reached by a person through their commands. A process ",
        "task's command is checked by the broker like any spawn; it belongs to the session, not to a ",
        "run, and ends when stopped, when the session exits, or by itself. A continued session ",
        "reports one that was running as `lost`, and never restarts it.\n\n",
        "| Tool | Command | Does | Arguments |\n| --- | --- | --- | --- |\n",
    ));
    for d in DEFS {
        let schema = (d.schema)();
        let args: Vec<String> = schema["properties"]
            .as_object()
            .map(|p| p.keys().map(|k| format!("`{k}`")).collect())
            .unwrap_or_default();
        out.push_str(&format!(
            "| `tasks.{}` | {} | {} | {} |\n",
            d.name,
            d.command
                .map_or_else(|| "—".to_owned(), |c| format!("`/{c}`")),
            d.description.replace('|', r"\|"),
            if args.is_empty() {
                "—".to_owned()
            } else {
                args.join(", ")
            }
        ));
    }
    out
}

/// How long ago, in a word: `12s`, `3m`, `1h`.
#[must_use]
pub fn age(started_ms: i64, now_ms: i64) -> String {
    let secs = (now_ms.saturating_sub(started_ms) / 1000).max(0);
    match secs {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s => format!("{}h", s / 3600),
    }
}

/// The session's tasks as lines for the model and a pipe.
#[must_use]
pub fn listing(tasks: &[TaskInfo]) -> String {
    if tasks.is_empty() {
        return "no tasks".to_owned();
    }
    let now = now_ms();
    tasks
        .iter()
        .map(|t| {
            let mut line = format!(
                "{}  {}  {}  {}  {}",
                t.id,
                t.kind.word(),
                t.state.word(),
                age(t.started_ms, now),
                t.label
            );
            if t.attached {
                line.push_str("  (attached)");
            }
            if let Some(port) = t.port {
                line.push_str(&format!("  port {port}"));
            }
            if let Some(code) = t.exit {
                line.push_str(&format!("  exit {code}"));
            }
            // Where to look, so nobody guesses a path: a process's output is
            // its log file; an agent's thread is read through the tree.
            if let Some(log) = &t.log {
                line.push_str(&format!("  log {log}"));
            } else if let Some(agent) = &t.agent {
                line.push_str(&format!("  thread agent_inspect {{\"id\":\"{agent}\"}}"));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn text(s: impl Into<String>) -> Outcome {
    Outcome::Ok {
        surface: None,
        value: Some(Value::String(s.into())),
    }
}

fn failed(code: &str, message: impl Into<String>) -> Outcome {
    Outcome::Failed {
        code: code.to_owned(),
        message: message.into(),
    }
}

/// The registry's one host, with the task tools in front of it: a call to
/// `tasks.*` goes to them, everything else to the host underneath.
pub struct WithTaskTools {
    tasks: Arc<Tasks>,
    rest: Arc<dyn ToolHost>,
}

impl WithTaskTools {
    /// Put the task tools in front of `rest`.
    #[must_use]
    pub fn new(tasks: Arc<Tasks>, rest: Arc<dyn ToolHost>) -> Arc<Self> {
        Arc::new(Self { tasks, rest })
    }
}

impl std::fmt::Debug for WithTaskTools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WithTaskTools").finish_non_exhaustive()
    }
}

#[async_trait]
impl ToolHost for WithTaskTools {
    async fn call(
        &self,
        r#ref: &ToolRef,
        input: Value,
        ctx: &CallCtx,
    ) -> Result<Outcome, ToolError> {
        if r#ref.ext.as_str() != EXT {
            return self.rest.call(r#ref, input, ctx).await;
        }
        let str_arg = |k: &str| {
            input
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        Ok(match r#ref.name.as_str() {
            "start" => {
                let Some(command) = str_arg("command") else {
                    return Ok(failed(
                        "invalid-input",
                        "`command` is required: the command to run",
                    ));
                };
                let port = match input.get("port") {
                    None | Some(Value::Null) => None,
                    Some(p) => match p
                        .as_u64()
                        .and_then(|p| u16::try_from(p).ok())
                        .filter(|p| *p > 0)
                    {
                        Some(p) => Some(p),
                        None => {
                            return Ok(failed(
                                "invalid-input",
                                format!("`port` must be 1–65535, not {p}"),
                            ));
                        }
                    },
                };
                match self
                    .tasks
                    .start_process(command, str_arg("cwd").map(str::to_owned), port, ctx)
                    .await
                {
                    Ok(t) => {
                        let mut said = format!("started {} · `{}`", t.id, t.label);
                        if let Some(pid) = t.pid {
                            said.push_str(&format!(" · pid {pid}"));
                        }
                        if let Some(port) = t.port {
                            said.push_str(&format!(" · port {port}"));
                        }
                        if let Some(log) = &t.log {
                            said.push_str(&format!(" · log {log}"));
                        }
                        said.push_str(&format!(
                            ". It runs in the background; stop it with tasks.stop(id=\"{}\").",
                            t.id
                        ));
                        text(said)
                    }
                    Err(why) => failed("refused", why),
                }
            }
            "list" => text(listing(&self.tasks.list())),
            "stop" => {
                let Some(id) = str_arg("id") else {
                    return Ok(failed(
                        "invalid-input",
                        "`id` is required: a task's id, from tasks.list",
                    ));
                };
                match self.tasks.stop(id) {
                    Ok(t) => text(format!("stopped {} · {}", t.id, t.label)),
                    Err(why) => failed("not-running", why),
                }
            }
            other => {
                return Err(ToolError::NoSuchTool {
                    name: format!("{EXT}.{other}"),
                });
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Fake(Arc<AtomicBool>, tokio::sync::watch::Sender<bool>);
    impl Process for Fake {
        fn kill(&self) {
            self.0.store(true, Ordering::SeqCst);
            let _ = self.1.send(true);
        }
    }

    /// Starts nothing: a process that ends when killed, or when `end` fires.
    struct FakeLauncher {
        killed: Arc<AtomicBool>,
        end: tokio::sync::watch::Sender<Option<i32>>,
    }

    #[async_trait]
    impl Launcher for FakeLauncher {
        async fn launch(
            &self,
            request: &LaunchRequest,
            _subject: &Subject,
            _scope: &orrery_proto::AgentScope,
            _call: CallId,
            _cancel: CancellationToken,
        ) -> Result<Launched, String> {
            if request.command.contains("forbidden") {
                return Err("denied by rule `spawn(forbidden)`".to_owned());
            }
            let (kill_tx, mut kill_rx) = tokio::sync::watch::channel(false);
            let mut end = self.end.subscribe();
            Ok(Launched {
                pid: Some(4242),
                process: Arc::new(Fake(self.killed.clone(), kill_tx)),
                exit: Box::pin(async move {
                    tokio::select! {
                        _ = kill_rx.changed() => None,
                        _ = end.changed() => *end.borrow(),
                    }
                }),
            })
        }
    }

    fn ctx() -> CallCtx {
        CallCtx::new(
            CallId::new(),
            Subject::Agent,
            orrery_proto::AgentScope {
                agent: MAIN.to_owned(),
                branch: orrery_proto::BranchId::new(),
                tools: vec!["*".into()],
                grant: orrery_proto::Grant::nothing(),
            },
            orrery_tools::ToolBudget::new(1000, 1000),
        )
    }

    type Rig = (
        Arc<Tasks>,
        Arc<AtomicBool>,
        tokio::sync::watch::Sender<Option<i32>>,
        Arc<Mutex<Vec<TaskEvent>>>,
    );

    fn with_fake() -> Rig {
        let tasks = Tasks::new();
        let killed = Arc::new(AtomicBool::new(false));
        let (end, _) = tokio::sync::watch::channel(None);
        tasks.set_launcher(Arc::new(FakeLauncher {
            killed: killed.clone(),
            end: end.clone(),
        }));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tasks.set_sink(Arc::new(move |e| log.lock().push(e.clone())));
        (tasks, killed, end, seen)
    }

    async fn until(tasks: &Tasks, id: &str, state: TaskState) {
        let mut changes = tasks.changes();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while tasks.get(id).map(|t| t.state) != Some(state) {
                changes.changed().await.unwrap();
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{id} never became {state:?}: {:?}", tasks.get(id)));
    }

    #[tokio::test]
    async fn a_process_task_runs_until_stopped_and_stays_listed() {
        let (tasks, killed, _end, seen) = with_fake();
        let t = tasks
            .start_process("pnpm dev", None, Some(5173), &ctx())
            .await
            .unwrap();
        assert_eq!(
            (t.id.as_str(), t.state, t.port, t.pid),
            ("t1", TaskState::Running, Some(5173), Some(4242))
        );
        assert!(
            t.log.as_deref().is_some_and(|l| l.ends_with("t1.log")),
            "{t:?}"
        );
        assert_eq!(tasks.running_background(), 1);
        let stopped = tasks.stop("t1").unwrap();
        assert_eq!(stopped.state, TaskState::Stopped);
        assert!(killed.load(Ordering::SeqCst), "the process was killed");
        tasks.settle(std::time::Duration::from_secs(2)).await;
        assert_eq!(
            tasks.get("t1").unwrap().state,
            TaskState::Stopped,
            "its exit does not overwrite `stopped`"
        );
        assert_eq!(tasks.running_background(), 0);
        assert!(tasks.stop("t1").unwrap_err().contains("not running"));
        assert!(
            tasks.stop("t9").unwrap_err().contains("t1"),
            "an unknown id names the ones there are"
        );
        let log = seen.lock();
        assert!(matches!(&log[0], TaskEvent::Started(t) if t.id == "t1"));
        assert!(
            log.iter()
                .any(|e| matches!(e, TaskEvent::Changed(t) if t.state == TaskState::Stopped))
        );
    }

    /// Decision 0032 §5: the processes an agent started that still run are
    /// what its report lists — its own, only while they run.
    #[tokio::test]
    async fn left_running_is_what_an_agent_started_that_still_runs() {
        let (tasks, _, _end, _) = with_fake();
        let mut sub = ctx();
        sub.scope.agent = "sub-1".to_owned();
        tasks
            .start_process("dir /s", None, None, &sub)
            .await
            .unwrap();
        tasks
            .start_process("pnpm dev", None, None, &ctx())
            .await
            .unwrap();
        let left = tasks.left_running("sub-1");
        assert_eq!(left.len(), 1, "only its own: {left:?}");
        assert_eq!(
            (left[0].id.as_str(), left[0].command.as_str()),
            ("t1", "dir /s")
        );
        assert!(
            left[0]
                .log
                .as_deref()
                .is_some_and(|l| l.ends_with("t1.log")),
            "{left:?}"
        );
        tasks.stop("t1").unwrap();
        assert!(
            tasks.left_running("sub-1").is_empty(),
            "a stopped one is not left running"
        );
    }

    #[tokio::test]
    async fn a_process_that_ends_by_itself_says_how() {
        let (tasks, _, end, _) = with_fake();
        tasks
            .start_process("make build", None, None, &ctx())
            .await
            .unwrap();
        end.send(Some(0)).unwrap();
        until(&tasks, "t1", TaskState::Exited).await;
        let (tasks, _, end, _) = with_fake();
        tasks
            .start_process("make build", None, None, &ctx())
            .await
            .unwrap();
        end.send(Some(2)).unwrap();
        until(&tasks, "t1", TaskState::Failed).await;
        assert_eq!(tasks.get("t1").unwrap().exit, Some(2));
    }

    #[tokio::test]
    async fn a_refused_command_starts_no_task() {
        let (tasks, _, _, _) = with_fake();
        let err = tasks
            .start_process("forbidden thing", None, None, &ctx())
            .await
            .unwrap_err();
        assert!(err.contains("denied"), "{err}");
        assert!(tasks.list().is_empty());
    }

    #[tokio::test]
    async fn the_session_exiting_kills_every_process() {
        let (tasks, killed, _end, _) = with_fake();
        tasks
            .start_process("pnpm dev", None, None, &ctx())
            .await
            .unwrap();
        assert_eq!(tasks.kill_all(), 1);
        assert!(killed.load(Ordering::SeqCst));
        assert_eq!(tasks.get("t1").unwrap().state, TaskState::Killed);
        assert_eq!(tasks.kill_all(), 0, "nothing left running");
    }

    #[test]
    fn a_continued_session_reports_a_running_process_lost() {
        let tasks = Tasks::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tasks.set_sink(Arc::new(move |e| log.lock().push(e.clone())));
        let row = |id: &str, kind, state| TaskInfo {
            id: id.into(),
            kind,
            label: "x".into(),
            state,
            started_ms: 1,
            attached: false,
            agent: (kind == TaskKind::Agent).then(|| "sub-1".to_owned()),
            port: None,
            log: None,
            pid: Some(1),
            exit: None,
        };
        tasks.restore(vec![
            row("t1", TaskKind::Process, TaskState::Running),
            row("t2", TaskKind::Process, TaskState::Stopped),
            row("t3", TaskKind::Agent, TaskState::Running),
        ]);
        assert_eq!(tasks.get("t1").unwrap().state, TaskState::Lost);
        assert_eq!(tasks.get("t2").unwrap().state, TaskState::Stopped);
        assert_eq!(tasks.get("t3").unwrap().state, TaskState::Stopped);
        assert_eq!(seen.lock().len(), 2, "the two that changed are recorded");
        // The tree bringing the agent back makes it running again.
        tasks.on_agent_event(&AgentEvent::Changed {
            info: orrery_proto::AgentInfo {
                id: "sub-1".into(),
                parent: Some(MAIN.into()),
                depth: 1,
                status: AgentStatus::Busy { task: "x".into() },
                availability: orrery_proto::Availability::Open,
                locked_by: None,
            },
        });
        assert_eq!(tasks.get("t3").unwrap().state, TaskState::Running);
        // New tasks continue the numbering.
        tasks.on_agent_event(&AgentEvent::RunEnded);
        assert_eq!(
            tasks.get("t3").unwrap().state,
            TaskState::Stopped,
            "the run ending stops a working agent"
        );
    }

    #[test]
    fn ages_are_one_word() {
        assert_eq!(age(0, 12_000), "12s");
        assert_eq!(age(0, 180_000), "3m");
        assert_eq!(age(0, 7_200_000), "2h");
        assert_eq!(listing(&[]), "no tasks");
    }

    /// Session `01a0e778`: `tasks.list` named no location, and the model
    /// guessed a path. Every row now says where to look.
    #[tokio::test]
    async fn the_listing_says_where_each_task_is() {
        let (tasks, _, _end, _) = with_fake();
        tasks
            .start_process("pnpm dev", None, None, &ctx())
            .await
            .unwrap();
        let agent = TaskInfo {
            id: "t2".into(),
            kind: TaskKind::Agent,
            label: "dir-finder-1 · find the top folders".into(),
            state: TaskState::Running,
            started_ms: now_ms(),
            attached: false,
            agent: Some("dir-finder-1".into()),
            port: None,
            log: None,
            pid: None,
            exit: None,
        };
        let mut rows = tasks.list();
        rows.push(agent);
        let text = listing(&rows);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        let log = tasks.get("t1").unwrap().log.unwrap();
        assert!(
            lines[0].starts_with("t1  process") && lines[0].ends_with(&format!("log {log}")),
            "{text}"
        );
        assert!(
            lines[1].starts_with("t2  agent")
                && lines[1].ends_with(r#"thread agent_inspect {"id":"dir-finder-1"}"#),
            "{text}"
        );
        assert!(
            DEFS.iter()
                .any(|d| d.name == "list" && d.description.contains("agent_inspect")),
            "the tool's description says where to look too"
        );
    }
}
