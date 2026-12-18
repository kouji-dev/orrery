//! The tray of `orrery --ade --window` (decision 0152 §3): the agents and
//! their state, Open, the Start-menu shortcut, Update, Quit.
//!
//! The menu is worked out here, from the tabs the shell posts; a tiny app of
//! our own, [`BUNDLE`], shows it with nsh's `Tray` and posts back the id of
//! what was chosen (`orrery.tray`). The window backend runs that app in a
//! hidden child of the main window (nsh puts a child's tray on its top-level
//! window).

use serde_json::{Value, json};

/// Shows the menu the host sends (`tray` events, `host.params` at start);
/// every choice comes back as `orrery.tray { id }`. A primary click opens.
pub const BUNDLE: &str = r#"import { host } from "nsh";
import { Tray } from "nsh/desktop";
const pick = (id) => () => host.post("orrery.tray", { id });
function show(m) {
  if (!m || !m.items) return;
  Tray.set({
    tooltip: m.tooltip,
    onClick: pick("open"),
    menu: m.items.map((i) =>
      i.separator ? { type: "separator" } : { label: i.label, disabled: !!i.disabled, onSelect: pick(i.id) },
    ),
  });
}
show(host.params);
host.on("tray", show);
"#;

/// Where the update stands, as the tray offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    /// Not from the installer's folder: the docs say to run the installer.
    NotOffered,
    Offered,
    Running,
    /// The installer finished: restart to use it.
    Installed,
    Failed,
}

/// How many sessions the desktop's menu lists before "N more…".
const SHOWN: usize = 9;

/// What the tray shows for these tabs (the shell's `tabs`, as views read them): the terminal ADE's agents, or the
/// desktop's sessions (decision 0164: a shell or an agent, each a tab while its terminal runs).
pub fn menu(tabs: &Value, shortcut_missing: bool, update: Update, desktop: bool) -> Value {
    let (tooltip, mut items) = if desktop {
        sessions(tabs)
    } else {
        agents(tabs)
    };
    tail(&mut items, shortcut_missing, update);
    json!({ "tooltip": tooltip, "items": items })
}

/// The desktop's sessions: needs you first, then the running ones, then those whose program ended; a press
/// shows that session (`session:<name>`), the tenth and later behind "N more…" (the window).
fn sessions(tabs: &Value) -> (String, Vec<Value>) {
    let rank = |t: &Value| match t["state"].as_str().unwrap_or("idle") {
        "needs-you" => 0,
        "exited" | "done" => 2,
        _ => 1,
    };
    let mut list: Vec<&Value> = tabs
        .as_array()
        .map(|a| a.iter().filter(|t| t["kind"] != "view").collect())
        .unwrap_or_default();
    // Stable: each group keeps the tabs' order.
    list.sort_by_key(|t| rank(t));
    let waiting = list.iter().filter(|t| rank(t) == 0).count();
    let running = list.iter().filter(|t| rank(t) < 2).count();
    let tooltip = match (running, waiting) {
        (0, _) => "Orrery: no session running".to_owned(),
        (n, 0) => format!("Orrery: {n} session{} running", plural(n)),
        (n, w) => format!(
            "Orrery: {n} session{} running, {w} need{} you",
            plural(n),
            if w == 1 { "s" } else { "" }
        ),
    };
    let mut items = Vec::new();
    if list.is_empty() {
        items.push(json!({ "id": "none", "label": "No session running", "disabled": true }));
    }
    for t in list.iter().take(SHOWN) {
        let name = t["name"].as_str().unwrap_or("session");
        let state = t["state"].as_str().unwrap_or("idle").replace('-', " ");
        items.push(json!({ "id": format!("session:{name}"), "label": format!("{name}: {state}") }));
    }
    if list.len() > SHOWN {
        items.push(json!({ "id": "open", "label": format!("{} more…", list.len() - SHOWN) }));
    }
    (tooltip, items)
}

/// The terminal ADE's agents, the leader's number of their tab each.
fn agents(tabs: &Value) -> (String, Vec<Value>) {
    let agents: Vec<(usize, &Value)> = tabs
        .as_array()
        .map(|a| {
            a.iter()
                .enumerate()
                .filter(|(_, t)| t["kind"] == "agent")
                .collect()
        })
        .unwrap_or_default();
    let waiting = agents
        .iter()
        .filter(|(_, t)| t["state"] == "needs-you")
        .count();
    let tooltip = match (agents.len(), waiting) {
        (0, _) => "Orrery: no agent running".to_owned(),
        (n, 0) => format!("Orrery: {n} agent{}", plural(n)),
        (n, w) => format!(
            "Orrery: {n} agent{}, {w} need{} you",
            plural(n),
            if w == 1 { "s" } else { "" }
        ),
    };
    let mut items = Vec::new();
    if agents.is_empty() {
        items.push(json!({ "id": "none", "label": "No agent yet", "disabled": true }));
    }
    for (i, t) in &agents {
        let name = t["name"].as_str().unwrap_or("agent");
        let state = t["state"].as_str().unwrap_or("idle").replace('-', " ");
        // The leader's 1–9 picks a tab; a later one only opens the window.
        let id = if *i < 9 {
            format!("tab:{}", i + 1)
        } else {
            "open".to_owned()
        };
        items.push(json!({ "id": id, "label": format!("{name}: {state}") }));
    }
    (tooltip, items)
}

