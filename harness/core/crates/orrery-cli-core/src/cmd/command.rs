//! `orrery command` - the app's and its extensions' exposed actions, listed,
//! shown and run from a session's terminal (decision 0188).
//!
//! The node is the one [`crate::cmd::cluster::resolve_node`] picks (`--node`,
//! `ORRERY_NODE_ID`, `node.default`); the session the one
//! [`crate::cmd::cluster::resolve_session`] picks (`--session`, `ORRERY_SESSION`).
//! The CLI asks the node (`POST /control`: `actions.list`, `actions.show`,
//! `actions.run`); the node relays it to an Orrery window, which checks
//! `exposed` and the input and answers (`orrery_transport::actions`).
//!
//! Exit codes: 2 a usage mistake (bad `--input`, no node, no session), 4 refused
//! by the node or the window (no window, unknown action, bad input, no answer in
//! time), 6 the node could not be reached. The fix is on stderr every time.

use std::time::Duration;

use serde_json::{Value, json};

use crate::args::{Cli, CommandCommand};
use crate::cmd::cluster;
use crate::exit::{Exit, fail};

/// Dispatch an `orrery command` subcommand.
pub fn dispatch(cli: &Cli, command: &CommandCommand) -> ! {
    let (node, mut request, wait) = match command {
        CommandCommand::List { node } => (
            node,
            json!({ "t": "actions.list" }),
            Duration::from_secs(10),
        ),
        CommandCommand::Show { id, node } => (
            node,
            json!({ "t": "actions.show", "action": id }),
            Duration::from_secs(10),
        ),
        CommandCommand::Run {
            id,
            input,
            node,
            session,
        } => {
            let input = parse_input(input.as_deref()).unwrap_or_else(|why| fail(Exit::Usage, why));
            let session = cluster::resolve_session(session.as_deref())
                .unwrap_or_else(|why| fail(Exit::Usage, why));
            let request =
                json!({ "t": "actions.run", "action": id, "input": input, "session": session });
            (node, request, Duration::from_secs(40))
        }
    };
    let node = cluster::resolve_node(node.as_deref()).unwrap_or_else(|why| fail(Exit::Usage, why));
    request["node"] = json!(node.id);
    // The session picks the window that shows it, for `list` and `show` too, when there is one.
    if request.get("session").is_none()
        && let Ok(session) = cluster::resolve_session(None)
    {
        request["session"] = json!(session);
    }
    let (status, body) = post(&node.file.http, &request, wait).unwrap_or_else(|e| {
        fail(
            Exit::Kernel,
            format!(
                "could not ask node {} at {} ({e}): `orrery node status` says whether it runs",
                node.id, node.file.http
            ),
        )
    });
    if status != 200 {
        let said = if body.trim().is_empty() {
            format!("the node answered {status}")
        } else {
            body.trim().to_owned()
        };
        fail(Exit::Denied, said);
    }
    let value: Value = serde_json::from_str(&body).unwrap_or_else(|e| {
        fail(
            Exit::Kernel,
            format!(
                "the node's answer is not JSON ({e}): is it the same version? `orrery node status`"
            ),
        )
    });
    let text = if cli.json {
        value.to_string()
    } else {
        match command {
            CommandCommand::List { .. } => list_text(&value),
            CommandCommand::Show { .. } => show_text(&value),
            CommandCommand::Run { .. } => serde_json::to_string_pretty(&value).unwrap_or_default(),
        }
    };
    println!("{}", text.trim_end());
    Exit::Ok.exit()
}

/// `--input`: a JSON object; absent, `{}`.
fn parse_input(given: Option<&str>) -> Result<Value, String> {
    let Some(text) = given else {
        return Ok(json!({}));
    };
    match serde_json::from_str::<Value>(text) {
        Ok(v @ Value::Object(_)) => Ok(v),
        Ok(other) => Err(format!(
            "`--input` is JSON but not an object (`{other}`): give the action's fields as one, like --input '{{\"path\":\"a.rs\"}}'"
        )),
        Err(e) => Err(format!(
            "`--input` is not JSON ({e}): give an object, like --input '{{\"path\":\"a.rs\"}}' (single quotes keep the shell off it)"
        )),
    }
}

