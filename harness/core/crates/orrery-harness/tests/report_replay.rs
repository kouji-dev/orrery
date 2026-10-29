//! Plan 33 part C (decision 0030): session `01a0e778`, replayed with the
//! fixture provider.
//!
//! On 2026-09-28 the person asked for "a sub agent that finds the top 3 dirs".
//! Main spawned `dir-finder-1` and waited; the child worked until its turn
//! budget ran out; `wait_for` answered `dir-finder-1 idle`, the report
//! (`out of budget (Turns)`, nothing it had found) sat in main's queue until
//! the run ended, and main — seeing nothing — spawned two more.
//!
//! The same shape now: one spawn, a budget stop, and main's wait returns what
//! the child found so far. Main answers from it and spawns nothing more; the
//! report is not delivered to main a second time from its queue.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use orrery_ext_provider_fixture::FixtureProvider;
use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{ContentBlock, Message, RunStop, UserInput};
use orrery_session::{EntryKind, TurnKind};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

const FOUND: &str = "Largest so far: AppData (41 GB), .cargo (12 GB); still measuring scoop.";
const ANSWER: &str = "dir-finder-1 ran out of turns; from what it found: AppData, then .cargo.";

fn stream(dir: &Path, name: &str, lines: &[String]) -> FixtureProvider {
    let path = dir.join(name);
    std::fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
    FixtureProvider::load(&path).unwrap()
}

