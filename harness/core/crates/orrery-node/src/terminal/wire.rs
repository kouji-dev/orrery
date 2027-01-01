//! The protocol: requests read into [`Ask`], and events, listings and replies
//! written as `orrery-proto` terminal frames. The only module that names those
//! types. v1 and v2 are two adapters: [`v1`] and [`v2`].
//!
//! Knows nothing of how anything is done.

use base64::Engine as _;
pub use orrery_proto::terminal::TerminalSaid;
use orrery_proto::terminal::{
    ACCOUNT_KEY_MAX, ACCOUNT_NAME_MAX, ACCOUNT_UNSET_MAX, AskKind as WireAskKind, AttachReply,
    InputGuard, LEFT_MAX, LEFT_NAME_MAX, LEFT_UNKNOWN_MESSAGE, LeftProgram, LeftWhy,
    NODE_PROCESSES, NOT_ASKING_MESSAGE, StateRoute, TERMINAL_ANSWER_MAX, TERMINAL_ASK_TEXT_MAX,
    TERMINAL_KEPT_BYTES, TERMINAL_PROMPT_MAX, TERMINAL_SAID_ANSWER_MAX, TerminalAccount,
    TerminalAsk, TerminalFrame, TerminalInfo, TerminalRequest, TerminalState, Words, account_key,
    account_variable, plain_line, plain_text, tool_name,
};
use serde_json::{Value, json};

use super::Event;
use super::log::ChunkSeq;
use super::signals::{Activity, AskKind, Asked, Route};
use super::size::TerminalSize;
use super::stream::SubId;
use super::tree::{Found, Why};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// Output bytes kept for a v1 replay.
pub const V1_KEPT_BYTES: usize = TERMINAL_KEPT_BYTES;

/// A request, read.
#[derive(Debug)]
pub enum Ask {
    /// `node.processes`: `app` is a process id or none.
    Processes { app: Option<u32> },
    /// Start a program.
    Open {
        command: String,
        args: Vec<String>,
        cwd: Option<String>,
        size: TerminalSize,
        name: Option<String>,
        route: Route,
        session: Option<String>,
        env: std::collections::BTreeMap<String, String>,
        account: Option<TerminalAccount>,
    },
    /// Keys, or with a `guard` text plus Enter.
    Input {
        terminal: String,
        data: Vec<u8>,
        guard: Option<InputGuard>,
    },
    /// A size asked for.
    Resize {
        terminal: String,
        size: TerminalSize,
    },
    /// Stop and forget; with `tree`, what it started too.
    Close { terminal: String, tree: bool },
    /// End what a close with `tree` named.
    EndLeft { terminal: String },
    /// What its hooks say it is doing, what a needs-you asks, and what was said.
    Notify {
        terminal: String,
        said: Activity,
        asked: Option<(AskKind, Option<String>)>,
        failed: bool,
        /// The tool that finished.
        tool: Option<String>,
        words: TerminalSaid,
    },
    /// The tool its CLI is about to ask a permission for: `""` when its hook named none.
    Asking {
        terminal: String,
        tool: String,
        listed: bool,
    },
    /// What was said in it.
    Said { terminal: String },
    /// Keys typed only if the question `ask` is still the one asked.
    Answer {
        terminal: String,
        ask: u64,
        input: Vec<u8>,
    },
    /// Every terminal.
    List,
    /// A new name.
    Rename { terminal: String, name: String },
    /// Stream it: `v2` with a snapshot, else the v1 replay.
    Attach { terminal: String, v2: bool },
    /// End a subscription.
    Detach { sub: SubId },
    /// A subscription took every chunk up to `seq`.
    Ack { sub: SubId, seq: ChunkSeq },
}

