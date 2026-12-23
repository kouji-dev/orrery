//! The window's start (the board's `#boot`): the window opens first, then this reaches the node, each step told
//! to the shell as it begins (`boot` event; `orrery.boot` answers the latest, for a shell that loads after it was
//! sent). A failure is said with its fix and waits for `orrery.bootRetry`, never a restart of the app. The views
//! are held (`Shared::hold_views`) until the node is there. What comes after (the sessions, the tabs, the views
//! listed) is the shell's own part (`ui/boot.ts`).

use parking_lot::Mutex;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use orrery_app::host::Core;
use serde_json::{Value, json};

/// The latest state and its order: an answer and an event that cross keep the newer.
#[derive(Default)]
struct State {
    seq: u64,
    now: Value,
}

/// The host's part of the start, as the shell reads it: `{ phase: "loading", step }`, `{ phase: "failed", what,
/// fix }` or `{ phase: "ready", older }`, with `seq`.
pub fn state(seq: u64, phase: &Phase) -> Value {
    match phase {
        Phase::Loading(step) => json!({ "phase": "loading", "step": step, "seq": seq }),
        Phase::Failed(why) => {
            let (what, fix) = said(why);
            json!({ "phase": "failed", "what": what, "fix": fix, "seq": seq })
        }
        Phase::Old(sessions) => json!({ "phase": "old", "sessions": sessions, "seq": seq }),
        Phase::Outdated => json!({ "phase": "outdated", "seq": seq }),
        Phase::Ready { older } => json!({ "phase": "ready", "older": older, "seq": seq }),
    }
}

/// Where the host's part is.
pub enum Phase {
    Loading(String),
    Failed(String),
    /// A node from an older Orrery runs here, with this many sessions (`None`: unknown): it waits for
    /// `orrery.bootRestart`.
    Old(Option<u64>),
    /// The `orrery` the app runs is missing or too old: nothing to retry, Orrery is installed again.
    Outdated,
    /// Connected. `older`: the node is another build than the app's and holds running sessions; it waits for
    /// `orrery.bootReplace` (decision 0180 §4).
    Ready {
        older: bool,
    },
}

/// The node's own words as what happened and what to do: its messages end in the command that fixes it
/// (`…: start it with \`orrery node up\``); one with no command (a refusal) gets the status command.
pub fn said(why: &str) -> (String, String) {
    // The app's own `orrery` refused: its first line, and nothing to type (the log has the rest).
    if let Some(first) = why.strip_prefix(orrery_app::node::NO_START) {
        let mut c = first.chars();
        let first = c.next().map_or_else(String::new, |f| {
            format!("{}{}.", f.to_uppercase(), c.as_str())
        });
        return (
            "Orrery could not start its background service.".to_owned(),
            first,
        );
    }
    let sentence = |s: &str| {
        let s = s.trim().trim_end_matches('.');
        let mut c = s.chars();
        c.next().map_or_else(String::new, |f| {
            format!("{}{}.", f.to_uppercase(), c.as_str())
        })
    };
    match why.rsplit_once(": ").filter(|(_, fix)| fix.contains('`')) {
        Some((what, fix)) => (
            sentence(what),
            format!("{} Then press Retry.", sentence(fix)),
        ),
        None => (
            sentence(why),
            "Run `orrery node status` in a terminal to see why, then press Retry.".to_owned(),
        ),
    }
}

/// The host's part of the start, shared by its two calls and the task that reaches the node.
#[derive(Clone)]
pub struct Boot {
    core: Core,
    node: Option<String>,
    token: Option<String>,
    state: Arc<Mutex<State>>,
    running: Arc<AtomicBool>,
}

impl Boot {
    /// The latest state (`orrery.boot`); the first step when none was told yet.
    pub fn now(&self) -> Value {
        let now = self.state.lock().now.clone();
        if now.is_null() {
            state(0, &Phase::Loading("service".into()))
        } else {
            now
        }
    }

    /// Reaches the node again (`orrery.bootRetry`), only after a failure: a start under way, or done, is left alone.
    pub fn retry(&self) {
        if self.state.lock().now["phase"] == "failed" {
            self.begin(false);
        }
    }

    /// Stops the older node and starts the app's own (`orrery.bootRestart`), only when that was the question.
    pub fn restart(&self) {
        if self.state.lock().now["phase"] == "old" {
            self.begin(true);
        }
    }

    /// Replaces an older node that holds sessions (`orrery.bootReplace`), only when the start said so: the node in
    /// use is let go without the shell hearing `node.lost`, then the start runs again with `replace`.
    pub fn replace(&self) {
        let now = self.state.lock().now.clone();
        if now["phase"] != "ready" || now["older"] != true {
            return;
        }
        if let Some(node) = self.core.node.lock().take() {
            node.hush();
        }
        self.begin(true);
    }

