//! Terminals the node hosts (harness decision 0145).
//!
//! Node-level requests, beside `sessions.*`, one JSON object per line:
//!
//! ```json
//! {"t":"terminal.open","id":"r1","command":"claude","args":[],"cwd":"C:/p/shop","cols":120,"rows":30,"name":"claude · shop"}
//! {"t":"terminal.attach","id":"r2","terminal":"t-01"}
//! {"t":"terminal.output","terminal":"t-01","seq":1,"data":"G1sxbQ=="}
//! {"t":"terminal.exit","terminal":"t-01","code":0}
//! ```
//!
//! The request's `id` is read by the transport, not here.

use serde::{Deserialize, Serialize};

/// The tag prefix every terminal request carries.
pub const TERMINAL_PREFIX: &str = "terminal.";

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
    /// The kept output, then live frames on the same connection. Answers
    /// `{ terminal, seq }`, `seq` being the last one the replay covers.
    #[serde(rename = "terminal.attach")]
    Attach {
        /// Which terminal.
        terminal: String,
    },
}

/// What a terminal is doing.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerminalState {
    /// Its process runs.
    #[serde(rename = "running")]
    Running,
    /// It rang the bell since the last input: it probably waits for the person.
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
    }
}
