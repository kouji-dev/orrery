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
//! A needs-you that asks a permission for a tool its launcher lists (decisions 0173, 0216), and its answer:
//!
//! ```json
//! {"t":"terminal.asking","id":"r6","terminal":"t-01","tool":"Bash","answerable":true}
//! {"t":"terminal.notify","id":"r7","terminal":"t-01","state":"needs-you","ask":"permission","text":"Claude needs your permission to use Bash"}
//! {"t":"terminal.state","terminal":"t-01","state":"needs-you","ask":{"id":1,"kind":"permission","text":"Claude needs your permission to use Bash","tool":"Bash"}}
//! {"t":"terminal.answer","id":"r8","terminal":"t-01","ask":1,"input":"MQ=="}
//! ```
//!
//! What was said in a terminal, as its hooks gave it: on request only, never in a frame:
//!
//! ```json
//! {"t":"terminal.notify","id":"r11","terminal":"t-01","state":"done","answer":"Refunds now keep the order's currency."}
//! {"t":"terminal.said","id":"r12","terminal":"t-01"}
//! {"t":"reply","reqId":"r12","ok":true,"value":{"prompt":"Rework refunds","answer":"Refunds now keep the order's currency."}}
//! ```
//!
//! An agent on another of the person's accounts: the node takes `unset` away, puts the account's `env`, and names what
//! was there and is gone, never a value. A node that does this lists [`TERMINAL_OPEN_ACCOUNT`] in `node.info`:
//!
//! ```json
//! {"t":"terminal.open","id":"r13","command":"claude","account":{"name":"Work","env":{"CLAUDE_CONFIG_DIR":"C:/Users/me/.claude-work"},"unset":["ANTHROPIC_API_KEY"]}}
//! {"t":"reply","reqId":"r13","ok":true,"value":{"terminal":"t-01","started":1767139200000,"without":["ANTHROPIC_API_KEY"]}}
//! ```
//!
//! For an agent whose sign-in does not move with its folder, `env` has its key too, and `key` names which of the two it
//! is. A node that takes it lists [`TERMINAL_OPEN_ACCOUNT_KEY`]:
//!
//! ```json
//! {"t":"terminal.open","id":"r14","command":"copilot","account":{"name":"Work","env":{"COPILOT_HOME":"C:/Users/me/.copilot-work","COPILOT_GITHUB_TOKEN":"…"},"key":"COPILOT_GITHUB_TOKEN"}}
//! ```
//!
//! A Stop that ends what the program started, and what it left running (named, never ended by the Stop):
//!
//! ```json
//! {"t":"terminal.close","id":"r9","terminal":"t-01","tree":true}
//! {"t":"reply","reqId":"r9","ok":true,"value":{"closed":"t-01","left":[{"pid":4120,"name":"node","why":"running"}]}}
//! {"t":"terminal.left","id":"r10","terminal":"t-01","end":true}
//! {"t":"reply","reqId":"r10","ok":true,"value":{"left":[]}}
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
//! process gets its id in `ORRERY_TERMINAL`, its session in [`SESSION_ENV`],
//! its node's id in [`NODE_ID_ENV`] (decision 0187) and its proof in
//! [`PROOF_ENV`].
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

/// The variable a session's programs find their proof in: what shows the node that `orrery command` really runs in
/// that session. Its name has none of the words agent CLIs hide variables by (`KEY`, `SECRET`, `TOKEN`, `AUTH`, …).
/// Never printed, logged or listed.
pub const PROOF_ENV: &str = "ORRERY_SESSION_PROOF";

/// The variables that put a terminal on an account, by name and joined by `,`: a node started from inside that terminal
/// leaves them behind.
pub const ACCOUNT_VARS_ENV: &str = "ORRERY_ACCOUNT_VARS";

/// What `node.info` lists, beside the requests, when `terminal.open` takes an `account`. A node that does not list it
/// ignores the field and would start the agent on the usual account: send it none.
pub const TERMINAL_OPEN_ACCOUNT: &str = "terminal.open.account";

/// What `node.info` lists too when that `account` may hold a `key`. A node that does not list it refuses two variables:
/// ask before the key is had.
pub const TERMINAL_OPEN_ACCOUNT_KEY: &str = "terminal.open.account.key";

/// The longest key of an account, in bytes.
pub const ACCOUNT_KEY_MAX: usize = 8192;