/// Read a request.
///
/// # Errors
///
/// What is wrong with it, saying what to do.
pub fn read(raw: &Value) -> Result<Ask, String> {
    let t = raw.get("t").and_then(Value::as_str).unwrap_or_default();
    if t == NODE_PROCESSES {
        let app =
            match raw.get("app") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(
                    || format!("{NODE_PROCESSES}: `app` is a process id or null, not {v}"),
                )?),
            };
        return Ok(Ask::Processes { app });
    }
    let request: TerminalRequest = serde_json::from_value(raw.clone())
        .map_err(|e| format!("{t}: {e}; see decision 0145 for its fields"))?;
    Ok(match request {
        TerminalRequest::Open {
            command,
            args,
            cwd,
            cols,
            rows,
            name,
            state,
            session,
            env,
            account: on,
        } => Ask::Open {
            command,
            args,
            cwd,
            size: TerminalSize::new(cols, rows),
            name,
            route: match state.unwrap_or_default() {
                StateRoute::Bell => Route::Bell,
                StateRoute::Hooks => Route::Hooks,
                _ => Route::Osc,
            },
            session,
            env,
            account: on.map(account).transpose()?,
        },
        TerminalRequest::Input {
            terminal,
            data,
            guard,
        } => Ask::Input {
            terminal,
            guard,
            data: B64
                .decode(data.as_bytes())
                .map_err(|e| format!("terminal.input: `data` is not base64: {e}"))?,
        },
        TerminalRequest::Resize {
            terminal,
            cols,
            rows,
        } => Ask::Resize {
            terminal,
            size: TerminalSize::new(cols, rows),
        },
        TerminalRequest::Close { terminal, tree } => Ask::Close { terminal, tree },
        TerminalRequest::Left {
            terminal,
            end: true,
        } => Ask::EndLeft { terminal },
        TerminalRequest::Left { .. } => {
            return Err(
                "terminal.left ends what `terminal.close` named: send `end: true`; to only see it, read that close's `left`"
                    .to_owned(),
            );
        }
        TerminalRequest::Notify {
            terminal,
            state,
            ask,
            failed,
            text,
            tool,
            prompt,
            answer,
        } => Ask::Notify {
            terminal,
            tool: tool
                .filter(|_| state == TerminalState::Working)
                .and_then(|t| tool_name(&t)),
            words: TerminalSaid {
                prompt: prompt
                    .filter(|_| state == TerminalState::Working)
                    .and_then(|p| words(&p, TERMINAL_PROMPT_MAX)),
                answer: answer
                    .filter(|_| state == TerminalState::Done)
                    .and_then(|a| words(&a, TERMINAL_SAID_ANSWER_MAX)),
            },
            failed: failed && state == TerminalState::NeedsYou,
            said: match state {
                TerminalState::Working => Activity::Working,
                TerminalState::NeedsYou => Activity::NeedsYou,
                TerminalState::Done => Activity::Done,
                _ => {
                    return Err("terminal.notify takes `working`, `needs-you` or `done`".to_owned());
                }
            },
            // `ask` counts only with `needs-you`.
            asked: match ask.filter(|_| state == TerminalState::NeedsYou) {
                None => None,
                Some(WireAskKind::Permission) => {
                    Some((AskKind::Permission, text.as_deref().and_then(clean)))
                }
                Some(_) => return Err("terminal.notify: `ask` takes `permission`".to_owned()),
            },
        },
        TerminalRequest::Asking {
            terminal,
            tool,
            answerable,
        } => {
            let tool = tool_name(&tool);
            Ask::Asking {
                terminal,
                listed: answerable && tool.is_some(),
                tool: tool.unwrap_or_default(),
            }
        }
        TerminalRequest::Said { terminal } => Ask::Said { terminal },
        TerminalRequest::Answer {
            terminal,
            ask,
            input,
        } => {
            let input = B64
                .decode(input.as_bytes())
                .map_err(|e| format!("terminal.answer: `input` is not base64: {e}"))?;
            if input.is_empty() || input.len() > TERMINAL_ANSWER_MAX {
                return Err(format!(
                    "terminal.answer types 1 to {TERMINAL_ANSWER_MAX} bytes, not {}: send the launcher's `answers` keys, or `terminal.input` for more",
                    input.len()
                ));
            }
            Ask::Answer {
                terminal,
                ask,
                input,
            }
        }
        TerminalRequest::List {} => Ask::List,
        TerminalRequest::Rename { terminal, name } => Ask::Rename { terminal, name },
        TerminalRequest::Attach { terminal, v } => Ask::Attach {
            terminal,
            v2: match v {
                None | Some(1) => false,
                Some(2) => true,
                Some(v) => {
                    return Err(format!(
                        "terminal.attach: this node speaks `v` 1 and 2, not {v}; update the node's Orrery"
                    ));
                }
            },
        },
        TerminalRequest::Detach { sub } => Ask::Detach { sub: SubId(sub) },
        TerminalRequest::Ack { sub, seq } => Ask::Ack {
            sub: SubId(sub),
            seq: ChunkSeq(seq),
        },
        _ => {
            return Err(format!(
                "`{t}` is not a terminal request this node knows; update Orrery"
            ));
        }
    })
}

