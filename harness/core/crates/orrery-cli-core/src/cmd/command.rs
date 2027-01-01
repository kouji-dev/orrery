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
//! A run in a session's own terminal also shows the node that session's proof
//! (`ORRERY_SESSION_PROOF`), so an action that writes in a session's name can
//! tell it from one that only says the name. It is never printed, and not shown
//! from inside tmux, screen or zellij: a pane there may have the proof of the
//! session that started their server.
//!
//! Exit codes: 2 a usage mistake (bad `--input`, no node, no session), 4 refused
//! by the node or the window (no window, unknown action, bad input, no answer in
//! time), 6 the node could not be reached. The fix is on stderr every time.

use std::io::{IsTerminal as _, Read};
use std::time::Duration;

use orrery_proto::terminal::PROOF_ENV;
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
            let piped = (input.as_deref() == Some("-")).then(|| {
                let stdin = std::io::stdin();
                read_input(stdin.lock(), stdin.is_terminal())
                    .unwrap_or_else(|why| fail(Exit::Usage, why))
            });
            let input = parse_input(piped.as_deref().or(input.as_deref()))
                .unwrap_or_else(|why| fail(Exit::Usage, why));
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
    let env = |name: &str| std::env::var(name).ok();
    if let Some(from) = other_session(&request["session"], env) {
        request["from"] = json!(from);
    }
    let mut held_back = String::new();
    if let CommandCommand::Run { .. } = command
        && let Some(session) = request["session"].as_str()
        && let Some(proof) = proof_for(session, &node.id, env)
    {
        match multiplexer(env) {
            None => request["proof"] = json!(proof),
            Some(inside) => {
                held_back = format!(
                    "\ninside {inside} Orrery cannot tell which session this is, so it did not say. An action that needs to know: run it outside {inside}"
                );
            }
        }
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
        fail(Exit::Denied, format!("{said}{held_back}"));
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

/// What [`tell_app_to_reload`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reloaded {
    /// The window reloaded; it now has this many extensions.
    Done(u64),
    /// The node answered, but no window reloaded: none open, or one without the action.
    NoWindow,
    /// No node named, or it could not be reached.
    NoNode,
    /// This terminal belongs to an Orrery session (`ORRERY_NODE_ID`) whose node is gone or stopped: the window the
    /// person is looking at was not told, so it is said, with the fix.
    Stale,
}

/// The app's action that reads the extension folders again (Orrery Desktop).
const RELOAD_ACTION: &str = "orrery.extensions.reload";

/// The ask [`tell_app_to_reload`] posts: the reload, for `session`'s window when there is one.
fn reload_request(node: &str, session: Option<&str>) -> Value {
    let mut request =
        json!({ "t": "actions.run", "action": RELOAD_ACTION, "input": {}, "node": node });
    if let Some(session) = session {
        request["session"] = json!(session);
    }
    request
}

/// The node's answer to [`reload_request`]: a 200 with `{ "extensions": n }` is a reload.
fn reload_answer(status: u16, body: &str) -> Reloaded {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["extensions"].as_u64())
        .filter(|_| status == 200)
        .map_or(Reloaded::NoWindow, Reloaded::Done)
}

/// Ask the open Orrery window to read the extension folders again, after `orrery install`,
/// `remove` or `ext dev` changed them. Best effort, never an error: no node, a node that does
/// not answer, no window, an older node or window all leave the next start to pick it up.
///
/// The app's own Add-ons runs `orrery install` too, so it reloads twice there: harmless, accepted.
pub(crate) fn tell_app_to_reload() -> Reloaded {
    let Ok(node) = cluster::resolve_node(None) else {
        return no_node(std::env::var(cluster::NODE_ID_ENV).ok().as_deref());
    };
    let session = cluster::resolve_session(None).ok();
    let request = reload_request(&node.id, session.as_deref());
    match post(&node.file.http, &request, Duration::from_secs(3)) {
        Ok((status, body)) => reload_answer(status, &body),
        Err(_) => Reloaded::NoNode,
    }
}

