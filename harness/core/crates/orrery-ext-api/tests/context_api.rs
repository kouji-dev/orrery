//! Decision 0016: the Rust native binding of the context API has every call
//! `harness/protocol/context-api.json` lists for an extension.

use std::sync::{Arc, Mutex};

use orrery_ext_api::offer::{ExtCtx, ExtRegistry, Visibility};
use serde_json::{Value, json};

fn extension_calls() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../protocol/context-api.json"))
        .expect("the fixture is in the tree");
    let doc: Value = serde_json::from_str(&text).expect("it is JSON");
    doc["calls"]
        .as_array()
        .expect("a list of calls")
        .iter()
        .filter(|c| c["extension"] == json!(true))
        .map(|c| c["name"].as_str().expect("a name").to_owned())
        .collect()
}

#[test]
fn the_native_binding_implements_every_extension_call() {
    let reg = ExtRegistry::new();
    let theme = ExtCtx::new(reg.clone(), "theme", json!({}));
    theme.state_shared("current", json!("dark"), Visibility::Public).unwrap().keep();
    let me = ExtCtx::new(reg.clone(), "status", json!({}));
    me.state_private("seen", json!(0)).unwrap().keep();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut watch = None;
    let mut subscription = None;
    for call in extension_calls() {
        match call.as_str() {
            "state.get" => assert_eq!(me.state_get("seen"), Some(json!(0))),
            "state.set" => me.state_set("seen", json!(1)).unwrap(),
            "state.watch" => {
                let h = heard.clone();
                watch = Some(me.watch("theme", "current", Arc::new(move |v| h.lock().unwrap().push(v.clone()))).unwrap());
                theme.state_set("current", json!("light")).unwrap();
            }
            "state.unwatch" => {
                watch.take().expect("watched first").dispose();
                theme.state_set("current", json!("dark")).unwrap();
            }
            "events.subscribe" => {
                let mut sub = me.events().subscribe(&[orrery_ext_api::events::EventKind::State]);
                theme.state_set("current", json!("light")).unwrap();
                assert!(matches!(sub.try_next(), Some(orrery_ext_api::events::Received::Event { .. })));
                subscription = Some(sub);
            }
            // Dropping a subscription is unsubscribing.
            "events.unsubscribe" => drop(subscription.take().expect("subscribed first")),
            other => panic!("`{other}` is in context-api.json but not in the Rust native binding"),
        }
    }
    assert_eq!(heard.lock().unwrap()[..2], [json!("dark"), json!("light")]);
}