    fn begin(&self, replace: bool) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        self.core.rt.spawn(async move {
            let tell = |phase: Phase| {
                let mut s = me.state.lock();
                s.seq += 1;
                s.now = state(s.seq, &phase);
                let _ = me.core.shell.send("boot", s.now.clone());
            };
            let reached = orrery_app::node::reach(
                me.node.as_deref(),
                me.token.as_deref(),
                me.core.listener(),
                replace,
                |step| tell(Phase::Loading(step.to_owned())),
            )
            .await;
            match reached {
                Ok(n) => {
                    let older = n.older;
                    // Told the sessions' folders before it is the app's node: a node replaced after an update knew none.
                    me.core.take_node(n).await;
                    let_views_go(&me.core);
                    tell(Phase::Ready { older });
                }
                Err(orrery_app::node::Unreached::Old { sessions }) => tell(Phase::Old(sessions)),
                Err(orrery_app::node::Unreached::Outdated) => tell(Phase::Outdated),
                Err(orrery_app::node::Unreached::Failed(why)) => {
                    orrery_app::log::warn("node", &format!("not connected: {why}"));
                    tell(Phase::Failed(why));
                }
            }
            me.running.store(false, Ordering::SeqCst);
        });
    }
}

/// The node is there: the views held for it load. Reached again (an older node replaced after an update), every
/// view loads again: what a view read and watches was the node before's, and a call made while there was none
/// failed, so Changes stayed on its failure until its extension was loaded again by hand. A view's own state is lost.
fn let_views_go(core: &Core) {
    let mut s = core.shared.lock();
    if !std::mem::replace(&mut s.hold_views, false) {
        // The node before took its watches with it: a view loaded again watches again, on this one.
        let mut registry = core.registry.lock();
        registry.watches.forget_gone();
        let keys: Vec<String> = registry.channels.keys().cloned().collect();
        s.reload.extend(keys);
    }
}

/// Serves `orrery.boot` and `orrery.bootRetry` and starts reaching the node (`--node`, `--token` as given) on the
/// app's runtime: the window opens meanwhile. The views wait for it.
pub fn serve(core: &Core, node: Option<String>, token: Option<String>) -> Boot {
    core.shared.lock().hold_views = true;
    let boot = Boot {
        core: core.clone(),
        node,
        token,
        state: Arc::default(),
        running: Arc::new(AtomicBool::new(false)),
    };
    let b = boot.clone();
    core.shell
        .handle("orrery.boot", move |call| call.resolve(b.now()));
    let b = boot.clone();
    core.shell.handle("orrery.bootRetry", move |call| {
        b.retry();
        call.resolve(Value::Null);
    });
    let b = boot.clone();
    core.shell.handle("orrery.bootRestart", move |call| {
        b.restart();
        call.resolve(Value::Null);
    });
    let b = boot.clone();
    core.shell.handle("orrery.bootReplace", move |call| {
        b.replace();
        call.resolve(Value::Null);
    });
    core.shell.handle("orrery.heal", move |call| {
        let data = call.data().clone();
        call.reply(heal(&orrery_app::node::user_node_dir(), &data));
    });
    boot.begin(false);
    boot
}