/// One field line: `  name: type (optional) - description`.
fn fields(out: &mut String, name: &str, of: &Value) {
    let Some(map) = of.as_object().filter(|m| !m.is_empty()) else {
        return;
    };
    out.push_str(&format!("{name}:\n"));
    for (k, f) in map {
        let kind = f["type"].as_str().unwrap_or("?");
        let optional = if f["optional"] == true {
            " (optional)"
        } else {
            ""
        };
        let about = f["description"]
            .as_str()
            .map(|d| format!(" - {d}"))
            .unwrap_or_default();
        out.push_str(&format!("  {k}: {kind}{optional}{about}\n"));
    }
}

/// `list`, for a person: each action's id and title, its description under it.
fn list_text(value: &Value) -> String {
    let all = value["actions"].as_array().cloned().unwrap_or_default();
    if all.is_empty() {
        return "No actions are exposed. An extension exposes one with `exposed = true` in its [action.<id>].".to_owned();
    }
    let mut out = String::new();
    for info in &all {
        let a = &info["action"];
        out.push_str(&format!(
            "{}  {}\n  {}\n",
            a["id"].as_str().unwrap_or_default(),
            a["title"].as_str().unwrap_or_default(),
            a["description"].as_str().unwrap_or_default()
        ));
    }
    out.push_str("`orrery command show <id>` for one's input.");
    out
}

/// `show`, for a person: the action in full.
fn show_text(info: &Value) -> String {
    let a = &info["action"];
    let mut out = format!(
        "{}  {}\n{}\nFrom: {}\n",
        a["id"].as_str().unwrap_or_default(),
        a["title"].as_str().unwrap_or_default(),
        a["description"].as_str().unwrap_or_default(),
        info["ext"].as_str().unwrap_or_default()
    );
    if a["input"].as_object().is_none_or(serde_json::Map::is_empty) {
        out.push_str("Input: none\n");
    }
    fields(&mut out, "Input", &a["input"]);
    fields(&mut out, "Returns", &a["returns"]);
    out.push_str(&format!(
        "Run: orrery command run {} --input '<json>'",
        a["id"].as_str().unwrap_or_default()
    ));
    out
}

/// `POST /control` to the node at `base` (`http://<addr>`), as `orrery ext ps` posts it: it connects within 2 s
/// and waits at most `wait` and 5 s more for the answer, so the command never hangs. The status and the body.
fn post(base: &str, body: &Value, wait: Duration) -> std::io::Result<(u16, String)> {
    use std::io::{Read as _, Write as _};
    let host = base
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let addr: std::net::SocketAddr = host
        .parse()
        .map_err(|_| std::io::Error::other(format!("`{base}` is not an address")))?;
    let mut socket = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    socket.set_read_timeout(Some(wait + Duration::from_secs(5)))?;
    let body = body.to_string();
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut answer = String::new();
    socket.read_to_string(&mut answer)?;
    let status = answer
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = answer
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::{list_text, parse_input, show_text};
    use serde_json::json;

    #[test]
    fn the_input_is_a_json_object_or_refused_with_the_fix() {
        assert_eq!(parse_input(None).unwrap(), json!({}));
        assert_eq!(parse_input(Some(r#"{"a":1}"#)).unwrap(), json!({ "a": 1 }));
        let bad = parse_input(Some("{a:1}")).unwrap_err();
        assert!(
            bad.contains("not JSON") && bad.contains("--input '{"),
            "{bad}"
        );
        let list = parse_input(Some("[1]")).unwrap_err();
        assert!(list.contains("not an object"), "{list}");
    }

    #[test]
    fn a_person_reads_the_list_and_one_action() {
        let info = json!({ "ext": "notes", "loaded": false, "action": {
            "id": "notes.note", "title": "Note", "description": "Adds a note.", "exposed": true,
            "input": { "text": { "type": "string" }, "tag": { "type": "string", "optional": true, "description": "a label" } },
        }});
        let list = list_text(&json!({ "actions": [info.clone()] }));
        assert!(
            list.starts_with("notes.note  Note\n  Adds a note.\n"),
            "{list}"
        );
        assert!(list_text(&json!({ "actions": [] })).contains("exposed = true"));
        let shown = show_text(&info);
        assert!(shown.contains("From: notes"), "{shown}");
        assert!(
            shown.contains("  tag: string (optional) - a label"),
            "{shown}"
        );
        assert!(shown.contains("orrery command run notes.note"), "{shown}");
    }
}
