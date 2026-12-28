//! Decision 0021 through the binary: the `agents` extension runs an agent
//! file through core's spawn — attached, the caller waits — when the model
//! calls `agents.spawn`, or when a person types the agent's command; its
//! result comes back as the folded block every client draws. `/agents` lists
//! them; `/agents create` has the agent-creator write one (decision 0023).

mod common;

use common::{args, base, home_with, orrery_in};

const REVIEWER: &str = "---\ndescription: Reviews a change for bugs\ntools: [builtin.read, builtin.bash(readonly)]\n---\nYou are a code reviewer.\n";

/// A home with `[extensions.agents]` declared and one agent file in the user
/// layer: the file alone is the setup (decision 0003).
fn agents_home() -> tempfile::TempDir {
    let home = home_with("[extensions.agents]\n");
    let agents = home.path().join(".orrery/agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(agents.join("code-reviewer.md"), REVIEWER).unwrap();
    home
}

/// A pass that calls `agents.spawn` with `input`.
fn calling(dir: &std::path::Path, input: &serde_json::Value) -> String {
    let path = dir.join("spawn.jsonl");
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    std::fs::write(
        &path,
        format!(
            "{{\"t\":\"started\",\"id\":\"msg_spawn\"}}\n\
             {{\"t\":\"tool-use-start\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e1\",\"name\":\"agents.spawn\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e1\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e1\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    path.display().to_string()
}

/// The agent's own pass: what it found.
fn reviewing(dir: &std::path::Path) -> String {
    let path = dir.join("review.jsonl");
    std::fs::write(
        &path,
        "{\"t\":\"started\",\"id\":\"msg_review\"}\n\
         {\"t\":\"text-delta\",\"text\":\"Two findings: the retry never backs off.\"}\n\
         {\"t\":\"done\",\"stop\":\"end-turn\"}\n",
    )
    .unwrap();
    path.display().to_string()
}

/// `orrery` down a pipe with a home of its own and `lines` on stdin.
fn piped_in(home: &std::path::Path, args: &[String], lines: &str) -> std::process::Output {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(lines.as_bytes())
        .expect("writable");
    child.wait_with_output().expect("it finishes")
}

/// Non-interactive: the main agent calls `agents.spawn`; the agent runs as
/// `code-reviewer-1`, the main agent waits, and the result — with its block —
/// is the tool's result. The main agent then answers. The agent starts from a
/// brief (decision 0026): one model call before its own, the second pass here.
#[test]
fn the_main_agent_runs_an_agent_attached_and_gets_its_result() {
    let home = agents_home();
    let dir = common::workspace();
    let first = calling(
        dir.path(),
        &serde_json::json!({ "name": "code-reviewer", "task": "review the diff" }),
    );
    let review = reviewing(dir.path());
    let base = base(
        dir.path(),
        &[&first, "text-turn.jsonl", &review, "text-turn.jsonl"],
    );
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "review my code", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("[code-reviewer-1 done]"),
        "the result names the agent: {text}"
    );
    assert!(
        text.contains("Two findings: the retry never backs off."),
        "its text: {text}"
    );
    assert!(
        text.contains("orrery.agent-result"),
        "with the block to draw: {text}"
    );
}

/// The agent works longer than a tool call may: the call ends, main is told the
/// agent goes on, and its report reaches main before the program ends.
#[test]
fn an_agent_that_outlives_its_call_still_reports() {
    let home = agents_home();
    let config = home.path().join(".orrery/config.toml");
    let mut set = std::fs::read_to_string(&config).unwrap();
    set.push_str("\n[budget]\ntoolTimeoutMs = 500\n");
    std::fs::write(&config, set).unwrap();
    let dir = common::workspace();
    let first = calling(
        dir.path(),
        &serde_json::json!({ "name": "code-reviewer", "task": "review the diff", "context": "fork" }),
    );
    let review = reviewing(dir.path());
    let slow = std::fs::read_to_string(&review).unwrap().replace(
        r#"{"t":"text-delta","#,
        r#"{"delay_ms":12000,"t":"text-delta","#,
    );
    std::fs::write(&review, slow).unwrap();
    let base = base(
        dir.path(),
        &[&first, &review, "text-turn.jsonl", "text-turn.jsonl"],
    );
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "review my code", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    let all = format!("{text}\n{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{all}");
    assert!(
        !text.contains("[code-reviewer-1 done]"),
        "the call was cut: {all}"
    );
    let store = orrery_harness::features::open_store(&dir.path().join(".orrery")).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let main = rt.block_on(async {
        let session = store.list_sessions().await.unwrap()[0].session;
        let root = store.open(session).await.unwrap().root;
        format!("{:?}", store.turns(root).await.unwrap())
    });
    assert_eq!(
        main.matches("[code-reviewer-1 goes on in the background]")
            .count(),
        1,
        "{main}"
    );
    assert_eq!(
        main.matches("[code-reviewer-1 finished").count(),
        1,
        "{main}"
    );
    assert!(
        main.contains("Two findings: the retry never backs off."),
        "{main}"
    );
}

/// An unknown agent is refused, naming the ones there are.
#[test]
fn an_unknown_agent_is_refused_naming_the_ones_there_are() {
    let home = agents_home();
    let dir = common::workspace();
    let first = calling(
        dir.path(),
        &serde_json::json!({ "name": "writer", "task": "x" }),
    );
    let base = base(dir.path(), &[&first, "text-turn.jsonl"]);
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "write it", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("writer") && text.contains("code-reviewer"),
        "{text}"
    );
}

/// A person's command, down a pipe: `/code-reviewer <task>` runs the agent
/// attached to the main thread — a run is opened for it — and its block is
/// drawn.
#[test]
fn a_persons_command_runs_the_agent_attached_to_the_main_thread() {
    let home = agents_home();
    let dir = common::workspace();
    let review = reviewing(dir.path());
    let base = base(dir.path(), &[&review]);
    let out = piped_in(home.path(), &base, "/code-reviewer review the diff\n");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("orrery.agent-result"), "the block: {text}");
    assert!(text.contains("Two findings"), "what it found: {text}");
    let text = String::from_utf8_lossy(
        &piped_in(home.path(), &base, "/agents run code-reviewer the tests\n").stdout,
    )
    .into_owned();
    assert!(
        text.contains("orrery.agent-result"),
        "`/agents run` reaches it too: {text}"
    );
}

