//! Decision 0088 §2: the `ui(<placement>)` rule kind, parsed and decided.

mod common;

use common::Workspace;
use orrery_policy::engine::no_rule;
use orrery_policy::{Decision, PendingCall, PolicyBuilder, PolicyEngine, Verdict, parse};
use orrery_proto::{Aspect, Layer, Placement, Subject};

fn engine(ws: &Workspace, text: &str) -> PolicyEngine {
    let rules = PolicyBuilder::new(ws.root())
        .layer_toml(text, "config.toml", Layer::User, false)
        .unwrap()
        .build()
        .unwrap();
    PolicyEngine::new(rules)
}

/// The text of the rule a decision was made by, or `None` for the default.
fn rule_text(engine: &PolicyEngine, decision: &Decision) -> Option<String> {
    engine.rules().rule(decision.rule()).map(|r| r.text.clone())
}

#[test]
fn ui_terms_parse_as_placements_and_star() {
    for text in [
        "ui(pane.right)",
        "ui(band)",
        "ui(*)",
        "ui(inline)",
        "ui(hidden)",
    ] {
        let (aspect, _) = parse::rule(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(aspect, Aspect::Ui, "{text}");
    }
    let (_, selector) = parse::rule("ui(pane.left)").unwrap();
    assert_eq!(selector.primary.as_deref(), Some("pane.left"));
}

#[test]
fn an_unknown_placement_is_refused_at_parse_and_names_the_valid_ones() {
    for text in ["ui(pane)", "ui(pane.*)", "ui(sidebar)", "ui(Band)"] {
        let said = parse::rule(text).expect_err(text).to_string();
        assert!(said.contains("is not a placement"), "{said}");
        for name in [
            "inline",
            "footer",
            "band",
            "pane.left",
            "pane.right",
            "hidden",
        ] {
            assert!(said.contains(name), "{text}: missing `{name}` in {said}");
        }
    }
}

#[test]
fn a_bad_placement_in_a_config_file_names_the_file() {
    let text = "[permissions]\ndeny = [\"ui(pain.right)\"]\n";
    let said = PolicyBuilder::new(".")
        .layer_toml(text, "config.toml", Layer::User, false)
        .expect_err("refused")
        .to_string();
    assert!(
        said.contains("config.toml") && said.contains("pain.right"),
        "{said}"
    );
}

#[test]
fn a_placement_with_no_rule_is_allowed() {
    let ws = Workspace::new();
    let engine = engine(&ws, "");
    for placement in Placement::ALL {
        let decision = engine.check_placement(placement, &Subject::Agent);
        assert_eq!(decision.verdict(), Verdict::Allow, "{placement}");
        assert_eq!(
            decision.rule(),
            no_rule(),
            "{placement}: no rule decided it"
        );
    }
}

#[test]
fn an_allow_rule_names_the_rule_that_decided() {
    let ws = Workspace::new();
    let engine = engine(&ws, "[permissions]\nallow = [\"ui(*)\"]\n");
    let decision = engine.check_placement(Placement::PaneRight, &Subject::Agent);
    assert_eq!(decision.verdict(), Verdict::Allow);
    assert_eq!(rule_text(&engine, &decision).as_deref(), Some("ui(*)"));
}

#[test]
fn deny_wins_over_an_allow_for_the_same_placement_only() {
    let ws = Workspace::new();
    let engine = engine(
        &ws,
        "[permissions]\ndeny = [\"ui(pane.right)\"]\nallow = [\"ui(*)\"]\n",
    );
    let denied = engine.check_placement(Placement::PaneRight, &Subject::Agent);
    assert_eq!(denied.verdict(), Verdict::Deny);
    assert_eq!(
        rule_text(&engine, &denied).as_deref(),
        Some("ui(pane.right)")
    );

    let allowed = engine.check_placement(Placement::Band, &Subject::Agent);
    assert_eq!(allowed.verdict(), Verdict::Allow);
    assert_eq!(rule_text(&engine, &allowed).as_deref(), Some("ui(*)"));
}

#[test]
fn an_ask_rule_asks() {
    let ws = Workspace::new();
    let engine = engine(&ws, "[permissions]\nask = [\"ui(band)\"]\n");
    let decision = engine.check_placement(Placement::Band, &Subject::Agent);
    assert_eq!(decision.verdict(), Verdict::Ask);
    assert_eq!(rule_text(&engine, &decision).as_deref(), Some("ui(band)"));
}

#[test]
fn an_extension_is_denied_its_own_placement_and_no_one_else() {
    let ws = Workspace::new();
    let engine = engine(
        &ws,
        "[permissions.\"ext:ci-watch\"]\ndeny = [\"ui(pane.left)\"]\n",
    );
    let ext: Subject = "ext:ci-watch".parse().unwrap();
    let other: Subject = "ext:other".parse().unwrap();

    let denied = engine.check_placement(Placement::PaneLeft, &ext);
    assert_eq!(denied.verdict(), Verdict::Deny);
    assert_eq!(
        rule_text(&engine, &denied).as_deref(),
        Some("ui(pane.left)")
    );

    assert_eq!(
        engine.check_placement(Placement::PaneRight, &ext).verdict(),
        Verdict::Allow,
        "only the named placement is denied"
    );
    assert_eq!(
        engine
            .check_placement(Placement::PaneLeft, &other)
            .verdict(),
        Verdict::Allow,
        "another extension is not"
    );
}

#[test]
fn explain_says_a_placement_is_allowed_by_default() {
    let ws = Workspace::new();
    let engine = engine(&ws, "");
    let explained = engine.explain(&PendingCall::new(Aspect::Ui, "band"), &Subject::Agent);
    assert_eq!(explained.verdict, Verdict::Allow);
    assert!(
        explained.reason.contains("allowed by default"),
        "{}",
        explained.reason
    );
}
