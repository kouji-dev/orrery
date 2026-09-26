//! Plan 27, step 6: a session closed mid-run is continued whole (decision
//! 0011 §4). The log is seeded the way a process that died mid-run leaves it:
//! a run with no end, one agent working, one idle, input still waiting, a
//! tool call cut off before its result, an extension's state.

use std::path::{Path, PathBuf};

use orrery_harness::resume::{CONTINUE_NOTE, SessionChoice};
use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{
    BranchId, CallId, ContentBlock, Grant, Outcome, RunStop, TokenBudget, Usage, UserInput,
};
use orrery_session::{CharsOverFour, EntryKind, NewTurn, TurnKind};
use tokio_util::sync::CancellationToken;

fn stream(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams")
        .join(name)
}

fn config(dir: &Path, session: SessionChoice) -> ResolvedConfig {
    let mut config = ResolvedConfig::fixture(dir, vec![stream("text-turn.jsonl")]);
    config.session = session;
    config
        .extension_params
        .insert("theme".to_owned(), serde_json::json!({}));
    config
}

fn spawned(id: &str, branch: BranchId) -> EntryKind {
    EntryKind::AgentSpawned {
        id: id.to_owned(),
        parent: "main".to_owned(),
        branch,
        task: format!("{id}'s task"),
        tools: vec!["*".to_owned()],
        depth: 1,
        grant: Grant::nothing(),
        budget: None,
        limits: [0, 0, 4, 32],
    }
}

fn status(id: &str, s: &str) -> EntryKind {
    EntryKind::AgentStatus {
        id: id.to_owned(),
        status: s.to_owned(),
        availability: "open".to_owned(),
        reason: None,
    }
}

/// Leave the store as a process that died mid-run would.
fn seed(dir: &Path) -> (orrery_proto::SessionId, BranchId, BranchId, CallId) {
    let first = Harness::build(config(dir, SessionChoice::New)).expect("builds");
    let store = first.store().clone();
    let (session, main) = (first.session(), first.branch());
    let call = CallId::new();
    let (sub1, sub2) = first.block_on(async {
        let lease = store.lease(main).await.unwrap();
        store
            .append(
                &lease,
                NewTurn::new(TurnKind::User {
                    input: UserInput::text("split the work"),
                }),
            )
            .await
            .unwrap();
        let cut = store
            .append(
                &lease,
                NewTurn::new(TurnKind::Assistant {
                    content: vec![
                        ContentBlock::Text {
                            text: "Splitting it in two.".into(),
                        },
                        ContentBlock::ToolUse {
                            call,
                            name: "builtin.read".into(),
                            input: serde_json::json!({ "path": "Cargo.toml" }),
                        },
                    ],
                    usage: Usage::default(),
                }),
            )
            .await
            .unwrap();
        drop(lease);
        let sub1 = store.branch(cut, "sub-1").await.unwrap();
        let sub2 = store.branch(cut, "sub-2").await.unwrap();
        {
            let lease = store.lease(sub1).await.unwrap();
            store
                .append(
                    &lease,
                    NewTurn::new(TurnKind::User {
                        input: UserInput::text("sub-1's task"),
                    }),
                )
                .await
                .unwrap();
        }
        for kind in [
            EntryKind::RunStart {
                run: "r1".into(),
                input: "split the work".into(),
            },
            spawned("sub-1", sub1),
            status("sub-1", "busy"),
            spawned("sub-2", sub2),
            status("sub-2", "idle"),
            EntryKind::InboxSent {
                agent: "main".into(),
                id: 3,
                target: "queue".into(),
                text: "then update the CHANGELOG".into(),
                source: "person".into(),
            },
            EntryKind::ExtState {
                ext: "theme".into(),
                key: "current".into(),
                value: serde_json::json!("dark"),
            },
        ] {
            store.record(session, kind).await.unwrap();
        }
        (sub1, sub2)
    });
    let _ = sub2;
    drop(first);
    (session, main, sub1, call)
}

#[test]
fn a_run_cut_off_mid_way_continues_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (session, main, sub1, call) = seed(dir.path());

    let again = Harness::build(config(dir.path(), SessionChoice::Continue)).expect("resumes");
    assert_eq!(again.session(), session, "the same session, not a new one");
    assert!(again.resumed());
    assert_eq!(again.interrupted().as_deref(), Some("split the work"));
    assert_eq!(again.repaired(), 1, "the cut tool call is closed");
    assert_eq!(
        again
            .offers()
            .state_read(&orrery_ext_api::offer::Caller::Person, "theme", "current")
            .unwrap(),
        serde_json::json!("dark"),
        "extension state comes back"
    );

    let store = again.store().clone();
    let rows = again.block_on(store.turns(main)).unwrap();
    let closed = rows.iter().find_map(|r| match &r.kind {
        TurnKind::ToolResult { call: c, outcome, .. } if *c == call => Some(outcome.clone()),
        _ => None,
    });
    match closed {
        Some(Outcome::Failed { code, message }) => {
            assert_eq!(code, "interrupted");
            assert!(message.contains("not re-run"), "{message}");
        }
        other => panic!("the cut call is answered as interrupted: {other:?}"),
    }

    let stop = again
        .block_on(again.run(
            UserInput::text("Continue where you left off."),
            CancellationToken::new(),
        ))
        .unwrap();
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");

    let child = again.block_on(store.turns(sub1)).unwrap();
    assert!(
        child.iter().any(|r| matches!(&r.kind, TurnKind::User { input } if input.text.contains(CONTINUE_NOTE))),
        "the working agent was told it was resumed"
    );
    let text = again
        .block_on(store.materialise(
            main,
            TokenBudget {
                max: 1_000_000,
                reserve: 0,
            },
            &CharsOverFour,
        ))
        .unwrap()
        .messages
        .iter()
        .flat_map(|m| m.content.iter())
        .filter_map(|b| match b {
            ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("[sub-1 finished"), "it reported back: {text}");
    assert!(text.contains("then update the CHANGELOG"), "waiting input was delivered: {text}");

    let agents = again.agents().list();
    let sub2 = agents.iter().find(|a| a.id == "sub-2");
    assert!(sub2.is_none() || !again.agents().is_busy("sub-2"), "an idle agent stays idle");

    // The continued run left its own record.
    let log = again.block_on(store.entries(session, None)).unwrap();
    assert!(log.iter().any(|e| matches!(&e.kind, EntryKind::SessionStart { resumed: true, .. })));
    assert!(log.iter().any(|e| matches!(&e.kind, EntryKind::RunStop { stop, .. } if stop == "completed")));
}

#[test]
fn a_session_open_in_a_live_process_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let first = Harness::build(config(dir.path(), SessionChoice::New)).expect("builds");
    let session = first.session();
    let store = first.store().clone();
    // A live process that is not this one holds it.
    let mut child = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "ping -n 30 127.0.0.1 > NUL"])
            .spawn()
            .unwrap()
    } else {
        std::process::Command::new("sleep").arg("30").spawn().unwrap()
    };
    first.block_on(store.release(session)).unwrap();
    first
        .block_on(store.claim(
            session,
            orrery_session::Holder {
                pid: child.id(),
                kind: "serve".into(),
                endpoint: None,
            },
        ))
        .unwrap();
    drop(first);
    let err = Harness::build(config(dir.path(), SessionChoice::Resume(session.to_string()[..8].to_owned())))
        .expect_err("refused while another process has it");
    let text = err.to_string();
    assert!(text.contains(&format!("pid {}", child.id())), "{text}");
    child.kill().unwrap();
    let _ = child.wait();
}