/// `orrery.heal`: the restart note in `dir` (`<orrery home>/node/restart.json`, runtime state, decision 0180 §5).
/// `{ op: "read" }` answers the note or null; `{ op: "write", note }` writes it whole (a temporary file, then a
/// rename: a crash never leaves half a note); `{ op: "clear" }` deletes it.
///
/// # Errors
///
/// An unknown `op`, or the disk refused, in words that say what to do.
pub fn heal(dir: &std::path::Path, data: &Value) -> Result<Value, String> {
    let file = dir.join("restart.json");
    match data["op"].as_str() {
        Some("read") => Ok(std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)),
        Some("write") => {
            let temp = dir.join("restart.json.tmp");
            std::fs::create_dir_all(dir)
                .and_then(|()| std::fs::write(&temp, data["note"].to_string()))
                .and_then(|()| std::fs::rename(&temp, &file))
                .map_err(|e| {
                    format!(
                        "could not write {} ({e}): check that Orrery's home folder takes files",
                        file.display()
                    )
                })?;
            Ok(Value::Null)
        }
        Some("clear") => match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!(
                "could not delete {} ({e}): delete it by hand",
                file.display()
            )),
            _ => Ok(Value::Null),
        },
        other => Err(format!(
            "`orrery.heal` takes op \"read\", \"write\" or \"clear\", not {other:?}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_ending_in_its_command_is_split_into_what_and_fix() {
        let (what, fix) = said(
            "could not reach the node at ws://127.0.0.1:1/ws (refused): start it with `orrery node up`",
        );
        assert_eq!(
            what,
            "Could not reach the node at ws://127.0.0.1:1/ws (refused)."
        );
        assert_eq!(fix, "Start it with `orrery node up`. Then press Retry.");
        let (what, fix) = said("the node did not start within 10 s: `orrery node status` says why");
        assert_eq!(what, "The node did not start within 10 s.");
        assert!(fix.starts_with("`orrery node status` says why."));
    }

    #[test]
    fn a_refusal_in_the_nodes_own_words_gets_the_status_command() {
        let (what, fix) = said("this node takes no token-less clients");
        assert_eq!(what, "This node takes no token-less clients.");
        assert!(fix.contains("`orrery node status`") && fix.ends_with("Retry."));
    }

    #[test]
    fn each_state_carries_its_order() {
        assert_eq!(
            state(3, &Phase::Loading("starting".into())),
            json!({ "phase": "loading", "step": "starting", "seq": 3 })
        );
        assert_eq!(
            state(4, &Phase::Ready { older: false }),
            json!({ "phase": "ready", "older": false, "seq": 4 })
        );
        assert_eq!(state(4, &Phase::Ready { older: true })["older"], true);
        assert_eq!(
            state(5, &Phase::Old(Some(1))),
            json!({ "phase": "old", "sessions": 1, "seq": 5 })
        );
        assert_eq!(state(6, &Phase::Old(None))["sessions"], Value::Null);
        assert_eq!(
            state(7, &Phase::Outdated),
            json!({ "phase": "outdated", "seq": 7 })
        );
        let (what, fix) = said(
            "orrery could not start its background service: could not open /x/node.log: denied",
        );
        assert_eq!(
            (what.as_str(), fix.as_str()),
            (
                "Orrery could not start its background service.",
                "Could not open /x/node.log: denied."
            )
        );
        let failed = state(5, &Phase::Failed("x: run `y`".into()));
        assert_eq!(
            (failed["phase"].as_str(), failed["seq"].as_u64()),
            (Some("failed"), Some(5))
        );
    }

    /// The restart note: none reads null, a written one reads back whole, clear deletes it (twice is fine).
    #[test]
    fn the_restart_note_is_read_written_and_cleared() {
        let dir = std::env::temp_dir()
            .join(format!("orrery-heal-{}", std::process::id()))
            .join("node");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(heal(&dir, &json!({ "op": "read" })), Ok(Value::Null));
        let note = json!({ "sessions": [{ "id": "s1", "how": "continue" }] });
        assert_eq!(
            heal(&dir, &json!({ "op": "write", "note": note })),
            Ok(Value::Null)
        );
        assert!(
            !dir.join("restart.json.tmp").exists(),
            "the temporary file is renamed"
        );
        assert_eq!(heal(&dir, &json!({ "op": "read" })), Ok(note));
        assert_eq!(heal(&dir, &json!({ "op": "clear" })), Ok(Value::Null));
        assert_eq!(heal(&dir, &json!({ "op": "read" })), Ok(Value::Null));
        assert_eq!(heal(&dir, &json!({ "op": "clear" })), Ok(Value::Null));
        assert!(heal(&dir, &json!({ "op": "nope" })).is_err());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The first node only lets the held views load; a node reached again loads every view again.
    #[test]
    fn a_node_reached_again_loads_every_view_again() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let reload = |core: &Core| core.shared.lock().reload.clone();
        {
            let mut s = core.shared.lock();
            s.hold_views = true;
            core.registry
                .lock()
                .channels
                .insert("changes:panel".into(), nsh_engine::HostChannel::new());
        }
        let_views_go(&core);
        assert!(!core.shared.lock().hold_views);
        assert!(reload(&core).is_empty(), "held views load by themselves");
        let_views_go(&core);
        assert_eq!(reload(&core), ["changes:panel"]);
    }

    /// A node that answers nothing: the start fails with the node's words and their fix, Retry tries again (a
    /// newer state), and the views stay held all along.
    #[test]
    fn an_unreachable_node_fails_with_its_fix_and_retry_runs_the_start_again() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        // Port 1 on this computer: nothing listens; the connect is refused at once.
        let boot = serve(&core, Some("http://127.0.0.1:1".into()), None);
        assert!(boot.now()["phase"] != "ready");
        let failed_after = |seq: u64| {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                let now = boot.now();
                if now["phase"] == "failed" && now["seq"].as_u64().unwrap() > seq {
                    return now;
                }
                assert!(
                    std::time::Instant::now() < end,
                    "never failed after {seq}: {now}"
                );
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        };
        let first = failed_after(0);
        assert!(
            first["what"].as_str().unwrap().contains("127.0.0.1:1"),
            "{first}"
        );
        assert!(
            first["fix"].as_str().unwrap().contains("`orrery node up`"),
            "{first}"
        );
        assert!(core.shared.lock().hold_views);
        // Each step before it was told in order: service, then connecting (no start: `--node` was given).
        assert_eq!(first["seq"], 3);
        boot.retry();
        failed_after(3);
        assert!(core.shared.lock().hold_views);
    }
}
