//! Plan 49, end to end: the real binary, the real provider and tool processes,
//! and a stub on this machine in place of the model. Each test reads what the
//! stub was sent, because what the model receives is the whole subject.
//!
//! **Nothing here leaves the machine,** and no model runs.

mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use common::{PROVIDER_KEYS, home_with, shipped};
use serde_json::{Value, json};

/// A tool the stub calls once, the first time a request offers it.
#[derive(Clone)]
struct Call {
    tool: String,
    args: Value,
}

struct Stub {
    url: String,
    seen: Arc<Mutex<Vec<Value>>>,
    script: Arc<Mutex<Vec<Call>>>,
}

impl Stub {
    /// Every chat request, as JSON.
    fn requests(&self) -> Vec<Value> {
        self.seen.lock().unwrap().clone()
    }

    /// The first request's `system` text.
    fn first_system(&self) -> String {
        system_of(&self.requests()[0])
    }

    /// Call this tool on the next request that offers it.
    fn will_call(&self, tool: &str, args: Value) {
        self.script.lock().unwrap().push(Call {
            tool: tool.to_owned(),
            args,
        });
    }
}

fn system_of(request: &Value) -> String {
    request["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["role"] == "system")
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn chunk(delta: Value, finish: Option<&str>) -> String {
    let mut c = json!({
        "id": "m", "object": "chat.completion.chunk", "created": 1, "model": "stub",
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    });
    if finish.is_some() {
        c["usage"] = json!({ "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 });
    }
    format!("data: {c}\n\n")
}

/// A stub of an OpenAI-compatible endpoint, on a thread, forever.
fn stub() -> Stub {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}/v1", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script: Arc<Mutex<Vec<Call>>> = Arc::new(Mutex::new(Vec::new()));
    let (log, plan) = (Arc::clone(&seen), Arc::clone(&script));
    std::thread::spawn(move || {
        for sock in listener.incoming() {
            let Ok(mut sock) = sock else { return };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match sock.read(&mut byte) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => head.push(byte[0]),
                }
            }
            let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
            let line = head.lines().next().unwrap_or_default().to_owned();
            let length: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "))
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(0);
            let mut body = vec![0u8; length];
            let _ = sock.read_exact(&mut body);
            if line.starts_with("get") {
                let answer = r#"{"object":"list","data":[{"id":"stub","object":"model"}]}"#;
                let _ = sock.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                        answer.len()
                    )
                    .as_bytes(),
                );
                continue;
            }
            let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            log.lock().unwrap().push(request.clone());
            let offered = request["tools"].as_array().cloned().unwrap_or_default();
            let last_is_input = request["messages"]
                .as_array()
                .and_then(|m| m.last())
                .is_some_and(|m| m["role"] == "user");
            let call = {
                let mut plan = plan.lock().unwrap();
                let next = plan.first().cloned().filter(|c| {
                    last_is_input
                        && offered.iter().any(|t| {
                            t["function"]["name"].as_str().is_some_and(|n| {
                                n == c.tool || n.ends_with(&format!("_{}", c.tool))
                            })
                        })
                });
                if next.is_some() {
                    plan.remove(0);
                }
                next
            };
            let mut out = String::new();
            match call {
                Some(call) => {
                    let name = offered
                        .iter()
                        .filter_map(|t| t["function"]["name"].as_str())
                        .find(|n| *n == call.tool || n.ends_with(&format!("_{}", call.tool)))
                        .unwrap_or_default()
                        .to_owned();
                    out.push_str(&chunk(
                        json!({ "role": "assistant", "tool_calls": [{
                            "index": 0, "id": "c1", "type": "function",
                            "function": { "name": name, "arguments": call.args.to_string() },
                        }] }),
                        None,
                    ));
                    out.push_str(&chunk(json!({}), Some("tool_calls")));
                }
                None => {
                    out.push_str(&chunk(
                        json!({ "role": "assistant", "content": "done" }),
                        None,
                    ));
                    out.push_str(&chunk(json!({}), Some("stop")));
                }
            }
            out.push_str("data: [DONE]\n\n");
            let _ = sock.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}",
                    out.len()
                )
                .as_bytes(),
            );
        }
    });
    Stub { url, seen, script }
}

/// A project: a temporary folder holding a repository, its home beside it, and
/// a stub. Runs start wherever the test says.
struct Project {
    _base: tempfile::TempDir,
    root: PathBuf,
    home: tempfile::TempDir,
    stub: Stub,
}

