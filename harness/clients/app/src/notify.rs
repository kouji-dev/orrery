//! System notifications when an agent needs the person or is done (`[notifications]` of `config-ade.toml`).
//!
//! The states come from the tabs the shell posts (`orrery.focus`, each with the node's `terminal.state`). A
//! transition becomes a notification once; three or more within [`WINDOW`] become one. nsh shows notifications
//! from JS only (`Notifications.show` in the app that was opened with `notifications: true`, the shell), so the
//! host sends the shell `notify.show { id, title, body }` and the shell posts `orrery.notifyPress { id }` back
//! when one is pressed (`Notifications.on("press")`, which already brings the window forward); the host answers
//! `terminal.show { terminal }`, and the shell shows that terminal's tab. `silent` in
//! `notify.show` is `[notifications] sound` off: the toast's own `<audio silent>`, no sound of Orrery's.
//!
//! `[notifications] cue` other than `system` makes the toast silent and adds `cue` and `volume` (0 to 100) to
//! `notify.show`: the shell plays Orrery's own cue (`ui/cue.ts`, through nsh's `Sound`). A cue that does not play (no
//! device, a refusal) is silence, and the shell posts `orrery.cueFailed { why }` once: one line in the log.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use orrery_config::ade::{self, NotifyCue, NotifyWhen};
use serde_json::{Value, json};

use crate::host::Core;

/// Three or more transitions within this become one notification.
pub const WINDOW: Duration = Duration::from_secs(2);
/// How often the tabs are looked at: well inside [`WINDOW`], which a notification waits anyway. A state held for less
/// than this can be missed (as one under 250 ms could before).
const TICK: Duration = Duration::from_secs(1);

/// `[notifications]`, with its defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefs {
    pub needs_you: bool,
    pub done: bool,
    pub when: NotifyWhen,
    /// A sound at all (`silent`, and no cue, when off).
    pub sound: bool,
    /// The system's sound (the toast's), or Orrery's own cue.
    pub cue: NotifyCue,
    /// The cue's volume, 0 to 100.
    pub volume: u8,
}

impl Prefs {
    pub fn of(file: &ade::AdeConfig) -> Self {
        let n = file.notifications;
        Self {
            needs_you: n.needs_you.unwrap_or(true),
            done: n.done.unwrap_or(true),
            when: n.when.unwrap_or_default(),
            sound: n.sound.unwrap_or(true),
            cue: n.cue.unwrap_or_default(),
            volume: n.volume.unwrap_or(ade::DEFAULT_VOLUME).min(100),
        }
    }

    /// What `notify.show` says of the sound: the toast silent or not, and Orrery's cue with its volume.
    pub fn tone(&self) -> Tone {
        match (self.sound, self.cue) {
            (false, _) => Tone::default(),
            (true, NotifyCue::System) => Tone {
                silent: false,
                cue: None,
            },
            (true, cue) => Tone::default().with(cue, self.volume),
        }
    }
}

/// The sound of a notification, as `notify.show` carries it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tone {
    pub silent: bool,
    /// Orrery's cue and its volume; none at volume 0.
    pub cue: Option<(&'static str, u8)>,
}

impl Default for Tone {
    fn default() -> Self {
        Self {
            silent: true,
            cue: None,
        }
    }
}

impl Tone {
    fn with(self, cue: NotifyCue, volume: u8) -> Self {
        Self {
            cue: (volume > 0).then_some((cue.as_str(), volume)),
            ..self
        }
    }

