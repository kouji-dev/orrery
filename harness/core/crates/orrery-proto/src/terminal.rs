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
//! A terminal's state is read the way its launcher says (decision 0151):
//! `bell` (a bell is `needs-you`), `osc` (the default: the bell, and OSC 9;4
//! progress and OSC 9 / 777 notifications), or `hooks` (the bell, and what
//! the CLI's own hooks report with `orrery node notify`). Every terminal's
//! process gets its id in `ORRERY_TERMINAL`.
//!
//! The request's `id` is read by the transport, not here.

use serde::{Deserialize, Serialize};

/// The tag prefix every terminal request carries.
pub const TERMINAL_PREFIX: &str = "terminal.";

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
    },
    /// What a terminal's CLI says it is doing (`orrery node notify`, from its
    /// hooks): `working`, `needs-you` or `done`. Answers `{}`.
    #[serde(rename = "terminal.notify")]
    Notify {
        /// Which terminal: its `ORRERY_TERMINAL`.
        terminal: String,
        /// What it is doing.
        state: TerminalState,
    },
    /// Keys to the terminal, base64. Answers `{}`.
    #[serde(rename = "terminal.input")]
    Input {
        /// Which terminal.
        terminal: String,
        /// The bytes, base64.
        data: String,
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
    /// The kept output, then live frames on the same connection. Answers
    /// `{ terminal, seq }`, `seq` being the last one the replay covers.
    #[serde(rename = "terminal.attach")]
    Attach {
        /// Which terminal.
        terminal: String,
    },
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
    },
    /// It was renamed (`terminal.rename`), by this connection or another.
    #[serde(rename = "terminal.renamed")]
    Renamed {
        /// Which terminal.
        terminal: String,
        /// Its name now.
        name: String,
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
                ..
            }
        ));
        let frame = TerminalFrame::State {
            terminal: "t-01".into(),
            state: TerminalState::Working,
        };
        assert_eq!(
            serde_json::to_string(&frame).unwrap(),
            r#"{"t":"terminal.state","terminal":"t-01","state":"working"}"#
        );
    }

    #[test]
    fn a_rename_and_its_frame_round_trip() {
        let wire = r#"{"t":"terminal.rename","terminal":"t-01","name":"new name"}"#;
        let rename: TerminalRequest =
            serde_json::from_str(r#"{"t":"terminal.rename","id":"r1","terminal":"t-01","name":"new name"}"#)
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