/// Whether `key` is one: 1 to [`ACCOUNT_KEY_MAX`] printable ASCII characters with no space.
#[must_use]
pub fn account_key(key: &str) -> bool {
    (1..=ACCOUNT_KEY_MAX).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic())
}

/// The longest name of an account, in characters.
pub const ACCOUNT_NAME_MAX: usize = 32;

/// Whether an account may move or take away the variable `name`: one of its agent's own. Never what the node says
/// (`ORRERY_*`), nor what other programs than the agent live by or are loaded with.
#[must_use]
pub fn account_variable(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !["PATH", "HOME", "USERPROFILE", "NODE_OPTIONS"].contains(&upper.as_str())
        && !["ORRERY_", "LD_", "DYLD_"]
            .iter()
            .any(|own| upper.starts_with(own))
}

/// The most variables an account takes away.
pub const ACCOUNT_UNSET_MAX: usize = 64;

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
        /// The person's account its agent runs on. Absent: the usual one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<TerminalAccount>,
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
        /// With `working` only: the tool that finished, as [`Asking`](Self::Asking) named it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool: Option<String>,
        /// With `working` only: what the person asked. The terminal keeps the first one it is given
        /// ([`TerminalSaid`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<Words>,
        /// With `done` only: what the agent answered. The terminal keeps the last one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer: Option<Words>,
    },
    /// Which tool a terminal's CLI is about to ask a permission for (`orrery node asking`, from its hook; decision
    /// 0216). It changes no state. Answers `{}`.
    #[serde(rename = "terminal.asking")]
    Asking {
        /// Which terminal: its `ORRERY_TERMINAL`.
        terminal: String,
        /// The tool, a [`tool_name`]; anything else is a tool nobody named.
        #[serde(default)]
        tool: String,
        /// The launcher lists it: its `answers.permission` keys answer its prompt.
        #[serde(default)]
        answerable: bool,
    },
    /// What was said in a terminal. Answers a [`TerminalSaid`], `{}` when nothing is known.
    #[serde(rename = "terminal.said")]
    Said {
        /// Which terminal.
        terminal: String,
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
    /// Stop its process and forget it. Answers `{ closed }`; with `tree`, `{ closed, left }`, `left` being
    /// at most [`LEFT_MAX`] [`LeftProgram`]s, with `more`, how many others, when there are more; `null` when the
    /// machine's processes could not be read (its process alone was ended then).
    #[serde(rename = "terminal.close")]
    Close {
        /// Which terminal.
        terminal: String,
        /// End what its process started too, as far as a chain of running parents says it did. What it detached, and
        /// what stays, is named and not ended.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        tree: bool,
    },
    /// End what a `terminal.close` with `tree` named; a program with a window is asked to close it. Answers
    /// `{ left: [LeftProgram], more? }`, what still runs, bounded as `terminal.close`'s; else the code [`LEFT_UNKNOWN`]. Never takes a process id: the node ends only what it named itself.
    #[serde(rename = "terminal.left")]
    Left {
        /// The terminal that was closed.
        terminal: String,
        /// Must be true.
        #[serde(default)]
        end: bool,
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

/// The tag of [`TerminalRequest::Close`].
pub const TERMINAL_CLOSE: &str = "terminal.close";

/// The tag of [`TerminalRequest::Left`].
pub const TERMINAL_LEFT: &str = "terminal.left";

/// The most [`LeftProgram`]s one reply carries; `more` counts the others.
pub const LEFT_MAX: usize = 50;

/// The longest name of a [`LeftProgram`], in characters.
pub const LEFT_NAME_MAX: usize = 60;

/// A program a session started that still runs after its Stop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftProgram {
    /// Its process, to show; no request takes it.
    pub pid: u32,
    /// Its name as one [`plain_line`], at most [`LEFT_NAME_MAX`] characters.
    pub name: String,
    /// Why it still runs.
    pub why: LeftWhy,
}

/// Why a [`LeftProgram`] still runs.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LeftWhy {
    /// It was detached from the program: a Stop does not end it.
    Running,
    /// It has a window of its own (Windows).
    Window,
    /// The system does not let the node end it.
    Refused,
    /// It was ended, and it is still there.
    Stayed,
}

/// The tag of [`TerminalRequest::Ack`]: a post, never answered.
pub const TERMINAL_ACK: &str = "terminal.ack";

/// The longest name of a tool, in characters.
pub const TERMINAL_TOOL_MAX: usize = 128;

