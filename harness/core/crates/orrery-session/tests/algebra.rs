//! Task 1 · the pure algebra. No database, no async.

use orrery_proto::{MessageRole, Seq, TokenBudget, TurnId, Usage, UserInput};
use orrery_session::algebra::{self, CharsOverFour, TokenCounter};
use orrery_session::turn::{TurnKind, TurnRow};

/// A branch every row in this file belongs to.
fn rows(kinds: Vec<TurnKind>) -> Vec<TurnRow> {
    let branch = orrery_proto::BranchId::new();
    kinds
        .into_iter()
        .enumerate()
        .map(|(i, kind)| TurnRow {
            id: TurnId::new(),
            branch,
            seq: Seq(i as u64 + 1),
            kind,
            created_at: i as i64,
        })
        .collect()
}

fn user(text: &str) -> TurnKind {
    TurnKind::User {
        by: orrery_proto::Origin::Person,
        input: UserInput::text(text),
    }
}

fn assistant(text: &str) -> TurnKind {
    TurnKind::Assistant {
        by: orrery_proto::Origin::Main,
        content: vec![orrery_proto::ContentBlock::Text { text: text.into() }],
        usage: Usage::default(),
    }
}

fn unbounded() -> TokenBudget {
    TokenBudget {
        max: u64::MAX,
        reserve: 0,
    }
}

