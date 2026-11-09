//! A scripted ACP agent: no model, no network (plan 51 step 0).
//!
//! Speaks ACP v1 on stdin and stdout. Each prompt is answered from what it
//! says:
//!
//! - always: a thought, then `fixture agent heard: <text> (prompt <n>)`, where
//!   `n` counts the prompts this process has had (one process per session);
//! - `tool`: a `Read README.md` tool call that completes, and an edit with a diff;
//! - `permission [<command>]`: asks the client's permission first (to run the
//!   command, when one follows) and says what was chosen;
//! - `read <path>`: asks the client to read the file and says its first line;
//! - `write <path>`: asks the client to write `written by the fixture agent`;
//! - `slow`: waits for `session/cancel`, then stops `cancelled`;
//! - `cost`: reports a cost of $0.01;
//! - `fail`: answers the prompt with an error, after saying it heard it;
//! - `run <line>`: runs the rest of the line in a client terminal and says
//!   its exit code and first line of output;
//! - `/review <what>`: its own command, answered `review ran on <what>`.
//!
//! It offers two models (`fixture-small`, the default, and `fixture-large`)
//! as `configOptions`, takes `session/set_config_option`, and names the one in
//! use after each answer: `[model <id>]`. After `session/new` it offers its
//! `/review` command.
//!
//! `FIXTURE_AGENT_AUTH=1` makes `session/new` ask for a sign-in.

use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

fn send(message: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

fn update(session: &str, update: Value) {
    send(&json!({ "jsonrpc": "2.0", "method": "session/update",
        "params": { "sessionId": session, "update": update } }));
}

fn say(session: &str, text: &str) {
    update(
        session,
        json!({ "sessionUpdate": "agent_message_chunk",
        "content": { "type": "text", "text": text } }),
    );
}

struct Agent {
    inbox: mpsc::Receiver<Value>,
    next: u64,
    prompts: u64,
    model: String,
}

fn options(model: &str) -> Value {
    json!([{ "id": "model", "name": "Model", "category": "model", "type": "select",
        "currentValue": model,
        "options": [
            { "value": "fixture-small", "name": "Small" },
            { "value": "fixture-large", "name": "Large" },
        ] }])
}

impl Agent {
    /// Ask the client something; the answer, with any cancel seen meanwhile.
    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = 1000 + self.next;
        send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        while let Ok(m) = self.inbox.recv() {
            if m["id"].as_u64() == Some(id) && m.get("method").is_none() {
                return m;
            }
        }
        Value::Null
    }

    fn prompt(&mut self, id: &Value, params: &Value) {
        self.prompts += 1;
        let session = params["sessionId"].as_str().unwrap_or("fx").to_owned();
        let text: String = params["prompt"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        update(
            &session,
            json!({ "sessionUpdate": "agent_thought_chunk",
            "content": { "type": "text", "text": "thinking it over" } }),
        );
        let last = text.lines().last().unwrap_or_default().to_owned();
        // Only the person's new words decide what it does: a fresh process is
        // told the earlier turns as well, and must not act on them again.
        let text = last.clone();
        if let Some(what) = text.trim().strip_prefix("/review") {
            say(&session, &format!("review ran on {}", what.trim()));
            send(&json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "end_turn" } }));
            return;
        }
        say(
            &session,
            &format!(
                "fixture agent heard: {last} (prompt {}) [model {}]",
                self.prompts, self.model
            ),
        );
        if text.contains("cost") {
            update(
                &session,
                json!({ "sessionUpdate": "usage_update", "used": 100, "size": 1000,
                "cost": { "amount": 0.01, "currency": "USD" } }),
            );
        }
        if text.contains("fail") {
            send(&json!({ "jsonrpc": "2.0", "id": id,
                "error": { "code": -32603, "message": "the fixture failed on purpose" } }));
            return;
        }
        if text.contains("slow") {
            while let Ok(m) = self.inbox.recv_timeout(Duration::from_secs(60)) {
                if m["method"] == "session/cancel" {
                    break;
                }
            }
            send(&json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "cancelled" } }));
            return;
        }
        if text.contains("permission") {
            // `ask permission <command>` names the command it wants to run.
            let command = text
                .split("permission")
                .nth(1)
                .unwrap_or_default()
                .trim()
                .to_owned();
            let mut call = json!({ "toolCallId": "p1", "title": "run the tests", "kind": "execute", "status": "pending" });
            if !command.is_empty() {
                call["rawInput"] = json!({ "command": command });
            }
            let answer = self.ask(
                "session/request_permission",
                json!({
                    "sessionId": session,
                    "toolCall": call,
                    "options": [
                        { "optionId": "yes", "name": "Allow once", "kind": "allow_once" },
                        { "optionId": "no", "name": "Refuse", "kind": "reject_once" },
                    ],
                }),
            );
            let chosen = answer["result"]["outcome"]["optionId"]
                .as_str()
                .unwrap_or("cancelled")
                .to_owned();
            say(&session, &format!(" permission: {chosen}."));
        }
        if let Some(path) = text
            .split("read ")
            .nth(1)
            .map(|p| p.split_whitespace().next().unwrap_or_default().to_owned())
        {
            let answer = self.ask(
                "fs/read_text_file",
                json!({ "sessionId": session, "path": path }),
            );
            match answer["result"]["content"].as_str() {
                Some(content) => say(
                    &session,
                    &format!(
                        " first line: {}.",
                        content.lines().next().unwrap_or_default()
                    ),
                ),
                None => say(
                    &session,
                    &format!(
                        " could not read: {}.",
                        answer["error"]["message"].as_str().unwrap_or("?")
                    ),
                ),
            }
        }
        if let Some(path) = text
            .split("write ")
            .nth(1)
            .map(|p| p.split_whitespace().next().unwrap_or_default().to_owned())
        {
            let answer = self.ask(
                "fs/write_text_file",
                json!({ "sessionId": session, "path": path,
                "content": "written by the fixture agent\n" }),
            );
            say(
                &session,
                if answer.get("error").is_some() {
                    " could not write."
                } else {
                    " wrote it."
                },
            );
        }
        if let Some(line) = text
            .split("run ")
            .nth(1)
            .map(|l| l.lines().next().unwrap_or_default().trim().to_owned())
        {
            let made = self.ask(
                "terminal/create",
                json!({ "sessionId": session, "command": line, "args": [] }),
            );
            match made["result"]["terminalId"].as_str() {
                Some(term) => {
                    let term = term.to_owned();
                    let exited = self.ask(
                        "terminal/wait_for_exit",
                        json!({ "sessionId": session, "terminalId": term }),
                    );
                    let out = self.ask(
                        "terminal/output",
                        json!({ "sessionId": session, "terminalId": term }),
                    );
                    self.ask(
                        "terminal/release",
                        json!({ "sessionId": session, "terminalId": term }),
                    );
                    say(
                        &session,
                        &format!(
                            " exit {}: {}.",
                            exited["result"]["exitCode"],
                            out["result"]["output"]
                                .as_str()
                                .unwrap_or_default()
                                .lines()
                                .next()
                                .unwrap_or_default()
                                .trim()
                        ),
                    );
                }
                None => say(&session, &format!(" could not run: {}.", made["error"])),
            }
        }
        if text.contains("tool") {
            update(
                &session,
                json!({ "sessionUpdate": "tool_call", "toolCallId": "t1",
                "title": "Read README.md", "kind": "read", "status": "pending" }),
            );
            update(
                &session,
                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1",
                "status": "completed",
                "content": [{ "type": "content", "content": { "type": "text", "text": "# Fixture" } }] }),
            );
            update(
                &session,
                json!({ "sessionUpdate": "tool_call", "toolCallId": "t2",
                "title": "Edit notes.md", "kind": "edit", "status": "in_progress" }),
            );
            update(
                &session,
                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t2",
                "status": "completed",
                "content": [{ "type": "diff", "path": "notes.md", "oldText": "a\n", "newText": "b\n" }] }),
            );
            update(
                &session,
                json!({ "sessionUpdate": "plan", "entries": [
                { "content": "read", "priority": "high", "status": "completed" } ] }),
            );
        }
        send(&json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "end_turn" } }));
    }
}

