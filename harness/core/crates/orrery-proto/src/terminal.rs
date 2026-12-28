//! Terminals the node hosts (harness decision 0145).
//!
//! Node-level requests, beside `sessions.*`, one JSON object per line:
//!
//! ```json
//! {"t":"terminal.open","id":"r1","command":"claude","args":[],"cwd":"C:/p/shop","cols":120,"rows":30,"name":"claude · shop"}
//! {"t":"terminal.attach","id":"r2","terminal":"t-01"}
//! {"t":"terminal.output","terminal":"t-01","seq":1,"data":"G1sxbQ=="}
//! {"t":"terminal.exit","terminal":"t-01","code":0}
//! {"t":"terminal.notify","id":"r3","terminal":"t-01","state":"working"}
//! {"t":"terminal.state","terminal":"t-01","state":"working"}
//! {"t":"terminal.rename","id":"r4","terminal":"t-01","name":"review · shop"}
//! {"t":"terminal.renamed","terminal":"t-01","name":"review · shop"}
//! ```
//!
//! A needs-you that asks a permission (decision 0173), and its answer:
//!
//! ```json
//! {"t":"terminal.notify","id":"r7","terminal":"t-01","state":"needs-you","ask":"permission","text":"Claude needs your permission to use Bash"}
//! {"t":"terminal.state","terminal":"t-01","state":"needs-you","ask":{"id":1,"kind":"permission","text":"Claude needs your permission to use Bash"}}
//! {"t":"terminal.answer","id":"r8","terminal":"t-01","ask":1,"input":"MQ=="}
//! ```
//!
//! Version 2 of `terminal.attach` (decision 0166) answers a snapshot of the
//! screen instead of replaying output, and opens a subscription (`sub`) the
//! client acknowledges what it has taken on:
//!
//! ```json
//! {"t":"terminal.attach","id":"r5","terminal":"t-01","v":2}
//! {"t":"reply","reqId":"r5","ok":true,"value":{"terminal":"t-01","sub":7,"seq":41,"state":"running","size":{"cols":120,"rows":30},"snapshot":"G2M..."}}
//! {"t":"terminal.output","terminal":"t-01","sub":7,"seq":42,"data":"aGk="}
//! {"t":"terminal.ack","sub":7,"seq":42}
//! {"t":"terminal.resync","terminal":"t-01","sub":7,"seq":97,"size":{"cols":120,"rows":30},"snapshot":"G2M..."}
//! {"t":"terminal.size","terminal":"t-01","sub":7,"cols":100,"rows":30}
//! {"t":"terminal.detach","id":"r6","sub":7}
//! ```
//!
//! A terminal's state is read the way its launcher says (decision 0151):
//! `bell` (a bell is `needs-you`), `osc` (the default: the bell, and OSC 9;4
//! progress and OSC 9 / 777 notifications), or `hooks` (the bell, and what
//! the CLI's own hooks report with `orrery node notify`). Every terminal's
//! process gets its id in `ORRERY_TERMINAL`, its session in [`SESSION_ENV`]
//! and its node's id in [`NODE_ID_ENV`] (decision 0187).
//!
//! The request's `id` is read by the transport, not here.

use serde::{Deserialize, Serialize};

/// The tag prefix every terminal request carries.
pub const TERMINAL_PREFIX: &str = "terminal.";

/// The variable a terminal's process finds its session in: `terminal.open`'s
/// `session`, else the terminal's own id (decision 0187).
pub const SESSION_ENV: &str = "ORRERY_SESSION";

/// The variable a terminal's process finds the id of the node that started it in
/// (decision 0187).
pub const NODE_ID_ENV: &str = "ORRERY_NODE_ID";

/// What Orrery runs on the node's machine (decision 0160 §8), answered by the
/// node's terminal table beside `terminal.*`: `{"t":"node.processes","app":24608}`
/// (or `"app": null`). Answers `{ app, agents, extensions }`.
pub const NODE_PROCESSES: &str = "node.processes";

