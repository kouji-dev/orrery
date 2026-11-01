//! Decision 0016: the client control wire has a request for every call
//! `harness/protocol/context-api.json` lists for a client.

use orrery_proto::Request;
use serde_json::{Value, json};

#[test]
fn the_control_wire_has_every_client_call() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../protocol/context-api.json"
    ))
    .unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    for call in doc["calls"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["client"] == json!(true))
    {
        let name = call["name"].as_str().unwrap();
        let mut request = json!({ "t": name, "id": orrery_proto::ReqId::new().to_string(), "session": orrery_proto::SessionId::new().to_string() });
        match name {
            "state.watch" => {
                request["ext"] = json!("theme");
                request["key"] = json!("current");
            }
            "state.unwatch" => request["watch"] = json!(1),
            other => {
                panic!("`{other}` is in context-api.json but has no request on the control wire")
            }
        }
        serde_json::from_value::<Request>(request).unwrap_or_else(|e| panic!("`{name}`: {e}"));
    }
}