fn tool_call(
    dir: &Path,
    name: &str,
    text: Option<&str>,
    tool: &str,
    input: &serde_json::Value,
) -> FixtureProvider {
    let call = "0192f3a0-0000-7000-8000-00000000e001";
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    let mut lines = vec![r#"{"t":"started","id":"msg"}"#.to_owned()];
    if let Some(text) = text {
        lines.push(format!(
            r#"{{"t":"text-delta","text":{}}}"#,
            serde_json::to_string(text).unwrap()
        ));
    }
    lines.extend([
        format!(r#"{{"t":"tool-use-start","call":"{call}","name":"{tool}"}}"#),
        format!(r#"{{"t":"tool-use-delta","call":"{call}","json_fragment":{fragment}}}"#),
        format!(r#"{{"t":"tool-use-end","call":"{call}"}}"#),
        r#"{"t":"usage","usage":{"input_tokens":100,"output_tokens":10,"cache_hits":0}}"#
            .to_owned(),
        r#"{"t":"done","stop":"tool-use"}"#.to_owned(),
    ]);
    stream(dir, name, &lines)
}

fn text(dir: &Path, name: &str, text: &str) -> FixtureProvider {
    stream(
        dir,
        name,
        &[
            r#"{"t":"started","id":"msg"}"#.to_owned(),
            format!(
                r#"{{"t":"text-delta","text":{}}}"#,
                serde_json::to_string(text).unwrap()
            ),
            r#"{"t":"usage","usage":{"input_tokens":100,"output_tokens":10,"cache_hits":0}}"#
                .to_owned(),
            r#"{"t":"done","stop":"end-turn"}"#.to_owned(),
        ],
    )
}

fn texts(messages: &[Message]) -> String {
    let mut out = String::new();
    for m in messages {
        for b in &m.content {
            match b {
                ContentBlock::Text { text } => out.push_str(text),
                ContentBlock::ToolResult { outcome, .. } => out.push_str(&format!("{outcome:?}")),
                _ => {}
            }
            out.push('\n');
        }
    }
    out
}

/// Answers by who is asking: the brief call, the child (whose first input
/// holds `## Your task`), or main — by how many tool results it has seen.
struct Session01a0e778 {
    spawn: FixtureProvider,
    wait: FixtureProvider,
    answer: FixtureProvider,
    brief: FixtureProvider,
    child: FixtureProvider,
    child_passes: AtomicUsize,
    /// What main was shown on its pass after the wait.
    main_saw: Mutex<Vec<String>>,
}

impl orrery_provider::Provider for Session01a0e778 {
    fn id(&self) -> &str {
        "fixture"
    }

    fn capabilities(&self) -> &orrery_provider::Capabilities {
        self.answer.capabilities()
    }

    fn stream(
        &self,
        req: orrery_provider::ModelRequest,
        cancel: CancellationToken,
    ) -> futures_util::stream::BoxStream<
        'static,
        Result<orrery_provider::ModelEvent, orrery_provider::ProviderError>,
    > {
        let seen = texts(&req.messages);
        if req.tools.is_empty() && seen.contains("Write the brief for a new agent") {
            return self.brief.stream(req, cancel);
        }
        if seen.contains("## Your task") {
            self.child_passes.fetch_add(1, Ordering::SeqCst);
            return self.child.stream(req, cancel);
        }
        let results = req
            .messages
            .iter()
            .flat_map(|m| m.content.iter())
            .filter(|b| matches!(b, ContentBlock::ToolResult { .. }))
            .count();
        match results {
            0 => self.spawn.stream(req, cancel),
            1 => self.wait.stream(req, cancel),
            _ => {
                self.main_saw.lock().push(seen);
                self.answer.stream(req, cancel)
            }
        }
    }

    fn counter(&self) -> Arc<dyn orrery_provider::TokenCounter> {
        self.answer.counter()
    }

    fn auth(&self) -> Arc<dyn orrery_provider::ProviderAuth> {
        self.answer.auth()
    }
}

#[test]
fn session_01a0e778_one_spawn_a_budget_stop_and_main_gets_what_it_found() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let task =
        "Find the top 3 largest directories in the current working directory and report them.";
    let provider = Arc::new(Session01a0e778 {
        spawn: tool_call(
            d,
            "spawn.jsonl",
            None,
            "spawn_agents",
            &serde_json::json!({ "name": "dir-finder", "tasks": [task] }),
        ),
        wait: tool_call(
            d,
            "wait.jsonl",
            None,
            "wait_for",
            &serde_json::json!({ "agents": ["dir-finder-1"] }),
        ),
        answer: text(d, "answer.jsonl", ANSWER),
        brief: text(
            d,
            "brief.jsonl",
            "Find the three largest folders here. Read only. Report names and sizes.",
        ),
        child: tool_call(
            d,
            "child.jsonl",
            Some(FOUND),
            "list_agents",
            &serde_json::json!({}),
        ),
        child_passes: AtomicUsize::new(0),
        main_saw: Mutex::new(Vec::new()),
    });
    let mut config = ResolvedConfig::fixture(d, Vec::<PathBuf>::new());
    config.state_dir = d.join(".state");
    config.provider = orrery_harness::ProviderChoice::Custom(provider.clone());
    let h = Arc::new(Harness::build(config).expect("builds"));

    let stop = h
        .block_on(async {
            tokio::time::timeout(
                std::time::Duration::from_secs(60),
                h.run(
                    UserInput::text(
                        "can you run a sub agent that find top 3 dirs in the current ?",
                    ),
                    CancellationToken::new(),
                ),
            )
            .await
        })
        .expect("the run ends")
        .expect("a stop");
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");

    // One spawn, which stopped on its budget: the sub-agent default.
    let entries: Vec<EntryKind> = h
        .block_on(async {
            h.recorder().flush().await;
            h.store().entries(h.session(), None).await
        })
        .unwrap()
        .into_iter()
        .map(|e| e.kind)
        .collect();
    let spawned: Vec<&String> = entries
        .iter()
        .filter_map(|e| match e {
            EntryKind::AgentSpawned { id, .. } => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(spawned, ["dir-finder-1"], "main does not spawn it again");
    let child_turns = provider.child_passes.load(Ordering::SeqCst);
    assert!(
        child_turns >= 2,
        "the child worked until its budget stopped it: {child_turns} passes"
    );

    // Main's wait returned the budget stop and what the child found so far.
    let rows = h
        .block_on(async {
            let root = h.store().open(h.session()).await.unwrap().root;
            h.store().turns(root).await
        })
        .unwrap();
    let wait_result = rows
        .iter()
        .find_map(|r| match &r.kind {
            TurnKind::ToolResult { r#ref, outcome, .. } if r#ref.name == "wait_for" => {
                Some(format!("{outcome:?}"))
            }
            _ => None,
        })
        .expect("main's wait_for settled");
    assert!(wait_result.contains("budget-stop"), "{wait_result}");
    assert!(
        wait_result.contains(&format!("{child_turns} turns")),
        "which budget: {wait_result}"
    );
    assert!(wait_result.contains(FOUND), "found so far: {wait_result}");
    assert!(
        !wait_result.contains("idle\""),
        "not a word per child: {wait_result}"
    );

    // Main's next pass saw it, and answered from it.
    let saw = provider.main_saw.lock().clone();
    assert_eq!(
        saw.len(),
        1,
        "main answered once, then its run completed: {saw:?}"
    );
    assert!(saw[0].contains(FOUND), "{}", saw[0]);

    // The report was handed over by the wait, not delivered again as a
    // queued task: no `[dir-finder-1 finished …]` input on main's thread.
    let requeued = rows.iter().any(|r| {
        matches!(&r.kind, TurnKind::User { input, .. } if input.text.contains("[dir-finder-1 finished"))
    });
    assert!(!requeued, "delivered twice");
    let left: usize = entries
        .iter()
        .filter(|e| matches!(e, EntryKind::InboxSent { agent, .. } if agent == "main"))
        .count();
    let claimed: usize = entries
        .iter()
        .filter_map(|e| match e {
            EntryKind::InboxClaimed { agent, ids } if agent == "main" => Some(ids.len()),
            _ => None,
        })
        .sum();
    assert_eq!(
        left, claimed,
        "every input to main was claimed: the report was withdrawn"
    );
}