/// `ext show agents` and `/agents` list what the file declared; `/agents
/// create` given everything at once writes a file that is an agent.
#[test]
fn agents_are_listed_and_created_from_the_file_alone() {
    let home = agents_home();
    let dir = common::workspace();
    let out = orrery_in(
        home.path(),
        &args(&common::quiet(dir.path()), &["ext", "show", "agents"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for want in [
        "code-reviewer",
        "/code-reviewer",
        "/agents",
        "/agents create",
        "/agents run",
    ] {
        assert!(text.contains(want), "missing `{want}`:\n{text}");
    }

    let base = base(dir.path(), &["text-turn.jsonl"]);
    let text =
        String::from_utf8_lossy(&piped_in(home.path(), &base, "/agents\n").stdout).into_owned();
    assert!(
        text.contains("code-reviewer") && text.contains("builtin.bash(readonly)"),
        "{text}"
    );

    let line = "/agents create {\"name\":\"doc-writer\",\"description\":\"Writes docs\",\"system_prompt\":\"You write docs.\"}\n";
    let out = piped_in(home.path(), &base, line);
    let text = String::from_utf8_lossy(&out.stdout);
    let path = home.path().join(".orrery/agents/doc-writer.md");
    assert!(path.exists(), "written: {text}");
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(
        written.contains("description: Writes docs") && written.contains("You write docs."),
        "{written}"
    );
    let text =
        String::from_utf8_lossy(&piped_in(home.path(), &base, "/agents\n").stdout).into_owned();
    assert!(
        text.contains("doc-writer"),
        "the next session has it: {text}"
    );
}

/// One model pass: `calls` (tool name, input) in order, or a closing `text`.
fn pass(
    dir: &std::path::Path,
    file: &str,
    calls: &[(&str, serde_json::Value)],
    text: Option<&str>,
) -> String {
    let path = dir.join(file);
    let mut out = format!(
        "{{\"t\":\"started\",\"id\":\"msg_{}\"}}\n",
        file.trim_end_matches(".jsonl")
    );
    for (i, (name, input)) in calls.iter().enumerate() {
        let call = format!("0192f3a0-0000-7000-8000-0000000000{:02x}", 0xa0 + i);
        let fragment = serde_json::to_string(&input.to_string()).unwrap();
        out.push_str(&format!(
            "{{\"t\":\"tool-use-start\",\"call\":\"{call}\",\"name\":\"{name}\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"{call}\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"{call}\"}}\n"
        ));
    }
    match text {
        Some(t) => out.push_str(&format!(
            "{{\"t\":\"text-delta\",\"text\":{}}}\n{{\"t\":\"done\",\"stop\":\"end-turn\"}}\n",
            serde_json::to_string(t).unwrap()
        )),
        None => out.push_str("{\"t\":\"done\",\"stop\":\"tool-use\"}\n"),
    }
    std::fs::write(&path, out).unwrap();
    path.display().to_string()
}

/// A whole agent file, as the agent-creator writes it: a header and a real
/// system prompt.
const MYCODE: &str = "---\nname: mycode-reviewer\ndescription: Reviews this project's changes for bugs. Use after code changes.\ntools: [builtin.read, builtin.grep, builtin.bash(readonly)]\n---\nYou review code changes in this project.\n\n## How you work\n1. Read the diff.\n2. Check each change.\n\n## Output\nFindings, most severe first.\n";

/// Decision 0023, down a pipe: `/agents create mycode-reviewer` runs the
/// agent-creator — the only model here — which saves the whole file with
/// `agents.write`; its report is drawn as the agent-result block.
#[test]
fn the_agent_creator_writes_a_whole_agent_file() {
    let home = agents_home();
    let dir = common::workspace();
    let write = pass(
        dir.path(),
        "write.jsonl",
        &[(
            "agents.write",
            serde_json::json!({ "name": "mycode-reviewer", "where": "user", "content": MYCODE }),
        )],
        None,
    );
    let report = pass(
        dir.path(),
        "report.jsonl",
        &[],
        Some("Saved mycode-reviewer. Run it with /mycode-reviewer <task>."),
    );
    let base = base(dir.path(), &[&write, &report]);
    let out = piped_in(home.path(), &base, "/agents create mycode-reviewer\n");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let path = home.path().join(".orrery/agents/mycode-reviewer.md");
    assert_eq!(
        std::fs::read_to_string(&path).expect(&text),
        MYCODE,
        "written whole"
    );
    assert!(
        text.contains("orrery.agent-result") && text.contains("agent-creator"),
        "its block: {text}"
    );
    assert!(text.contains("/mycode-reviewer"), "how to run it: {text}");
    let listed =
        String::from_utf8_lossy(&piped_in(home.path(), &base, "/agents\n").stdout).into_owned();
    assert!(
        listed.contains("mycode-reviewer"),
        "the next session has it: {listed}"
    );
}

/// A file that would not load is refused with the loader's own words, and
/// the agent-creator fixes it; nothing is written until it reads back.
#[test]
fn a_refused_file_goes_back_to_the_agent_creator_to_fix() {
    let home = agents_home();
    let dir = common::workspace();
    let bad = pass(
        dir.path(),
        "bad.jsonl",
        &[(
            "agents.write",
            serde_json::json!({ "name": "fixer", "where": "user", "content": "---\nname: fixer\ncolour: red\n---\nYou fix.\n" }),
        )],
        None,
    );
    let good = pass(
        dir.path(),
        "good.jsonl",
        &[(
            "agents.write",
            serde_json::json!({ "name": "fixer", "where": "user", "content": "---\nname: fixer\ndescription: Fixes things. Use when asked to fix.\n---\nYou fix.\n" }),
        )],
        None,
    );
    let report = pass(
        dir.path(),
        "report.jsonl",
        &[],
        Some("Saved fixer: /fixer <task>."),
    );
    let base = base(dir.path(), &[&bad, &good, &report]);
    let out = piped_in(home.path(), &base, "/agents create fixer\n");
    let text = String::from_utf8_lossy(&out.stdout);
    // Its own steps stay inside it: only its result reaches the pipe. The
    // refusal's words are the unit tests'; here, only the fixed file lands.
    let written =
        std::fs::read_to_string(home.path().join(".orrery/agents/fixer.md")).expect(&text);
    assert!(
        written.contains("description: Fixes things"),
        "the fixed file: {written}"
    );
}

/// The agent-creator asks "global or local?" with `agents.ask-person`: down a pipe
/// the question arrives as any question does, and the answer comes back to
/// it. `/agent create` is the same command.
#[test]
fn the_agent_creator_asks_the_person_through_the_session() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    use std::time::Duration;
    let home = agents_home();
    let dir = common::workspace();
    let ask = pass(
        dir.path(),
        "ask.jsonl",
        &[(
            "agents.ask-person",
            serde_json::json!({ "question": "Global or local?", "choices": ["global", "local"] }),
        )],
        None,
    );
    let content = MYCODE.replace("mycode-reviewer", "local-reviewer");
    let write = pass(
        dir.path(),
        "write.jsonl",
        &[(
            "agents.write",
            serde_json::json!({ "name": "local-reviewer", "where": "workspace", "content": content }),
        )],
        None,
    );
    let report = pass(
        dir.path(),
        "report.jsonl",
        &[],
        Some("Saved local-reviewer in this project."),
    );
    let base = base(dir.path(), &[&ask, &write, &report]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(&base)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary runs");
    let mut stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for l in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    writeln!(stdin, "/agent create a reviewer for this project").expect("a line");
    stdin.flush().expect("flushed");
    let mut seen = String::new();
    let mut answered = false;
    while let Ok(l) = rx.recv_timeout(Duration::from_secs(30)) {
        seen.push_str(&l);
        seen.push('\n');
        let event: serde_json::Value = serde_json::from_str(&l).unwrap_or_default();
        let id = event["delta"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|op| {
                let v = &op["value"];
                (v["status"] == "pending" && v["kind"]["t"] == "question").then(|| {
                    op["path"]
                        .as_str()
                        .unwrap_or_default()
                        .trim_start_matches("/surfaces/")
                        .to_owned()
                })
            });
        if let Some(id) = id {
            let answer =
                serde_json::json!({ "intent": { "surface": id, "value": { "choice": "local" } } });
            writeln!(stdin, "{answer}").expect("the answer");
            stdin.flush().expect("flushed");
            answered = true;
            break;
        }
    }
    drop(stdin);
    while let Ok(l) = rx.recv_timeout(Duration::from_secs(30)) {
        seen.push_str(&l);
        seen.push('\n');
    }
    let ended = (0..300).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        child.try_wait().ok().flatten().is_some()
    });
    if !ended {
        // Only ever this test's own child, by its handle.
        let _ = child.kill();
        let _ = child.wait();
        panic!("orrery did not end after stdin closed:\n{seen}");
    }
    assert!(answered, "no question came up:\n{seen}");
    assert!(seen.contains("Global or local?"), "{seen}");
    assert!(
        seen.contains("\"local\""),
        "the answer went back to it: {seen}"
    );
    assert!(
        dir.path().join(".orrery/agents/local-reviewer.md").exists(),
        "written where the person said:\n{seen}"
    );
}

/// Non-interactive: a question with nobody to answer is refused, saying
/// what to do instead, and the run ends — no hang.
#[test]
fn a_question_with_nobody_to_answer_is_refused() {
    let home = agents_home();
    let dir = common::workspace();
    let ask = pass(
        dir.path(),
        "ask.jsonl",
        &[(
            "agents.ask-person",
            serde_json::json!({ "question": "Global or local?", "choices": ["global", "local"] }),
        )],
        None,
    );
    let base = base(dir.path(), &[&ask, "text-turn.jsonl"]);
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "make me an agent", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("non-interactive") && text.contains("agents.create"),
        "says what to do: {text}"
    );
}

