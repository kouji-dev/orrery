//! What a terminal is doing, read from its output and its CLI's hooks
//! (decisions 0151, 0205): the bell, OSC 9;4 progress, OSC 9 and 777
//! notifications, and OSC 7501, a program's own status record
//! (<https://www.superlogical.com/rex/docs/build/program-status>). A permission
//! is one only when the CLI's hook named a tool its launcher lists (decision 0216).
//!
//! Knows nothing of streams, screens or the wire: it is fed bytes and told of
//! input, and answers an [`Activity`].

use orrery_proto::terminal::{ASKING_MESSAGE, InputGuard, MAY_BE_ASKING_MESSAGE};

/// What a terminal is doing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Activity {
    /// Its process runs, and nothing said more.
    Running,
    /// Its CLI says it is at work.
    Working,
    /// Its CLI says it finished and waits for the next prompt.
    Done,
    /// It rang the bell or asked for the person since the last input.
    NeedsYou,
    /// Its process ended.
    Exited,
}

/// How a terminal's state is read: its launcher's `state`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Route {
    /// The bell only.
    Bell,
    /// The bell and OSC.
    #[default]
    Osc,
    /// The bell and the CLI's hooks; OSC is ignored, so the two never disagree.
    Hooks,
}

/// What a needs-you asks (decision 0173).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AskKind {
    /// A permission prompt for a listed tool: Needs you may answer it.
    Permission,
    /// One only the conversation answers (decision 0205).
    Question,
}

/// The question a needs-you stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// New for every hook that asks, per terminal.
    pub id: u64,
    pub kind: AskKind,
    pub text: Option<String>,
    /// What a permission is asked for: a tool on its launcher's list (decision 0216). A question has none.
    pub tool: Option<String>,
}

/// What its CLI's prompts are for, as its own hook said (decision 0216).
#[derive(Debug, Default, PartialEq, Eq)]
enum Prompt {
    /// No hook said.
    #[default]
    Unknown,
    /// A tool on its launcher's list: the next permission is this one's.
    Listed(String),
    /// Another tool; `""` when the hook gave no name, or for several.
    Unlisted {
        tool: String,
        /// The person has typed since it, or since the last question: without that, what finishes next is another
        /// agent's.
        typed: bool,
    },
}

/// A terminal's signals so far (decisions 0151, 0173, 0205). Its CLI's hooks win over its own status record, the record
/// over OSC 9;4, 9, 777 and the bell.
#[derive(Default)]
pub struct Signals {
    route: Route,
    scan: Scan,
    needs_you: bool,
    /// `working` or `done`, as OSC or the CLI's hooks last said.
    reported: Option<Activity>,
    /// A question is open; its words and id in `asked` when it gave some.
    question: bool,
    /// What the question asks.
    asked: Option<Asked>,
    /// The last [`Asked::id`] given.
    last_ask: u64,
    /// Something else of the agent went on beside the question: it may have been answered elsewhere.
    stale: bool,
    /// A question was open and nothing said its turn ended: typing and a `working` (another tool of the same agent may
    /// have finished) both leave it open for all we know.
    unsure: bool,
    /// What it is about to ask, or asks, a permission for.
    prompt: Prompt,
    /// Its program sends status records (OSC 7501): the bell and the other OSC say nothing more.
    records: bool,
}

impl Signals {
    /// Nothing read yet, under `route`.
    #[must_use]
    pub fn new(route: Route) -> Self {
        Self {
            route,
            ..Self::default()
        }
    }

    /// What it is doing; `exited` wins over everything.
    #[must_use]
    pub fn activity(&self, exited: bool) -> Activity {
        match (exited, self.needs_you, self.reported) {
            (true, _, _) => Activity::Exited,
            (false, true, _) => Activity::NeedsYou,
            (false, false, Some(said)) => said,
            (false, false, None) => Activity::Running,
        }
    }

    /// Its CLI is about to ask a permission for `tool`, which its launcher lists or not (decision 0216). It changes no
    /// state: the CLI may still settle it without the person. A tool that is not listed holds until [`Self::hook`] ends
    /// it, whatever is asked beside it, and takes an open Allow away.
    pub fn asking(&mut self, tool: String, listed: bool) {
        let held = matches!(self.prompt, Prompt::Unlisted { .. });
        if !listed {
            self.prompt = Prompt::Unlisted {
                tool: if held { String::new() } else { tool },
                typed: false,
            };
        } else if !held {
            self.prompt = Prompt::Listed(tool);
        }
        if !listed {
            self.only_there();
        }
    }

    /// Its CLI's hook says `said`: about `tool` when that one finished, `prompted` when the person sent a new prompt.
    /// Only a hook ends an unlisted prompt, never what a program prints, and only after the person typed: agents that
    /// share the terminal finish tools of the same name, and turns, while one of them still waits.
    pub fn hook(&mut self, said: Activity, tool: Option<&str>, prompted: bool) {
        if let Prompt::Unlisted {
            tool: held,
            typed: true,
        } = &self.prompt
            && (said == Activity::Done || prompted || tool == Some(held))
        {
            self.prompt = Prompt::Unknown;
            // As after a question: another agent's may still be open. `say` drops it when the turn ends.
            self.unsure = true;
        }
        self.say(said);
    }

    /// A listed prompt may be answered, or no longer the one on the screen: nothing is known of the next permission.
    fn forget_listed(&mut self) {
        if matches!(self.prompt, Prompt::Listed(_)) {
            self.prompt = Prompt::Unknown;
            self.unsure = true;
        }
    }

    /// Take `said` as what the terminal is doing. A question stays beside a `working`: a tool or a sub-agent of the same
    /// agent ended while the prompt waits. Nobody can tell any more, so its Allow goes.
    pub fn say(&mut self, said: Activity) {
        self.forget_listed();
        if said == Activity::Working && self.question {
            self.reported = Some(said);
            self.stale = true;
            self.unsure = true;
            self.only_there();
            return;
        }
        let unsure = said != Activity::Done && (self.unsure || self.question);
        self.settle();
        self.unsure = unsure;
        if said == Activity::NeedsYou {
            self.needs_you = true;
            // Hooks say it for a question they have no words for (an elicitation); an OSC one may be a finished turn.
            self.question = self.route == Route::Hooks;
        } else {
            self.reported = Some(said);
        }
    }