/// `given` when it is a tool's name: one [`plain_line`] of at most [`TERMINAL_TOOL_MAX`] characters. Never a part of a
/// longer one: names are compared whole.
#[must_use]
pub fn tool_name(given: &str) -> Option<String> {
    plain_line(given, TERMINAL_TOOL_MAX).filter(|name| name == given)
}

/// The longest question text a terminal keeps, in characters.
pub const TERMINAL_ASK_TEXT_MAX: usize = 300;

/// The longest [`TerminalSaid::prompt`], in characters.
pub const TERMINAL_PROMPT_MAX: usize = 1000;

/// The longest [`TerminalSaid::answer`], in characters.
pub const TERMINAL_SAID_ANSWER_MAX: usize = 2000;

/// Words of a person's conversation with an agent. `Debug` gives their length alone, so no log holds them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Words(pub String);

impl std::fmt::Debug for Words {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Words({} bytes)", self.0.len())
    }
}

/// What was said in a terminal, as its hooks gave it, each a [`plain_text`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSaid {
    /// The first prompt, at most [`TERMINAL_PROMPT_MAX`] characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<Words>,
    /// The last answer, at most [`TERMINAL_SAID_ANSWER_MAX`] characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Words>,
}

/// A mark that turns text around or has no width.
fn hidden(c: char) -> bool {
    matches!(
        c,
        '\u{AD}'
            | '\u{61C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{3164}'
            | '\u{FEFF}'
            | '\u{E0000}'..='\u{E007F}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

/// [`plain_line`] with its line breaks kept, each as `\n`.
#[must_use]
pub fn plain_text(text: &str, max: usize) -> Option<String> {
    let text: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\n' | '\r' | '\u{2028}' | '\u{2029}' => Some('\n'),
            '\t' => Some(' '),
            c => (!c.is_control() && !hidden(c)).then_some(c),
        })
        .collect();
    let text: String = text.trim().chars().take(max).collect();
    (!text.is_empty()).then_some(text)
}

/// A text from outside as one plain line: line breaks and tabs become spaces; control characters and the marks that turn
/// text around or have no width are dropped; trimmed, at most `max` characters; nothing left is no line.
#[must_use]
pub fn plain_line(text: &str, max: usize) -> Option<String> {
    let text: String = text
        .chars()
        .filter_map(|c| match c {
            '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}' => Some(' '),
            c => (!c.is_control() && !hidden(c)).then_some(c),
        })
        .collect();
    let text: String = text.trim().chars().take(max).collect();
    (!text.is_empty()).then_some(text)
}

/// The most bytes `terminal.answer` types.
pub const TERMINAL_ANSWER_MAX: usize = 64;

/// The code of a `terminal.answer` whose question is no longer asked.
pub const NOT_ASKING: &str = "not_asking";

/// What a `terminal.answer` whose question is no longer asked says.
pub const NOT_ASKING_MESSAGE: &str = "the question is gone: it was answered or the agent moved on";

/// The code of a `terminal.left` for a terminal whose left programs this node does not know: never an empty answer, which
/// says that all of them ended.
pub const LEFT_UNKNOWN: &str = "left_unknown";

/// What it says.
pub const LEFT_UNKNOWN_MESSAGE: &str = "this node does not know what that terminal left: it started again since, or 32 others that left something were closed after it. End them yourself";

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
        LEFT_UNKNOWN_MESSAGE => Some(LEFT_UNKNOWN),
        _ => None,
    }
}