/// `agents.create` with explicit fields still writes directly — the path the
/// main agent takes when a person asks without the command.
#[test]
fn agents_create_with_fields_still_writes_directly() {
    let home = agents_home();
    let dir = common::workspace();
    let create = pass(
        dir.path(),
        "create.jsonl",
        &[(
            "agents.create",
            serde_json::json!({ "name": "doc-writer", "description": "Writes docs", "system_prompt": "You write docs.", "where": "workspace" }),
        )],
        None,
    );
    let base = base(dir.path(), &[&create, "text-turn.jsonl"]);
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "make a doc writer agent", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dir.path().join(".orrery/agents/doc-writer.md").exists(),
        "{text}"
    );
}

/// Decision 0031 §4, answering 0024's first question: main's thread keeps
/// only the agent's block — running, then its result. The agent's own tool
/// calls live in its view (drawn from its branch), not as calls in main's
/// stream; `orrery session show <id> --agent <agent>` prints them.
#[test]
fn an_agents_tool_calls_stay_out_of_mains_thread() {
    let home = agents_home();
    let dir = common::workspace();
    for i in 0..40 {
        std::fs::write(dir.path().join(format!("noise-{i:02}.txt")), "x").unwrap();
    }
    let look = pass(
        dir.path(),
        "look.jsonl",
        &[("builtin.glob", serde_json::json!({ "pattern": "**" }))],
        None,
    );
    let write = pass(
        dir.path(),
        "write.jsonl",
        &[(
            "agents.write",
            serde_json::json!({ "name": "mycode-reviewer", "where": "user", "content": MYCODE }),
        )],
        None,
    );
    let report = pass(
        dir.path(),
        "report.jsonl",
        &[],
        Some("Saved mycode-reviewer. Run it with /mycode-reviewer <task>."),
    );
    let base = base(dir.path(), &[&look, &write, &report]);
    let out = piped_in(home.path(), &base, "/agents create mycode-reviewer\n");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("orrery.agent-result"),
        "the result block reaches the thread: {text}"
    );
    let names: Vec<String> = text
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|e| {
            e.get("toolCallName")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    assert!(
        !names.iter().any(|n| n.contains("glob")),
        "the child's glob is in its view, not main's thread: {names:?}"
    );
    assert!(
        !names.iter().any(|n| n.contains("agents.write")),
        "nor its write: {names:?}"
    );
}