fn text_of(m: &orrery_proto::Message) -> String {
    m.content
        .iter()
        .filter_map(|b| match b {
            orrery_proto::ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

#[test]
fn materialise_is_oldest_first() {
    let rows = rows(vec![user("one"), assistant("two"), user("three")]);
    let out = algebra::materialise(&rows, None, unbounded(), &CharsOverFour);

    assert_eq!(out.messages.len(), 3, "three turns in, three messages out");
    assert_eq!(text_of(&out.messages[0]), "one");
    assert_eq!(text_of(&out.messages[1]), "two");
    assert_eq!(text_of(&out.messages[2]), "three");
    assert_eq!(out.messages[1].role, MessageRole::Assistant);
    assert!(out.elided.is_empty());
    assert_eq!(out.watermark, None);
}

#[test]
fn elision_never_drops_the_head() {
    // Five turns of 40 characters each: 10 tokens apiece under CharsOverFour.
    let body = "x".repeat(40);
    let rows = rows((1..=5).map(|i| user(&format!("{i}{body}"))).collect());
    // Room for two turns and no more.
    let budget = TokenBudget {
        max: 22,
        reserve: 0,
    };

    let out = algebra::materialise(&rows, None, budget, &CharsOverFour);

    assert_eq!(out.messages.len(), 2, "the budget fits two turns");
    assert!(
        text_of(&out.messages[0]).starts_with('1'),
        "the head is the cached prefix and is never cut"
    );
    assert!(
        text_of(&out.messages[1]).starts_with('5'),
        "the most recent turn is never elided"
    );
    assert_eq!(out.elided.len(), 3, "turns 2, 3 and 4 were taken");
    assert_eq!(
        out.elided,
        vec![rows[1].id, rows[2].id, rows[3].id],
        "elision takes from the middle, oldest first"
    );
}

#[test]
fn watermark_replaces_the_prefix() {
    let mut rows = rows(vec![
        user("one"),
        assistant("two"),
        user("three"),
        assistant("four"),
        user("five"),
    ]);
    rows.push(TurnRow {
        id: TurnId::new(),
        branch: rows[0].branch,
        seq: Seq(6),
        kind: TurnKind::Summary {
            covers: (Seq(1), Seq(3)),
            text: "the first three turns, in brief".into(),
            usage: Usage::default(),
        },
        created_at: 6,
    });

    let out = algebra::materialise(&rows, Some(Seq(3)), unbounded(), &CharsOverFour);

    assert_eq!(out.messages.len(), 3, "summary + turns 4 and 5");
    assert_eq!(text_of(&out.messages[0]), "the first three turns, in brief");
    assert_eq!(text_of(&out.messages[1]), "four");
    assert_eq!(text_of(&out.messages[2]), "five");
    assert_eq!(out.watermark, Some(Seq(3)));
    // The rows themselves are untouched: compaction wrote, it did not mutate.
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0].seq, Seq(1));
}

/// A fork stored by an older version numbers its rows from 1 again. Rows stay in
/// ancestry order, and a mark from above such a fork reaches nothing below it.
#[test]
fn a_mark_is_not_inherited_past_a_fork_numbered_from_one() {
    let summary = TurnKind::Summary {
        covers: (Seq(1), Seq(2)),
        text: "s".into(),
        usage: Usage::default(),
    };
    let root = rows(vec![user("a"), user("b"), summary, user("c")]);
    let old = rows(vec![user("d"), user("e")]);
    let mut new = rows(vec![user("f")]);
    new[0].seq = Seq(3);
    let (old_branch, new_branch) = (old[0].branch, new[0].branch);

    // A fork with no row yet will number on, so it inherits.
    assert_eq!(
        algebra::effective_mark(&root, old_branch, None),
        Some(Seq(2))
    );
    let mut all = [root, old].concat();
    assert_eq!(algebra::effective_mark(&all, old_branch, None), None);
    all.extend(new);
    assert_eq!(algebra::effective_mark(&all, new_branch, None), None);
    assert_eq!(
        algebra::effective_mark(&all, new_branch, Some(Seq(1))),
        Some(Seq(1))
    );

    let out = algebra::materialise(&all, None, unbounded(), &CharsOverFour);
    let texts: Vec<String> = out.messages.iter().map(text_of).collect();
    assert_eq!(texts, ["a", "b", "s", "c", "d", "e", "f"]);
}

#[test]
fn the_most_recent_turn_survives_any_budget() {
    let rows = rows(vec![user(&"a".repeat(400)), user(&"b".repeat(400))]);
    let out = algebra::materialise(
        &rows,
        None,
        TokenBudget { max: 1, reserve: 0 },
        &CharsOverFour,
    );
    assert_eq!(out.messages.len(), 1);
    assert!(text_of(&out.messages[0]).starts_with('b'));
}

#[test]
fn chars_over_four_counts_something() {
    let m = orrery_proto::Message::text(MessageRole::User, "x".repeat(40));
    assert_eq!(CharsOverFour.count(std::slice::from_ref(&m)), 10);
}

#[test]
fn a_turn_stored_before_0076_reads_as_person_and_main() {
    use orrery_proto::Origin;
    let user: TurnKind =
        serde_json::from_value(serde_json::json!({"t": "user", "input": {"text": "hi"}})).unwrap();
    assert!(
        matches!(
            user,
            TurnKind::User {
                by: Origin::Person,
                ..
            }
        ),
        "{user:?}"
    );
    let assistant: TurnKind = serde_json::from_value(serde_json::json!({
        "t": "assistant", "content": [], "usage": Usage::default(),
    }))
    .unwrap();
    assert!(
        matches!(
            assistant,
            TurnKind::Assistant {
                by: Origin::Main,
                ..
            }
        ),
        "{assistant:?}"
    );

    // And a new one keeps its origin through a round trip.
    let by = Origin::Extension {
        id: "git".into(),
        via: orrery_proto::Via::Input,
    };
    let sent = TurnKind::User {
        by: by.clone(),
        input: UserInput::text("from git"),
    };
    let back: TurnKind = serde_json::from_value(serde_json::to_value(&sent).unwrap()).unwrap();
    assert_eq!(back, sent);
}

#[test]
fn materialise_shows_the_model_an_ext_message() {
    let rows = rows(vec![
        user("one"),
        TurnKind::ExtMessage {
            ext: "git".into(),
            text: "on branch main".into(),
        },
        assistant("two"),
    ]);
    let out = algebra::materialise(&rows, None, unbounded(), &CharsOverFour);
    assert_eq!(out.messages.len(), 3);
    assert_eq!(out.messages[1].role, MessageRole::User);
    assert!(text_of(&out.messages[1]).contains("on branch main"));
}

#[test]
fn ext_call_and_context_edit_never_reach_the_model() {
    use orrery_session::EntryKind;
    let call = EntryKind::ExtCall {
        ext: "git".into(),
        via: orrery_proto::Via::Model,
        prompt: serde_json::json!("p"),
        answer: serde_json::json!("a"),
        usage: Usage::default(),
        call: None,
        turn: Some(TurnId::new()),
    };
    let edit = EntryKind::ContextEdit {
        turn: TurnId::new(),
        pass: 1,
        edits: serde_json::json!([]),
    };
    let message = EntryKind::ExtMessage {
        ext: "git".into(),
        text: "t".into(),
        shown: serde_json::Value::Null,
    };
    assert!(!call.model_visible());
    assert!(!edit.model_visible());
    assert!(message.model_visible());
}

/// A result saved late (repaired on resume, after more turns) is read back
/// right after its call, or the provider refuses every later request.
#[test]
fn a_late_tool_result_is_read_back_beside_its_call() {
    use orrery_proto::{CallId, ContentBlock, ExtId, Outcome, ToolRef};
    let (a, b) = (CallId::new(), CallId::new());
    let result = |call| TurnKind::ToolResult {
        call,
        r#ref: ToolRef {
            ext: ExtId::new("builtin").unwrap(),
            name: "read".into(),
        },
        outcome: Outcome::Failed {
            code: "interrupted".into(),
            message: String::new(),
        },
    };
    let asked = TurnKind::Assistant {
        by: orrery_proto::Origin::Main,
        content: vec![
            ContentBlock::ToolUse {
                call: a,
                name: "read".into(),
                input: serde_json::json!({}),
            },
            ContentBlock::ToolUse {
                call: b,
                name: "read".into(),
                input: serde_json::json!({}),
            },
        ],
        usage: Usage::default(),
    };
    let rows = rows(vec![user("go"), asked, result(a), user("later"), result(b)]);
    let out = algebra::materialise(&rows, None, unbounded(), &CharsOverFour);
    let calls: Vec<Option<CallId>> = out
        .messages
        .iter()
        .map(|m| match m.content.first() {
            Some(ContentBlock::ToolResult { call, .. }) => Some(*call),
            _ => None,
        })
        .collect();
    assert_eq!(calls, vec![None, None, Some(a), Some(b), None]);
    assert_eq!(text_of(&out.messages[4]), "later");
}