/// A question's words as a terminal keeps them: [`plain_line`], at most [`TERMINAL_ASK_TEXT_MAX`] characters.
pub(super) fn clean(text: &str) -> Option<String> {
    plain_line(text, TERMINAL_ASK_TEXT_MAX)
}

/// Words of the conversation as a terminal keeps them.
fn words(given: &Words, max: usize) -> Option<Words> {
    plain_text(&given.0, max).map(Words)
}

/// `terminal.said`'s answer.
#[must_use]
pub fn said(words: &TerminalSaid) -> Value {
    json!(words)
}

/// Say in `answer` what still runs: `left`, at most [`LEFT_MAX`] of them with `more` for the others, or `null` when
/// that is not known. A name is a program's own word: one plain line.
pub fn left(answer: &mut Value, found: Option<&[Found]>) {
    let Some(found) = found else {
        answer["left"] = Value::Null;
        return;
    };
    if found.len() > LEFT_MAX {
        answer["more"] = json!(found.len() - LEFT_MAX);
    }
    let named: Vec<LeftProgram> = found
        .iter()
        .take(LEFT_MAX)
        .map(|p| LeftProgram {
            pid: p.pid,
            name: plain_line(&p.name, LEFT_NAME_MAX).unwrap_or_else(|| "a program".to_owned()),
            why: match p.why {
                Why::Running => LeftWhy::Running,
                Why::Window => LeftWhy::Window,
                Why::Refused => LeftWhy::Refused,
                Why::Stayed => LeftWhy::Stayed,
            },
        })
        .collect();
    answer["left"] = json!(named);
}

/// `terminal.left` for a terminal whose left programs are not known.
#[must_use]
pub fn left_unknown() -> String {
    LEFT_UNKNOWN_MESSAGE.to_owned()
}

/// `terminal.answer` to a question no longer asked.
#[must_use]
pub fn not_asking() -> String {
    NOT_ASKING_MESSAGE.to_owned()
}

/// What a needs-you asks, on the wire.
fn ask(a: &Asked) -> TerminalAsk {
    TerminalAsk {
        id: a.id,
        kind: match a.kind {
            AskKind::Permission => WireAskKind::Permission,
            AskKind::Question => WireAskKind::Question,
        },
        text: a.text.clone(),
        tool: a.tool.clone(),
    }
}

/// `terminal.attach` without a way to stream back.
#[must_use]
pub fn attach_needs_a_stream() -> String {
    "terminal.attach streams its output: send it over the node's pipe or WebSocket, not `POST /control`".to_owned()
}

fn state(activity: Activity) -> TerminalState {
    match activity {
        Activity::Running => TerminalState::Running,
        Activity::Working => TerminalState::Working,
        Activity::Done => TerminalState::Done,
        Activity::NeedsYou => TerminalState::NeedsYou,
        Activity::Exited => TerminalState::Exited,
    }
}

/// The account of a `terminal.open`, or why nothing opens: a part of it dropped quietly would start the agent on the usual
/// account. No value is repeated: one of them may be a key.
fn account(on: TerminalAccount) -> Result<TerminalAccount, String> {
    let why = if plain_line(&on.name, ACCOUNT_NAME_MAX).as_ref() != Some(&on.name) {
        format!("its `name` is one line of 1 to {ACCOUNT_NAME_MAX} characters")
    } else if on.env.len() != 1 + usize::from(on.key.is_some()) {
        "its `env` has one variable, the one that moves the agent to it, and with `key` the one of that name too"
            .to_owned()
    } else if on.key.as_ref().is_some_and(|k| !on.env.contains_key(k)) {
        "its `key` is the name of the one in `env` that holds the key".to_owned()
    } else if on.unset.len() > ACCOUNT_UNSET_MAX {
        format!("its `unset` has at most {ACCOUNT_UNSET_MAX} names")
    } else if let Some(name) = on
        .env
        .keys()
        .chain(&on.unset)
        .find(|name| !account_variable(name))
    {
        format!(
            "`{name}` is not one it may set or take away: name a variable of the agent, never `PATH`, `HOME` or `ORRERY_*`"
        )
    } else if let Some(name) = on.key.as_ref().filter(|k| !account_key(&on.env[*k])) {
        format!(
            "the key in `{name}` is 1 to {ACCOUNT_KEY_MAX} printable ASCII characters with no space"
        )
    } else if let Some((name, _)) = on
        .env
        .iter()
        .filter(|(name, _)| Some(*name) != on.key.as_ref())
        .find(|(_, v)| v.contains('\0') || !std::path::Path::new(v).is_absolute())
    {
        format!("`{name}` is the account's folder: send its whole path")
    } else {
        return Ok(on);
    };
    Err(format!(
        "terminal.open: `account`: {why}. Nothing was opened"
    ))
}

