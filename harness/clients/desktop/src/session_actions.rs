//! The four session actions (decision 0207): `orrery.session.list`, `open`, `focus` and `rename`, run by an agent
//! (`orrery command run`) or a view (`run`). The host checks the input and hands the call to the shell, which alone
//! knows what is open, what has the keys and whether a key was just pressed.
//!
//! The contract with the shell (`ui/session-actions.ts`):
//! - host to shell, the event `session.act`: `{ id, what: "list"|"open"|"focus"|"rename", input, caller }`, `caller`
//!   as the host got it (`{ kind: "agent", session: <terminal id>, node }` or `{ kind: "extension", ext }`);
//! - shell to host, `call("sessionActions", …)` (`orrery.sessionActions`): `{ op: "asker" }` once it listens, then per
//!   ask `{ op: "answer", id, ok: true, value }` or `{ op: "answer", id, ok: false, refused: { why, fix } }`, answered
//!   `{ ok }` (false: the ask had ended).
//!
//! Limits: the window must be open and its shell loaded; [`MOST`] calls wait at once; an answer later than 20 s is
//! dropped and the caller is told, while what it asked for may still happen. An `id` that is not one, and a `name` with
//! a quote or a character that hides or reorders text (so emoji joined by U+200D too), are refused before the shell is
//! asked.

use std::sync::{Arc, mpsc};

use nsh_engine::HostCall;
use orrery_app::{
    host::{Core, HostAction, Reply},
    node::CallError,
};
use serde_json::{Value, json};

use crate::shell_ask::{ASK_WAIT, ShellAsk, Slot, Unasked};

/// The shell's channel: `orrery.sessionActions`.
const CHANNEL: &str = "orrery.sessionActions";
/// The event the shell listens to.
const EVENT: &str = "session.act";
/// Calls waiting for the shell at once; each holds one thread.
const MOST: usize = 16;

/// Each action's name, title, description, input and returns, as `orrery command show` prints them.
fn descriptors() -> [(&'static str, Value); 4] {
    let text = |d: &str| json!({ "type": "string", "description": d });
    let id = || text("The session's id, from orrery.session.list.");
    let maybe = |kind: &str| json!({ "type": kind, "optional": true });
    let action = |title: &str, description: &str, input: Value, returns: Value| {
        json!({ "title": title, "description": description, "exposed": true, "input": input, "returns": returns })
    };
    [
        (
            "list",
            action(
                "List sessions",
                "Lists the sessions of the app with their id, name, state and folder; `current` is the id of the session that asks.",
                json!({}),
                json!({ "sessions": "array", "current": maybe("string") }),
            ),
        ),
        (
            "open",
            action(
                "Open a session",
                "Opens the session's tab without bringing it to the front, and starts it when it is stopped.",
                json!({ "id": id() }),
                json!({ "id": "string", "state": "string" }),
            ),
        ),
        (
            "focus",
            action(
                "Show a session",
                "Brings the session's tab to the front; it does not take the keys while the person types, and never starts a stopped session.",
                json!({ "id": id() }),
                json!({ "id": "string", "shown": "boolean", "keys": "boolean", "note": maybe("string") }),
            ),
        ),
        (
            "rename",
            action(
                "Rename a session",
                "Gives the session another name at once; the app says who did it and offers Undo to the person.",
                json!({ "id": id(), "name": text("The new name.") }),
                json!({ "id": "string", "name": "string", "was": "string" }),
            ),
        ),
    ]
}

/// What the shell answered, as the caller gets it.
fn outcome(answer: &Value) -> Result<Value, String> {
    if answer["ok"] == true {
        return Ok(answer["value"].clone());
    }
    let r = &answer["refused"];
    Err(match (r["why"].as_str(), r["fix"].as_str()) {
        (Some(why), Some(fix)) => CallError::refused(why, fix),
        _ => CallError::fault("the Orrery window failed without saying why: update Orrery"),
    }
    .to_string())
}

/// A character that makes a name read as something else, or ends a quoted one: controls, `"`, U+00A0, and Unicode's
/// categories Cf (format, direction marks included), Zl and Zp.
fn hides(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '"' | '\u{a0}' | '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
            | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0001}' | '\u{e0020}'..='\u{e007f}')
}

