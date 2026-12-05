//! System notifications when an agent needs the person or is done (`[notifications]` of `config-ade.toml`).
//!
//! The states come from the tabs the shell posts (`orrery.focus`, each with the node's `terminal.state`). A
//! transition becomes a notification once; three or more within [`WINDOW`] become one. nsh shows notifications
//! from JS only (`Notifications.show` in the app that was opened with `notifications: true`, the shell), so the
//! host sends the shell `notify.show { id, title, body }` and the shell posts `orrery.notifyPress { id }` back
//! when one is pressed (`Notifications.on("press")`, which already brings the window forward).

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use orrery_config::ade::{self, NotifyWhen};
use serde_json::{Value, json};

use crate::host::Core;

/// Three or more transitions within this become one notification.
pub const WINDOW: Duration = Duration::from_secs(2);
/// How often the tabs are looked at.
const TICK: Duration = Duration::from_millis(250);

/// `[notifications]`, with its defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefs {
    pub needs_you: bool,
    pub done: bool,
    pub when: NotifyWhen,
}

impl Prefs {
    pub fn of(file: &ade::AdeConfig) -> Self {
        let n = file.notifications;
        Self {
            needs_you: n.needs_you.unwrap_or(true),
            done: n.done.unwrap_or(true),
            when: n.when.unwrap_or_default(),
        }
    }
}

/// An agent that turned `needs-you` or `done`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fire {
    /// The tab's id (`terminal`, as the shell posts it).
    pub terminal: String,
    pub name: String,
    pub cwd: String,
    pub needs_you: bool,
}

/// Each agent's last state, and the transitions waiting to be shown.
#[derive(Default)]
pub struct Watch {
    states: HashMap<String, String>,
    queue: Vec<Fire>,
    first: Option<Instant>,
}

impl Watch {
    /// The agents in `tabs` that turned `needs-you` or `done` since the last look. An agent seen for the
    /// first time never fires: it was in that state already. A closed tab is forgotten.
    pub fn transitions(&mut self, tabs: &Value) -> Vec<Fire> {
        let mut seen = HashMap::new();
        let mut fired = Vec::new();
        for t in tabs.as_array().into_iter().flatten() {
            if t["kind"] != "agent" {
                continue;
            }
            let (Some(id), Some(state)) = (t["terminal"].as_str(), t["state"].as_str()) else {
                continue;
            };
            let before = self.states.get(id).map(String::as_str);
            if before.is_some() && before != Some(state) && (state == "needs-you" || state == "done") {
                fired.push(Fire {
                    terminal: id.to_owned(),
                    name: t["name"].as_str().unwrap_or("An agent").to_owned(),
                    cwd: t["cwd"].as_str().unwrap_or_default().to_owned(),
                    needs_you: state == "needs-you",
                });
            }
            seen.insert(id.to_owned(), state.to_owned());
        }
        self.states = seen;
        fired
    }

    /// Queues what passes `prefs`: not the tab in view while the window has the focus.
    pub fn offer(&mut self, fired: Vec<Fire>, prefs: Prefs, focused: bool, in_view: Option<&str>, now: Instant) {
        for f in fired {
            let wanted = if f.needs_you { prefs.needs_you } else { prefs.done };
            let shown = match prefs.when {
                NotifyWhen::Never => false,
                NotifyWhen::Always => true,
                NotifyWhen::Unfocused => !focused,
            };
            if !wanted || !shown || (focused && in_view == Some(f.terminal.as_str())) {
                continue;
            }
            self.first.get_or_insert(now);
            self.queue.push(f);
        }
    }

    /// What to show now: one or two transitions each on their own, or three or more as one, once [`WINDOW`]
    /// has passed since the first was queued.
    pub fn due(&mut self, now: Instant) -> Vec<Value> {
        if self.first.is_none_or(|t| now.duration_since(t) < WINDOW) {
            return Vec::new();
        }
        self.first = None;
        let queue = std::mem::take(&mut self.queue);
        if queue.len() < 3 {
            return queue.iter().map(one).collect();
        }
        let need = queue.iter().filter(|f| f.needs_you).count();
        let done = queue.len() - need;
        let title = match (need, done) {
            (n, 0) => format!("{n} agents need you"),
            (0, d) => format!("{d} agents are done"),
            (n, d) => format!(
                "{n} agent{} {} you, {d} {} done",
                if n == 1 { "" } else { "s" },
                if n == 1 { "needs" } else { "need" },
                if d == 1 { "is" } else { "are" }
            ),
        };
        let names: Vec<&str> = queue.iter().map(|f| f.name.as_str()).collect();
        vec![json!({ "id": "agents", "title": title, "body": names.join(", ") })]
    }
}

fn one(f: &Fire) -> Value {
    let title = if f.needs_you {
        format!("{} needs you", f.name)
    } else {
        format!("{} is done", f.name)
    };
    json!({ "id": format!("agent:{}", f.terminal), "title": title, "body": f.cwd })
}

/// The leader's number of the tab a pressed notification names (`agent:<terminal>`), as the tray picks one;
/// `None` for the coalesced one, or a tab past the ninth, which only bring the window forward.
pub fn pressed_tab(id: &str, tabs: &Value) -> Option<usize> {
    let terminal = id.strip_prefix("agent:")?;
    let i = tabs
        .as_array()?
        .iter()
        .position(|t| t["terminal"] == terminal)?;
    (i < 9).then_some(i + 1)
}

/// Whether one of this process's windows has the focus. Elsewhere than Windows: never known, so `unfocused`
/// shows every one (shortcut: no focus check off Windows; add one with the macOS window when it notifies).
#[cfg(windows)]
fn focused() -> bool {
    use nsh_platform_windows::windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let mut pid = 0u32;
    // SAFETY: reads the foreground window's process id; a null window answers 0.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid == std::process::id()
}