    /// Nothing is asked and nobody is needed.
    fn settle(&mut self) {
        self.needs_you = false;
        self.question = false;
        self.asked = None;
        self.stale = false;
        self.unsure = false;
    }

    /// A question, under a new id. Beside one still open nobody knows which is on the screen: only the conversation
    /// answers it. A permission is one only over a listed tool, and uses that up.
    pub fn ask(&mut self, kind: AskKind, text: Option<String>) {
        if let Prompt::Unlisted { typed, .. } = &mut self.prompt {
            // What was typed until now answered a question before this one.
            *typed = false;
        }
        let tool = match std::mem::take(&mut self.prompt) {
            Prompt::Listed(tool) => Some(tool),
            held => {
                self.prompt = held;
                None
            }
        }
        .filter(|_| kind == AskKind::Permission && !self.question);
        self.say(Activity::NeedsYou);
        self.question = true;
        self.last_ask += 1;
        self.asked = Some(Asked {
            id: self.last_ask,
            kind: if tool.is_some() {
                AskKind::Permission
            } else {
                AskKind::Question
            },
            text,
            tool,
        });
    }

    /// Its reply failed: it needs the person and asks nothing. A question open beside it (another agent's) stays.
    pub fn failed(&mut self) {
        self.forget_listed();
        if !self.question {
            self.settle();
            self.reported = None;
            self.needs_you = true;
        }
    }

    /// What the needs-you asks, while it holds.
    #[must_use]
    pub fn asked(&self) -> Option<&Asked> {
        self.asked.as_ref()
    }

    /// Why text under `guard` is not written now.
    #[must_use]
    pub fn refuses(&self, guard: InputGuard) -> Option<&'static str> {
        if self.asked.is_some() && !self.stale {
            Some(ASKING_MESSAGE)
        } else if guard == InputGuard::Asking
            && (self.needs_you || self.unsure || self.prompt != Prompt::Unknown)
        {
            Some(MAY_BE_ASKING_MESSAGE)
        } else {
            None
        }
    }

    /// The person typed `data`: whatever needed them is answered. Keys that only move answer nothing, and a program that
    /// sends records says itself when its question is over; its Allow goes all the same, since the choice may have moved.
    /// Ctrl+C ends that one too: the program may be dead, and what it said before with it.
    pub fn typed(&mut self, data: &[u8]) {
        self.forget_listed();
        if let Prompt::Unlisted { typed, .. } = &mut self.prompt {
            *typed |= !only_moves(data);
        }
        let stopped = matches!(data, b"\x03" | b"\x1b[99;5u");
        if self.question && (only_moves(data) || (self.records && !stopped)) {
            self.only_there();
        } else {
            if self.question && self.records {
                self.records = false;
                self.reported = None;
            }
            self.over();
        }
        // Hooks do not say that a turn was interrupted: its key does. What still runs says `working` again.
        if self.route == Route::Hooks
            && self.reported == Some(Activity::Working)
            && !self.needs_you
            && matches!(data, b"\x1b" | b"\x03")
        {
            self.reported = None;
        }
    }

    /// The question is over; what the agent does now is not known.
    fn over(&mut self) {
        self.unsure |= self.question;
        self.needs_you = false;
        self.question = false;
        self.asked = None;
        self.stale = false;
    }

    /// Only the conversation answers the open question from now on.
    fn only_there(&mut self) {
        if let Some(asked) = &mut self.asked {
            asked.kind = AskKind::Question;
            asked.tool = None;
        }
    }

    /// `input` answers permission `ask`: `false` when that is no longer what it asks. Answered once, whatever the keys are.
    pub fn answered(&mut self, ask: u64, input: &[u8]) -> bool {
        let is = self
            .asked
            .as_ref()
            .is_some_and(|a| a.id == ask && a.kind == AskKind::Permission);
        if is {
            self.over();
            self.typed(input);
        }
        is
    }

    /// Read a chunk of output.
    pub fn read(&mut self, data: &[u8]) {
        let mut found = Vec::new();
        self.scan.feed(data, &mut found);
        for signal in found {
            match signal {
                // A bell under a question (a CLI that rings with its prompt) keeps it.
                Signal::Bell if self.question || self.records => {}
                Signal::Bell => self.needs_you = true,
                Signal::Osc(body) if self.route == Route::Osc => self.osc(&body),
                Signal::Osc(_) => {}
            }
        }
    }

    fn osc(&mut self, body: &str) {
        if let Some(record) = record(body) {
            self.recorded(record);
        } else if !self.records {
            if let Some(said) = osc_state(body) {
                self.say(said);
            }
        } else if body == "133;A" || body.starts_with("133;A;") {
            // A shell's prompt: the program that sent them is gone, and what it was doing with it.
            self.records = false;
            if self.question {
                self.settle();
            }
            if self.reported == Some(Activity::Working) {
                self.reported = None;
            }
        }
    }

    /// Its program's own word: it replaces all it said before.
    fn recorded(&mut self, record: Record) {
        self.records = !matches!(record, Record::Clear);
        self.forget_listed();
        match record {
            // The same question told again (its progress moved) is the same question.
            Record::Blocked(text)
                if self.question && self.asked.as_ref().is_some_and(|a| a.text == text) => {}
            Record::Blocked(text) => {
                self.settle();
                self.ask(AskKind::Question, text);
            }
            Record::Error => {
                self.settle();
                self.failed();
            }
            Record::Idle | Record::Clear => {
                self.settle();
                self.reported = None;
            }
            Record::Working | Record::Done => {
                self.settle();
                self.reported = Some(match record {
                    Record::Done => Activity::Done,
                    _ => Activity::Working,
                });
            }
        }
    }
}