/// No node was found: silent in a plain terminal (no app to tell), said in a session's terminal, whose
/// `ORRERY_NODE_ID` (`named`) promised one.
fn no_node(named: Option<&str>) -> Reloaded {
    if named.is_some_and(|n| !n.trim().is_empty()) {
        Reloaded::Stale
    } else {
        Reloaded::NoNode
    }
}

/// This program's own session (`env`), when it asks for another one: the window holds it to the limits of the session it
/// is in. A program that clears its variables does not say it: the proof is what cannot be made up.
fn other_session(asked: &Value, env: impl Fn(&str) -> Option<String>) -> Option<String> {
    env(cluster::SESSION_ENV).filter(|own| !own.trim().is_empty() && *asked != own.trim())
}

/// The proof to show `node` for `session`: this program's own (`env`), when it is a program of that session on that
/// node. For another one it would not hold, so it is not sent.
fn proof_for(session: &str, node: &str, env: impl Fn(&str) -> Option<String>) -> Option<String> {
    let is = |name: &str, value: &str| env(name).is_some_and(|v| v.trim() == value);
    env(PROOF_ENV)
        .filter(|p| !p.is_empty())
        .filter(|_| is(cluster::SESSION_ENV, session) && is(cluster::NODE_ID_ENV, node))
}

/// The terminal multiplexer this program runs in, by name.
fn multiplexer(env: impl Fn(&str) -> Option<String>) -> Option<&'static str> {
    cluster::MULTIPLEXERS
        .iter()
        .find(|(name, _)| env(name).is_some_and(|v| !v.is_empty()))
        .map(|(_, inside)| *inside)
}

/// The most `--input -` reads.
const INPUT_MAX: usize = 1024 * 1024;