/// Open, the shortcut, the update and Quit, under the list.
fn tail(items: &mut Vec<Value>, shortcut_missing: bool, update: Update) {
    items.push(json!({ "separator": true }));
    items.push(json!({ "id": "open", "label": "Open Orrery" }));
    if shortcut_missing {
        items.push(json!({ "id": "shortcut", "label": "Add Orrery ADE to the Start menu" }));
    }
    match update {
        Update::NotOffered => {}
        Update::Offered => items.push(json!({ "id": "update", "label": "Update Orrery" })),
        Update::Failed => {
            items.push(json!({ "id": "update", "label": "Update Orrery (the last try failed)" }))
        }
        Update::Running => {
            items.push(json!({ "id": "none", "label": "Updating…", "disabled": true }))
        }
        Update::Installed => {
            items.push(json!({ "id": "restart", "label": "Restart to use the update" }))
        }
    }
    items.push(json!({ "separator": true }));
    items.push(json!({ "id": "quit", "label": "Quit Orrery" }));
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(m: &Value) -> Vec<String> {
        m["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["label"].as_str().unwrap_or("---").to_owned())
            .collect()
    }

    #[test]
    fn agents_with_their_state_then_open_and_quit() {
        let tabs = json!([
            { "kind": "agent", "name": "claude", "state": "working" },
            { "kind": "view", "name": "Changes" },
            { "kind": "agent", "name": "codex", "state": "needs-you" },
        ]);
        let m = menu(&tabs, false, Update::NotOffered, false);
        assert_eq!(m["tooltip"], "Orrery: 2 agents, 1 needs you");
        assert_eq!(
            labels(&m),
            [
                "claude: working",
                "codex: needs you",
                "---",
                "Open Orrery",
                "---",
                "Quit Orrery"
            ]
        );
        // The leader's number of the tab, views counted: codex is the third tab.
        assert_eq!(m["items"][1]["id"], "tab:3");
    }

    #[test]
    fn empty_says_so_and_offers_shortcut_and_update() {
        let m = menu(&Value::Null, true, Update::Installed, false);
        assert_eq!(m["tooltip"], "Orrery: no agent running");
        assert_eq!(m["items"][0]["disabled"], true);
        let l = labels(&m);
        assert!(l.contains(&"Add Orrery ADE to the Start menu".to_owned()));
        assert!(l.contains(&"Restart to use the update".to_owned()));
    }

    #[test]
    fn a_tenth_tab_only_opens_the_window() {
        let tabs = Value::Array(
            (0..10)
                .map(|i| json!({ "kind": "agent", "name": format!("a{i}"), "state": "working" }))
                .collect(),
        );
        let m = menu(&tabs, false, Update::NotOffered, false);
        assert_eq!(m["items"][8]["id"], "tab:9");
        assert_eq!(m["items"][9]["id"], "open");
    }

    #[test]
    fn the_desktop_lists_sessions_shells_too_needs_you_first_then_running_then_ended() {
        // On the desktop a shell's terminal is a tab of kind `agent` too; a file's tab is a view.
        let tabs = json!([
            { "kind": "agent", "name": "pwsh · api", "state": "exited" },
            { "kind": "view", "name": "main.rs" },
            { "kind": "agent", "name": "pwsh · web", "state": "running" },
            { "kind": "agent", "name": "claude · api", "state": "needs-you" },
            { "kind": "orrery", "name": "orrery · shop", "state": "working" },
        ]);
        let m = menu(&tabs, false, Update::NotOffered, true);
        assert_eq!(m["tooltip"], "Orrery: 3 sessions running, 1 needs you");
        assert_eq!(
            labels(&m),
            [
                "claude · api: needs you",
                "pwsh · web: running",
                "orrery · shop: working",
                "pwsh · api: exited",
                "---",
                "Open Orrery",
                "---",
                "Quit Orrery"
            ]
        );
        // A press shows that session by name: the desktop's tabs are not the leader's numbers.
        assert_eq!(m["items"][0]["id"], "session:claude · api");
    }

    #[test]
    fn the_desktop_caps_at_nine_then_n_more_opens_the_window() {
        let tabs = Value::Array(
            (0..12)
                .map(|i| json!({ "kind": "agent", "name": format!("s{i}"), "state": "running" }))
                .collect(),
        );
        let m = menu(&tabs, false, Update::NotOffered, true);
        assert_eq!(m["items"][8]["id"], "session:s8");
        assert_eq!(m["items"][9]["label"], "3 more…");
        assert_eq!(m["items"][9]["id"], "open");
        let empty = menu(&Value::Null, false, Update::NotOffered, true);
        assert_eq!(empty["tooltip"], "Orrery: no session running");
        assert_eq!(labels(&empty)[0], "No session running");
    }
}