/// A program's status record.
#[derive(Debug, PartialEq, Eq)]
enum Record {
    Idle,
    Working,
    Done,
    /// It asks, with its words.
    Blocked(Option<String>),
    Error,
    /// It is leaving.
    Clear,
}

/// The longest `msg` of a record, in base64.
const MSG_MAX: usize = 2732;

/// An OSC 7501 body, revision 0.4: `7501;key=value:key=value`. Only the main record counts: one with an `id`, valid or
/// not, is a part of the program's (a sub-agent) and is `None`, as are a probe, an unknown state and one too long.
fn record(body: &str) -> Option<Record> {
    let rest = body
        .strip_prefix("7501;")
        .filter(|rest| body.len() <= OSC_MAX && !rest.starts_with('?'))?;
    let (mut state, mut kind, mut msg) = (None, None, None);
    for pair in rest.split(':') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key == "id" {
            return None;
        }
        let reads = value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b));
        if !reads || !pair.contains('=') {
            continue;
        }
        match key {
            "state" => state = Some(value),
            "kind" => kind = Some(value),
            "msg" => msg = Some(value),
            _ => {}
        }
    }
    Some(match state? {
        "idle" => Record::Idle,
        "working" => Record::Working,
        "done" => Record::Done,
        "error" => Record::Error,
        "clear" => Record::Clear,
        // Marked as its words: any file printed in a terminal can hold them.
        "blocked" => Record::Blocked(
            msg.and_then(words)
                .map(|w| format!("It says: {w}"))
                .or_else(|| {
                    let says = match kind? {
                        "permission" => "Asks for a permission",
                        "question" => "Asks a question",
                        "auth" => "Asks you to sign in",
                        _ => return None,
                    };
                    Some(says.to_owned())
                }),
        ),
        _ => return None,
    })
}

/// A record's `msg`, as a terminal keeps a question's words.
fn words(msg: &str) -> Option<String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(Some(msg).filter(|m| m.len() <= MSG_MAX)?)
        .ok()?;
    super::wire::clean(std::str::from_utf8(&bytes).ok()?)
}

/// `data` is keys that only move in a prompt: arrows, Home, End, paging and Tab, with or without a modifier.
fn only_moves(mut data: &[u8]) -> bool {
    let one = |data: &[u8]| -> Option<usize> {
        if data.first() == Some(&b'\t') {
            return Some(1);
        }
        let rest = data.strip_prefix(b"\x1b")?;
        if let [b'O', b'A'..=b'D' | b'F' | b'H', ..] = rest {
            return Some(3);
        }
        let csi = rest.strip_prefix(b"[")?;
        let end = csi.iter().position(|b| (0x40..=0x7e).contains(b))?;
        let is = match csi[end] {
            b'A'..=b'D' | b'F' | b'H' | b'Z' => true,
            b'~' => matches!(
                csi[..end].split(|b| *b == b';').next(),
                Some(b"1" | b"4" | b"5" | b"6" | b"7" | b"8")
            ),
            _ => false,
        };
        is.then_some(3 + end)
    };
    while !data.is_empty() {
        let Some(len) = one(data) else {
            return false;
        };
        data = &data[len..];
    }
    true
}

/// `data` is what a terminal sends by itself and no typing: focus, mouse moves, the wheel, a button let go, and its
/// answers to the program (cursor, status, device, colours). A button pressed is typing: a prompt can be clicked.
#[must_use]
pub fn only_reports(mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let Some((len, _)) = report(data) else {
            return false;
        };
        data = &data[len..];
    }
    true
}

/// `data` is what an emulator answers by itself to a program's query: two clients on one terminal both answer, and the
/// program asked once. Not focus nor the mouse, which each client has of its own.
#[must_use]
pub fn only_answers(mut data: &[u8]) -> bool {
    let any = !data.is_empty();
    while !data.is_empty() {
        let Some((len, true)) = report(data) else {
            return false;
        };
        data = &data[len..];
    }
    any
}

/// The length of the report `data` starts with, and whether it is an answer.
fn report(data: &[u8]) -> Option<(usize, bool)> {
    /// A move, or the wheel.
    const MOVES: u16 = 32 | 64;
    let rest = data.strip_prefix(b"\x1b")?;
    // OSC (colours), DCS (version, settings) and APC (images): text up to a BEL or an ST.
    if let [b']' | b'P' | b'_', text @ ..] = rest {
        let end = text.iter().position(|b| matches!(b, 0x07 | 0x1b))?;
        let mark = if text[end] == 0x07 {
            1
        } else {
            text[end..].starts_with(b"\x1b\\").then_some(2)?
        };
        return Some((2 + end + mark, true));
    }
    let csi = rest.strip_prefix(b"[")?;
    // The old mouse form: the button, the column and the row, a byte each, 32 added; past 95, UTF-8's two bytes.
    if let [b'M', button, at @ ..] = csi {
        let button = u16::from(button.checked_sub(32)?);
        let one = |at: &[u8]| match at {
            [0xc2..=0xdf, 0x80..=0xbf, ..] => Some(2),
            [_, ..] => Some(1),
            [] => None,
        };
        let col = one(at)?;
        let row = one(&at[col..])?;
        return (button & MOVES != 0 || button & 3 == 3).then_some((4 + col + row, false));
    }
    let end = csi.iter().position(|b| (0x40..=0x7e).contains(b))?;
    let body = std::str::from_utf8(&csi[..end]).ok()?;
    let (is, answer) = match csi[end] {
        b'I' | b'O' => (body.is_empty(), false),
        b'M' => {
            let button = body.strip_prefix('<')?.split(';').next()?;
            (button.parse::<u16>().ok()? & MOVES != 0, false)
        }
        b'm' => (body.starts_with('<'), false),
        b'R' => (body.contains(';'), true),
        b'n' => (body == "0" || body.starts_with('?'), true),
        b'c' => (body.starts_with(['?', '>']), true),
        // A mode asked for, and the kitty keyboard's flags.
        b'y' => (body.ends_with('$'), true),
        b'u' => (body.starts_with('?'), true),
        _ => (false, false),
    };
    is.then_some((3 + end, answer))
}