/// The longest name `terminal.rename` takes, in characters (after the
/// [`PLAIN_PREFIX`], when there is one).
pub const TERMINAL_NAME_MAX: usize = 80;

/// The name prefix of a plain terminal (the desktop's Terminal dock), not an
/// agent. A rename keeps it or keeps it away, so a rename never turns one kind
/// into the other.
pub const PLAIN_PREFIX: &str = "terminal:";

/// Output bytes a terminal keeps for a reattach: 256 KiB.
pub const TERMINAL_KEPT_BYTES: usize = 256 * 1024;

fn default_cols() -> u16 {
    80
}

fn default_rows() -> u16 {
    24
}

/// A request on the node's terminals (module docs).
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum TerminalRequest {
    /// Run `command` in a new pseudo-terminal. Answers `{ terminal }`.
    #[serde(rename = "terminal.open")]
    Open {
        /// The program: a name on `PATH` or a path.
        command: String,
        /// Its arguments.
        #[serde(default)]
        args: Vec<String>,
        /// Where it runs. Absent: the node's own directory.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        /// Columns. Default 80.
        #[serde(default = "default_cols")]
        cols: u16,
        /// Rows. Default 24.
        #[serde(default = "default_rows")]
        rows: u16,
        /// What to call it in a listing. Absent: the command.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// How its state is read: its launcher's `state`. Absent: `osc`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<StateRoute>,
        /// The session it belongs to, put in `ORRERY_SESSION` (decision 0187).
        /// Absent: the terminal's own id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        /// Variables its process gets besides the node's own: its launcher's `env`
        /// (decision 0205). The node's (`ORRERY_*`, `PATH`) win.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        env: std::collections::BTreeMap<String, String>,
    },
    /// What a terminal's CLI says it is doing (`orrery node notify`, from its
    /// hooks): `working`, `needs-you` or `done`. Answers `{}`.
    #[serde(rename = "terminal.notify")]
    Notify {
        /// Which terminal: its `ORRERY_TERMINAL`.
        terminal: String,
        /// What it is doing.
        state: TerminalState,
        /// With `needs-you` only: what it asks (decision 0173). The terminal
        /// keeps a [`TerminalAsk`] while that needs-you holds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<AskKind>,
        /// With `needs-you` only: its reply failed, so it asks nothing (decision 0205).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        failed: bool,
        /// The question's words, cut to [`TERMINAL_ASK_TEXT_MAX`] characters,
        /// control characters dropped.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// Type `input` (base64, at most [`TERMINAL_ANSWER_MAX`] bytes) only if the
    /// terminal still asks the question `ask` names (decision 0173); then it is
    /// an input. Answers `{}`; else the code [`NOT_ASKING`].
    #[serde(rename = "terminal.answer")]
    Answer {
        /// Which terminal.
        terminal: String,
        /// The [`TerminalAsk::id`] answered.
        ask: u64,
        /// The keys, base64: the launcher's `answers`.
        input: String,
    },
    /// Keys to the terminal, base64. Answers `{}`.
    #[serde(rename = "terminal.input")]
    Input {
        /// Which terminal.
        terminal: String,
        /// The bytes, base64.
        data: String,
        /// Text plus Enter: refused, with nothing written, while the agent asks something
        /// ([`ASKING`], [`MAY_BE_ASKING`]). None: keys, always written.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guard: Option<InputGuard>,
    },
    /// A new size. Answers `{}`.
    #[serde(rename = "terminal.resize")]
    Resize {
        /// Which terminal.
        terminal: String,
        /// Columns.
        cols: u16,
        /// Rows.
        rows: u16,
    },
    /// Stop its process and forget it. Answers `{ closed }`.
    #[serde(rename = "terminal.close")]
    Close {
        /// Which terminal.
        terminal: String,
    },
    /// Every terminal. Answers `{ terminals: [TerminalInfo] }`.
    #[serde(rename = "terminal.list")]
    List {},
    /// A new name, trimmed: 1 to [`TERMINAL_NAME_MAX`] characters, no
    /// control characters. A name starting [`PLAIN_PREFIX`] stays so, and one
    /// that does not cannot gain it. Answers `{ terminal, name }`; every
    /// attached connection hears `terminal.renamed`.
    #[serde(rename = "terminal.rename")]
    Rename {
        /// Which terminal.
        terminal: String,
        /// What to call it now.
        name: String,
    },
    /// Without `v` (or `v: 1`): the kept output, then live frames on the same
    /// connection; answers `{ terminal, seq, state }`, `seq` being the last one
    /// the replay covers. With `v: 2`: answers an [`AttachReply`] and nothing
    /// is replayed; attaching again on the same connection replaces the
    /// subscription.
    #[serde(rename = "terminal.attach")]
    Attach {
        /// Which terminal.
        terminal: String,
        /// The attach's version: absent or 1, or 2.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        v: Option<u8>,
    },
    /// A v2 client has taken every chunk up to `seq`. A post: no reply.
    #[serde(rename = "terminal.ack")]
    Ack {
        /// The subscription.
        sub: u64,
        /// The last chunk taken.
        seq: u64,
    },
    /// End a v2 subscription. Answers `{}`, also for one already ended.
    #[serde(rename = "terminal.detach")]
    Detach {
        /// The subscription.
        sub: u64,
    },
}

/// The tag of [`TerminalRequest::Ack`]: a post, never answered.
pub const TERMINAL_ACK: &str = "terminal.ack";

/// The longest question text a terminal keeps, in characters.
pub const TERMINAL_ASK_TEXT_MAX: usize = 300;

/// The most bytes `terminal.answer` types.
pub const TERMINAL_ANSWER_MAX: usize = 64;

/// The code of a `terminal.answer` whose question is no longer asked.
pub const NOT_ASKING: &str = "not_asking";

/// What a `terminal.answer` whose question is no longer asked says.
pub const NOT_ASKING_MESSAGE: &str = "the question is gone: it was answered or the agent moved on";

/// What refuses a `terminal.input` that is text and not keys.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputGuard {
    /// A question that is open, or may be.
    Asking,
    /// Only one known to be open: the person was told that one may be, and said yes.
    Asked,
}