/// What a needs-you asks (decision 0173).
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AskKind {
    /// A permission prompt for a tool the launcher lists: its `answers.permission` answers it.
    Permission,
    /// A question only its conversation answers (decision 0205): one a program's own status record says, a
    /// permission for a tool that is not listed or that no hook named (decision 0216), or one after something else of
    /// that agent went on. `terminal.notify` does not take it.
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
    /// The listed tool a permission is asked for. None on a question, and from a node that does not check it: such a
    /// permission is answered in the conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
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

/// The account an agent is started on: its variables win over the launcher's `env`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalAccount {
    /// What the person calls it.
    pub name: String,
    /// What moves the agent to it.
    pub env: std::collections::BTreeMap<String, String>,
    /// What would win over it, taken away.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unset: Vec<String>,
    /// The name of the one in `env` that holds a key; the other is its folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// The names of its variables, never a value.
impl std::fmt::Debug for TerminalAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalAccount")
            .field("name", &self.name)
            .field("env", &self.env.keys())
            .field("unset", &self.unset)
            .field("key", &self.key)
            .finish()
    }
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
    /// The name of the account it was started on; the usual one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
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
    fn a_plain_line_has_no_hidden_character_and_no_break() {
        assert_eq!(
            plain_line(" a\r\nb\tc\u{2028}\x1b[31m\u{202E}\u{200B}d\u{E0041} ", 300).as_deref(),
            Some("a  b c [31md")
        );
        assert_eq!(plain_line("\u{200B}\x07 \n", 300), None);
        assert_eq!(plain_line(&"é".repeat(9), 4).as_deref(), Some("éééé"));
    }

    #[test]
    fn an_account_moves_its_agents_variables_alone() {
        for own in ["CLAUDE_CONFIG_DIR", "HOMEBREW_X", "LDX", "a1"] {
            assert!(account_variable(own), "{own}");
        }
        for not in [
            "PATH",
            "Path",
            "HOME",
            "UserProfile",
            "NODE_OPTIONS",
            "LD_PRELOAD",
            "DYLD_INSERT_LIBRARIES",
            "ORRERY_SESSION_PROOF",
            "",
            "1A",
            "A=B",
            "A,B",
        ] {
            assert!(!account_variable(not), "{not}");
        }
    }

    #[test]
    fn a_plain_text_keeps_its_line_breaks_and_nothing_hidden() {
        assert_eq!(
            plain_text(
                "\n a\r\nb\rc\u{2028}\n\td\x1b[31m\u{202E}\u{200B}\u{E0041} \r\n",
                300
            )
            .as_deref(),
            Some("a\nb\nc\n\n d[31m")
        );
        assert_eq!(plain_text("\u{200B}\r\n\x07", 300), None);
        assert_eq!(plain_text(&"é".repeat(9), 4).as_deref(), Some("éééé"));
    }

    /// An older hook sends neither text, and what was said shows in no `Debug`.
    #[test]
    fn what_was_said_reads_and_is_never_printed() {
        let read = |text: &str| serde_json::from_str::<TerminalRequest>(text).unwrap();
        let old = r#"{"t":"terminal.notify","terminal":"t-01","state":"done"}"#;
        assert_eq!(serde_json::to_string(&read(old)).unwrap(), old);
        let done = read(
            r#"{"t":"terminal.notify","id":"r1","terminal":"t-01","state":"done","answer":"Fixed the refunds"}"#,
        );
        assert!(
            matches!(&done, TerminalRequest::Notify { answer: Some(a), prompt: None, .. } if a.0 == "Fixed the refunds")
        );
        assert_eq!(
            read(r#"{"t":"terminal.said","id":"r2","terminal":"t-01"}"#),
            TerminalRequest::Said {
                terminal: "t-01".into()
            }
        );
        let said = TerminalSaid {
            prompt: Some(Words("Rework refunds".into())),
            answer: None,
        };
        assert_eq!(
            serde_json::to_string(&said).unwrap(),
            r#"{"prompt":"Rework refunds"}"#
        );
        for shown in [format!("{done:?}"), format!("{said:?}")] {
            assert!(!shown.contains("refunds"), "{shown}");
        }
    }

    /// With no account the message is the one of before, and an account's values show in no `Debug`.
    #[test]
    fn an_account_reads_and_its_values_are_never_printed() {
        let read = |text: &str| serde_json::from_str::<TerminalRequest>(text).unwrap();
        let old = r#"{"t":"terminal.open","command":"claude","args":[],"cols":80,"rows":24}"#;
        assert_eq!(serde_json::to_string(&read(old)).unwrap(), old);
        let before = r#"{"t":"terminal.open","command":"claude","args":[],"cols":80,"rows":24,"account":{"name":"Work","env":{"CLAUDE_CONFIG_DIR":"C:/work"},"unset":["ANTHROPIC_API_KEY"]}}"#;
        let work = read(before);
        assert_eq!(serde_json::to_string(&work).unwrap(), before);
        let TerminalRequest::Open {
            account: Some(account),
            ..
        } = &work
        else {
            panic!("{work:?}")
        };
        assert_eq!(account.env["CLAUDE_CONFIG_DIR"], "C:/work");
        assert_eq!(account.unset, ["ANTHROPIC_API_KEY"]);
        let shown = format!("{work:?}");
        assert!(
            shown.contains("CLAUDE_CONFIG_DIR") && !shown.contains("C:/work"),
            "{shown}"
        );
        let keyed = read(
            r#"{"t":"terminal.open","command":"copilot","account":{"name":"Work","env":{"COPILOT_HOME":"C:/work","COPILOT_GITHUB_TOKEN":"planted"},"key":"COPILOT_GITHUB_TOKEN"}}"#,
        );
        let shown = format!("{keyed:?}");
        assert!(
            shown.contains("Some(\"COPILOT_GITHUB_TOKEN\")") && !shown.contains("planted"),
            "{shown}"
        );
    }

    #[test]
    fn a_key_is_plain_and_of_one_word() {
        assert!(account_key("a") && account_key(&"k".repeat(ACCOUNT_KEY_MAX)));
        for not in ["", "a b", "a\n", "é", "a\0"] {
            assert!(!account_key(not), "{not:?}");
        }
        assert!(!account_key(&"k".repeat(ACCOUNT_KEY_MAX + 1)));
    }

    /// An older app sends no `tree` and gets the close it always had.
    #[test]
    fn a_close_without_tree_reads_as_before() {
        let read = |text: &str| serde_json::from_str::<TerminalRequest>(text).unwrap();
        let old = r#"{"t":"terminal.close","terminal":"t-01"}"#;
        let close = |tree| TerminalRequest::Close {
            terminal: "t-01".into(),
            tree,
        };
        assert_eq!(read(old), close(false));
        assert_eq!(serde_json::to_string(&close(false)).unwrap(), old);
        assert_eq!(
            read(r#"{"t":"terminal.close","id":"r9","terminal":"t-01","tree":true}"#),
            close(true)
        );
        assert_eq!(
            read(r#"{"t":"terminal.left","id":"r10","terminal":"t-01","end":true}"#),
            TerminalRequest::Left {
                terminal: "t-01".into(),
                end: true
            }
        );
        assert_eq!(
            serde_json::to_string(&LeftProgram {
                pid: 4120,
                name: "node".into(),
                why: LeftWhy::Running
            })
            .unwrap(),
            r#"{"pid":4120,"name":"node","why":"running"}"#
        );
    }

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
                tool: None,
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
            account: None,
        };
        let row = serde_json::to_value(&row).unwrap();
        assert!(row.get("ask").is_none() && row.get("account").is_none());
    }

    /// Decision 0216: the tool of an ask, and what an older node or hook leaves out.
    #[test]
    fn an_ask_names_its_tool() {
        let wire = r#"{"id":3,"kind":"permission","text":"Allow Bash?","tool":"Bash"}"#;
        let ask: TerminalAsk = serde_json::from_str(wire).unwrap();
        assert_eq!(ask.tool.as_deref(), Some("Bash"));
        assert_eq!(serde_json::to_string(&ask).unwrap(), wire);
        let older = r#"{"id":3,"kind":"permission"}"#;
        let ask: TerminalAsk = serde_json::from_str(older).unwrap();
        assert_eq!(ask.tool, None);
        assert_eq!(serde_json::to_string(&ask).unwrap(), older);

        let read = |text: &str| serde_json::from_str::<TerminalRequest>(text).unwrap();
        let asking = |tool: &str, answerable| TerminalRequest::Asking {
            terminal: "t-01".into(),
            tool: tool.into(),
            answerable,
        };
        assert_eq!(
            read(
                r#"{"t":"terminal.asking","id":"r6","terminal":"t-01","tool":"Bash","answerable":true}"#
            ),
            asking("Bash", true)
        );
        assert_eq!(
            read(r#"{"t":"terminal.asking","terminal":"t-01"}"#),
            asking("", false),
            "nothing said is nothing listed"
        );
        let worked =
            read(r#"{"t":"terminal.notify","terminal":"t-01","state":"working","tool":"Bash"}"#);
        assert!(
            matches!(&worked, TerminalRequest::Notify { tool: Some(t), .. } if t == "Bash"),
            "{worked:?}"
        );
    }

    #[test]
    fn a_tool_name_is_whole_or_none() {
        let long = "a".repeat(TERMINAL_TOOL_MAX);
        for name in ["Bash", "mcp__shop__refund", &long] {
            assert_eq!(tool_name(name).as_deref(), Some(name));
        }
        for bad in ["", " Bash", "Bash\n", "Ba\u{200B}sh", &format!("{long}a")] {
            assert_eq!(tool_name(bad), None, "{bad:?}");
        }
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