/// Decision 0023: the agent-creator's report is what the person reads — its
/// block, folded to the report's first line and opening to the whole of it:
/// the file, the description, the tools, an outline of the system prompt,
/// and how to run it.
#[test]
fn the_agent_creators_report_is_its_block() {
    let home = agents_home();
    let dir = common::workspace();
    let write = pass(
        dir.path(),
        "write.jsonl",
        &[(
            "agents.write",
            serde_json::json!({ "name": "mycode-reviewer", "where": "user", "content": MYCODE }),
        )],
        None,
    );
    let report_text = "Created `mycode-reviewer` — reviews this project's changes for bugs.\n\n\
        - **File:** `~/.orrery/agents/mycode-reviewer.md` (global)\n\
        - **Description:** Reviews this project's changes for bugs. Use after code changes.\n\
        - **Tools:** builtin.read, builtin.grep, builtin.bash(readonly)\n\
        - **System prompt:** How you work — read the diff, check each change; Output — findings, most severe first\n\
        - **Run it:** `/mycode-reviewer <task>` — from the next session";
    let report = pass(dir.path(), "report.jsonl", &[], Some(report_text));
    let base = base(dir.path(), &[&write, &report]);
    let out = piped_in(home.path(), &base, "/agents create mycode-reviewer\n");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let block = text
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|e| {
            (e.get("kind").and_then(serde_json::Value::as_str) == Some("orrery.agent-result"))
                .then(|| e["payload"]["text"].as_str().unwrap_or_default().to_owned())
        })
        // The last publish of the block: the running one before it is
        // replaced in place (decision 0025).
        .next_back()
        .unwrap_or_else(|| panic!("the creator's block: {text}"));
    assert_eq!(
        block.trim(),
        report_text,
        "the block holds the whole report"
    );
    assert!(
        block
            .lines()
            .next()
            .unwrap()
            .starts_with("Created `mycode-reviewer`"),
        "folded, its first line says what was made"
    );
}

