//! Settings › Terminals against a faked `orrery.sessions` and its shell calls: the list, Add (arguments split on
//! spaces, quotes kept), Edit, Make default, Remove (a question first when a session uses it), Found's Add, and a
//! refusal's words.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use serde_json::{Value, json};

type Log = Arc<Mutex<Vec<(String, Value)>>>;

/// Two shells (pwsh the default, used by both sessions), cmd found; `save` answers `shellSave`.
fn host(node: &Node, save: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) -> Log {
    let all = json!({
        "folders": [],
        "sessions": [{ "name": "api", "shell": "pwsh" }, { "name": "web" }],
        "shells": [
            { "name": "pwsh", "command": "pwsh.exe", "args": ["-NoLogo"] },
            { "name": "bash", "command": "bash", "args": ["--login", "-i"] },
        ],
        "shell": "pwsh",
        "home": "C:/Users/me",
        "found": [{ "name": "cmd", "command": "cmd.exe", "args": [] }],
    });
    let log = Log::default();
    let save = Arc::new(save);
    for name in ["sessions", "shellSave", "shellRemove", "shellDefault"] {
        let (log, all, save) = (log.clone(), all.clone(), save.clone());
        node.channel.handle(format!("orrery.{name}"), move |call| {
            let data = call.data().clone();
            log.lock().unwrap().push((name.to_owned(), data.clone()));
            call.reply(if name == "shellSave" { (*save)(&data).map(|_| all.clone()) } else { Ok(all.clone()) });
        });
    }
    log
}

