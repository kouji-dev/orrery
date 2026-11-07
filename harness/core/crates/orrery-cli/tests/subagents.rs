//! Sub-agents through the binary (decisions 0009, 0010, 0011): the main agent
//! calls the sub-agent extension's tool, the children run and report back,
//! and a request above the configured cap stops the run naming the key.

mod common;

use common::{args, base, home_with, orrery_in};

/// A first pass that asks for two sub-agents.
fn spawning(dir: &std::path::Path, tasks: &[&str], max: Option<u32>) -> String {
    let path = dir.join("spawn.jsonl");
    let mut input = serde_json::json!({ "tasks": tasks });
    if let Some(m) = max {
        input["max_agents"] = m.into();
    }
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    std::fs::write(
        &path,
        format!(
            "{{\"t\":\"started\",\"id\":\"msg_spawn\"}}\n\
             {{\"t\":\"tool-use-start\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\",\"name\":\"spawn_agents\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    path.display().to_string()
}

#[test]
fn the_main_agent_splits_work_and_hears_back() {
    let home = home_with("");
    let dir = common::workspace();
    let first = spawning(dir.path(), &["count the crates", "read the README"], None);
    let base = base(dir.path(), &[&first, "text-turn.jsonl"]);
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "split it", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("spawned sub-1, sub-2"), "{text}");
    // A sub-agent's stream is not the main agent's message: its passes are
    // not narrated into the run (decision 0008).
    // The main agent speaks after the spawn, then once per report, or once
    // for both when they finish together and arrive in one turn. The two
    // sub-agents' own answers would make it four or five.
    let starts = text.matches("TEXT_MESSAGE_START").count();
    assert!(
        (2..=3).contains(&starts),
        "only the main agent's passes are messages ({starts}): {text}"
    );
}

/// Plan 32 B (decision 0026), non-interactive: a sub-agent starts from a
/// brief its creator's model wrote with `briefPrompt` from the config file —
/// the file alone sets it (decision 0003). The brief is recorded with the
/// spawn, it is the sub-agent's first input before its task, and it is never
/// narrated as the main agent's message.
#[test]
fn a_sub_agent_starts_from_the_brief_its_creator_wrote() {
    let home = home_with(
        "[extensions.subagents]\nbriefPrompt = \"Brief it: task, files, what not to touch.\"\n",
    );
    let dir = common::workspace();
    let first = spawning(dir.path(), &["add a due date"], None);
    let brief = "You own src/todo.rs. Do not touch the CSS. Report what changed.";
    let briefing = dir.path().join("brief.jsonl");
    std::fs::write(
        &briefing,
        format!(
            "{{\"t\":\"started\",\"id\":\"msg_brief\"}}\n\
             {{\"t\":\"text-delta\",\"text\":\"{brief}\"}}\n\
             {{\"t\":\"usage\",\"usage\":{{\"input_tokens\":100,\"output_tokens\":12,\"cache_hits\":0}}}}\n\
             {{\"t\":\"done\",\"stop\":\"end-turn\"}}\n"
        ),
    )
    .unwrap();
    let briefing = briefing.display().to_string();
    let base = base(dir.path(), &[&first, &briefing, "text-turn.jsonl"]);
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "split it", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("spawned sub-1"), "{text}");
    // After the spawn, and once for the report: the brief is not a message.
    assert_eq!(text.matches("TEXT_MESSAGE_START").count(), 2, "{text}");

    let store =
        orrery_harness::features::open_store(&dir.path().join(".orrery")).expect("the store");
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let (recorded, first_input) = rt.block_on(async {
        let session = store.list_sessions().await.unwrap()[0].session;
        let entries = store.entries(session, None).await.unwrap();
        let branch = entries
            .iter()
            .find_map(|e| match &e.kind {
                orrery_session::EntryKind::AgentSpawned { id, branch, .. } if id == "sub-1" => {
                    Some(*branch)
                }
                _ => None,
            })
            .expect("agent.spawned for sub-1");
        // Recorded when it starts, its brief written (decision 0034 §1).
        let recorded = entries
            .iter()
            .find_map(|e| match &e.kind {
                orrery_session::EntryKind::AgentBriefed { id, brief, .. } if id == "sub-1" => {
                    Some(brief.clone())
                }
                _ => None,
            })
            .expect("agent.briefed for sub-1");
        let turns = store.turns(branch).await.unwrap();
        let first_input = turns.iter().find_map(|t| match &t.kind {
            orrery_session::TurnKind::User { input, .. } => Some(input.text.clone()),
            _ => None,
        });
        (recorded, first_input)
    });
    assert_eq!(
        recorded.as_deref(),
        Some(brief),
        "agent.briefed records the brief"
    );
    assert_eq!(
        first_input.as_deref(),
        Some(format!("{brief}\n\n## Your task\n\nadd a due date").as_str()),
        "the brief, then the task, on a branch of its own"
    );
}

