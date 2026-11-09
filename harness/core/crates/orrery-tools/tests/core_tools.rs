//! Decision 0080 §7-8: core's memory tools and `context.compact`, dispatched
//! through the seam the harness binds.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use common::wide_scope;
use orrery_proto::{CallId, Outcome, Subject, ToolRef};
use orrery_tools::{
    CallCtx, CompactRequest, CompactTool, CoreTools, MemoryHit, MemoryTools, Registry, ToolBudget,
    UnavailableHost,
};
use serde_json::json;

struct Mem;

#[async_trait]
impl MemoryTools for Mem {
    async fn save(&self, _: &CallCtx, text: String, scope: String) -> Result<String, String> {
        Ok(format!("{scope}:{text}"))
    }
    async fn search(
        &self,
        _: &CallCtx,
        query: String,
        _: Option<String>,
    ) -> Result<Vec<MemoryHit>, String> {
        Ok(vec![MemoryHit {
            id: "1".into(),
            text: query,
            scope: "project".into(),
        }])
    }
    async fn forget(&self, _: &CallCtx, _: String) -> Result<(), String> {
        Err("no such memory".into())
    }
}

struct Compact;

#[async_trait]
impl CompactTool for Compact {
    async fn compact(&self, _: &CallCtx, r: CompactRequest) -> Result<String, String> {
        Ok(format!("kept {}", r.focus.unwrap_or_default()))
    }
}

fn setup() -> (Registry, Arc<CoreTools>) {
    let core = Arc::new(CoreTools::new());
    let mut reg =
        Registry::with_host(core.host(Arc::new(UnavailableHost))).with_offer(core.clone());
    CoreTools::register(&mut reg);
    (reg, core)
}

fn ctx() -> CallCtx {
    CallCtx::new(
        CallId::new(),
        Subject::Agent,
        wide_scope(),
        ToolBudget::new(1_000, 1 << 16),
    )
}

