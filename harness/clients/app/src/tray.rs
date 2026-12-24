//! The tray (decision 0152 §3): the sessions and their state, Open, Quit.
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

/// How many sessions the menu lists before "N more…".
const SHOWN: usize = 9;

/// What the tray shows for these tabs (the shell's `tabs`, as views read them; decision 0164: a shell or an agent,
/// each a tab while its terminal runs): needs you first, then the running ones, then those whose program ended; a
/// press shows that session (`session:<name>`), the tenth and later behind "N more…" (the window).
pub fn menu(tabs: &Value) -> Value {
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
    items.extend([
        json!({ "separator": true }),
        json!({ "id": "open", "label": "Open Orrery" }),
        json!({ "separator": true }),
        json!({ "id": "quit", "label": "Quit Orrery" }),
    ]);
    json!({ "tooltip": tooltip, "items": items })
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
    fn the_desktop_lists_sessions_shells_too_needs_you_first_then_running_then_ended() {
        // On the desktop a shell's terminal is a tab of kind `agent` too; a file's tab is a view.
        let tabs = json!([
            { "kind": "agent", "name": "pwsh · api", "state": "exited" },
            { "kind": "view", "name": "main.rs" },
            { "kind": "agent", "name": "pwsh · web", "state": "running" },
            { "kind": "agent", "name": "claude · api", "state": "needs-you" },
            { "kind": "orrery", "name": "orrery · shop", "state": "working" },
        ]);
        let m = menu(&tabs);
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
        let m = menu(&tabs);
        assert_eq!(m["items"][8]["id"], "session:s8");
        assert_eq!(m["items"][9]["label"], "3 more…");
        assert_eq!(m["items"][9]["id"], "open");
        let empty = menu(&Value::Null);
        assert_eq!(empty["tooltip"], "Orrery: no session running");
        assert_eq!(labels(&empty)[0], "No session running");
    }
}