/// Why `input` is refused before the shell is asked: the host checked its types, not what they hold.
fn unfit(what: &str, input: &Value) -> Option<String> {
    if what == "list" {
        return None;
    }
    let id_fits = input["id"].as_str().is_some_and(|i| {
        (1..=64).contains(&i.len())
            && i.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    });
    if !id_fits {
        return Some(
            CallError::refused(
                "that is not a session id (1 to 64 of a-z, 0-9 and -)",
                "run orrery.session.list for the ids",
            )
            .to_string(),
        );
    }
    let name_fits = || {
        input["name"]
            .as_str()
            .is_some_and(|n| (1..=80).contains(&n.chars().count()) && !n.chars().any(hides))
    };
    (what == "rename" && !name_fits()).then(|| {
        CallError::refused(
            "the name does not fit: it is 1 to 80 characters on one line, with no `\"` and no hidden or direction character",
            "pass another name",
        )
        .to_string()
    })
}

/// What a caller is told when no answer came.
fn unasked(ask: &ShellAsk, why: Unasked) -> String {
    match why {
        Unasked::Deaf => CallError::refused(
            "the Orrery window is starting",
            "run it again in a moment",
        ),
        Unasked::Full => CallError::refused("too many session actions wait", "run it again"),
        Unasked::Silent => CallError::fault(format!(
            "the Orrery window did not answer in {} s: look at the window, then run it again (a start may still finish)",
            ask.wait().as_secs()
        )),
    }
    .to_string()
}

fn act(ask: &ShellAsk, slot: Slot, what: &str, input: Value, caller: Value) -> Result<Value, String> {
    match ask.send(slot, json!({ "what": what, "input": input, "caller": caller })) {
        Ok(answer) => outcome(&answer),
        Err(why) => Err(unasked(ask, why)),
    }
}

/// Adds the four actions to the app's, asked through `ask`.
pub fn register(core: &Core, ask: Arc<ShellAsk>) {
    for (what, descriptor) in descriptors() {
        let asking = Arc::clone(&ask);
        let handler: HostAction = Arc::new(move |input, caller, reply| {
            if let Some(why) = unfit(what, &input) {
                return reply(Err(why));
            }
            // The place is taken here: a refused call starts no thread.
            let slot = match asking.reserve() {
                Ok(slot) => slot,
                Err(why) => return reply(Err(unasked(&asking, why))),
            };
            // Off the caller's thread: the shell has up to 20 s. The call is handed over once the thread is there, so
            // a thread that cannot start still leaves `reply` to refuse with.
            let (hand, take) = mpsc::sync_channel::<(Slot, Value, Value, Reply)>(1);
            let waiting = Arc::clone(&asking);
            let spawned = std::thread::Builder::new()
                .name("session-ask".to_owned())
                .spawn(move || {
                    if let Ok((slot, input, caller, reply)) = take.recv() {
                        reply(act(&waiting, slot, what, input, caller));
                    }
                });
            match spawned {
                Ok(_) => drop(hand.send((slot, input, caller, reply))),
                Err(e) => {
                    asking.release(slot);
                    reply(Err(CallError::refused(
                        format!("no thread could be started: {e}"),
                        "run it again",
                    )
                    .to_string()));
                }
            }
        });
        let id = format!("orrery.session.{what}");
        if let Err(e) = core.host_action(&id, &descriptor, handler) {
            orrery_app::log::warn("sessions", &format!("`{id}` is not offered to agents: {e}"));
        }
    }
}