/// Every `orrery.agent-result` block on stdout, in order, as `(surface id,
/// state)`: a replace at `/surfaces/<id>`, or a call's result surface.
fn agent_blocks(stdout: &str) -> Vec<(String, String)> {
    let block = |s: &serde_json::Value| {
        (s["kind"]["kind"] == "orrery.agent-result").then(|| {
            (
                s["id"].as_str().unwrap_or_default().to_owned(),
                s["kind"]["payload"]["state"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            )
        })
    };
    stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .flat_map(|e| match e["type"].as_str() {
            Some("STATE_DELTA") => e["delta"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|op| block(&op["value"]))
                .collect(),
            Some("TOOL_CALL_RESULT") => block(&e["metadata"]["orrery"]["outcome"]["surface"])
                .into_iter()
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// Decision 0025: an attached agent is one block from spawn to end — drawn
/// `running` under the agent's id while it works, then replaced in place by
/// its result under the same id. Both ways in: the model's call (`run -p
/// --json`) and a person's command down a pipe.
#[test]
fn an_attached_agent_is_one_block_from_spawn_to_end() {
    let home = agents_home();
    let dir = common::workspace();
    let first = calling(
        dir.path(),
        &serde_json::json!({ "name": "code-reviewer", "task": "review the diff" }),
    );
    let review = reviewing(dir.path());
    let model = base(dir.path(), &[&first, &review, "text-turn.jsonl"]);
    let out = orrery_in(
        home.path(),
        &args(&model, &["run", "-p", "review my code", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let person = base(dir.path(), &[&review]);
    let piped = String::from_utf8_lossy(
        &piped_in(home.path(), &person, "/code-reviewer review the diff\n").stdout,
    )
    .into_owned();
    for (way, out) in [("the model's call", &text), ("a person's command", &piped)] {
        let blocks = agent_blocks(out);
        assert!(
            blocks.len() >= 2,
            "{way}: drawn, then its result: {blocks:?}\n{out}"
        );
        let id = &blocks[0].0;
        assert!(
            !id.is_empty() && blocks.iter().all(|(b, _)| b == id),
            "{way}: one block, one id: {blocks:?}"
        );
        assert_eq!(blocks[0].1, "running", "{way}: running first: {blocks:?}");
        assert_eq!(
            blocks.last().unwrap().1,
            "done",
            "{way}: its result last: {blocks:?}"
        );
    }
}

/// Decision 0025: a bare command never asks in a form. One whose tool
/// requires a field it was not given is refused with its usage line, down
/// a pipe as in the TUI, and nothing runs.
#[test]
fn a_bare_command_missing_its_task_prints_its_usage() {
    let home = agents_home();
    let dir = common::workspace();
    let review = reviewing(dir.path());
    let base = base(dir.path(), &[&review]);
    let out = piped_in(home.path(), &base, "/code-reviewer\n");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("usage: /code-reviewer <task> · task: What it should do"),
        "its usage: {text}"
    );
    assert!(!text.contains("\"t\":\"form\""), "no form: {text}");
    assert!(!text.contains("orrery.agent-result"), "nothing ran: {text}");
}