/// The code of a guarded `terminal.input` while the agent asks something.
pub const ASKING: &str = "asking";

/// What it says.
pub const ASKING_MESSAGE: &str =
    "the agent is asking the person something: nothing was sent. Answer it first, then send again";

/// The code of a guarded `terminal.input` while nobody can tell whether the agent asks something.
pub const MAY_BE_ASKING: &str = "may_be_asking";

/// What it says.
pub const MAY_BE_ASKING_MESSAGE: &str = "the agent may be asking the person something: nothing was sent. Look at it first, then send with `guard: \"asked\"`";

/// The code a client acts on, for a terminal's refusal that has one.
#[must_use]
pub fn refusal_code(why: &str) -> Option<&'static str> {
    match why {
        NOT_ASKING_MESSAGE => Some(NOT_ASKING),
        ASKING_MESSAGE => Some(ASKING),
        MAY_BE_ASKING_MESSAGE => Some(MAY_BE_ASKING),
        _ => None,
    }
}

/// What a needs-you asks (decision 0173).
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AskKind {
    /// A permission prompt: the launcher's `answers.permission` answers it.
    Permission,
    /// A question only its conversation answers (decision 0205): one a program's own status record says, or a
    /// permission after something else of that agent went on. `terminal.notify` does not take it.
    Question,
}

/// The question a terminal's needs-you stands for, while it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalAsk {
    /// New for every `terminal.notify` that carries `ask`, per terminal.
    pub id: u64,
    /// What it asks.
    pub kind: AskKind,
    /// Its words, when the hook gave them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Columns and rows of a terminal, on the wire.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSize {
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
}