#[cfg(not(windows))]
fn focused() -> bool {
    false
}

/// Watches the tabs and sends the shell `notify.show`; answers `orrery.notifyPress`.
pub fn serve(core: &Core) {
    let c = core.clone();
    core.shell.handle("orrery.notifyPress", move |call| {
        let id = call.data()["id"].as_str().unwrap_or_default();
        let tabs = c.shared.lock().expect("shared").tabs.clone();
        if let Some(n) = pressed_tab(id, &tabs) {
            // The shell's own leader keys: 1–9 picks a tab.
            let _ = c.shell.send("leader", json!({ "key": n.to_string() }));
        }
    });
    let c = core.clone();
    core.rt.spawn(async move {
        let mut watch = Watch::default();
        let mut last = Value::Null;
        let mut tick = tokio::time::interval(TICK);
        loop {
            tick.tick().await;
            let (tabs, in_view) = {
                let s = c.shared.lock().expect("shared");
                (s.tabs.clone(), s.focus["terminal"].as_str().map(str::to_owned))
            };
            if tabs != last {
                let fired = watch.transitions(&tabs);
                last = tabs;
                if !fired.is_empty() {
                    // Read when something fired, so a change in Settings counts without a restart.
                    let prefs = ade::AdeConfig::load(Some(&c.workspace))
                        .map(|f| Prefs::of(&f))
                        .unwrap_or(Prefs::of(&ade::AdeConfig::default()));
                    watch.offer(fired, prefs, focused(), in_view.as_deref(), Instant::now());
                }
            }
            for n in watch.due(Instant::now()) {
                let _ = c.shell.send("notify.show", n);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(states: &[(&str, &str)]) -> Value {
        Value::Array(
            states
                .iter()
                .map(|(id, s)| json!({ "kind": "agent", "terminal": id, "name": id, "cwd": format!("/w/{id}"), "state": s }))
                .collect(),
        )
    }
    const ON: Prefs = Prefs { needs_you: true, done: true, when: NotifyWhen::Unfocused };

    #[test]
    fn once_per_transition_never_for_a_state_found_at_start() {
        let mut w = Watch::default();
        assert!(w.transitions(&tabs(&[("a", "needs-you"), ("b", "working")])).is_empty());
        let f = w.transitions(&tabs(&[("a", "needs-you"), ("b", "done")]));
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].terminal.as_str(), f[0].needs_you), ("b", false));
        assert!(w.transitions(&tabs(&[("a", "needs-you"), ("b", "done")])).is_empty(), "not again while it stays");
        assert_eq!(w.transitions(&tabs(&[("a", "working"), ("b", "done")])).len(), 0);
        assert_eq!(w.transitions(&tabs(&[("a", "needs-you"), ("b", "done")])).len(), 1);
    }

    #[test]
    fn the_settings_and_the_tab_in_view_decide() {
        let fire = |id: &str, needs_you| Fire { terminal: id.into(), name: id.into(), cwd: "/w".into(), needs_you };
        let t0 = Instant::now();
        let later = t0 + WINDOW;
        let mut w = Watch::default();
        w.offer(vec![fire("a", true)], ON, true, Some("b"), t0);
        assert!(w.due(later).is_empty(), "unfocused only");
        w.offer(vec![fire("a", true)], Prefs { when: NotifyWhen::Always, ..ON }, true, Some("a"), t0);
        assert!(w.due(later).is_empty(), "never the tab in view");
        w.offer(vec![fire("a", true)], Prefs { when: NotifyWhen::Always, ..ON }, true, Some("b"), t0);
        assert_eq!(w.due(later)[0]["title"], "a needs you");
        w.offer(vec![fire("a", false)], Prefs { done: false, ..ON }, false, None, t0);
        assert!(w.due(later).is_empty(), "done is off");
        w.offer(vec![fire("a", false)], Prefs { when: NotifyWhen::Never, ..ON }, false, None, t0);
        assert!(w.due(later).is_empty());
        w.offer(vec![fire("a", false)], ON, false, Some("a"), t0);
        let shown = w.due(later);
        assert_eq!((shown[0]["title"].as_str(), shown[0]["body"].as_str()), (Some("a is done"), Some("/w")));
        assert_eq!(shown[0]["id"], "agent:a");
    }

    #[test]
    fn three_within_two_seconds_are_one() {
        let fire = |id: &str, needs_you| Fire { terminal: id.into(), name: id.into(), cwd: "/w".into(), needs_you };
        let t0 = Instant::now();
        let mut w = Watch::default();
        w.offer(vec![fire("a", true), fire("b", true)], ON, false, None, t0);
        w.offer(vec![fire("c", true)], ON, false, None, t0 + Duration::from_secs(1));
        assert!(w.due(t0 + Duration::from_secs(1)).is_empty(), "waits for the window");
        let shown = w.due(t0 + WINDOW);
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0]["id"].as_str(), shown[0]["title"].as_str()), (Some("agents"), Some("3 agents need you")));
        w.offer(vec![fire("a", true), fire("b", false), fire("c", false)], ON, false, None, t0);
        assert_eq!(w.due(t0 + WINDOW)[0]["title"], "1 agent needs you, 2 are done");
        w.offer(vec![fire("a", true), fire("b", false)], ON, false, None, t0);
        assert_eq!(w.due(t0 + WINDOW).len(), 2, "two stay two");
    }

    #[test]
    fn a_press_goes_to_its_tab() {
        let t = tabs(&[("a", "working"), ("b", "needs-you")]);
        assert_eq!(pressed_tab("agent:b", &t), Some(2));
        assert_eq!(pressed_tab("agents", &t), None);
        assert_eq!(pressed_tab("agent:gone", &t), None);
    }
}