fn main() {
    let (tx, inbox) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(m) = serde_json::from_str::<Value>(&line)
                && tx.send(m).is_err()
            {
                break;
            }
        }
    });
    let mut agent = Agent {
        inbox,
        next: 0,
        prompts: 0,
        model: "fixture-small".to_owned(),
    };
    while let Ok(m) = agent.inbox.recv() {
        let id = m["id"].clone();
        match m["method"].as_str() {
            Some("initialize") => send(&json!({ "jsonrpc": "2.0", "id": id, "result": {
                "protocolVersion": 1,
                "agentCapabilities": { "loadSession": false },
                "authMethods": [{ "id": "login", "name": "Log in", "description": "Run the fixture's login",
                    "type": "terminal", "args": ["--login"] }],
            } })),
            Some("session/new") => {
                if std::env::var("FIXTURE_AGENT_AUTH").as_deref() == Ok("1") {
                    send(&json!({ "jsonrpc": "2.0", "id": id,
                        "error": { "code": -32000, "message": "Authentication required" } }));
                } else {
                    send(&json!({ "jsonrpc": "2.0", "id": id,
                        "result": { "sessionId": "fx-1", "configOptions": options(&agent.model) } }));
                    update(
                        "fx-1",
                        json!({ "sessionUpdate": "available_commands_update", "availableCommands": [
                        { "name": "review", "description": "Review the changes", "input": { "hint": "<what>" } } ] }),
                    );
                }
            }
            Some("session/set_config_option") => {
                let value = m["params"]["value"].as_str().unwrap_or_default().to_owned();
                if m["params"]["configId"] == "model" && value.starts_with("fixture-") {
                    agent.model = value;
                    send(
                        &json!({ "jsonrpc": "2.0", "id": id, "result": { "configOptions": options(&agent.model) } }),
                    );
                } else {
                    send(&json!({ "jsonrpc": "2.0", "id": id,
                        "error": { "code": -32602, "message": "no such option value" } }));
                }
            }
            Some("session/prompt") => {
                let params = m["params"].clone();
                agent.prompt(&id, &params);
            }
            Some("session/cancel") | None => {}
            Some(other) => send(&json!({ "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": format!("no {other}") } })),
        }
    }
}