/// Where the escape scanner is between chunks.
#[derive(Default)]
enum Scan {
    #[default]
    Ground,
    Esc,
    Osc(Vec<u8>),
    OscEsc(Vec<u8>),
}

/// What the scanner finds in output.
#[derive(Debug, PartialEq, Eq)]
enum Signal {
    Bell,
    Osc(String),
}

/// The longest OSC body read. One byte more is kept, which tells a longer one; the rest is dropped.
const OSC_MAX: usize = 4096;

impl Scan {
    /// Bells (outside OSC) and OSC bodies in `data`, carried across chunks.
    fn feed(&mut self, mut data: &[u8], out: &mut Vec<Signal>) {
        loop {
            // Plain text says nothing: on to the next control character.
            if matches!(self, Scan::Ground) {
                let next = data.iter().position(|b| matches!(b, 0x07 | 0x1b));
                data = &data[next.unwrap_or(data.len())..];
            }
            let Some((&b, rest)) = data.split_first() else {
                return;
            };
            data = rest;
            *self = match (std::mem::take(self), b) {
                (Scan::Ground, 0x07) => {
                    out.push(Signal::Bell);
                    Scan::Ground
                }
                (Scan::Ground | Scan::Esc, 0x1b) => Scan::Esc,
                (Scan::Ground, _) => Scan::Ground,
                (Scan::Esc, b']') => Scan::Osc(Vec::new()),
                (Scan::Esc, _) => Scan::Ground,
                (Scan::Osc(body) | Scan::OscEsc(body), 0x07) => {
                    out.push(Signal::Osc(String::from_utf8_lossy(&body).into_owned()));
                    Scan::Ground
                }
                (Scan::Osc(body), 0x1b) => Scan::OscEsc(body),
                (Scan::Osc(_) | Scan::OscEsc(_), 0x18 | 0x1a) => Scan::Ground,
                (Scan::Osc(mut body), b) => {
                    if body.len() <= OSC_MAX {
                        body.push(b);
                    }
                    Scan::Osc(body)
                }
                (Scan::OscEsc(body), b'\\') => {
                    out.push(Signal::Osc(String::from_utf8_lossy(&body).into_owned()));
                    Scan::Ground
                }
                // An ESC that is no string terminator starts something else.
                (Scan::OscEsc(_), b']') => Scan::Osc(Vec::new()),
                (Scan::OscEsc(_), _) => Scan::Ground,
            };
        }
    }
}