    /// `notify.show { id, title, body }` with the sound's fields.
    fn show(self, id: String, title: String, body: impl Into<Value>) -> Value {
        let mut v = json!({ "id": id, "title": title, "body": body.into(), "silent": self.silent });
        if let Some((cue, volume)) = self.cue {
            v["cue"] = json!(cue);
            v["volume"] = json!(volume);
        }
        v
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
    /// What its needs-you asks, in the CLI's words (decision 0173 §7): the body, in place of the folder.
    pub ask: Option<String>,
    /// It needed them already, and asks something else now.
    pub again: bool,
}

/// How soon another question of an agent that still needs the person is told again: a program that keeps asking is not
/// told every second.
const AGAIN: Duration = Duration::from_secs(10);

/// Each agent's last state, and the transitions waiting to be shown.
#[derive(Default)]
pub struct Watch {
    states: HashMap<String, (String, Option<u64>)>,
    /// When each agent was last told to need the person.
    told: HashMap<String, Instant>,
    /// Another question that came too soon after that, told when its time comes if it still waits.
    later: HashMap<String, Fire>,
    queue: Vec<Fire>,
    first: Option<Instant>,
    /// The sound, as read at the last offer.
    tone: Tone,
}

impl Watch {
    /// The agents in `tabs` that turned `needs-you` or `done` since the last look. An agent seen for the
    /// first time never fires: it was in that state already. A closed tab is forgotten. `asks`: what each tab's
    /// needs-you asks, by its id (`orrery.focus`'s `asks`: `{ id, text }`). Another question fires again.
    pub fn transitions(&mut self, tabs: &Value, asks: &Value) -> Vec<Fire> {
        let mut seen = HashMap::new();
        let mut fired = Vec::new();
        for t in tabs.as_array().into_iter().flatten() {
            if t["kind"] != "agent" {
                continue;
            }
            let (Some(id), Some(state)) = (t["terminal"].as_str(), t["state"].as_str()) else {
                continue;
            };
            let ask = asks[id]["id"].as_u64().filter(|_| state == "needs-you");
            let before = self.states.get(id);
            let turned = before.is_some_and(|(was, _)| was != state);
            let again = !turned && before.is_some_and(|(_, asked)| asked.is_some() && ask > *asked);
            if (turned || again) && (state == "needs-you" || state == "done") {
                self.later.remove(id);
                fired.push(Fire {
                    terminal: id.to_owned(),
                    name: t["name"].as_str().unwrap_or("An agent").to_owned(),
                    cwd: t["cwd"].as_str().unwrap_or_default().to_owned(),
                    needs_you: state == "needs-you",
                    ask: asks[id]["text"]
                        .as_str()
                        .filter(|_| state == "needs-you")
                        .map(str::to_owned),
                    again,
                });
            }
            seen.insert(id.to_owned(), (state.to_owned(), ask));
        }
        self.told.retain(|id, _| seen.contains_key(id));
        self.later
            .retain(|id, _| seen.get(id).is_some_and(|(_, ask)| ask.is_some()));
        self.states = seen;
        fired
    }

    /// The questions whose wait is over.
    pub fn late(&mut self, now: Instant) -> Vec<Fire> {
        let told = &self.told;
        self.later
            .extract_if(|id, _| told.get(id).is_none_or(|t| now.duration_since(*t) >= AGAIN))
            .map(|(_, f)| f)
            .collect()
    }