async fn call(reg: &Registry, tool: &str, input: serde_json::Value) -> Outcome {
    let r#ref: ToolRef = tool.parse().expect("valid");
    reg.dispatch(&r#ref, input, ctx())
        .await
        .expect("dispatches")
}

#[tokio::test]
async fn bound_memory_answers_and_is_offered() {
    let (reg, core) = setup();
    core.bind_memory(Some(Arc::new(Mem)));
    let names: Vec<String> = reg
        .visible(&wide_scope())
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert!(
        names.contains(&"save".to_owned()) && names.contains(&"forget".to_owned()),
        "{names:?}"
    );

    let saved = call(
        &reg,
        "memory.save",
        json!({ "text": "t", "scope": "project" }),
    )
    .await;
    assert_eq!(
        saved,
        Outcome::Ok {
            surface: None,
            value: Some(json!({ "id": "project:t" }))
        }
    );

    let forgot = call(&reg, "memory.forget", json!({ "id": "9" })).await;
    assert!(
        matches!(forgot, Outcome::Failed { ref code, .. } if code == "memory"),
        "{forgot:?}"
    );
}

#[tokio::test]
async fn unbound_memory_fails_with_the_fix() {
    let (reg, _) = setup();
    let out = call(&reg, "memory.search", json!({ "query": "q" })).await;
    assert!(
        matches!(&out, Outcome::Failed { code, message } if code == "unbound" && message.contains("memory =")),
        "{out:?}"
    );
}

#[tokio::test]
async fn bad_scope_is_refused_at_the_boundary() {
    let (reg, core) = setup();
    core.bind_memory(Some(Arc::new(Mem)));
    let out = call(
        &reg,
        "memory.save",
        json!({ "text": "t", "scope": "galaxy" }),
    )
    .await;
    assert!(
        matches!(&out, Outcome::Failed { code, .. } if code == "invalid-input"),
        "{out:?}"
    );
}

#[tokio::test]
async fn compact_passes_its_request() {
    let (reg, core) = setup();
    core.bind_compact(Some(Arc::new(Compact)));
    let out = call(&reg, "context.compact", json!({ "focus": "paths" })).await;
    assert_eq!(
        out,
        Outcome::Ok {
            surface: None,
            value: Some(json!("kept paths"))
        }
    );
}

#[tokio::test]
async fn a_search_with_nothing_to_find_says_so() {
    let (reg, core) = setup();
    // Nothing searchable: an empty answer that says so, never an error.
    core.begin_turn("test", &orrery_tools::Offer::default());
    let out = call(&reg, "tools.search", json!({ "query": "anything" })).await;
    let Outcome::Ok {
        value: Some(value), ..
    } = out
    else {
        panic!("{out:?}");
    };
    assert_eq!(value["tools"], json!([]));
    assert!(value["note"].as_str().unwrap().contains("anything"));
}

/// Records what reached it; refuses the id `input` as the host does.
#[derive(Default)]
struct Board(parking_lot::Mutex<Vec<String>>);

impl orrery_tools::UiTools for Board {
    fn show(&self, _: &CallCtx, r: orrery_tools::ShowRequest) -> Result<(), String> {
        if r.id == "input" {
            return Err("ui.show `input`: the host's alone: show it under another id".into());
        }
        self.0.lock().push(format!("show {} {}", r.id, r.placement));
        Ok(())
    }
    fn hide(&self, _: &CallCtx, id: String) -> Result<(), String> {
        self.0.lock().push(format!("hide {id}"));
        Ok(())
    }
}

/// Decision 0088 §1, §8: `ui.show`'s schema carries the surface's own, so a
/// malformed surface is refused before the host; the result text is short.
#[tokio::test]
async fn ui_show_checks_the_surface_and_answers_briefly() {
    let (reg, core) = setup();
    let names = |reg: &Registry| {
        reg.visible(&wide_scope())
            .into_iter()
            .map(|d| d.name)
            .collect::<Vec<_>>()
    };
    assert!(
        !names(&reg).contains(&"show".to_owned()),
        "unbound: not offered"
    );
    let board = Arc::new(Board::default());
    core.bind_ui(Some(board.clone()));
    assert!(names(&reg).contains(&"show".to_owned()), "bound: offered");

    let entry = reg.entry(&"ui.show".parse().unwrap()).expect("registered");
    let schema = entry.spec.input_schema.to_string();
    for part in ["\"surface\"", "\"placement\"", "pane.left", "\"required\""] {
        assert!(schema.contains(part), "{part} missing from {schema}");
    }

    let text = json!({ "kind": { "t": "text", "value": "3 green" } });
    let shown = call(
        &reg,
        "ui.show",
        json!({ "id": "ci", "placement": "band", "surface": text }),
    )
    .await;
    assert_eq!(
        shown,
        Outcome::Ok {
            surface: None,
            value: Some(json!("shown `ci` on band"))
        }
    );

    let bad = reg
        .dispatch(
            &"ui.show".parse().unwrap(),
            json!({ "id": "ci", "placement": "sideways", "surface": text }),
            ctx(),
        )
        .await;
    assert!(
        bad.is_err() || matches!(bad, Ok(Outcome::Failed { .. })),
        "an unknown placement is refused: {bad:?}"
    );

    let refused = call(
        &reg,
        "ui.show",
        json!({ "id": "input", "placement": "band", "surface": text }),
    )
    .await;
    assert!(
        matches!(&refused, Outcome::Failed { code, message } if code == "ui" && message.contains("another id")),
        "{refused:?}"
    );

    let hidden = call(&reg, "ui.hide", json!({ "id": "ci" })).await;
    assert_eq!(
        hidden,
        Outcome::Ok {
            surface: None,
            value: Some(json!("hidden `ci`"))
        }
    );
    assert_eq!(*board.0.lock(), ["show ci band", "hide ci"]);
}

/// Decision 0092 §8 (plan 42 W2.4): `ui.show` takes a component or a
/// structure with data, and the catalog is in what `tools.search` answers.
#[tokio::test]
async fn ui_show_takes_a2ui_surfaces_and_its_search_doc_lists_the_catalog() {
    let (reg, core) = setup();
    let board = Arc::new(Board::default());
    core.bind_ui(Some(board.clone()));
    let entry = reg.entry(&"ui.show".parse().unwrap()).expect("registered");
    let doc = &entry.spec.description;
    for part in [
        "`a2ui`",
        "`declared`",
        "@path",
        "formatString",
        "List(",
        "Table(",
        "Button(",
        "TextField(",
    ] {
        assert!(doc.contains(part), "{part} missing from {doc}");
    }
    assert!(
        doc.lines().next().unwrap().len() < 200,
        "the first line stays short: {doc}"
    );

    let data = json!({ "failed": 2 });
    let shown = call(
        &reg,
        "ui.show",
        json!({ "id": "ci", "placement": "band", "declared": "ci.runs", "data": data }),
    )
    .await;
    assert_eq!(
        shown,
        Outcome::Ok {
            surface: None,
            value: Some(json!("shown `ci` on band"))
        }
    );
    let inline = json!({ "surfaceId": "t", "catalogId": orrery_proto::a2ui::CATALOG_ID,
        "components": [{ "id": "root", "component": "Text", "text": "hi" }], "dataModel": data });
    let shown = call(
        &reg,
        "ui.show",
        json!({ "id": "t", "placement": "inline", "a2ui": inline }),
    )
    .await;
    assert!(matches!(shown, Outcome::Ok { .. }), "{shown:?}");
    assert_eq!(*board.0.lock(), ["show ci band", "show t inline"]);
}