/// What an OSC body says a terminal is doing: 9;4 progress (`1`, `3`
/// working; `0` done; `2` error and `4` paused need the person), an OSC 9
/// notification (not one of ConEmu's numbered commands, such as 9;9 for the
/// folder) or an OSC 777 `notify`.
fn osc_state(body: &str) -> Option<Activity> {
    if body == "9;4" || body.starts_with("9;4;") {
        return match body.split(';').nth(2).unwrap_or("0") {
            "" | "0" => Some(Activity::Done),
            "1" | "3" => Some(Activity::Working),
            "2" | "4" => Some(Activity::NeedsYou),
            _ => None,
        };
    }
    if body.starts_with("777;notify;") {
        return Some(Activity::NeedsYou);
    }
    let text = body.strip_prefix("9;")?;
    let first = text.split(';').next().unwrap_or_default();
    let numbered = !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit());
    (!numbered && !text.is_empty()).then_some(Activity::NeedsYou)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A permission for a tool its launcher lists: the CLI's two hooks, in their order.
    fn permit(s: &mut Signals, text: Option<&str>) {
        s.asking("Bash".into(), true);
        s.ask(AskKind::Permission, text.map(str::to_owned));
    }

    fn kind(s: &Signals) -> Option<AskKind> {
        s.asked().map(|a| a.kind)
    }

    fn scan(chunks: &[&[u8]]) -> Vec<Signal> {
        let (mut scan, mut out) = (Scan::default(), Vec::new());
        for c in chunks {
            scan.feed(c, &mut out);
        }
        out
    }

    #[test]
    fn a_bell_that_ends_an_osc_is_not_a_bell() {
        assert_eq!(
            scan(&[b"\x1b]0;title\x07"]),
            vec![Signal::Osc("0;title".into())]
        );
        assert_eq!(scan(&[b"hi\x07"]), vec![Signal::Bell]);
        assert_eq!(
            scan(&[b"\x1b]9;4;", b"1;50\x1b", b"\\ \x07"]),
            vec![Signal::Osc("9;4;1;50".into()), Signal::Bell],
            "split across chunks, ended by ST"
        );
        assert_eq!(scan(&[b"\x1b[31mred\x1b[0m"]), vec![], "CSI is not OSC");
    }

    #[test]
    fn osc_says_what_the_terminal_is_doing() {
        use Activity::{Done, NeedsYou, Working};
        assert_eq!(osc_state("9;4;1;20"), Some(Working));
        assert_eq!(osc_state("9;4;3"), Some(Working));
        assert_eq!(osc_state("9;4;0;0"), Some(Done));
        assert_eq!(osc_state("9;4;2;100"), Some(NeedsYou));
        assert_eq!(osc_state("777;notify;Claude;Waiting"), Some(NeedsYou));
        assert_eq!(osc_state("9;Build finished"), Some(NeedsYou));
        assert_eq!(osc_state("9;9;C:\\p\\shop"), None, "ConEmu's folder report");
        assert_eq!(osc_state("0;title"), None);
    }

    #[test]
    fn needs_you_wins_until_input_then_what_was_said_shows() {
        let mut s = Signals::default();
        assert_eq!(s.activity(false), Activity::Running);
        s.say(Activity::Working);
        assert_eq!(s.activity(false), Activity::Working);
        s.say(Activity::NeedsYou);
        assert_eq!(s.activity(false), Activity::NeedsYou);
        s.typed(b"1");
        assert_eq!(s.activity(false), Activity::Working);
        s.say(Activity::Done);
        assert_eq!(s.activity(false), Activity::Done);
        assert_eq!(s.activity(true), Activity::Exited);
    }

    /// Decision 0173: an ask holds while its needs-you does, under a new id each time.
    #[test]
    fn an_ask_holds_until_anything_ends_its_needs_you() {
        let mut s = Signals::new(Route::Hooks);
        s.ask(AskKind::Permission, Some("Allow?".into()));
        assert_eq!(s.activity(false), Activity::NeedsYou);
        assert_eq!(s.asked().map(|a| a.id), Some(1));
        s.ask(AskKind::Permission, None);
        assert_eq!(s.asked().map(|a| a.id), Some(2), "a new id for every ask");
        s.typed(b"1");
        assert!(s.asked().is_none(), "input ends it");
        s.ask(AskKind::Permission, None);
        s.read(b"\x07");
        assert_eq!(
            s.asked().map(|a| a.id),
            Some(3),
            "a bell keeps a standing ask"
        );
        s.typed(b"1");
        s.read(b"\x07");
        assert!(
            s.asked().is_none(),
            "a bell alone is a needs-you that asks nothing"
        );
        assert_eq!(s.activity(false), Activity::NeedsYou);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Permission));
        s.say(Activity::Working);
        assert_eq!(
            s.asked().map(|a| (a.id, a.kind)),
            Some((4, AskKind::Question)),
            "it stays beside another tool, with no Allow (decision 0205)"
        );
        assert_eq!(
            s.refuses(InputGuard::Asking),
            Some(MAY_BE_ASKING_MESSAGE),
            "another tool of the same agent may have finished"
        );
        s.say(Activity::Done);
        assert_eq!(s.refuses(InputGuard::Asking), None, "its turn ended");
        s.say(Activity::NeedsYou);
        s.typed(b"1");
        assert_eq!(
            s.refuses(InputGuard::Asking),
            Some(MAY_BE_ASKING_MESSAGE),
            "a question its hooks reported without an ask, typed at"
        );
        s.say(Activity::Done);
        s.read(b"\x07");
        assert_eq!(s.refuses(InputGuard::Asking), Some(MAY_BE_ASKING_MESSAGE));
        s.typed(b"1");
        assert_eq!(
            s.refuses(InputGuard::Asking),
            None,
            "a finished agent that rang, typed at"
        );
        s.say(Activity::Done);
        s.ask(AskKind::Permission, None);
        s.say(Activity::NeedsYou);
        assert!(
            s.asked().is_none(),
            "a needs-you without an ask replaces it"
        );
        let mut osc = Signals::new(Route::Osc);
        osc.ask(AskKind::Permission, None);
        osc.read(b"\x1b]9;Waiting\x07");
        assert!(osc.asked().is_none(), "an OSC needs-you too");
    }

    #[test]
    fn the_route_decides_whether_osc_counts() {
        let mut osc = Signals::new(Route::Osc);
        osc.read(b"\x1b]9;4;1;5\x07");
        assert_eq!(osc.activity(false), Activity::Working);
        let mut hooks = Signals::new(Route::Hooks);
        hooks.read(b"\x1b]9;4;1;5\x07");
        assert_eq!(hooks.activity(false), Activity::Running);
        hooks.read(b"\x07");
        assert_eq!(
            hooks.activity(false),
            Activity::NeedsYou,
            "the bell always counts"
        );
    }

    /// Decision 0205: seen with a real Claude Code, whose sub-agent ends a tool while its prompt waits.
    #[test]
    fn a_question_stays_until_it_is_answered() {
        let mut s = Signals::new(Route::Hooks);
        s.say(Activity::Working);
        permit(&mut s, Some("Allow?"));
        assert_eq!(kind(&s), Some(AskKind::Permission));
        s.say(Activity::Working);
        s.read(b"\x07");
        assert_eq!(s.activity(false), Activity::NeedsYou);
        assert_eq!(s.asked().unwrap().text.as_deref(), Some("Allow?"));
        assert!(!s.answered(1, b"1"), "an old row answers nothing");
        assert_eq!(s.activity(false), Activity::NeedsYou);
        s.typed(b"1");
        assert_eq!(s.activity(false), Activity::Working);
        // One without words (an elicitation) stays too.
        s.say(Activity::NeedsYou);
        s.say(Activity::Working);
        assert_eq!(s.activity(false), Activity::NeedsYou);
        s.say(Activity::Done);
        assert_eq!(s.activity(false), Activity::Done);
        // A second permission beside an open one: which is on the screen is not known.
        permit(&mut s, None);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Question));
        // A bell alone is a needs-you that a `working` ends, as before.
        let mut rang = Signals::new(Route::Hooks);
        rang.read(b"\x07");
        rang.say(Activity::Working);
        assert_eq!(rang.activity(false), Activity::Working);
    }

    #[test]
    fn keys_that_only_move_answer_nothing() {
        for keys in [
            "\x1b[A",
            "\x1b[B",
            "\x1bOB",
            "\x1b[1;5C",
            "\x1b[6~",
            "\t",
            "\x1b[Z",
            "\x1b[H\x1b[F",
        ] {
            let mut s = Signals::new(Route::Hooks);
            permit(&mut s, None);
            s.typed(keys.as_bytes());
            assert_eq!(
                kind(&s),
                Some(AskKind::Question),
                "it stays, and an Allow could land on another choice: {keys:?}"
            );
            assert!(!s.answered(1, b"1"));
        }
        for keys in [
            "\r",
            "1",
            "\x1b",
            "\x1b[A\r",
            "\x1b[3~",
            "\x1b[200~x\x1b[201~",
            " ",
        ] {
            let mut s = Signals::new(Route::Hooks);
            permit(&mut s, None);
            s.typed(keys.as_bytes());
            assert!(s.asked().is_none(), "{keys:?}");
        }
    }

    #[test]
    fn the_key_that_interrupts_ends_working() {
        let mut s = Signals::new(Route::Hooks);
        s.say(Activity::Working);
        s.typed(b"a");
        s.typed(b"\x1b[A");
        assert_eq!(s.activity(false), Activity::Working);
        s.typed(b"\x1b");
        assert_eq!(s.activity(false), Activity::Running, "nothing is announced");
        s.say(Activity::Working);
        s.typed(b"\x03");
        assert_eq!(s.activity(false), Activity::Running);
        // Deny from Needs you is the same key.
        s.say(Activity::Working);
        permit(&mut s, None);
        assert!(s.answered(1, b"\x1b"));
        assert_eq!(s.activity(false), Activity::Running);
        s.say(Activity::Done);
        s.typed(b"\x1b");
        assert_eq!(s.activity(false), Activity::Done);
        let mut osc = Signals::new(Route::Osc);
        osc.read(b"\x1b]9;4;3\x07");
        osc.typed(b"\x1b");
        assert_eq!(osc.activity(false), Activity::Working, "it says so itself");
    }

    #[test]
    fn a_reply_that_failed_needs_you_and_asks_nothing() {
        let mut s = Signals::new(Route::Hooks);
        s.say(Activity::Working);
        s.failed();
        assert_eq!(s.activity(false), Activity::NeedsYou);
        assert!(s.asked().is_none());
        s.typed(b"g");
        assert_eq!(s.activity(false), Activity::Running, "not working again");
        assert_eq!(s.refuses(InputGuard::Asking), None);
        s.failed();
        s.say(Activity::Working);
        assert_eq!(s.activity(false), Activity::Working, "it went on by itself");
        s.ask(AskKind::Permission, None);
        s.failed();
        assert!(s.asked().is_some(), "the question beside it stays");
    }

    fn sent(s: &mut Signals, body: &str) -> Activity {
        s.read(format!("\x1b]7501;{body}\x1b\\").as_bytes());
        s.activity(false)
    }

    /// What pi 1.12.0 printed through a real Windows console.
    #[test]
    fn a_program_says_its_own_state() {
        use Activity::{Done, NeedsYou, Running, Working};
        let mut s = Signals::new(Route::Osc);
        assert_eq!(sent(&mut s, "state=idle:app=pi"), Running);
        assert_eq!(sent(&mut s, "state=working:app=pi"), Working);
        assert_eq!(sent(&mut s, "state=done:app=pi"), Done);
        s.read(b"\x07\x1b]9;Turn done\x07\x1b]9;4;3\x07\x1b]777;notify;a;b\x07");
        assert_eq!(s.activity(false), Done, "the record alone counts now");
        // "Which one?", with a mark that turns text around.
        assert_eq!(
            sent(
                &mut s,
                "app=pi:kind=question:msg=4oCuV2hpY2ggb25lPw==:state=blocked"
            ),
            NeedsYou
        );
        let asked = s.asked().unwrap().clone();
        assert_eq!(
            (asked.kind, asked.text.as_deref()),
            (AskKind::Question, Some("It says: Which one?"))
        );
        assert!(!s.answered(asked.id, b"1"), "no Allow on a program's word");
        s.typed(b"\x1b[B");
        s.typed(b"x");
        sent(&mut s, "state=blocked:progress=4:msg=V2hpY2ggb25lPw==");
        assert_eq!(s.asked(), Some(&asked), "it says itself when it is over");
        assert_eq!(s.refuses(InputGuard::Asked), Some(ASKING_MESSAGE));
        assert_eq!(sent(&mut s, "state=working:app=pi"), Working);
        assert_eq!(s.refuses(InputGuard::Asking), None);
        sent(&mut s, "state=blocked:kind=permission");
        assert_eq!(
            s.asked().unwrap().text.as_deref(),
            Some("Asks for a permission")
        );
        assert_eq!(s.asked().unwrap().kind, AskKind::Question);
        assert_eq!(sent(&mut s, "state=error:msg=bm8="), NeedsYou);
        assert!(s.asked().is_none());
        // Killed while it asked, in a shell with no prompt mark.
        for stop in ["\x03", "\x1b[99;5u"] {
            sent(&mut s, "state=working");
            sent(&mut s, "state=blocked");
            s.typed(b"x");
            assert_eq!(s.activity(false), NeedsYou);
            s.typed(stop.as_bytes());
            assert_eq!(s.activity(false), Running);
        }
        // Killed at work: the shell's prompt says so, after the key.
        sent(&mut s, "state=working");
        s.typed(b"\x03");
        assert_eq!(s.activity(false), Working, "it may go on");
        s.read(b"\x1b]133;A\x07");
        assert_eq!(s.activity(false), Running);
        assert_eq!(sent(&mut s, "state=clear"), Running);
        s.read(b"\x07");
        assert_eq!(
            s.activity(false),
            NeedsYou,
            "it left: the bell counts again"
        );
    }

    /// A CLI with both a hook that asks and records: its Allow never outlives a key or an answer.
    #[test]
    fn a_permission_beside_records_is_answered_once() {
        for keys in ["x", "\t"] {
            let mut s = Signals::new(Route::Osc);
            sent(&mut s, "state=working");
            permit(&mut s, None);
            assert!(s.answered(1, keys.as_bytes()));
            assert!(!s.answered(1, keys.as_bytes()), "{keys:?}");
            permit(&mut s, None);
            s.typed(keys.as_bytes());
            assert!(!s.answered(2, b"1"), "typed at: {keys:?}");
        }
    }

    #[test]
    fn a_record_that_is_not_the_main_one_changes_nothing() {
        let mut s = Signals::new(Route::Osc);
        sent(&mut s, "state=working");
        let long = format!("state=done:title={}", "a".repeat(OSC_MAX));
        for body in [
            "state=clear:id=sub/1",
            "id=bad id:state=clear",
            "id:state=clear",
            "state=clear:id=",
            "?",
            "?:state=done",
            "state=later",
            "state=do ne",
            "app=pi",
            "",
            "=",
            "state",
            &long,
        ] {
            assert_eq!(sent(&mut s, body), Activity::Working, "{body:.40}");
        }
        assert_eq!(
            sent(&mut s, "wrong pair:x=1:state=idle:state=done"),
            Activity::Done,
            "the last one wins"
        );
        let mut hooks = Signals::new(Route::Hooks);
        assert_eq!(
            sent(&mut hooks, "state=working"),
            Activity::Running,
            "its hooks win"
        );
    }

    #[test]
    fn a_shells_prompt_ends_what_a_dead_program_said() {
        for (body, after) in [
            ("state=working", Activity::Running),
            ("state=blocked", Activity::Running),
            ("state=done", Activity::Done),
        ] {
            let mut s = Signals::new(Route::Osc);
            sent(&mut s, body);
            s.read(b"\x1b]133;A\x07");
            assert_eq!(s.activity(false), after, "{body}");
            s.read(b"\x07");
            assert_eq!(
                s.activity(false),
                Activity::NeedsYou,
                "the bell counts again"
            );
        }
    }

    /// Whatever is printed, nothing panics and nothing gives an Allow.
    #[test]
    fn printed_text_never_gives_an_allow() {
        let mut seed = 7_u64;
        let mut next = |n: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(seed >> 33).unwrap() % n
        };
        let bits = [
            "\x1b]7501;",
            "state=",
            "blocked",
            "clear",
            "working",
            ":",
            "kind=permission",
            "msg=",
            "QQ==",
            "id=",
            "\x07",
            "\x1b\\",
            "\x1b",
            "é",
            "\x18",
            "\x1b]9;4;1",
            "\x1b]133;A",
            "=",
        ];
        for route in [Route::Osc, Route::Hooks, Route::Bell] {
            let mut s = Signals::new(route);
            for _ in 0..35_000 {
                s.asking("Bash".into(), true);
                s.read(bits[next(bits.len())].as_bytes());
                assert_ne!(kind(&s), Some(AskKind::Permission));
            }
            // Nor does it end an unlisted prompt.
            let mut s = Signals::new(route);
            s.asking("ExitPlanMode".into(), false);
            for _ in 0..5_000 {
                s.read(bits[next(bits.len())].as_bytes());
            }
            permit(&mut s, None);
            assert_eq!(kind(&s), Some(AskKind::Question));
        }
    }

    /// Decision 0216: over a tool that is not on the launcher's list, or one its hook could not name.
    #[test]
    fn a_plan_or_a_question_never_gets_an_allow() {
        for tool in ["ExitPlanMode", "AskUserQuestion", "mcp__shop__refund", ""] {
            let mut s = Signals::new(Route::Hooks);
            s.asking(tool.into(), false);
            s.ask(AskKind::Permission, Some("Allow?".into()));
            let asked = s.asked().unwrap().clone();
            assert_eq!((asked.kind, asked.tool), (AskKind::Question, None));
            assert_eq!(asked.text.as_deref(), Some("Allow?"), "its words stay");
            assert!(!s.answered(1, b"1"), "{tool:?}");
        }
    }

    #[test]
    fn a_permission_with_no_named_tool_gets_no_allow() {
        let mut s = Signals::new(Route::Hooks);
        s.ask(AskKind::Permission, None);
        assert_eq!(kind(&s), Some(AskKind::Question));
        s.say(Activity::Done);
        permit(&mut s, None);
        assert_eq!(s.asked().unwrap().tool.as_deref(), Some("Bash"));
        assert!(s.answered(2, b"1"));
        // One name is good for one permission, and only until something else goes on.
        s.ask(AskKind::Permission, None);
        assert_eq!(kind(&s), Some(AskKind::Question));
        let between: [fn(&mut Signals); 5] = [
            |s| s.typed(b"x"),
            |s| s.typed(b"\x1b[B"),
            |s| s.hook(Activity::Working, Some("Read"), false),
            |s| s.hook(Activity::Done, None, false),
            Signals::failed,
        ];
        for (i, goes_on) in between.into_iter().enumerate() {
            let mut s = Signals::new(Route::Hooks);
            s.asking("Bash".into(), true);
            goes_on(&mut s);
            s.ask(AskKind::Permission, None);
            assert_eq!(kind(&s), Some(AskKind::Question), "{i}");
        }
        let mut s = Signals::new(Route::Hooks);
        s.asking("Bash".into(), true);
        s.asking("Edit".into(), true);
        s.ask(AskKind::Permission, None);
        assert_eq!(s.asked().unwrap().tool.as_deref(), Some("Edit"));
    }

    #[test]
    fn a_plan_takes_an_open_allow_away() {
        let mut s = Signals::new(Route::Hooks);
        permit(&mut s, Some("Allow Bash?"));
        s.asking("Edit".into(), true);
        assert_eq!(kind(&s), Some(AskKind::Permission), "both are listed");
        s.asking("ExitPlanMode".into(), false);
        let asked = s.asked().unwrap().clone();
        assert_eq!(
            (asked.id, asked.kind, asked.tool),
            (1, AskKind::Question, None),
            "the same row, without its Allow"
        );
        assert!(!s.answered(1, b"1"));
    }

    #[test]
    fn a_plan_wins_over_a_tool_asked_after_it() {
        let mut s = Signals::new(Route::Hooks);
        s.asking("ExitPlanMode".into(), false);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Question));
        s.hook(Activity::Done, None, false);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Question), "another agent's turn");
        s.typed(b"\x1b[B");
        s.hook(Activity::Done, None, false);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Question), "it only moved");
        s.typed(b"\r");
        s.hook(Activity::Done, None, false);
        permit(&mut s, None);
        assert_eq!(
            kind(&s),
            Some(AskKind::Permission),
            "answered, and its turn ended"
        );
    }

    #[test]
    fn typing_at_a_plan_does_not_clear_it() {
        for keys in ["no, smaller steps", "\r", "\x1b", "\x1b[B"] {
            let mut s = Signals::new(Route::Hooks);
            s.asking("ExitPlanMode".into(), false);
            s.typed(keys.as_bytes());
            permit(&mut s, None);
            assert_eq!(kind(&s), Some(AskKind::Question), "{keys:?}");
        }
    }

    #[test]
    fn its_own_tool_finished_clears_it() {
        let after = |asked: &[&str], keys: &str, finished: Option<&str>| {
            let mut s = Signals::new(Route::Hooks);
            for tool in asked {
                s.asking((*tool).into(), false);
            }
            s.typed(keys.as_bytes());
            s.hook(Activity::Working, finished, false);
            permit(&mut s, None);
            kind(&s).unwrap()
        };
        let plan = "ExitPlanMode";
        assert_eq!(after(&[plan], "\r", Some(plan)), AskKind::Permission);
        // Nobody answered it here: that was another agent's call of the same tool.
        assert_eq!(
            after(&["WebSearch"], "", Some("WebSearch")),
            AskKind::Question
        );
        for (asked, finished) in [
            (&[plan][..], Some("Read")),
            (&[plan], None),
            (&[""], None),
            (&[plan, "AskUserQuestion"], Some(plan)),
            (&[plan, plan], Some(plan)),
        ] {
            assert_eq!(
                after(asked, "\r", finished),
                AskKind::Question,
                "{asked:?} {finished:?}"
            );
        }
    }

    /// A plan asked behind a command: the key for the command says nothing about the plan.
    #[test]
    fn a_key_for_the_prompt_before_it_does_not_end_it() {
        let mut s = Signals::new(Route::Hooks);
        permit(&mut s, None);
        s.asking("ExitPlanMode".into(), false);
        s.typed(b"1");
        s.ask(AskKind::Permission, None);
        s.hook(Activity::Done, None, false);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Question));
        s.typed(b"1");
        s.hook(Activity::Done, None, false);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Permission));
    }

    /// Esc on a plan reports nothing: the prompt the person sends next says that it is over.
    #[test]
    fn a_new_prompt_ends_a_refused_one() {
        let mut s = Signals::new(Route::Hooks);
        s.asking("ExitPlanMode".into(), false);
        s.ask(AskKind::Permission, None);
        s.hook(Activity::Working, None, true);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Question), "nobody typed here");
        s.typed(b"\x1b");
        s.hook(Activity::Working, None, true);
        permit(&mut s, None);
        assert_eq!(kind(&s), Some(AskKind::Permission));
    }

    #[test]
    fn an_emulators_answer_is_told_from_the_mouse() {
        let answers: [&[u8]; 10] = [
            b"\x1b[24;80R",
            b"\x1b[0n",
            b"\x1b[?997;1n",
            b"\x1b[?62;22c",
            b"\x1b[>0;276;0c",
            b"\x1b[?2026;2$y",
            b"\x1b[?1u",
            b"\x1b]11;rgb:1111/2222/3333\x1b\\",
            b"\x1b]10;rgb:ffff/ffff/ffff\x07",
            b"\x1bP>|WezTerm 2026\x1b\\",
        ];
        for a in answers {
            let shown = String::from_utf8_lossy(a);
            assert!(only_answers(a) && only_reports(a), "{shown:?}");
        }
        assert!(only_answers(&answers.concat()), "several in one read");
        // Focus, a move, the wheel in both forms, a button let go: reports, no answers.
        let own: [&[u8]; 6] = [
            b"\x1b[I",
            b"\x1b[O",
            b"\x1b[<35;10;5M",
            b"\x1b[<64;10;5M",
            b"\x1b[M`!!",
            b"\x1b[<0;10;5m",
        ];
        for r in own {
            let shown = String::from_utf8_lossy(r);
            assert!(only_reports(r) && !only_answers(r), "{shown:?}");
            assert!(!only_answers(&[answers[0], r].concat()), "{shown:?}");
        }
        // A click, a key as the kitty protocol says it, text: neither.
        for typed in [&b"\x1b[<0;10;5M"[..], b"\x1b[113;5u", b"a", b"\x1b"] {
            assert!(!only_reports(typed) && !only_answers(typed), "{typed:?}");
        }
        assert!(only_reports(b"") && !only_answers(b""));
    }

    #[test]
    fn asking_never_changes_the_state() {
        let states: [fn(&mut Signals); 5] = [
            |_| {},
            |s| s.say(Activity::Working),
            |s| s.say(Activity::Done),
            |s| s.say(Activity::NeedsYou),
            |s| permit(s, None),
        ];
        for (i, start) in states.into_iter().enumerate() {
            for listed in [true, false] {
                let mut s = Signals::new(Route::Hooks);
                start(&mut s);
                let was = (s.activity(false), s.asked().map(|a| a.id));
                s.asking("Read".into(), listed);
                assert_eq!((s.activity(false), s.asked().map(|a| a.id)), was, "{i}");
            }
        }
    }

    /// Text plus Enter waits from the moment a prompt is named, not from its needs-you.
    #[test]
    fn text_waits_while_a_prompt_is_recorded() {
        for listed in [true, false] {
            let mut s = Signals::new(Route::Hooks);
            s.say(Activity::Working);
            assert_eq!(s.refuses(InputGuard::Asking), None);
            s.asking("Bash".into(), listed);
            let steps: [fn(&mut Signals); 4] = [
                |_| {},
                |s| s.typed(b"\x1b[B"),
                |s| s.typed(b"1"),
                |s| s.hook(Activity::Working, Some("Bash"), false),
            ];
            for step in steps {
                step(&mut s);
                assert_eq!(s.refuses(InputGuard::Asking), Some(MAY_BE_ASKING_MESSAGE));
                assert_eq!(s.refuses(InputGuard::Asked), None, "on purpose");
            }
            s.hook(Activity::Done, None, false);
            assert_eq!(s.refuses(InputGuard::Asking), None);
        }
    }
}