#[test]
fn asking_for_more_than_the_cap_stops_the_run_naming_the_key() {
    let home = home_with("[extensions.subagents]\nmax_children = 1\n");
    let dir = common::workspace();
    let first = spawning(dir.path(), &["a", "b"], Some(2));
    let base = base(dir.path(), &[&first, "text-turn.jsonl"]);
    let out = orrery_in(home.path(), &args(&base, &["run", "-p", "use two agents"]));
    assert_eq!(out.status.code(), Some(3), "a cap is a ceiling: exit 3");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("asked for 2, the limit is 1"), "{err}");
    assert!(
        err.contains("extensions.subagents.max_children"),
        "names the key: {err}"
    );
}

/// Plan 35 A (decision 0034), non-interactive: three tasks in one call, and
/// every pass after the spawn is the thinking-only answer of session
/// `01a0e974` — so every brief comes back empty, whichever order main and
/// the briefs take the passes in. The call still starts all three (one
/// `started` entry each, `ok`), each brief is asked for twice and no more,
/// each agent starts from its task and says why it had no brief, and every
/// empty answer is in the audit log with its stop reason and token counts.
#[test]
fn three_empty_briefs_cost_no_agent() {
    let home = home_with("");
    let dir = common::workspace();
    let first = spawning(
        dir.path(),
        &["pick a colour", "tell the time", "write fibonacci"],
        None,
    );
    let empty = dir.path().join("thinking-only.jsonl");
    std::fs::write(
        &empty,
        "{\"t\":\"started\",\"id\":\"msg_think\"}\n\
         {\"t\":\"thinking-delta\",\"text\":\"The brief should name the task.\"}\n\
         {\"t\":\"usage\",\"usage\":{\"input_tokens\":678,\"output_tokens\":1292,\"cache_hits\":0}}\n\
         {\"t\":\"done\",\"stop\":\"end-turn\"}\n",
    )
    .unwrap();
    let empty = empty.display().to_string();
    let base = base(dir.path(), &[&first, &empty]);
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "three sub-agents", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for (n, id) in ["sub-1", "sub-2", "sub-3"].iter().enumerate() {
        assert!(
            text.contains(&format!("{}. started {id}", n + 1)),
            "{id}: {text}"
        );
    }
    assert!(
        !text.contains("of 3") && !text.contains("refused"),
        "no spawn failed: {text}"
    );

    let mut audit = String::new();
    for entry in std::fs::read_dir(dir.path().join(".orrery/audit")).expect("an audit directory") {
        audit.push_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap_or_default());
    }
    let briefs: Vec<serde_json::Value> = audit
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["t"] == "agent.brief")
        .collect();
    assert_eq!(briefs.len(), 6, "two tries for each of three: {audit}");
    for b in &briefs {
        assert_eq!(b["result"], "empty", "{b}");
        assert_eq!(b["stop"], "end-turn", "{b}");
        assert_eq!(b["output_tokens"], 1292, "{b}");
        assert_eq!(b["thinking_tokens"], 1292, "{b}");
    }

    // Each started from its task alone, and its report says why.
    let store =
        orrery_harness::features::open_store(&dir.path().join(".orrery")).expect("the store");
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let (spawned, reports) = rt.block_on(async {
        let session = store.list_sessions().await.unwrap()[0].session;
        let entries = store.entries(session, None).await.unwrap();
        let spawned: Vec<(String, Option<String>, Option<String>)> = entries
            .iter()
            .filter_map(|e| match &e.kind {
                orrery_session::EntryKind::AgentBriefed {
                    id, brief, note, ..
                } => Some((id.clone(), brief.clone(), note.clone())),
                _ => None,
            })
            .collect();
        let root = store.open(session).await.unwrap().root;
        let reports: Vec<String> = store
            .turns(root)
            .await
            .unwrap()
            .into_iter()
            .filter_map(|t| match t.kind {
                orrery_session::TurnKind::User { input, .. }
                    if input.text.contains(" finished") =>
                {
                    Some(input.text)
                }
                _ => None,
            })
            .collect();
        (spawned, reports)
    });
    assert_eq!(spawned.len(), 3, "{spawned:?}");
    assert!(
        spawned.iter().all(|(_, brief, note)| brief.is_none()
            && note.as_deref().is_some_and(|n| n.starts_with("no brief: "))),
        "each starts from its task, recorded with why: {spawned:?}"
    );
    let reports = reports.join("\n");
    assert_eq!(
        reports
            .matches("no brief: the model wrote an empty brief")
            .count(),
        3,
        "{reports}"
    );
}
