//! `ui/*` before the UI is wired (decision 0088 §5): an extension's first
//! `ext/load` runs while the session is still being built. Its calls are held
//! and handed over, in order, once the harness wires the UI.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::offer::ExtRegistry;
use orrery_ext_api::facades::UiFacade;
use orrery_ext_api::wire::{UiHideParams, UiNotifyParams, UiShowParams, UiStatusParams};
use parking_lot::Mutex;

#[derive(Default)]
struct Seen(Mutex<Vec<String>>);

#[async_trait]
impl UiFacade for Seen {
    async fn notify(&self, ext: &str, p: UiNotifyParams) -> Result<(), String> {
        self.0.lock().push(format!("{ext} notify {}", p.text));
        Ok(())
    }
    async fn status(&self, ext: &str, p: UiStatusParams) -> Result<(), String> {
        self.0.lock().push(format!("{ext} status {}", p.key));
        Ok(())
    }
    async fn show(&self, ext: &str, p: UiShowParams) -> Result<(), String> {
        self.0.lock().push(format!("{ext} show {} {}", p.id, p.placement));
        Ok(())
    }
    async fn hide(&self, ext: &str, p: UiHideParams) -> Result<(), String> {
        self.0.lock().push(format!("{ext} hide {}", p.id));
        Ok(())
    }
}

fn show(id: &str) -> UiShowParams {
    serde_json::from_value(serde_json::json!({
        "id": id, "placement": "pane.right", "surface": {"kind": {"t": "text", "value": "x"}}
    }))
    .expect("show params")
}

#[tokio::test]
async fn calls_before_the_ui_is_wired_are_held_then_replayed_in_order() {
    let reg = ExtRegistry::new();
    let early = reg.ui_facade().expect("held, not refused");
    early.show("ci", show("pane")).await.expect("held");
    early.status("ci", UiStatusParams { key: "ci".into(), text: Some("ok".into()) }).await.expect("held");
    early.hide("ci", UiHideParams { id: "pane".into() }).await.expect("held");

    let seen = Arc::new(Seen::default());
    reg.set_ui(seen.clone());
    assert!(seen.0.lock().is_empty(), "nothing is handed over until the replay");
    reg.replay_early_ui().await;
    assert_eq!(*seen.0.lock(), ["ci show pane pane.right", "ci status ci", "ci hide pane"]);

    // Once wired, calls go straight through, and a second replay has nothing.
    reg.ui_facade().expect("wired").show("ci", show("late")).await.expect("shown");
    reg.replay_early_ui().await;
    assert_eq!(seen.0.lock().len(), 4);
}