/// The answer to a v2 `terminal.attach`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachReply {
    /// Which terminal.
    pub terminal: String,
    /// The subscription: every frame to it carries it.
    pub sub: u64,
    /// The last chunk the snapshot holds; output goes on from `seq + 1`.
    pub seq: u64,
    /// What it is doing.
    pub state: TerminalState,
    /// What its needs-you asks, while it holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<TerminalAsk>,
    /// Its size, which the snapshot is drawn at.
    pub size: TerminalSize,
    /// Base64 bytes that redraw the screen, with its scrollback's tail, on a
    /// terminal of `size`; they start with a reset.
    pub snapshot: String,
}

/// How a terminal's state is read (decision 0151), as a launcher's `state`
/// and `terminal.open`'s `state` write it.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StateRoute {
    /// The bell only: a bell is `needs-you`.
    Bell,
    /// The bell, OSC 9;4 progress (`working`, `done`) and OSC 9 / OSC 777
    /// notifications (`needs-you`).
    #[default]
    Osc,
    /// The bell and the CLI's hooks (`orrery node notify`); OSC is ignored,
    /// so the two never disagree.
    Hooks,
}

/// What a terminal is doing.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerminalState {
    /// Its process runs, and nothing said more.
    #[serde(rename = "running")]
    Running,
    /// Its CLI says it is at work.
    #[serde(rename = "working")]
    Working,
    /// Its CLI says it finished and waits for the next prompt.
    #[serde(rename = "done")]
    Done,
    /// It rang the bell or asked for the person since the last input.
    #[serde(rename = "needs-you")]
    NeedsYou,
    /// Its process ended.
    #[serde(rename = "exited")]
    Exited,
}

/// One row of `terminal.list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalInfo {
    /// Its id.
    pub terminal: String,
    /// What to call it.
    pub name: String,
    /// The program it runs.
    pub command: String,
    /// Where it runs.
    pub cwd: String,
    /// When it started, Unix milliseconds.
    pub started: u64,
    /// What it is doing.
    pub state: TerminalState,
    /// What its needs-you asks, while it holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<TerminalAsk>,
    /// Its exit code, once exited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<i64>,
}

