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
    let out = orrery_in(home.path(), &args(&base, &["run", "-p", "split it", "--json"]));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("spawned sub-1, sub-2"), "{text}");
    // A sub-agent's stream is not the main agent's message: its passes are
    // not narrated into the run (decision 0008).
    // The main agent speaks three times: after the spawn, and once per
    // report as each queued report becomes a task. The two sub-agents'
    // own answers would make it five.
    let starts = text.matches("TEXT_MESSAGE_START").count();
    assert_eq!(starts, 3, "only the main agent's passes are messages: {text}");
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
    assert!(err.contains("extensions.subagents.max_children"), "names the key: {err}");
}

/// A home with the persona extension declared and one persona file in the
/// user layer (decision 0013).
fn persona_home() -> tempfile::TempDir {
    let home = home_with("[extensions.agent-personas]\n");
    let agents = home.path().join(".orrery/agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("code-reviewer.md"),
        "---\ndescription: Reviews a change for bugs\ntools: [builtin.read, builtin.bash(readonly)]\n---\nYou are a code reviewer.\n",
    )
    .unwrap();
    home
}

/// A first pass that spawns `agent`, by name.
fn spawning_as(dir: &std::path::Path, agent: &str) -> String {
    let path = dir.join("spawn-as.jsonl");
    let input = serde_json::json!({ "tasks": ["review the diff"], "agent": agent });
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    std::fs::write(
        &path,
        format!(
            "{{\"t\":\"started\",\"id\":\"msg_spawn\"}}\n\
             {{\"t\":\"tool-use-start\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d2\",\"name\":\"spawn_agents\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d2\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d2\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    path.display().to_string()
}

/// Decision 0013, non-interactive: the main agent delegates to a persona by
/// name; the child takes the persona's name.
#[test]
fn the_main_agent_delegates_to_a_persona_by_name() {
    let home = persona_home();
    let dir = common::workspace();
    let first = spawning_as(dir.path(), "code-reviewer");
    let base = base(dir.path(), &[&first, "text-turn.jsonl"]);
    let out = orrery_in(home.path(), &args(&base, &["run", "-p", "review it", "--json"]));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("spawned code-reviewer-1"), "{text}");
}

/// An unknown persona is refused, listing the ones that exist.
#[test]
fn an_unknown_persona_is_refused_listing_what_exists() {
    let home = persona_home();
    let dir = common::workspace();
    let first = spawning_as(dir.path(), "writer");
    let base = base(dir.path(), &[&first, "text-turn.jsonl"]);
    let out = orrery_in(home.path(), &args(&base, &["run", "-p", "write it", "--json"]));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("no agent `writer`; these exist: code-reviewer"), "{text}");
}

/// `ext show` lists what the extension registered, `/agents` lists the
/// personas — both from the file alone (decision 0003).
#[test]
fn ext_show_and_slash_agents_list_the_personas() {
    let home = persona_home();
    let dir = common::workspace();
    let out = orrery_in(home.path(), &args(&common::quiet(dir.path()), &["ext", "show", "agent-personas"]));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("/agents"), "{text}");

    use std::io::Write;
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(&base)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"/agents\n").unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("code-reviewer"), "{text}");
    assert!(text.contains("builtin.bash(readonly)"), "{text}");
}