impl Project {
    fn new(config: &str) -> Self {
        let base = tempfile::tempdir().expect("a folder");
        // Without the `\\?\` a Windows canonical path starts with.
        let canonical = std::fs::canonicalize(base.path()).unwrap();
        let shown = canonical.display().to_string();
        let root = PathBuf::from(shown.trim_start_matches(r"\\?\")).join("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        Self {
            _base: base,
            root,
            home: home_with(config),
            stub: stub(),
        }
    }

    fn write(&self, path: &str, text: &str) -> PathBuf {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    fn skill(&self, dir: &str, name: &str, body: &str) {
        self.write(
            &format!("{dir}/{name}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: What {name} does\n---\n{body}\n"),
        );
    }

    fn orrery(&self, cwd: &Path, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_orrery"));
        for var in PROVIDER_KEYS {
            command.env_remove(var);
        }
        command
            .args(args)
            .current_dir(cwd)
            .env("ORRERY_SHIPPED_DIR", shipped())
            .env("COLUMNS", "100")
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("ProgramData", self.home.path().join("ProgramData"))
            .env_remove("ORRERY_HOME")
            .stdin(Stdio::null())
            .output()
            .expect("the orrery binary runs")
    }

    fn trust(&self) {
        let out = self.orrery(&self.root, &["trust", "grant"]);
        assert!(out.status.success(), "{}", stderr(&out));
    }

    fn provider(&self) -> String {
        format!("openai-compat:stub@{}", self.stub.url)
    }

    fn run(&self, cwd: &Path, prompt: &str) -> Output {
        self.orrery(
            cwd,
            &[
                "--provider",
                &self.provider(),
                "--json",
                "run",
                "-p",
                prompt,
            ],
        )
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

impl Project {
    /// The newest session's id.
    fn session(&self) -> String {
        let out = self.orrery(&self.root, &["--json", "session", "list"]);
        stdout(&out)
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find_map(|v| v["session"].as_str().map(str::to_owned))
            .unwrap_or_else(|| panic!("no session in {}", stdout(&out)))
    }
}

// ------------------------------------------------- 0116 · instructions ---

#[test]
fn a_projects_instructions_reach_the_model_in_order_from_a_subfolder() {
    let p = Project::new("");
    p.write("AGENTS.md", "from the root");
    p.write("CLAUDE.md", "not this one");
    p.write("sub/deep/AGENTS.md", "from deep");
    std::fs::write(p.home.path().join(".orrery/AGENTS.md"), "from the person").unwrap();
    p.trust();
    let deep = p.root.join("sub").join("deep");

    let out = p.run(&deep, "hi");
    assert!(out.status.success(), "{}", stderr(&out));
    let system = p.stub.first_system();
    let at = |s: &str| system.find(s).unwrap_or_else(|| panic!("{s} in {system}"));
    assert!(at("from the person") < at("from the root"));
    assert!(at("from the root") < at("from deep"));
    assert!(!system.contains("not this one"), "one file per folder");
    assert!(
        system.contains(&format!("Working folder: {}", deep.display())),
        "{system}"
    );
    assert!(
        system.contains(&format!("Project root: {}", p.root.display())),
        "{system}"
    );
    assert!(system.contains("Git repository: yes"), "{system}");

    // One `.orrery`, at the root: not a second one here.
    assert!(p.root.join(".orrery/sessions.db").exists());
    assert!(!deep.join(".orrery").exists());
}

#[test]
fn an_untrusted_project_keeps_its_instructions_and_skills_to_itself() {
    let p = Project::new("");
    p.write("AGENTS.md", "SECRET PROJECT TEXT");
    p.skill(".orrery/skills", "theirs", "body");
    let out = p.run(&p.root, "hi");
    assert!(out.status.success(), "{}", stderr(&out));
    let system = p.stub.first_system();
    assert!(!system.contains("SECRET PROJECT TEXT"), "{system}");
    assert!(!system.contains("theirs"), "{system}");
}

#[test]
fn no_files_add_nothing_and_an_empty_list_reads_none() {
    let p = Project::new("[instructions]\nfiles = []\n");
    p.write("AGENTS.md", "IGNORED");
    p.trust();
    assert!(p.run(&p.root, "hi").status.success());
    assert!(!p.stub.first_system().contains("IGNORED"));
}

#[test]
fn the_prompt_can_be_replaced_or_added_to_by_key_and_by_flag() {
    let p = Project::new(
        "systemPrompt = \"BASE FROM THE KEY\"\nsystemPromptAppend = \"ADDED BY THE KEY\"\n",
    );
    let out = p.run(&p.root, "hi");
    assert!(out.status.success(), "{}", stderr(&out));
    let system = p.stub.first_system();
    assert!(system.contains("BASE FROM THE KEY"), "{system}");
    assert!(system.contains("ADDED BY THE KEY"), "{system}");
    assert!(!system.contains("You are Orrery"), "{system}");

    let flagged = p.orrery(
        &p.root,
        &[
            "--provider",
            &p.provider(),
            "--system-prompt",
            "BASE FROM THE FLAG",
            "--append-system-prompt",
            "ADDED BY THE FLAG",
            "run",
            "-p",
            "hi",
        ],
    );
    assert!(flagged.status.success(), "{}", stderr(&flagged));
    let system = system_of(p.stub.requests().last().unwrap());
    assert!(system.contains("BASE FROM THE FLAG"), "{system}");
    assert!(system.contains("ADDED BY THE FLAG"), "{system}");
    assert!(!system.contains("BASE FROM THE KEY"), "a flag beats a file");
}

#[test]
fn the_default_base_says_how_to_work_and_the_tool_list_is_not_in_it() {
    let p = Project::new("");
    assert!(p.run(&p.root, "hi").status.success());
    let requests = p.stub.requests();
    let system = system_of(&requests[0]);
    assert!(system.contains("You are Orrery"), "{system}");
    assert!(system.contains("Operating system:"), "{system}");
    assert!(
        !system.contains("# Tools\n"),
        "the list goes out once: {system}"
    );
    assert!(
        requests[0]["tools"]
            .as_array()
            .is_some_and(|t| !t.is_empty()),
        "it is in the request's tools"
    );
    let date = requests[0]["messages"].to_string();
    assert!(
        date.contains("Today's date is"),
        "in the log, not the top: {date}"
    );
    assert!(!system.contains("Today's date"), "{system}");
}

#[test]
fn a_share_outside_zero_to_one_names_the_file_and_the_line() {
    let p = Project::new("[tools]\nclearAt = 7\n");
    let out = p.run(&p.root, "hi");
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    let said = stderr(&out);
    assert!(said.contains("config.toml:2"), "{said}");
    assert!(said.contains("tools.clearAt"), "{said}");
    assert!(said.contains("0.1"), "{said}");
}

#[test]
fn a_relative_path_starts_from_the_working_folder() {
    let p = Project::new("");
    p.write("sub/note.txt", "the note in sub");
    p.write("note.txt", "the note at the root");
    p.trust();
    p.stub.will_call("read", json!({ "path": "note.txt" }));
    let out = p.run(&p.root.join("sub"), "read it");
    assert!(out.status.success(), "{}", stderr(&out));
    let sent = p.stub.requests().last().unwrap().to_string();
    assert!(sent.contains("the note in sub"), "{sent}");
}

#[test]
fn a_folders_file_is_appended_when_the_model_works_there() {
    let p = Project::new("");
    p.write("AGENTS.md", "root rules");
    p.write("src/AGENTS.md", "src rules");
    p.write("src/a.txt", "contents");
    p.trust();
    p.stub.will_call("read", json!({ "path": "src/a.txt" }));
    let out = p.run(&p.root, "read it");
    assert!(out.status.success(), "{}", stderr(&out));
    let requests = p.stub.requests();
    assert!(
        !requests[0].to_string().contains("src rules"),
        "not until it works there"
    );
    let after = requests.last().unwrap();
    assert!(after.to_string().contains("src rules"), "{after}");
    assert!(!system_of(&requests[0]).contains("src rules"));
}

// ------------------------------------------------------ 0117 · skills ---

#[test]
fn a_project_with_only_a_skills_folder_has_its_skills_as_an_index() {
    let p = Project::new("");
    p.skill(".orrery/skills", "review", "SECRET BODY OF THE SKILL");
    p.skill(".agents/skills", "shared", "another body");
    p.trust();

    let list = p.orrery(&p.root, &["--json", "skills", "list"]);
    let rows = stdout(&list);
    assert!(
        rows.contains("\"review\""),
        "no config file is needed: {rows}"
    );
    assert!(rows.contains("\"shared\""), "{rows}");

    assert!(p.run(&p.root, "hi").status.success());
    let system = p.stub.first_system();
    assert!(system.contains("review: What review does"), "{system}");
    assert!(system.contains("shared: What shared does"), "{system}");
    assert!(system.contains("SKILL.md"), "the path: {system}");
    assert!(!system.contains("SECRET BODY"), "no body: {system}");
    let tools = p.stub.requests()[0]["tools"].to_string();
    assert!(tools.contains("skill"), "the load tool is offered: {tools}");
}

#[test]
fn with_no_skills_there_is_no_section_and_no_load_tool() {
    let p = Project::new("");
    assert!(p.run(&p.root, "hi").status.success());
    assert!(!p.stub.first_system().contains("# Skills"));
    let tools = p.stub.requests()[0]["tools"].to_string();
    assert!(
        !tools.contains("skill_load") && !tools.contains("skill.load"),
        "{tools}"
    );
}

#[test]
fn loading_a_skill_appends_its_body_and_its_folder() {
    let p = Project::new("");
    p.skill(".orrery/skills", "review", "THE BODY OF THE SKILL");
    p.trust();
    p.stub.will_call("load", json!({ "name": "review" }));
    let out = p.run(&p.root, "review this");
    assert!(out.status.success(), "{}", stderr(&out));
    let requests = p.stub.requests();
    assert!(!requests[0].to_string().contains("THE BODY OF THE SKILL"));
    let after = requests.last().unwrap();
    let sent = after["messages"].to_string();
    assert!(sent.contains("THE BODY OF THE SKILL"), "{sent}");
    assert!(sent.contains("review"), "{sent}");
    assert_eq!(
        system_of(&requests[0]),
        system_of(after),
        "the top does not move for a load"
    );
}

#[test]
fn a_skill_hidden_from_the_model_stays_out_of_the_index() {
    let p = Project::new("");
    p.write(
        ".orrery/skills/deploy/SKILL.md",
        "---\nname: deploy\ndescription: Release steps\ndisable-model-invocation: true\n---\nsteps\n",
    );
    p.trust();
    assert!(p.run(&p.root, "hi").status.success());
    assert!(!p.stub.first_system().contains("deploy"));
}

#[test]
fn a_skill_scoped_elsewhere_is_refused_naming_the_scope() {
    let p =
        Project::new("[skills.only]\nscope = [\"reviewer\"]\n[skills.mine]\nscope = [\"main\"]\n");
    p.skill(".orrery/skills", "only", "body");
    p.skill(".orrery/skills", "mine", "mine");
    p.trust();
    p.stub.will_call("load", json!({ "name": "only" }));
    assert!(p.run(&p.root, "go").status.success());
    assert!(!p.stub.first_system().contains("only:"));
    let sent = p.stub.requests().last().unwrap()["messages"].to_string();
    assert!(sent.contains("reviewer"), "{sent}");
}

// ------------------------------------------------- 0119 · tool output ---

#[test]
fn a_large_output_is_cut_for_the_model_and_kept_in_a_file_until_the_session_goes() {
    let p = Project::new("[windows.\"stub\"]\ntokens = 16000\n");
    p.write("big.txt", &"line of the big file\n".repeat(10_000));
    p.trust();
    // A read sizes its own page, so it is never cut: a search is.
    p.stub.will_call(
        "grep",
        json!({ "pattern": "big file", "path": "big.txt", "max_matches": 1000 }),
    );
    let out = p.run(&p.root, "search it");
    assert!(out.status.success(), "{}", stderr(&out));
    let session = p.session();
    let requests = p.stub.requests();
    let sent = requests.last().unwrap()["messages"].to_string();
    assert!(sent.len() < 16_000 * 4, "{}", sent.len());
    assert!(
        sent.contains("the limit is 1600"),
        "{}",
        &sent[..200.min(sent.len())]
    );
    let output = p.root.join(".orrery/output").join(&session);
    let files: Vec<_> = std::fs::read_dir(&output)
        .expect("the folder")
        .flatten()
        .collect();
    assert_eq!(files.len(), 1);
    assert_eq!(
        std::fs::read_to_string(files[0].path())
            .unwrap()
            .matches("line of the big file")
            .count(),
        1_000,
        "it holds all of it"
    );

    let rm = p.orrery(&p.root, &["session", "rm", &session, "--yes"]);
    assert!(rm.status.success(), "{}", stderr(&rm));
    assert!(!output.exists(), "removed with its session");
}

#[test]
fn a_context_that_cannot_fit_stops_with_what_fills_it_and_exit_3() {
    let p = Project::new("[windows.\"stub\"]\ntokens = 4000\n");
    for name in ["one", "two", "three"] {
        p.write(
            &format!(".orrery/skills/{name}/SKILL.md"),
            &format!(
                "---\nname: {name}\ndescription: {}\n---\nbody\n",
                "words ".repeat(50)
            ),
        );
    }
    p.write("AGENTS.md", &"rules ".repeat(4_000));
    p.trust();
    let huge = "words ".repeat(5_000);
    let out = p.orrery(&p.root, &["--provider", &p.provider(), "run", "-p", &huge]);
    assert_eq!(out.status.code(), Some(3), "{}", stderr(&out));
    let said = stderr(&out);
    assert!(said.contains("does not fit"), "{said}");
    assert!(said.contains("holds 4000 tokens"), "{said}");
    assert!(said.contains("orrery context"), "{said}");
    assert!(!said.contains("maxTokens"), "the wrong fix is gone: {said}");
}

// -------------------------------------------- 0120 · compaction by a person ---

#[test]
fn a_script_can_compact_with_a_prompt_and_read_what_fills_the_window() {
    let p = Project::new("");
    p.trust();
    let first = p.run(&p.root, "the first thing");
    assert!(first.status.success(), "{}", stderr(&first));
    let session = p.session();
    let second = p.orrery(
        &p.root,
        &[
            "--provider",
            &p.provider(),
            "--resume",
            &session,
            "run",
            "-p",
            "the second thing",
        ],
    );
    assert!(second.status.success(), "{}", stderr(&second));

    let report = p.orrery(
        &p.root,
        &["--provider", &p.provider(), "--json", "context", &session],
    );
    assert!(report.status.success(), "{}", stderr(&report));
    let report: Value = serde_json::from_str(stdout(&report).lines().last().unwrap()).unwrap();
    assert_eq!(report["session"], session.as_str());
    assert!(report["parts"].to_string().contains("messages"), "{report}");

    let before = p.stub.requests().len();
    let compact = p.orrery(
        &p.root,
        &[
            "--provider",
            &p.provider(),
            "--json",
            "session",
            "compact",
            &session,
            "--keep",
            "1",
            "--prompt",
            "keep the first thing; from now on touch only src",
        ],
    );
    assert!(compact.status.success(), "{}", stderr(&compact));
    let said: Value = serde_json::from_str(stdout(&compact).lines().last().unwrap()).unwrap();
    assert_eq!(said["compacted"], true, "{said}");
    assert_eq!(said["turns"], 1, "{said}");
    let requests = p.stub.requests();
    assert_eq!(requests.len(), before + 1, "one call: the summariser");
    let summariser = requests.last().unwrap();
    assert!(
        system_of(summariser).contains("keep the first thing"),
        "it steers the summary"
    );
    assert!(
        summariser["messages"]
            .to_string()
            .contains("the first thing")
    );
    assert!(
        !summariser["messages"]
            .to_string()
            .contains("the second thing"),
        "the kept turn"
    );
    assert!(
        summariser["tools"].is_null() || summariser["tools"].as_array().is_some_and(Vec::is_empty)
    );

    // The view starts from the summary, and the original turns stay in the store.
    let show = p.orrery(&p.root, &["session", "show", &session]);
    assert!(
        stdout(&show).contains("compacted up to"),
        "{}",
        stdout(&show)
    );
    let store: Vec<u8> = ["sessions.db", "sessions.db-wal"]
        .iter()
        .filter_map(|f| std::fs::read(p.root.join(".orrery").join(f)).ok())
        .flatten()
        .collect();
    assert!(
        store.windows(15).any(|w| w == b"the first thing"),
        "the originals are kept"
    );
}

#[test]
fn compacting_a_fresh_session_says_there_is_nothing_to_compact() {
    let p = Project::new("");
    let first = p.orrery(
        &p.root,
        &[
            "--provider",
            &p.provider(),
            "--json",
            "session",
            "compact",
            "not-a-session",
        ],
    );
    assert!(!first.status.success());
    assert!(!stderr(&first).is_empty());
    assert!(p.run(&p.root, "one").status.success());
    let session = p.session();
    let compacted = p.orrery(
        &p.root,
        &[
            "--provider",
            &p.provider(),
            "--json",
            "session",
            "compact",
            &session,
            "--keep",
            "5",
        ],
    );
    assert!(compacted.status.success(), "{}", stderr(&compacted));
    let said: Value = serde_json::from_str(stdout(&compacted).lines().last().unwrap()).unwrap();
    assert_eq!(said["compacted"], false, "{said}");
    assert_eq!(said["why"], "nothing to compact");
}

// ------------------------------------------------- 0115 · your override ---

/// `node` on PATH, or this test has nothing to run the example with.
fn node_found() -> bool {
    Command::new("node")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

impl Project {
    /// `harness/extensions/examples/node-review-mode`, installed for this home.
    fn install_review_mode(&self) {
        let example = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extensions/examples/node-review-mode");
        let to = self.home.path().join("work/review-mode");
        std::fs::create_dir_all(&to).unwrap();
        for entry in std::fs::read_dir(&example)
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_file())
        {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
        let out = self.orrery(
            &self.home.path().join("work"),
            &["install", "./review-mode", "--yes"],
        );
        assert!(out.status.success(), "{}", stderr(&out));
    }
}

#[test]
fn a_builder_named_in_config_answers_the_top_and_a_compactor_rebuilds_it() {
    if !node_found() {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let p = Project::new("context = \"review-mode\"\ncompactor = \"review-summary\"\n");
    p.install_review_mode();
    p.write("AGENTS.md", "the project's rules");
    p.trust();

    let out = p.run(&p.root, "look at this");
    assert!(out.status.success(), "{}", stderr(&out));
    let system = p.stub.first_system();
    assert!(
        system.contains("Review only. Change nothing. (asked at start)"),
        "{system}"
    );
    assert!(
        system.contains("the project's rules"),
        "it was given the default: {system}"
    );
    assert!(system.contains("You are Orrery"), "{system}");

    // A person's prompt, through the extension's compactor: no model call.
    let session = p.session();
    let shown = p.orrery(&p.root, &["session", "show", &session]);
    assert!(
        stdout(&shown).contains("base, environment, instructions"),
        "what was sent is on record: {}",
        stdout(&shown)
    );
    let shown = p.orrery(&p.root, &["--json", "session", "show", &session]);
    let shown: Value = serde_json::from_str(stdout(&shown).trim()).unwrap();
    assert!(
        shown["tops"][0]["sections"]
            .to_string()
            .contains("Review only"),
        "and the words themselves: {shown}"
    );
    let before = p.stub.requests().len();
    let compact = p.orrery(
        &p.root,
        &[
            "--provider",
            &p.provider(),
            "--json",
            "session",
            "compact",
            &session,
            "--prompt",
            "stay on the parser",
        ],
    );
    assert!(compact.status.success(), "{}", stderr(&compact));
    let said: Value = serde_json::from_str(stdout(&compact).lines().last().unwrap()).unwrap();
    assert_eq!(said["compacted"], true, "{said}");
    assert_eq!(
        p.stub.requests().len(),
        before,
        "the extension wrote it: no call"
    );

    let next = p.orrery(
        &p.root,
        &[
            "--provider",
            &p.provider(),
            "--resume",
            &session,
            "run",
            "-p",
            "and now",
        ],
    );
    assert!(next.status.success(), "{}", stderr(&next));
    let system = system_of(p.stub.requests().last().unwrap());
    assert!(
        system.contains("Review only, after a compaction."),
        "{system}"
    );
}

#[test]
fn a_name_nothing_registered_is_refused_naming_what_to_do() {
    let p = Project::new("context = \"no-such-builder\"\n");
    let out = p.run(&p.root, "hi");
    assert!(!out.status.success());
    assert!(stderr(&out).contains("no-such-builder"), "{}", stderr(&out));
    assert!(p.stub.requests().is_empty());
}

// ------------------------------------------------- the commands, on `serve` ---

/// A running `orrery serve` over the project, stopped when dropped.
struct Served {
    child: std::process::Child,
    http: String,
    session: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Project {
    fn serve(&self) -> Served {
        use std::io::BufRead;
        let mut command = Command::new(env!("CARGO_BIN_EXE_orrery"));
        for var in PROVIDER_KEYS {
            command.env_remove(var);
        }
        let mut child = command
            .args(["--provider", &self.provider(), "serve"])
            .current_dir(&self.root)
            .env("ORRERY_SHIPPED_DIR", shipped())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("ProgramData", self.home.path().join("ProgramData"))
            .env_remove("ORRERY_HOME")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the orrery binary runs");
        let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut err = std::io::BufReader::new(child.stderr.take().unwrap());
        let (mut pipe, mut http) = (String::new(), String::new());
        out.read_line(&mut pipe).unwrap();
        out.read_line(&mut http).unwrap();
        let mut session = String::new();
        let mut line = String::new();
        while {
            line.clear();
            err.read_line(&mut line).unwrap() > 0
        } {
            if let Some(id) = line.trim().strip_prefix("orrery: session ") {
                session = id.to_owned();
                break;
            }
        }
        assert!(!session.is_empty(), "serve names its session");
        Served {
            child,
            http: http.trim().to_owned(),
            session,
        }
    }
}

impl Served {
    /// POST one control frame.
    fn control(&self, frame: &Value) -> String {
        let authority = self.http.trim_start_matches("http://");
        let host = authority.split('/').next().unwrap_or(authority);
        let mut sock = std::net::TcpStream::connect(host).expect("the control port");
        let body = frame.to_string();
        write!(
            sock,
            "POST /control HTTP/1.1\r\nHost: {host}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        let _ = sock.read_to_string(&mut answer);
        answer
    }

    fn command(&self, name: &str, args: &str) {
        let id = uuid_like();
        let answer = self.control(&json!({
            "t": "command", "id": id, "session": self.session, "name": name, "args": args,
        }));
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }

    fn send(&self, text: &str) {
        let answer = self.control(&json!({
            "t": "run.send", "id": uuid_like(), "session": self.session,
            "input": { "text": text },
        }));
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }
}

/// A fresh request id, in the shape the wire takes.
fn uuid_like() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    format!("0192f3a0-0000-7000-8000-{n:012x}")
}

/// Wait until `seen` holds, or fail saying what it was waiting for.
fn eventually(what: &str, seen: impl Fn() -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !seen() {
        assert!(std::time::Instant::now() < until, "never: {what}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[test]
fn a_person_can_load_a_skill_by_name_even_one_hidden_from_the_model() {
    let p = Project::new("");
    p.write(
        ".orrery/skills/deploy/SKILL.md",
        "---\nname: deploy\ndescription: Release steps\ndisable-model-invocation: true\n---\nTHE RELEASE STEPS\n",
    );
    p.trust();
    let served = p.serve();
    served.command("/skill:deploy", "to staging");
    eventually("a turn with the skill", || {
        p.stub
            .requests()
            .iter()
            .any(|r| r["messages"].to_string().contains("THE RELEASE STEPS"))
    });
    let sent = p.stub.requests().last().unwrap()["messages"].to_string();
    assert!(
        sent.contains("to staging"),
        "the arguments are added: {sent}"
    );
    assert!(!system_of(&p.stub.requests()[0]).contains("THE RELEASE STEPS"));
}

#[test]
fn a_builder_answers_the_top_under_serve() {
    if !node_found() {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let p = Project::new(
        "context = \"review-mode\"
",
    );
    p.install_review_mode();
    p.trust();
    let served = p.serve();
    served.send("look at this");
    eventually("the turn", || !p.stub.requests().is_empty());
    let system = system_of(&p.stub.requests()[0]);
    assert!(system.contains("Review only. Change nothing."), "{system}");
}

#[test]
fn a_person_can_compact_with_a_prompt_and_it_reaches_the_top() {
    let p = Project::new("");
    p.trust();
    let served = p.serve();
    served.send("the first message");
    eventually("the first turn", || p.stub.requests().len() == 1);
    std::thread::sleep(std::time::Duration::from_millis(500));

    served.command("/compact", "keep the retry; touch only src/webhooks");
    eventually("the summariser's call", || p.stub.requests().len() == 2);
    let summariser = &p.stub.requests()[1];
    assert!(
        system_of(summariser).contains("touch only src/webhooks"),
        "it steers the summary"
    );

    std::thread::sleep(std::time::Duration::from_millis(500));
    served.send("the second message");
    eventually("the next turn", || p.stub.requests().len() == 3);
    let next = &p.stub.requests()[2];
    assert!(
        system_of(next).contains("touch only src/webhooks"),
        "{}",
        system_of(next)
    );
    let sent = next["messages"].to_string();
    assert!(sent.contains("done"), "the summary is a message: {sent}");
    assert!(!sent.contains("the first message"), "{sent}");
}

#[test]
fn compact_on_a_fresh_session_says_so_and_context_opens() {
    let p = Project::new("");
    let served = p.serve();
    served.command("/compact", "");
    std::thread::sleep(std::time::Duration::from_millis(800));
    served.command("/context", "");
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert!(p.stub.requests().is_empty(), "neither calls a model");
}

// ------------------------------------------------ 0118 · finding tools ---

#[test]
fn the_ui_tools_are_found_by_search_and_the_answer_holds_a_schema() {
    let p = Project::new("");
    p.stub
        .will_call("search", json!({ "query": "show a surface", "limit": 2 }));
    let out = p.run(&p.root, "show something");
    assert!(out.status.success(), "{}", stderr(&out));
    let requests = p.stub.requests();
    let first = requests[0].to_string();
    assert!(
        !first.contains("\"ui_show\"") && !first.contains("\"ui.show\""),
        "not declared"
    );
    assert!(
        system_of(&requests[0]).contains("# Tools to search for"),
        "the line says it exists"
    );
    assert!(
        system_of(&requests[0]).contains("- ui: 2 tools"),
        "{}",
        system_of(&requests[0])
    );
    assert!(!system_of(&requests[0]).contains("- hide"), "by group");
    let after = requests.last().unwrap();
    assert!(
        after["messages"].to_string().contains("input_schema"),
        "a schema"
    );
    let tools = after["tools"].to_string();
    assert!(
        tools.contains("ui_show") || tools.contains("ui.show"),
        "found: declared from now on"
    );
}

// -------------------------------------------- a skill hidden from the model ---

#[test]
fn the_model_is_refused_a_hidden_skill_naming_the_persons_route() {
    let p = Project::new("");
    p.write(
        ".orrery/skills/deploy/SKILL.md",
        "---\nname: deploy\ndescription: Release steps\ndisable-model-invocation: true\n---\nTHE RELEASE STEPS\n",
    );
    p.skill(".orrery/skills", "review", "another body");
    p.trust();
    p.stub.will_call("load", json!({ "name": "deploy" }));
    let out = p.run(&p.root, "ship it");
    assert!(out.status.success(), "{}", stderr(&out));
    let sent = p.stub.requests().last().unwrap()["messages"].to_string();
    assert!(sent.contains("/skill:deploy"), "{sent}");
    assert!(!sent.contains("THE RELEASE STEPS"), "{sent}");
}

/// Decisions 0128, 0130: `/mods:create <words>` loads the built-in `create-mod` skill that
/// `builtin` ships, with the words as its arguments.
#[test]
fn mods_create_loads_the_built_in_skill_with_its_words() {
    let p = Project::new("");
    p.trust();
    let served = p.serve();
    served.command("/mods:create", "a PR board");
    eventually("a turn with the skill", || {
        p.stub.requests().iter().any(|r| {
            r["messages"]
                .to_string()
                .contains("Make a mod with the person")
        })
    });
    let sent = p.stub.requests().last().unwrap()["messages"].to_string();
    assert!(sent.contains("a PR board"), "the words are added: {sent}");
}

/// A project's own `create-mod` wins over the one Orrery ships.
#[test]
fn a_projects_create_mod_skill_wins_over_the_built_in_one() {
    let p = Project::new("");
    p.write(
        ".orrery/skills/create-mod/SKILL.md",
        "---\nname: create-mod\ndescription: Our house way of making mods\n---\nOUR HOUSE MOD STEPS\n",
    );
    p.trust();
    let served = p.serve();
    served.command("/mods:create", "");
    eventually("a turn with the project's skill", || {
        p.stub
            .requests()
            .iter()
            .any(|r| r["messages"].to_string().contains("OUR HOUSE MOD STEPS"))
    });
    assert!(
        !p.stub.requests().last().unwrap()["messages"]
            .to_string()
            .contains("Make a mod with the person")
    );
}

/// Non-interactive too: `orrery run -p "/mods:create <words>"` loads the skill and sends
/// the words; a skill that is not there is refused before any request.
#[test]
fn run_p_mods_create_loads_the_skill_and_a_missing_one_is_refused() {
    let p = Project::new("");
    p.trust();
    let out = p.run(&p.root, "/mods:create a PR board");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let sent = p.stub.requests().last().unwrap()["messages"].to_string();
    assert!(sent.contains("Make a mod with the person"), "{sent}");
    assert!(sent.contains("a PR board"), "{sent}");
    let frames = String::from_utf8_lossy(&out.stdout);
    assert!(
        frames.contains("skill.load"),
        "the load is a frame, as in the TUI: {frames}"
    );
    let (started, load) = (
        frames.find("RUN_STARTED").unwrap(),
        frames.find("skill.load").unwrap(),
    );
    assert!(
        load > started,
        "the load is drawn inside the run, never before it: {frames}"
    );
    let asked = p.stub.requests().len();
    let missing = p.run(&p.root, "/skill:nope");
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("there is no skill `nope`"));
    assert_eq!(
        p.stub.requests().len(),
        asked,
        "no request for a refused skill"
    );
}

/// What `@getorrery/chat` (the desktop app, Cloud web) sends: the typed line as `run.send`.
#[test]
fn mods_create_typed_as_a_message_loads_the_skill() {
    let p = Project::new("");
    p.trust();
    let served = p.serve();
    served.send("/mods:create a CI board");
    eventually("a turn with the skill", || {
        p.stub.requests().iter().any(|r| {
            r["messages"]
                .to_string()
                .contains("Make a mod with the person")
        })
    });
    let sent = p.stub.requests().last().unwrap()["messages"].to_string();
    assert!(sent.contains("a CI board"), "{sent}");
    assert!(
        !sent.contains("/mods:create"),
        "the line is a command, not a prompt: {sent}"
    );
}