/// Registers the four and takes the shell's answers. Only the shell reaches this channel: a view or an agent cannot
/// answer an ask.
pub fn serve(core: &Core) {
    let ask = Arc::new(ShellAsk::new(core.shell.clone(), EVENT, ASK_WAIT, MOST));
    register(core, Arc::clone(&ask));
    core.shell.clone().handle(CHANNEL, move |call: HostCall| {
        let d = call.data().clone();
        match d["op"].as_str().unwrap_or_default() {
            "asker" => {
                ask.ready();
                call.resolve(Value::Null);
            }
            "answer" => {
                let ok = d["id"].as_u64().is_some_and(|id| ask.answered(id, d));
                call.resolve(json!({ "ok": ok }));
            }
            other => call.reject(format!(
                "orrery.sessionActions: no op `{other}`: use asker or answer"
            )),
        }
    });
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;

    fn core() -> (tokio::runtime::Runtime, Core) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        (rt, core)
    }

    fn deaf(wait: Duration) -> Arc<ShellAsk> {
        Arc::new(ShellAsk::new(Default::default(), EVENT, wait, MOST))
    }

    #[test]
    fn the_four_session_actions_are_listed_exposed_and_owned_by_the_app() {
        let (_rt, core) = core();
        register(&core, deaf(ASK_WAIT));
        let listed = core.actions();
        let mut ids: Vec<&str> = listed
            .iter()
            .filter(|a| a.ext == "orrery" && a.action.exposed)
            .map(|a| a.action.id.as_str())
            .collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            [
                "orrery.session.focus",
                "orrery.session.list",
                "orrery.session.open",
                "orrery.session.rename"
            ]
        );
        let rename = listed
            .iter()
            .find(|a| a.action.id == "orrery.session.rename")
            .unwrap();
        assert_eq!(rename.action.input.keys().collect::<Vec<_>>(), ["id", "name"]);
    }

    #[test]
    fn a_session_action_before_the_shell_listens_is_refused_at_once() {
        let (_rt, core) = core();
        register(&core, deaf(ASK_WAIT));
        let (tx, rx) = mpsc::channel();
        core.run_action(
            "orrery.session.list",
            Value::Null,
            json!({ "kind": "agent", "session": "t-01" }),
            Box::new(move |r| drop(tx.send(r))),
        );
        let why = rx.try_recv().expect("answered before the call returned");
        assert!(why.unwrap_err().contains("the Orrery window is starting"));
    }

    #[test]
    fn the_shells_answer_is_passed_on_with_its_value_or_its_refusal() {
        assert_eq!(
            outcome(&json!({ "ok": true, "value": { "id": "s-1" } })),
            Ok(json!({ "id": "s-1" }))
        );
        let no = outcome(&json!({ "ok": false, "refused": { "why": "no session x", "fix": "list them" } }))
            .unwrap_err();
        assert!(no.contains("no session x") && no.contains("list them"), "{no}");
        assert!(outcome(&json!({ "ok": false })).is_err());
    }

    #[test]
    fn a_silent_window_is_a_fault_and_a_late_answer_is_dropped() {
        // A shell nothing runs yet takes the send and never answers.
        let ask = ShellAsk::new(Default::default(), EVENT, ASK_WAIT, MOST)
            .hurried(Duration::from_millis(20));
        ask.ready();
        let why = act(&ask, ask.reserve().unwrap(), "list", json!({}), Value::Null).unwrap_err();
        assert!(why.contains("did not answer in 20 s"), "{why}");
        assert!(!ask.answered(1, json!({ "ok": true })));
    }

    #[test]
    fn a_waiting_place_is_taken_before_the_thread_and_given_back() {
        let ask = deaf(ASK_WAIT);
        ask.ready();
        let mut held: Vec<Slot> = (0..MOST).map(|_| ask.reserve().unwrap()).collect();
        assert_eq!(ask.reserve().err(), Some(Unasked::Full));
        ask.release(held.pop().unwrap());
        assert!(ask.reserve().is_ok());
    }

    fn refusal(what: &str, input: Value) -> String {
        let (_rt, core) = core();
        register(&core, deaf(ASK_WAIT));
        let (tx, rx) = mpsc::channel();
        core.run_action(
            &format!("orrery.session.{what}"),
            input,
            json!({ "kind": "agent", "session": "t-01" }),
            Box::new(move |r| drop(tx.send(r))),
        );
        rx.try_recv()
            .expect("answered before the call returned")
            .unwrap_err()
    }

    #[test]
    fn a_name_with_a_hidden_or_direction_character_is_refused_before_the_window_is_asked() {
        let long = "a".repeat(81);
        for name in [
            "", &long, "a\tb", "a\"b", "a\u{a0}b", "a\u{ad}b", "a\u{200b}b", "a\u{202e}b", "a\u{2028}b",
            "a\u{2029}b", "a\u{2066}b", "a\u{feff}b", "a\u{e0041}b",
        ] {
            let why = refusal("rename", json!({ "id": "s-1", "name": name }));
            assert!(why.contains("the name does not fit"), "{name:?}: {why}");
        }
        // A name that fits gets as far as the window, which does not listen here.
        let why = refusal("rename", json!({ "id": "s-1", "name": "stripe retry é" }));
        assert!(why.contains("is starting"), "{why}");
    }

    #[test]
    fn an_id_that_is_not_an_id_is_refused_before_the_window_is_asked() {
        let long = "a".repeat(65);
        for what in ["open", "focus", "rename"] {
            for id in ["", &long, "My API", "s_1", "s-\u{202e}"] {
                let input = if what == "rename" {
                    json!({ "id": id, "name": "x" })
                } else {
                    json!({ "id": id })
                };
                let why = refusal(what, input);
                assert!(why.contains("not a session id"), "{what} {id:?}: {why}");
            }
        }
    }
}