fn sent(app: &mut nsh_testing::Headless, log: &Log, name: &str) -> Value {
    for _ in 0..100 {
        if let Some((_, d)) = log.lock().unwrap().iter().find(|(n, _)| n == name) {
            return d.clone();
        }
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
    panic!("the shell never sent `{name}`: {:?}", log.lock().unwrap());
}

fn none(app: &mut nsh_testing::Headless, log: &Log, name: &str) {
    app.wait(GONE).unwrap();
    assert!(!log.lock().unwrap().iter().any(|(n, _)| n == name), "`{name}` was sent");
}

fn terminals(node: &Node) -> nsh_testing::Headless {
    let mut app = start(node);
    app.wait_for("text:Commands").unwrap();
    // No session open: the first run offers New session; it is not what these tests are about.
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    if app.shows("Create") {
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:Create", GONE).unwrap();
    }
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^Terminals$/").unwrap();
    app.wait_for("text:Found on this computer").unwrap();
    app
}

#[test]
fn lists_the_shells_the_default_and_the_found_ones() {
    let node = Node::new();
    let log = host(&node, |_| Ok(Value::Null));
    let mut app = terminals(&node);
    sent(&mut app, &log, "sessions");
    app.wait_for("text:System shell").unwrap();
    app.wait_for("text:pwsh.exe -NoLogo").unwrap();
    app.wait_for("text:bash --login -i").unwrap();
    app.wait_for("text:default").unwrap();
    app.wait_for("text:cmd.exe").unwrap();
    app.wait_for("text:/shell = \"pwsh\"/").unwrap();
}

#[test]
fn add_sends_the_name_the_command_and_the_split_arguments() {
    let node = Node::new();
    let log = host(&node, |_| Ok(Value::Null));
    let mut app = terminals(&node);
    app.type_text("label:Shell name", "zsh").unwrap();
    app.type_text("label:Shell command", "C:/tools/zsh.exe").unwrap();
    app.type_text("label:Shell arguments", "-l -c \"echo hi\"").unwrap();
    app.press("text:Add >> nth=0").unwrap();
    let d = sent(&mut app, &log, "shellSave");
    assert!(d["was"].is_null());
    assert_eq!(d["shell"], json!({ "name": "zsh", "command": "C:/tools/zsh.exe", "args": ["-l", "-c", "echo hi"] }));
}

#[test]
fn edit_sends_was() {
    let node = Node::new();
    let log = host(&node, |_| Ok(Value::Null));
    let mut app = terminals(&node);
    app.press("text:Edit >> nth=0").unwrap();
    app.wait_for("text:Edit pwsh").unwrap();
    app.clear("label:Shell name").unwrap();
    app.type_text("label:Shell name", "pwsh7").unwrap();
    app.press("text:Save").unwrap();
    let d = sent(&mut app, &log, "shellSave");
    assert_eq!(d["was"], "pwsh");
    assert_eq!(d["shell"], json!({ "name": "pwsh7", "command": "pwsh.exe", "args": ["-NoLogo"] }));
}

#[test]
fn make_default_sends_the_name_and_on_the_system_shell_none() {
    let node = Node::new();
    let log = host(&node, |_| Ok(Value::Null));
    let mut app = terminals(&node);
    // The system shell's row, then bash's (pwsh is the default: its badge, no button).
    app.press("text:Make default >> nth=1").unwrap();
    assert_eq!(sent(&mut app, &log, "shellDefault"), json!({ "name": "bash" }));
    log.lock().unwrap().clear();
    app.press("text:Make default >> nth=0").unwrap();
    assert_eq!(sent(&mut app, &log, "shellDefault"), json!({ "name": null }));
}

#[test]
fn remove_asks_first_when_a_session_uses_it() {
    let node = Node::new();
    let log = host(&node, |_| Ok(Value::Null));
    let mut app = terminals(&node);
    // pwsh: api names it, web runs the default.
    app.press("text:Remove >> nth=0").unwrap();
    app.wait_for("text:Remove pwsh?").unwrap();
    app.wait_for("text:/2 sessions use it/").unwrap();
    none(&mut app, &log, "shellRemove");
    app.press("text:Remove >> nth=2").unwrap();
    assert_eq!(sent(&mut app, &log, "shellRemove"), json!({ "name": "pwsh" }));

    // bash: no session uses it, removed at once.
    log.lock().unwrap().clear();
    app.press("text:Remove >> nth=1").unwrap();
    assert_eq!(sent(&mut app, &log, "shellRemove"), json!({ "name": "bash" }));
}

#[test]
fn a_found_shell_is_added_as_it_is() {
    let node = Node::new();
    let log = host(&node, |_| Ok(Value::Null));
    let mut app = terminals(&node);
    app.press("text:Add >> nth=1").unwrap();
    let d = sent(&mut app, &log, "shellSave");
    assert_eq!(d["shell"], json!({ "name": "cmd", "command": "cmd.exe", "args": [] }));
}

#[test]
fn a_refusal_shows_the_hosts_words() {
    let node = Node::new();
    let _log = host(&node, |_| Err(refused("A shell named pwsh is already there", "Pick another name, or edit pwsh.")));
    let mut app = terminals(&node);
    app.type_text("label:Shell name", "pwsh").unwrap();
    app.type_text("label:Shell command", "pwsh.exe").unwrap();
    app.press("text:Add >> nth=0").unwrap();
    app.wait_for("text:/A shell named pwsh is already there/").unwrap();
    app.wait_for("text:/Pick another name, or edit pwsh/").unwrap();
}

/// `[new-session]` set to a branch template; `newSessionDefaults` refused with `refuse` when given.
fn defaults_host(node: &Node, refuse: Option<String>) -> Log {
    let all = json!({
        "folders": [], "sessions": [], "shells": [{ "name": "bash", "command": "bash", "args": [] }], "shell": null,
        "home": "C:/Users/me", "found": [{ "name": "cmd", "command": "cmd.exe", "args": [] }],
        "defaults": { "branch": "agent/{name}" },
    });
    let log = Log::default();
    for name in ["sessions", "newSessionDefaults"] {
        let (log, all, refuse) = (log.clone(), all.clone(), refuse.clone());
        node.channel.handle(format!("orrery.{name}"), move |call| {
            log.lock().unwrap().push((name.to_owned(), call.data().clone()));
            call.reply(match (&refuse, name) {
                (Some(why), "newSessionDefaults") => Err(why.clone()),
                _ => Ok(all.clone()),
            });
        });
    }
    log
}

#[test]
fn new_session_rows_name_their_keys_and_write_the_call() {
    let node = Node::new();
    let log = defaults_host(&node, None);
    let mut app = terminals(&node);
    for key in ["[new-session] run", "[new-session] branch", "[new-session] worktrees"] {
        app.wait_for(&format!("text:{key}")).unwrap();
    }
    // Run: the shells and the agents installed; Pi is not.
    app.press("text:Default shell").unwrap();
    app.wait_for("text:bash >> nth=1").unwrap();
    assert!(app.wait_for_gone("text:/^Pi$/", GONE).is_ok());
    app.press("text:Claude Code").unwrap();
    assert_eq!(sent(&mut app, &log, "newSessionDefaults"), json!({ "run": "claude" }));
    log.lock().unwrap().clear();
    app.clear("label:Branch template").unwrap();
    app.type_text("label:Branch template", "wip/{name}").unwrap();
    app.press_key("enter").unwrap();
    assert_eq!(sent(&mut app, &log, "newSessionDefaults"), json!({ "branch": "wip/{name}" }));
}

#[test]
fn a_refused_default_shows_the_hosts_words_under_its_row() {
    let node = Node::new();
    let _log = defaults_host(&node, Some(refused("[new-session] worktrees = \"wt\" is not a whole path", "start it with {repo}, ~ or a drive")));
    let mut app = terminals(&node);
    app.type_text("label:Worktrees folder", "wt").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:/is not a whole path/").unwrap();
}
