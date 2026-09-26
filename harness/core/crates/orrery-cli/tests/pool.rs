//! A flat pool through the binary (decision 0014, plan 29 step 7): a second
//! shape of multi-agent work, built on the same core API as sub-agents.

mod common;

use common::{args, base, home_with, orrery_in};

/// A first pass that maps `tasks` over the pool.
fn mapping(dir: &std::path::Path, tasks: &[&str], max_parallel: Option<u32>) -> String {
    let path = dir.join("map.jsonl");
    let mut input = serde_json::json!({ "tasks": tasks });
    if let Some(m) = max_parallel {
        input["max_parallel"] = m.into();
    }
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    std::fs::write(
        &path,
        format!(
            "{{\"t\":\"started\",\"id\":\"msg_map\"}}\n\
             {{\"t\":\"tool-use-start\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e1\",\"name\":\"pool.map\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e1\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e1\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    path.display().to_string()
}

#[test]
fn the_pool_maps_tasks_and_returns_every_report_in_order() {
    let home = home_with("[extensions.pool]\nmax_parallel = 2\n");
    let dir = common::workspace();
    let first = mapping(dir.path(), &["a", "b", "c", "d"], Some(2));
    let base = base(dir.path(), &[&first, "text-turn.jsonl"]);
    let out = orrery_in(home.path(), &args(&base, &["run", "-p", "map it", "--json"]));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    let result = text
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| v["type"] == "TOOL_CALL_RESULT")
        .expect("the map call answered");
    let content = result["content"].as_str().unwrap_or_default().to_owned();
    for (i, task) in ["a", "b", "c", "d"].iter().enumerate() {
        let agent = format!("pool-{}", i + 1);
        assert!(content.contains(&agent), "{agent} ran: {content}");
        assert!(content.contains(&format!("\\\"task\\\":\\\"{task}\\\"")) || content.contains(&format!("\"task\":\"{task}\"")), "{task}: {content}");
    }
    let order: Vec<usize> = ["pool-1", "pool-2", "pool-3", "pool-4"]
        .iter()
        .map(|a| content.find(a).expect("each is named"))
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "in the order of the tasks: {content}");
    assert!(content.contains("finished · completed"), "each report came back: {content}");
}

#[test]
fn asking_for_more_at_once_than_the_cap_stops_the_run_naming_the_key() {
    let home = home_with("[extensions.pool]\nmax_parallel = 2\n");
    let dir = common::workspace();
    let first = mapping(dir.path(), &["a", "b", "c"], Some(3));
    let base = base(dir.path(), &[&first, "text-turn.jsonl"]);
    let out = orrery_in(home.path(), &args(&base, &["run", "-p", "all at once"]));
    assert_eq!(out.status.code(), Some(3), "a cap is a ceiling: exit 3");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("extensions.pool.max_parallel"), "names the key: {err}");
}

#[test]
fn undeclared_there_is_no_pool() {
    let home = home_with("");
    let dir = common::workspace();
    let first = mapping(dir.path(), &["a"], None);
    let base = base(dir.path(), &[&first, "text-turn.jsonl"]);
    let out = orrery_in(home.path(), &args(&base, &["run", "-p", "map it", "--json"]));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("pool-1"), "nothing was spawned: {text}");
}