/// A frame a terminal streams to an attached connection.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum TerminalFrame {
    /// Output bytes, base64. `seq` rises by one per chunk; a gap means this
    /// connection fell behind and missed some (attach again to replay).
    #[serde(rename = "terminal.output")]
    Output {
        /// Which terminal.
        terminal: String,
        /// The chunk's number.
        seq: u64,
        /// The bytes, base64.
        data: String,
    },
    /// Its process ended.
    #[serde(rename = "terminal.exit")]
    Exit {
        /// Which terminal.
        terminal: String,
        /// The exit code.
        code: i64,
    },
    /// Its state changed (decision 0151); sent once after the replay too.
    #[serde(rename = "terminal.state")]
    State {
        /// Which terminal.
        terminal: String,
        /// What it is doing now.
        state: TerminalState,
        /// What its needs-you asks, while it holds; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<TerminalAsk>,
    },
    /// It was renamed (`terminal.rename`), by this connection or another.
    #[serde(rename = "terminal.renamed")]
    Renamed {
        /// Which terminal.
        terminal: String,
        /// Its name now.
        name: String,
    },
    /// To a v2 subscription that fell 1 MiB behind: what waited was dropped;
    /// clear, draw `snapshot`, go on from `seq + 1`.
    #[serde(rename = "terminal.resync")]
    Resync {
        /// Which terminal.
        terminal: String,
        /// The subscription.
        sub: u64,
        /// The last chunk the snapshot holds.
        seq: u64,
        /// The size it is drawn at.
        size: TerminalSize,
        /// Base64 bytes that redraw the screen, as in [`AttachReply`].
        snapshot: String,
    },
    /// To every v2 subscription: the terminal's size changed.
    #[serde(rename = "terminal.size")]
    Size {
        /// Which terminal.
        terminal: String,
        /// The subscription.
        sub: u64,
        /// Columns.
        cols: u16,
        /// Rows.
        rows: u16,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_reads_as_the_plan_writes_it() {
        let open: TerminalRequest = serde_json::from_str(
            r#"{"t":"terminal.open","id":"r1","command":"claude","args":[],"cwd":"C:/p/shop","cols":120,"rows":30,"name":"claude · shop"}"#,
        )
        .unwrap();
        assert!(matches!(
            open,
            TerminalRequest::Open {
                cols: 120,
                rows: 30,
                ..
            }
        ));
        let list: TerminalRequest = serde_json::from_str(r#"{"t":"terminal.list"}"#).unwrap();
        assert_eq!(list, TerminalRequest::List {});
        let out = TerminalFrame::Output {
            terminal: "t-01".into(),
            seq: 1,
            data: "G1sxbQ==".into(),
        };
        assert_eq!(
            serde_json::to_string(&out).unwrap(),
            r#"{"t":"terminal.output","terminal":"t-01","seq":1,"data":"G1sxbQ=="}"#
        );
        assert_eq!(
            serde_json::to_value(TerminalState::NeedsYou).unwrap(),
            "needs-you"
        );
        let notify: TerminalRequest =
            serde_json::from_str(r#"{"t":"terminal.notify","terminal":"t-01","state":"done"}"#)
                .unwrap();
        assert!(matches!(
            notify,
            TerminalRequest::Notify {
                state: TerminalState::Done,
                ..
            }
        ));
        let hooks: TerminalRequest =
            serde_json::from_str(r#"{"t":"terminal.open","command":"claude","state":"hooks"}"#)
                .unwrap();
        assert!(matches!(
            hooks,
            TerminalRequest::Open {
                state: Some(StateRoute::Hooks),
                session: None,
                ..
            }
        ));
        let session: TerminalRequest =
            serde_json::from_str(r#"{"t":"terminal.open","command":"sh","session":"shop"}"#)
                .unwrap();
        assert!(
            matches!(&session, TerminalRequest::Open { session: Some(s), .. } if s == "shop"),
            "{session:?}"
        );
        let frame = TerminalFrame::State {
            terminal: "t-01".into(),
            state: TerminalState::Working,
            ask: None,
        };
        assert_eq!(
            serde_json::to_string(&frame).unwrap(),
            r#"{"t":"terminal.state","terminal":"t-01","state":"working"}"#
        );
    }

    /// Decision 0173: a needs-you that asks, and its answer.
    #[test]
    fn an_ask_and_its_answer_read_as_the_decision_writes_them() {
        let notify: TerminalRequest = serde_json::from_str(
            r#"{"t":"terminal.notify","terminal":"t-01","state":"needs-you","ask":"permission","text":"Allow Bash?"}"#,
        )
        .unwrap();
        assert!(matches!(
            notify,
            TerminalRequest::Notify { ask: Some(AskKind::Permission), text: Some(ref t), .. } if t == "Allow Bash?"
        ));
        let unknown = serde_json::from_str::<TerminalRequest>(
            r#"{"t":"terminal.notify","terminal":"t-01","state":"needs-you","ask":"riddle"}"#,
        )
        .unwrap_err()
        .to_string();
        assert!(
            unknown.contains("permission"),
            "names what exists: {unknown}"
        );
        let answer: TerminalRequest = serde_json::from_str(
            r#"{"t":"terminal.answer","id":"r1","terminal":"t-01","ask":3,"input":"MQ=="}"#,
        )
        .unwrap();
        assert_eq!(
            answer,
            TerminalRequest::Answer {
                terminal: "t-01".into(),
                ask: 3,
                input: "MQ==".into()
            }
        );
        let frame = TerminalFrame::State {
            terminal: "t-01".into(),
            state: TerminalState::NeedsYou,
            ask: Some(TerminalAsk {
                id: 3,
                kind: AskKind::Permission,
                text: Some("Allow Bash?".into()),
            }),
        };
        assert_eq!(
            serde_json::to_string(&frame).unwrap(),
            r#"{"t":"terminal.state","terminal":"t-01","state":"needs-you","ask":{"id":3,"kind":"permission","text":"Allow Bash?"}}"#
        );
        // A v1 client's row: no `ask` key when nothing is asked.
        let row = TerminalInfo {
            terminal: "t-01".into(),
            name: "n".into(),
            command: "c".into(),
            cwd: "/".into(),
            started: 0,
            state: TerminalState::Running,
            ask: None,
            exit: None,
        };
        assert!(serde_json::to_value(&row).unwrap().get("ask").is_none());
    }

    #[test]
    fn the_v2_messages_read_as_the_plan_writes_them() {
        let attach: TerminalRequest =
            serde_json::from_str(r#"{"t":"terminal.attach","id":"r1","terminal":"t-01","v":2}"#)
                .unwrap();
        assert_eq!(
            attach,
            TerminalRequest::Attach {
                terminal: "t-01".into(),
                v: Some(2)
            }
        );
        let v1: TerminalRequest =
            serde_json::from_str(r#"{"t":"terminal.attach","terminal":"t-01"}"#).unwrap();
        assert_eq!(
            serde_json::to_string(&v1).unwrap(),
            r#"{"t":"terminal.attach","terminal":"t-01"}"#
        );
        let ack: TerminalRequest =
            serde_json::from_str(r#"{"t":"terminal.ack","sub":7,"seq":42}"#).unwrap();
        assert_eq!(ack, TerminalRequest::Ack { sub: 7, seq: 42 });
        let detach: TerminalRequest =
            serde_json::from_str(r#"{"t":"terminal.detach","id":"r2","sub":7}"#).unwrap();
        assert_eq!(detach, TerminalRequest::Detach { sub: 7 });
        let resync = TerminalFrame::Resync {
            terminal: "t-01".into(),
            sub: 7,
            seq: 97,
            size: TerminalSize {
                cols: 120,
                rows: 30,
            },
            snapshot: "G2M=".into(),
        };
        assert_eq!(
            serde_json::to_string(&resync).unwrap(),
            r#"{"t":"terminal.resync","terminal":"t-01","sub":7,"seq":97,"size":{"cols":120,"rows":30},"snapshot":"G2M="}"#
        );
        let size = TerminalFrame::Size {
            terminal: "t-01".into(),
            sub: 7,
            cols: 100,
            rows: 30,
        };
        assert_eq!(
            serde_json::to_string(&size).unwrap(),
            r#"{"t":"terminal.size","terminal":"t-01","sub":7,"cols":100,"rows":30}"#
        );
    }

    #[test]
    fn a_rename_and_its_frame_round_trip() {
        let wire = r#"{"t":"terminal.rename","terminal":"t-01","name":"new name"}"#;
        let rename: TerminalRequest = serde_json::from_str(
            r#"{"t":"terminal.rename","id":"r1","terminal":"t-01","name":"new name"}"#,
        )
        .unwrap();
        assert_eq!(
            rename,
            TerminalRequest::Rename {
                terminal: "t-01".into(),
                name: "new name".into()
            }
        );
        assert_eq!(serde_json::to_string(&rename).unwrap(), wire);
        let frame = TerminalFrame::Renamed {
            terminal: "t-01".into(),
            name: "new name".into(),
        };
        let text = serde_json::to_string(&frame).unwrap();
        assert_eq!(
            text,
            r#"{"t":"terminal.renamed","terminal":"t-01","name":"new name"}"#
        );
        assert_eq!(serde_json::from_str::<TerminalFrame>(&text).unwrap(), frame);
    }
}