/// One row of `terminal.list`.
pub struct Row<'a> {
    pub terminal: &'a str,
    pub name: &'a str,
    pub command: &'a str,
    pub cwd: &'a str,
    pub started: u64,
    pub activity: Activity,
    pub ask: Option<&'a Asked>,
    pub exit: Option<i64>,
    pub account: Option<&'a str>,
}

/// `terminal.list`'s answer.
#[must_use]
pub fn list(rows: &[Row<'_>]) -> Value {
    let rows: Vec<TerminalInfo> = rows
        .iter()
        .map(|r| TerminalInfo {
            terminal: r.terminal.to_owned(),
            name: r.name.to_owned(),
            command: r.command.to_owned(),
            cwd: r.cwd.to_owned(),
            started: r.started,
            state: state(r.activity),
            ask: r.ask.map(ask),
            exit: r.exit,
            account: r.account.map(str::to_owned),
        })
        .collect();
    json!({ "terminals": rows })
}

/// The v1 adapter: a replay, then every event as it comes.
pub mod v1 {
    use base64::Engine as _;

    use super::super::signals::Activity;
    use super::{B64, ChunkSeq, Event, TerminalFrame, Value, ask, json, state};

    /// The answer to a v1 attach.
    #[must_use]
    pub fn attached(terminal: &str, seq: ChunkSeq, activity: Activity) -> Value {
        json!({ "terminal": terminal, "seq": seq.0, "state": state(activity) })
    }

    /// The replay: the kept bytes as one output frame.
    #[must_use]
    pub fn replay(terminal: &str, seq: ChunkSeq, kept: &[u8]) -> Value {
        frame(TerminalFrame::Output {
            terminal: terminal.to_owned(),
            seq: seq.0,
            data: B64.encode(kept),
        })
    }

    /// `event` as a v1 frame; `None` for what v1 does not hear (a size).
    #[must_use]
    pub fn event(terminal: &str, event: &Event) -> Option<Value> {
        let terminal = terminal.to_owned();
        Some(frame(match event {
            Event::Output { seq, data } => TerminalFrame::Output {
                terminal,
                seq: seq.0,
                data: B64.encode(data),
            },
            Event::State { activity, asked } => TerminalFrame::State {
                terminal,
                state: state(*activity),
                ask: asked.as_ref().map(ask),
            },
            Event::Renamed(name) => TerminalFrame::Renamed {
                terminal,
                name: name.clone(),
            },
            Event::Exit { code } => TerminalFrame::Exit {
                terminal,
                code: *code,
            },
            Event::Size(_) => return None,
        }))
    }

    pub(super) fn frame(f: TerminalFrame) -> Value {
        serde_json::to_value(f).unwrap_or_default()
    }
}

/// The v2 adapter: a snapshot, then frames that carry the subscription.
pub mod v2 {
    use base64::Engine as _;

    use super::super::signals::{Activity, Asked};
    use super::{
        AttachReply, B64, ChunkSeq, Event, SubId, TerminalFrame, TerminalSize, Value, ask, state,
    };

    fn size(s: TerminalSize) -> orrery_proto::terminal::TerminalSize {
        orrery_proto::terminal::TerminalSize {
            cols: s.cols,
            rows: s.rows,
        }
    }

    /// The answer to a v2 attach.
    #[must_use]
    pub fn attached(
        terminal: &str,
        sub: SubId,
        seq: ChunkSeq,
        (activity, asked): (Activity, Option<&Asked>),
        at: TerminalSize,
        snapshot: &[u8],
    ) -> Value {
        serde_json::to_value(AttachReply {
            terminal: terminal.to_owned(),
            sub: sub.0,
            seq: seq.0,
            state: state(activity),
            ask: asked.map(ask),
            size: size(at),
            snapshot: B64.encode(snapshot),
        })
        .unwrap_or_default()
    }

    /// `terminal.resync`.
    #[must_use]
    pub fn resync(
        terminal: &str,
        sub: SubId,
        seq: ChunkSeq,
        at: TerminalSize,
        snapshot: &[u8],
    ) -> Value {
        super::v1::frame(TerminalFrame::Resync {
            terminal: terminal.to_owned(),
            sub: sub.0,
            seq: seq.0,
            size: size(at),
            snapshot: B64.encode(snapshot),
        })
    }

    /// `event` as a frame to `sub`.
    #[must_use]
    pub fn event(terminal: &str, sub: SubId, event: &Event) -> Value {
        if let Event::Size(s) = event {
            return super::v1::frame(TerminalFrame::Size {
                terminal: terminal.to_owned(),
                sub: sub.0,
                cols: s.cols,
                rows: s.rows,
            });
        }
        let mut frame = super::v1::event(terminal, event).unwrap_or_default();
        if let Some(obj) = frame.as_object_mut() {
            obj.insert("sub".to_owned(), sub.0.into());
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn what_still_runs_is_bounded_and_null_when_not_known() {
        let mut answer = json!({});
        left(&mut answer, None);
        assert_eq!(answer, json!({ "left": null }));
        let found: Vec<Found> = (0..LEFT_MAX as u32 + 2)
            .map(|pid| Found {
                pid,
                started: None,
                name: "node".into(),
                why: Why::Running,
            })
            .collect();
        for (given, more) in [(LEFT_MAX, None), (LEFT_MAX + 2, Some(2))] {
            let mut answer = json!({});
            left(&mut answer, Some(&found[..given]));
            assert_eq!(answer["left"].as_array().unwrap().len(), LEFT_MAX);
            assert_eq!(answer["more"].as_u64(), more);
        }
    }

    #[test]
    fn requests_read_into_asks() {
        let attach = read(&json!({ "t": "terminal.attach", "terminal": "t-01", "v": 2 })).unwrap();
        assert!(matches!(attach, Ask::Attach { v2: true, .. }));
        let v1 = read(&json!({ "t": "terminal.attach", "terminal": "t-01" })).unwrap();
        assert!(matches!(v1, Ask::Attach { v2: false, .. }));
        let v3 = read(&json!({ "t": "terminal.attach", "terminal": "t-01", "v": 3 })).unwrap_err();
        assert!(v3.contains("update"), "{v3}");
        let ack = read(&json!({ "t": "terminal.ack", "sub": 7, "seq": 42 })).unwrap();
        assert!(matches!(
            ack,
            Ask::Ack {
                sub: SubId(7),
                seq: ChunkSeq(42)
            }
        ));
        let bad =
            read(&json!({ "t": "terminal.input", "terminal": "t", "data": "!" })).unwrap_err();
        assert!(bad.contains("base64"), "{bad}");
        let notify = read(&json!({ "t": "terminal.notify", "terminal": "t", "state": "exited" }))
            .unwrap_err();
        assert!(notify.contains("working"), "{notify}");
        let left = read(&json!({ "t": "terminal.left", "terminal": "t" })).unwrap_err();
        assert!(left.contains("`end: true`"), "{left}");
        let app = read(&json!({ "t": "node.processes", "app": "me" })).unwrap_err();
        assert!(app.contains("a process id or null"), "{app}");
    }

    /// What cannot be put whole opens nothing: the agent would run on the usual account.
    #[test]
    fn an_account_that_does_not_hold_opens_nothing() {
        let open = |account: Value| {
            read(&json!({ "t": "terminal.open", "command": "claude", "account": account }))
        };
        let folder = std::env::temp_dir();
        let work = json!({ "name": "Work", "env": { "CLAUDE_CONFIG_DIR": folder }, "unset": ["ANTHROPIC_API_KEY"] });
        assert!(matches!(
            open(work.clone()),
            Ok(Ask::Open {
                account: Some(_),
                ..
            })
        ));
        let many: Vec<String> = (0..=ACCOUNT_UNSET_MAX).map(|n| format!("A{n}")).collect();
        for (key, value) in [
            ("name", json!("")),
            ("name", json!("Wo\nrk")),
            ("name", json!("W".repeat(ACCOUNT_NAME_MAX + 1))),
            ("env", json!({})),
            ("env", json!({ "PATH": folder })),
            ("env", json!({ "orrery_session_proof": folder })),
            ("env", json!({ "A,B": folder })),
            ("env", json!({ "A": format!("{}\u{0}", folder.display()) })),
            ("env", json!({ "A": folder, "B": folder })),
            ("env", json!({ "A": "" })),
            ("env", json!({ "A": "w" })),
            ("env", json!({ "A": "~/w" })),
            ("unset", json!(["ORRERY_SESSION_PROOF"])),
            ("unset", json!(["path"])),
            ("unset", json!([""])),
            ("unset", json!(many)),
        ] {
            let mut bad = work.clone();
            bad[key] = value.clone();
            let why = open(bad).expect_err(key);
            assert!(why.contains("Nothing was opened"), "{key} {value}: {why}");
        }
    }

    #[test]
    fn an_account_with_a_key_holds_or_opens_nothing() {
        let open = |account: Value| {
            read(&json!({ "t": "terminal.open", "command": "acme", "account": account }))
        };
        let folder = std::env::temp_dir();
        let work = json!({ "name": "Work", "env": { "ACME_HOME": folder, "ACME_KEY": "planted-key" }, "key": "ACME_KEY" });
        assert!(matches!(
            open(work.clone()),
            Ok(Ask::Open { account: Some(a), .. }) if a.env["ACME_KEY"] == "planted-key"
        ));
        let env = |key: &str| json!({ "ACME_HOME": folder, "ACME_KEY": key });
        let long = "planted".repeat(ACCOUNT_KEY_MAX / 7 + 1);
        for (key, value) in [
            ("key", Value::Null),
            ("key", json!("ACME_TOKEN")),
            // The two the other way round: what is then read as the folder is the key.
            ("key", json!("ACME_HOME")),
            ("env", env("")),
            ("env", env(&long)),
            ("env", env("planted\nkey")),
            ("env", env("planted key")),
            ("env", env("planted-é")),
            ("env", json!({ "ACME_HOME": "w", "ACME_KEY": "planted-key" })),
            ("env", json!({ "ACME_KEY": "planted-key" })),
            (
                "env",
                json!({ "ACME_HOME": folder, "ACME_KEY": "planted-key", "B": folder }),
            ),
        ] {
            let mut bad = work.clone();
            bad[key] = value;
            let why = open(bad.clone()).expect_err(key);
            assert!(why.contains("Nothing was opened"), "{bad}: {why}");
            assert!(!why.contains("planted"), "{why}");
        }
    }

    /// Decision 0173: what a hook says it asks, and an answer's limits.
    #[test]
    fn an_ask_is_read_and_its_text_cleaned() {
        let notify = |state: &str, text: &str| {
            read(
                &json!({ "t": "terminal.notify", "terminal": "t", "state": state, "ask": "permission", "text": text }),
            )
        };
        let Ask::Notify { asked, .. } = notify("needs-you", "Allow\n\x1b[31mBash\x07?").unwrap()
        else {
            panic!("a notify")
        };
        assert_eq!(
            asked,
            Some((AskKind::Permission, Some("Allow [31mBash?".into())))
        );
        let Ask::Notify { asked, .. } = notify("working", "x").unwrap() else {
            panic!("a notify")
        };
        assert_eq!(asked, None, "`ask` counts only with needs-you");
        let Ask::Notify { asked, .. } = notify("needs-you", "\x1b\n").unwrap() else {
            panic!("a notify")
        };
        assert_eq!(
            asked,
            Some((AskKind::Permission, None)),
            "nothing left is no text"
        );
        let Ask::Notify { asked, .. } = notify("needs-you", &"é".repeat(400)).unwrap() else {
            panic!("a notify")
        };
        assert_eq!(
            asked.unwrap().1.unwrap().chars().count(),
            TERMINAL_ASK_TEXT_MAX
        );
        let unknown = read(&json!({ "t": "terminal.notify", "terminal": "t", "state": "needs-you", "ask": "question" }))
            .unwrap_err();
        assert!(unknown.contains("permission"), "{unknown}");
        let answer = |input: &[u8]| {
            read(
                &json!({ "t": "terminal.answer", "terminal": "t", "ask": 1, "input": B64.encode(input) }),
            )
        };
        assert!(matches!(answer(b"1").unwrap(), Ask::Answer { ask: 1, .. }));
        let long = answer(&[b'1'; 65]).unwrap_err();
        assert!(long.contains("1 to 64 bytes"), "{long}");
    }

    /// Decision 0216: only a whole name counts, and a finished tool only with `working`.
    #[test]
    fn a_tool_is_read_whole_or_not_at_all() {
        let asking = |tool: &str| {
            let read = read(
                &json!({ "t": "terminal.asking", "terminal": "t", "tool": tool, "answerable": true }),
            );
            let Ask::Asking { tool, listed, .. } = read.unwrap() else {
                panic!("an asking")
            };
            (tool, listed)
        };
        assert_eq!(asking("Bash"), ("Bash".to_owned(), true));
        for bad in ["", "Bash\n", &"a".repeat(129)] {
            assert_eq!(asking(bad), (String::new(), false), "{bad:?}");
        }
        let finished = |state: &str| {
            let read = read(
                &json!({ "t": "terminal.notify", "terminal": "t", "state": state, "tool": "Bash" }),
            );
            let Ask::Notify { tool, .. } = read.unwrap() else {
                panic!("a notify")
            };
            tool
        };
        assert_eq!(finished("working").as_deref(), Some("Bash"));
        assert_eq!(finished("done"), None);
    }

    #[test]
    fn what_was_said_is_cut_and_counts_with_its_own_state_only() {
        let notify = |state: &str, prompt: &str, answer: &str| {
            let read = read(
                &json!({ "t": "terminal.notify", "terminal": "t", "state": state, "prompt": prompt, "answer": answer }),
            )
            .unwrap();
            assert!(!format!("{read:?}").contains("refunds"), "{read:?}");
            let Ask::Notify { words, .. } = read else {
                panic!("a notify")
            };
            said(&words)
        };
        assert_eq!(
            notify("working", "Rework\r\nrefunds\x07", "x"),
            json!({ "prompt": "Rework\nrefunds" })
        );
        assert_eq!(
            notify("done", "x", "refunds done"),
            json!({ "answer": "refunds done" })
        );
        assert_eq!(notify("needs-you", "x", "y"), json!({}));
        assert_eq!(notify("working", "\u{200B}\n", ""), json!({}));
        let long = "é".repeat(3000);
        for (state, key, max) in [
            ("working", "prompt", TERMINAL_PROMPT_MAX),
            ("done", "answer", TERMINAL_SAID_ANSWER_MAX),
        ] {
            let kept = notify(state, &long, &long);
            assert_eq!(kept[key].as_str().unwrap().chars().count(), max);
        }
    }

    #[test]
    fn v2_frames_carry_the_subscription_and_v1_frames_do_not() {
        let out = Event::Output {
            seq: ChunkSeq(3),
            data: Arc::from(&b"hi"[..]),
        };
        let one = v1::event("t-01", &out).unwrap();
        assert_eq!(
            one,
            json!({ "t": "terminal.output", "terminal": "t-01", "seq": 3, "data": "aGk=" })
        );
        let two = v2::event("t-01", SubId(7), &out);
        assert_eq!(two["sub"], 7);
        let size = Event::Size(TerminalSize::new(100, 30));
        assert!(v1::event("t-01", &size).is_none());
        assert_eq!(
            v2::event("t-01", SubId(7), &size),
            json!({ "t": "terminal.size", "terminal": "t-01", "sub": 7, "cols": 100, "rows": 30 })
        );
        let reply = v2::attached(
            "t-01",
            SubId(7),
            ChunkSeq(3),
            (Activity::Running, None),
            TerminalSize::new(80, 24),
            b"\x1bc",
        );
        assert_eq!(reply["size"], json!({ "cols": 80, "rows": 24 }));
        assert_eq!(reply["snapshot"], "G2M=");
        assert_eq!(reply["state"], "running");
    }
}