    /// Queues what passes `prefs`: not the tab in view while the window has the focus.
    pub fn offer(
        &mut self,
        fired: Vec<Fire>,
        prefs: Prefs,
        focused: bool,
        in_view: Option<&str>,
        now: Instant,
    ) {
        self.tone = prefs.tone();
        for f in fired {
            let wanted = if f.needs_you {
                prefs.needs_you
            } else {
                prefs.done
            };
            let shown = match prefs.when {
                NotifyWhen::Never => false,
                NotifyWhen::Always => true,
                NotifyWhen::Unfocused => !focused,
            };
            if !wanted || !shown || (focused && in_view == Some(f.terminal.as_str())) {
                continue;
            }
            if f.needs_you {
                let last = self.told.get(&f.terminal);
                if f.again && last.is_some_and(|t| now.duration_since(*t) < AGAIN) {
                    self.later.insert(f.terminal.clone(), f);
                    continue;
                }
                self.later.remove(&f.terminal);
                self.told.insert(f.terminal.clone(), now);
            }
            self.first.get_or_insert(now);
            // Its last word replaces one still waiting: an agent is counted once.
            self.queue.retain(|q| q.terminal != f.terminal);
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
            return queue.iter().map(|f| one(f, self.tone)).collect();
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
        vec![self.tone.show("agents".to_owned(), title, names.join(", "))]
    }
}

fn one(f: &Fire, tone: Tone) -> Value {
    let title = if f.needs_you {
        format!("{} needs you", f.name)
    } else {
        format!("{} is done", f.name)
    };
    tone.show(
        format!("agent:{}", f.terminal),
        title,
        f.ask.clone().unwrap_or_else(|| f.cwd.clone()),
    )
}

/// The terminal a pressed notification names (`agent:<terminal>`), while a tab still shows it; `None` for the
/// coalesced one or a tab closed since, which only bring the window forward. By id, never by position or name:
/// the desktop's tabs are not the shell's, and a name is not unique.
pub fn pressed_terminal<'a>(id: &'a str, tabs: &Value) -> Option<&'a str> {
    let terminal = id.strip_prefix("agent:")?;
    tabs.as_array()?
        .iter()
        .any(|t| t["terminal"] == terminal)
        .then_some(terminal)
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
        let tabs = c.shared.lock().tabs.clone();
        if let Some(terminal) = pressed_terminal(id, &tabs) {
            // The shell shows that terminal's tab; the desktop, its session in its folder.
            let _ = c
                .shell
                .send("terminal.show", json!({ "terminal": terminal }));
        }
    });
    // The shell's cue did not play (no device, muted output, a refusal): one line, the first time only.
    core.shell.handle("orrery.cueFailed", |call| {
        static SAID: std::sync::Once = std::sync::Once::new();
        let why = call.data()["why"].as_str().unwrap_or("unknown").to_owned();
        SAID.call_once(|| {
            crate::log::warn(
                "notify",
                &format!("the notification sound did not play ({why}): notifications stay silent"),
            )
        });
    });
    let c = core.clone();
    core.rt.spawn(async move {
        let mut watch = Watch::default();
        let mut last = (Value::Null, Value::Null);
        let mut tick = tokio::time::interval(TICK);
        loop {
            tick.tick().await;
            // Copied only when the tabs moved: an idle pass is one comparison under the lock.
            let moved = {
                let s = c.shared.lock();
                (s.tabs != last.0 || s.ask_texts != last.1)
                    .then(|| (s.tabs.clone(), s.ask_texts.clone()))
            };
            let mut fired = Vec::new();
            if let Some((tabs, asks)) = moved {
                fired = watch.transitions(&tabs, &asks);
                last = (tabs, asks);
            }
            fired.extend(watch.late(Instant::now()));
            if !fired.is_empty() {
                let in_view = c.shared.lock().focus["terminal"]
                    .as_str()
                    .map(str::to_owned);
                // Read when something fired, so a change in Settings counts without a restart.
                let prefs = Prefs::of(&ade::in_force(Some(&c.workspace)).config);
                watch.offer(fired, prefs, focused(), in_view.as_deref(), Instant::now());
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
    const ON: Prefs = Prefs {
        needs_you: true,
        done: true,
        when: NotifyWhen::Unfocused,
        sound: true,
        cue: NotifyCue::System,
        volume: 70,
    };

    #[test]
    fn once_per_transition_never_for_a_state_found_at_start() {
        let mut w = Watch::default();
        assert!(
            w.transitions(&tabs(&[("a", "needs-you"), ("b", "working")]), &Value::Null)
                .is_empty()
        );
        let f = w.transitions(&tabs(&[("a", "needs-you"), ("b", "done")]), &Value::Null);
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].terminal.as_str(), f[0].needs_you), ("b", false));
        assert!(
            w.transitions(&tabs(&[("a", "needs-you"), ("b", "done")]), &Value::Null)
                .is_empty(),
            "not again while it stays"
        );
        assert_eq!(
            w.transitions(&tabs(&[("a", "working"), ("b", "done")]), &Value::Null)
                .len(),
            0
        );
        assert_eq!(
            w.transitions(&tabs(&[("a", "needs-you"), ("b", "done")]), &Value::Null)
                .len(),
            1
        );
    }

    #[test]
    fn the_settings_and_the_tab_in_view_decide() {
        let fire = |id: &str, needs_you| Fire {
            terminal: id.into(),
            name: id.into(),
            cwd: "/w".into(),
            needs_you,
            ask: None,
            again: false,
        };
        let t0 = Instant::now();
        let later = t0 + WINDOW;
        let mut w = Watch::default();
        w.offer(vec![fire("a", true)], ON, true, Some("b"), t0);
        assert!(w.due(later).is_empty(), "unfocused only");
        w.offer(
            vec![fire("a", true)],
            Prefs {
                when: NotifyWhen::Always,
                ..ON
            },
            true,
            Some("a"),
            t0,
        );
        assert!(w.due(later).is_empty(), "never the tab in view");
        w.offer(
            vec![fire("a", true)],
            Prefs {
                when: NotifyWhen::Always,
                ..ON
            },
            true,
            Some("b"),
            t0,
        );
        assert_eq!(w.due(later)[0]["title"], "a needs you");
        w.offer(
            vec![fire("a", false)],
            Prefs { done: false, ..ON },
            false,
            None,
            t0,
        );
        assert!(w.due(later).is_empty(), "done is off");
        w.offer(
            vec![fire("a", false)],
            Prefs {
                when: NotifyWhen::Never,
                ..ON
            },
            false,
            None,
            t0,
        );
        assert!(w.due(later).is_empty());
        w.offer(vec![fire("a", false)], ON, false, Some("a"), t0);
        let shown = w.due(later);
        assert_eq!(
            (shown[0]["title"].as_str(), shown[0]["body"].as_str()),
            (Some("a is done"), Some("/w"))
        );
        assert_eq!(shown[0]["id"], "agent:a");
        assert_eq!(shown[0]["silent"], false, "the system's sound by default");
        w.offer(
            vec![fire("a", false)],
            Prefs { sound: false, ..ON },
            false,
            None,
            t0,
        );
        assert_eq!(w.due(later)[0]["silent"], true, "sound off: a silent toast");
    }

    #[test]
    fn a_cue_of_orrerys_silences_the_toast_and_carries_its_volume() {
        let fire = Fire {
            terminal: "a".into(),
            name: "a".into(),
            cwd: "/w".into(),
            needs_you: true,
            ask: None,
            again: false,
        };
        let shown = |prefs: Prefs| {
            let mut w = Watch::default();
            let t0 = Instant::now();
            w.offer(vec![fire.clone()], prefs, false, None, t0);
            w.due(t0 + WINDOW).remove(0)
        };
        let s = shown(Prefs {
            cue: NotifyCue::Chime,
            volume: 40,
            ..ON
        });
        assert_eq!(
            (&s["silent"], &s["cue"], &s["volume"]),
            (&json!(true), &json!("chime"), &json!(40))
        );
        let s = shown(ON);
        assert_eq!(
            (&s["silent"], s.get("cue")),
            (&json!(false), None),
            "system: the toast's sound"
        );
        let s = shown(Prefs {
            sound: false,
            cue: NotifyCue::Ping,
            ..ON
        });
        assert_eq!(
            (&s["silent"], s.get("cue")),
            (&json!(true), None),
            "sound off: nothing"
        );
        let s = shown(Prefs {
            cue: NotifyCue::Pop,
            volume: 0,
            ..ON
        });
        assert_eq!(
            (&s["silent"], s.get("cue")),
            (&json!(true), None),
            "volume 0: nothing"
        );
        // As the file has them: unset is the system's sound at 70.
        let file = ade::AdeConfig::parse("[notifications]\ncue = \"glass\"\n", "t").unwrap();
        assert_eq!(
            (Prefs::of(&file).cue, Prefs::of(&file).volume),
            (NotifyCue::Glass, 70)
        );
        assert_eq!(
            Prefs::of(&ade::AdeConfig::default()).tone(),
            Tone {
                silent: false,
                cue: None
            }
        );
    }

    #[test]
    fn three_within_two_seconds_are_one() {
        let fire = |id: &str, needs_you| Fire {
            terminal: id.into(),
            name: id.into(),
            cwd: "/w".into(),
            needs_you,
            ask: None,
            again: false,
        };
        let t0 = Instant::now();
        let mut w = Watch::default();
        w.offer(vec![fire("a", true), fire("b", true)], ON, false, None, t0);
        w.offer(
            vec![fire("c", true)],
            ON,
            false,
            None,
            t0 + Duration::from_secs(1),
        );
        assert!(
            w.due(t0 + Duration::from_secs(1)).is_empty(),
            "waits for the window"
        );
        let shown = w.due(t0 + WINDOW);
        assert_eq!(shown.len(), 1);
        assert_eq!(
            (shown[0]["id"].as_str(), shown[0]["title"].as_str()),
            (Some("agents"), Some("3 agents need you"))
        );
        w.offer(
            vec![fire("a", true), fire("b", false), fire("c", false)],
            ON,
            false,
            None,
            t0,
        );
        assert_eq!(
            w.due(t0 + WINDOW)[0]["title"],
            "1 agent needs you, 2 are done"
        );
        w.offer(vec![fire("a", true), fire("b", false)], ON, false, None, t0);
        assert_eq!(w.due(t0 + WINDOW).len(), 2, "two stay two");
    }

    #[test]
    fn a_needs_you_says_what_it_asks_in_its_body() {
        let mut w = Watch::default();
        let asks = json!({ "a": { "id": 1, "text": "Claude needs your permission to use Bash" }, "b": { "id": 1, "text": "stale" } });
        w.transitions(&tabs(&[("a", "working"), ("b", "working")]), &Value::Null);
        let f = w.transitions(&tabs(&[("a", "needs-you"), ("b", "done")]), &asks);
        assert_eq!(
            f[0].ask.as_deref(),
            Some("Claude needs your permission to use Bash")
        );
        assert_eq!(f[1].ask, None, "done asks nothing");
        let t0 = Instant::now();
        w.offer(f, ON, false, None, t0);
        let shown = w.due(t0 + WINDOW);
        assert_eq!(shown[0]["body"], "Claude needs your permission to use Bash");
        assert_eq!(shown[1]["body"], "/w/b", "no ask: the folder, as before");
    }

    /// Decision 0205: the needs-you holds from one question to the next, and each is told once.
    #[test]
    fn another_question_is_told_again() {
        let mut w = Watch::default();
        let asks = |id: u64| json!({ "a": { "id": id, "text": "Allow?" } });
        w.transitions(&tabs(&[("a", "working")]), &Value::Null);
        assert_eq!(
            w.transitions(&tabs(&[("a", "needs-you")]), &asks(1)).len(),
            1
        );
        assert_eq!(
            w.transitions(&tabs(&[("a", "needs-you")]), &asks(1)).len(),
            0
        );
        assert_eq!(
            w.transitions(&tabs(&[("a", "needs-you")]), &asks(2)).len(),
            1
        );
        assert_eq!(
            w.transitions(&tabs(&[("a", "needs-you")]), &Value::Null)
                .len(),
            0,
            "answered while a failure still needs them"
        );
        assert_eq!(
            w.transitions(&tabs(&[("a", "working")]), &Value::Null)
                .len(),
            0
        );
    }

    #[test]
    fn a_program_that_keeps_asking_is_told_once_in_ten_seconds() {
        let mut w = Watch::default();
        let t0 = Instant::now();
        let mut shown = Vec::new();
        w.transitions(&tabs(&[("a", "working")]), &Value::Null);
        for s in 0..13_u64 {
            let now = t0 + Duration::from_secs(s);
            // The last one comes after 5 seconds: it is told late, not lost.
            let n = s.min(5);
            let asks = json!({ "a": { "id": n + 1, "text": format!("{n}") } });
            let mut fired = w.transitions(&tabs(&[("a", "needs-you")]), &asks);
            fired.extend(w.late(now));
            w.offer(fired, ON, false, None, now);
            shown.extend(w.due(now));
        }
        let bodies: Vec<_> = shown.iter().map(|n| n["body"].as_str().unwrap()).collect();
        assert_eq!(bodies, ["0", "5"], "alone each time, never three agents");
        // Held, then answered while a bell keeps the needs-you: its old words are not told.
        let asks = json!({ "a": { "id": 9, "text": "held" } });
        let needs = tabs(&[("a", "needs-you")]);
        let fired = w.transitions(&needs, &asks);
        w.offer(fired, ON, false, None, t0 + Duration::from_secs(13));
        w.transitions(&needs, &Value::Null);
        assert!(w.late(t0 + Duration::from_secs(60)).is_empty());
    }

    #[test]
    fn a_press_goes_to_its_tab() {
        let t = tabs(&[("a", "working"), ("b", "needs-you")]);
        assert_eq!(pressed_terminal("agent:b", &t), Some("b"));
        assert_eq!(pressed_terminal("agents", &t), None);
        assert_eq!(pressed_terminal("agent:gone", &t), None);
    }
}