/// `--input -`: the JSON on standard input. `terminal`: that is a keyboard, which would leave the command waiting.
fn read_input(from: impl Read, terminal: bool) -> Result<String, String> {
    if terminal {
        return Err(
            "`--input -` reads the JSON from a pipe, and nothing is piped in: `orrery command run <id> --input - < input.json`, or give the JSON itself as `--input`"
                .to_owned(),
        );
    }
    let mut bytes = Vec::new();
    from.take(INPUT_MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| {
            format!("`--input -` could not read standard input ({e}): pipe the JSON in again")
        })?;
    if bytes.len() > INPUT_MAX {
        return Err(
            "`--input -` takes at most 1 MB: send less in one call, or name a file in the input"
                .to_owned(),
        );
    }
    let text = String::from_utf8(bytes).map_err(|_| {
        "`--input -` reads UTF-8, and standard input is not: save or pipe the JSON as UTF-8, or write such letters as `\\u00e9`"
            .to_owned()
    })?;
    // Windows programs put a byte order mark first, which JSON does not allow.
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// `--input`: a JSON object; absent, `{}`.
fn parse_input(given: Option<&str>) -> Result<Value, String> {
    let Some(text) = given else {
        return Ok(json!({}));
    };
    match serde_json::from_str::<Value>(text) {
        Ok(v @ Value::Object(_)) => Ok(v),
        Ok(other) => Err(format!(
            "`--input` is JSON but not an object (`{}`): give the action's fields as one, like --input '{{\"path\":\"a.rs\"}}'",
            other.to_string().chars().take(60).collect::<String>()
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
    use super::{
        INPUT_MAX, Reloaded, cluster, list_text, multiplexer, other_session, parse_input,
        proof_for, read_input, reload_answer, reload_request, show_text,
    };
    use serde_json::json;

    #[test]
    fn the_reload_ask_names_the_action_and_the_session_when_there_is_one() {
        assert_eq!(
            reload_request("n1", Some("t-01")),
            json!({ "t": "actions.run", "action": "orrery.extensions.reload", "input": {},
                    "node": "n1", "session": "t-01" })
        );
        assert!(reload_request("n1", None).get("session").is_none());
    }

    /// A plain terminal with no node says nothing; a session's terminal whose node is gone says the window was
    /// not told.
    #[test]
    fn a_sessions_terminal_whose_node_is_gone_is_said() {
        assert_eq!(super::no_node(None), Reloaded::NoNode);
        assert_eq!(super::no_node(Some("  ")), Reloaded::NoNode);
        assert_eq!(super::no_node(Some("UsfHj6ry23d1")), Reloaded::Stale);
    }

    #[test]
    fn only_a_200_with_a_count_is_a_reload() {
        assert_eq!(reload_answer(200, r#"{"extensions":7}"#), Reloaded::Done(7));
        // No window, an old node or window, a body that is not the answer: nothing reloaded.
        assert_eq!(
            reload_answer(409, r#"{"extensions":7}"#),
            Reloaded::NoWindow
        );
        assert_eq!(reload_answer(404, ""), Reloaded::NoWindow);
        assert_eq!(reload_answer(200, "null"), Reloaded::NoWindow);
        assert_eq!(reload_answer(200, "not json"), Reloaded::NoWindow);
    }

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
    fn a_proof_is_shown_for_its_own_session_and_node_only() {
        let env = |name: &str| {
            Some(match name {
                "ORRERY_SESSION" => "t-01".to_owned(),
                "ORRERY_NODE_ID" => "node-a".to_owned(),
                "ORRERY_SESSION_PROOF" => "p".to_owned(),
                _ => return None,
            })
        };
        assert_eq!(proof_for("t-01", "node-a", env).as_deref(), Some("p"));
        assert_eq!(proof_for("t-02", "node-a", env), None, "`--session`");
        assert_eq!(proof_for("t-01", "node-b", env), None, "`--node`");
        assert_eq!(proof_for("t-01", "node-a", |_| None), None);
    }

    #[test]
    fn a_call_for_another_session_says_whose_it_is() {
        let own = |id: &'static str| {
            move |name: &str| (name == cluster::SESSION_ENV).then(|| id.to_owned())
        };
        assert_eq!(
            other_session(&json!("t-02"), own("t-01")),
            Some("t-01".to_owned())
        );
        assert_eq!(other_session(&json!("t-01"), own("t-01")), None);
        assert_eq!(other_session(&json!("t-01"), own(" ")), None);
        assert_eq!(other_session(&json!("t-01"), |_| None), None);
    }

    #[test]
    fn a_multiplexer_is_known_by_its_variable() {
        let set = |only: &'static str, value: &'static str| {
            move |name: &str| (name == only).then(|| value.to_owned())
        };
        assert_eq!(multiplexer(set("TMUX", "/tmp/t,1,0")), Some("tmux"));
        assert_eq!(multiplexer(set("STY", "1.pts-0.box")), Some("screen"));
        assert_eq!(multiplexer(set("ZELLIJ", "0")), Some("zellij"));
        assert_eq!(multiplexer(set("TMUX", "")), None);
        assert_eq!(multiplexer(|_| None), None);
    }

    #[test]
    fn standard_input_is_utf_8_up_to_1_mb() {
        let read = |bytes: &[u8]| read_input(bytes, false);
        assert_eq!(read(b"{}").unwrap(), "{}");
        assert_eq!(
            read("\u{feff}{}".as_bytes()).unwrap(),
            "{}",
            "no byte order mark"
        );
        assert!(read(&vec![b' '; INPUT_MAX]).is_ok());
        assert!(
            read(&vec![b' '; INPUT_MAX + 1])
                .unwrap_err()
                .contains("at most 1 MB")
        );
        assert!(read(&[b'"', 0xe9, b'"']).unwrap_err().contains("UTF-8"));
        assert!(
            read_input(std::io::empty(), true)
                .unwrap_err()
                .contains("from a pipe")
        );
        assert!(parse_input(Some("")).unwrap_err().contains("is not JSON"));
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
