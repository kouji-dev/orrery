//! Decision 0082: per-session hides, the selector seam and core's tool search.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use common::{ext, register, scope, wide_scope};
use orrery_proto::{AgentScope, Layer, ToolDescriptor, ToolRef};
use orrery_tools::{CoreTools, DeclareAll, Hides, Registry, Selection, ToolSelector};

fn names(reg: &Registry, scope: &AgentScope) -> Vec<String> {
    reg.visible(scope).into_iter().map(|d| d.name).collect()
}

fn with_hides() -> (Registry, Arc<Hides>) {
    let hides = Arc::new(Hides::new());
    let mut reg = Registry::new().with_offer(hides.clone());
    register(&mut reg, "git", "status", Layer::Project);
    register(&mut reg, "mcp.github", "issue", Layer::Project);
    register(&mut reg, "mcp.github", "pr", Layer::Project);
    (reg, hides)
}

fn globs(g: &[&str]) -> Vec<String> {
    g.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn hide_narrows_and_show_lifts_only_own() {
    let (reg, hides) = with_hides();
    hides
        .hide(&ext("a"), &globs(&["mcp.github.*"]))
        .expect("glob");
    hides.hide(&ext("b"), &globs(&["issue"])).expect("glob");
    assert_eq!(names(&reg, &wide_scope()), vec!["status".to_owned()]);

    // `a` lifts its hide; `b`'s hide of `issue` stays.
    hides
        .show(&ext("a"), &globs(&["mcp.github.*"]))
        .expect("glob");
    assert_eq!(
        names(&reg, &wide_scope()),
        vec!["status".to_owned(), "pr".to_owned()]
    );

    // `c` hid nothing: its show lifts nothing.
    hides.show(&ext("c"), &globs(&["*"])).expect("glob");
    assert!(!names(&reg, &wide_scope()).contains(&"issue".to_owned()));
}

#[test]
fn show_never_widens_past_scope() {
    let (reg, hides) = with_hides();
    hides.hide(&ext("a"), &globs(&["*"])).expect("glob");
    hides.show(&ext("a"), &globs(&["*"])).expect("glob");
    assert_eq!(names(&reg, &scope(&["git.*"])), vec!["status".to_owned()]);
}

#[test]
fn narrower_show_after_wider_hide() {
    let (reg, hides) = with_hides();
    hides.hide(&ext("a"), &globs(&["mcp.*"])).expect("glob");
    hides
        .show(&ext("a"), &globs(&["mcp.github.pr"]))
        .expect("glob");
    assert_eq!(
        names(&reg, &wide_scope()),
        vec!["status".to_owned(), "pr".to_owned()]
    );
}

#[test]
fn bad_glob_fails_loudly() {
    let (_, hides) = with_hides();
    assert!(hides.hide(&ext("a"), &globs(&["[unclosed"])).is_err());
}

/// Declares `status`, puts the GitHub tools behind the search, and names a
/// tool the scope cannot see.
struct Split;

#[async_trait]
impl ToolSelector for Split {
    async fn select(&self, _: &AgentScope, _: &[ToolDescriptor]) -> Selection {
        Selection {
            declared: vec!["status".into(), "secret.tool".into()],
            searchable: vec!["mcp.github.issue".into(), "pr".into()],
        }
    }
}

fn with_core() -> (Registry, Arc<CoreTools>) {
    let core = Arc::new(CoreTools::new());
    let mut reg = Registry::new().with_offer(core.clone());
    CoreTools::register(&mut reg);
    register(&mut reg, "git", "status", Layer::Project);
    register(&mut reg, "mcp.github", "issue", Layer::Project);
    register(&mut reg, "mcp.github", "pr", Layer::Project);
    (reg, core)
}

#[tokio::test]
async fn declare_all_is_the_visible_set() {
    let (reg, _) = with_core();
    let offer = reg.offer(&wide_scope(), &DeclareAll).await;
    assert!(offer.searchable.is_empty());
    let declared: Vec<String> = offer.descriptors().into_iter().map(|d| d.name).collect();
    assert_eq!(declared, names(&reg, &wide_scope()));
    // Nothing searchable, so no search tool; memory and compact are unbound.
    assert_eq!(
        declared,
        vec!["status".to_owned(), "issue".to_owned(), "pr".to_owned()]
    );
}

#[tokio::test]
async fn selector_splits_and_cannot_widen() {
    let (mut reg, _) = with_core();
    register(&mut reg, "secret", "tool", Layer::Project);
    let offer = reg
        .offer(&scope(&["git.*", "mcp.github.*", "tools.*"]), &Split)
        .await;
    let declared: Vec<String> = offer.declared.iter().map(|o| o.r#ref.to_string()).collect();
    assert_eq!(
        declared,
        vec!["git.status".to_owned(), "tools.search".to_owned()]
    );
    let searchable: Vec<String> = offer
        .searchable
        .iter()
        .map(|o| o.r#ref.to_string())
        .collect();
    assert_eq!(
        searchable,
        vec!["mcp.github.issue".to_owned(), "mcp.github.pr".to_owned()]
    );
}

#[tokio::test]
async fn search_gates_calls_until_a_checkpoint() {
    let (reg, core) = with_core();
    let offer = reg.offer(&wide_scope(), &Split).await;
    core.begin_turn("test", &offer);

    let issue: ToolRef = "mcp.github.issue".parse().expect("valid");
    let pr: ToolRef = "mcp.github.pr".parse().expect("valid");
    let status: ToolRef = "git.status".parse().expect("valid");
    assert!(
        core.check("test", &status).is_ok(),
        "declared tools need no search"
    );
    let refused = core.check("test", &issue).expect_err("not found yet");
    assert!(refused.contains("tools.search"), "{refused}");

    let hits = core.search("test", "issue", 5);
    assert_eq!(hits.len(), 1);
    assert!(core.check("test", &issue).is_ok());
    assert!(
        core.check("test", &pr).is_err(),
        "only what the search found"
    );

    // A new turn keeps what was found: nothing is searched for twice
    // (decision 0118 §4).
    core.begin_turn("test", &offer);
    assert!(core.check("test", &issue).is_ok());
}

#[test]
fn memory_and_compact_offered_only_when_bound() {
    let (reg, _) = with_core();
    let all = names(&reg, &wide_scope());
    assert!(
        !all.iter()
            .any(|n| n == "save" || n == "forget" || n == "compact"),
        "{all:?}"
    );
    assert!(
        !all.iter().any(|n| n.contains("search")),
        "tools.search is offer()'s: {all:?}"
    );
}

#[test]
fn memory_aspects_follow_scope() {
    use orrery_proto::{Aspect, Capability};
    let save: ToolRef = "memory.save".parse().expect("valid");
    let search: ToolRef = "memory.search".parse().expect("valid");
    let compact: ToolRef = "context.compact".parse().expect("valid");
    assert_eq!(
        CoreTools::capability(
            &save,
            &serde_json::json!({ "text": "x", "scope": "project" })
        ),
        Some(Capability::scoped(Aspect::MemWrite, ["project"]))
    );
    assert_eq!(
        CoreTools::capability(&search, &serde_json::json!({ "query": "x" })),
        Some(Capability::all(Aspect::MemRead))
    );
    assert_eq!(
        CoreTools::capability(&compact, &serde_json::json!({})),
        None
    );
}

/// Decision 0118 §3, §4: a search answers schemas, finds by argument names too,
/// and what it found stays through later offers until a checkpoint.
#[tokio::test]
async fn what_a_search_finds_stays_until_a_checkpoint() {
    use std::collections::HashSet;
    let core = Arc::new(CoreTools::new());
    let mut reg = Registry::new();
    register(&mut reg, "mcp.github", "issue", Layer::Project);
    register(&mut reg, "mcp.github", "pr", Layer::Project);
    let scope = wide_scope();
    let offer = reg.offer(&scope, &Everything).await;
    assert_eq!(offer.searchable.len(), 2);
    core.begin_turn("test", &offer);
    let issue: ToolRef = "mcp.github.issue".parse().unwrap();
    let pr: ToolRef = "mcp.github.pr".parse().unwrap();

    let hits = core.search("test", "issue", 5);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "issue");
    assert!(hits[0].input_schema.is_object(), "a schema");
    assert_eq!(core.search("test", "github", 1).len(), 1, "the limit holds");
    assert!(core.is_found("test", &issue));

    // A later offer, as a named selector makes each turn: still found.
    core.begin_turn("test", &offer);
    assert!(core.check("test", &issue).is_ok(), "no second search");

    // A checkpoint: what was used stays declared, the rest needs a new search.
    let used: HashSet<String> = ["mcp.github.issue".to_owned()].into();
    core.checkpoint("test", &used);
    assert!(core.kept("test").contains(&issue));
    assert!(!core.is_found("test", &pr));
    assert!(core.check("test", &pr).is_err(), "a new search");
    assert!(core.check("test", &issue).is_ok(), "kept");
}

/// Everything behind the search.
struct Everything;

#[async_trait]
impl ToolSelector for Everything {
    async fn select(&self, _: &AgentScope, visible: &[ToolDescriptor]) -> Selection {
        Selection {
            declared: Vec::new(),
            searchable: visible.iter().map(|d| d.name.clone()).collect(),
        }
    }
}
