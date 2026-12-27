//! What a terminal is doing, read from its output and its CLI's hooks
//! (decision 0151): the bell, OSC 9;4 progress, OSC 9 and 777 notifications.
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
    /// A permission prompt.
    Permission,
}

/// The question a needs-you stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// New for every hook that asks, per terminal.
    pub id: u64,
    pub kind: AskKind,
    pub text: Option<String>,
}

/// A terminal's signals so far.
#[derive(Default)]
pub struct Signals {
    route: Route,
    scan: Scan,
    needs_you: bool,
    /// `working` or `done`, as OSC or the CLI's hooks last said.
    reported: Option<Activity>,
    /// What the needs-you asks; only while `needs_you`.
    asked: Option<Asked>,
    /// The last [`Asked::id`] given.
    last_ask: u64,
    /// A question was open and nothing said its turn ended: typing (an arrow does not answer it, `1` does) and a
    /// `working` (another tool of the same agent may have finished) both leave it open for all we know.
    unsure: bool,
    /// The needs-you is a bell's: it may be a finished turn, and typing ends it.
    rang: bool,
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

    /// Take `said` as what the terminal is doing; whatever was asked is gone, for certain only once `done`.
    pub fn say(&mut self, said: Activity) {
        self.unsure = said != Activity::Done && (self.unsure || self.open());
        self.asked = None;
        self.rang = false;
        if said == Activity::NeedsYou {
            self.needs_you = true;
        } else {
            self.needs_you = false;
            self.reported = Some(said);
        }
    }

    /// A question is open: one with its `ask`, or one the hooks reported without (an elicitation).
    fn open(&self) -> bool {
        self.asked.is_some() || (self.route == Route::Hooks && self.needs_you && !self.rang)
    }

    /// A needs-you that asks `kind`, under a new id.
    pub fn ask(&mut self, kind: AskKind, text: Option<String>) {
        self.say(Activity::NeedsYou);
        self.last_ask += 1;
        self.asked = Some(Asked {
            id: self.last_ask,
            kind,
            text,
        });
    }

    /// What the needs-you asks, while it holds.
    #[must_use]
    pub fn asked(&self) -> Option<&Asked> {
        self.asked.as_ref()
    }

    /// Why text under `guard` is not written now.
    #[must_use]
    pub fn refuses(&self, guard: InputGuard) -> Option<&'static str> {
        if self.asked.is_some() {
            Some(ASKING_MESSAGE)
        } else if guard == InputGuard::Asking && (self.needs_you || self.unsure) {
            Some(MAY_BE_ASKING_MESSAGE)
        } else {
            None
        }
    }

    /// The person typed: whatever needed them is answered.
    pub fn typed(&mut self) {
        self.unsure |= self.open();
        self.needs_you = false;
        self.asked = None;
    }

    /// Read a chunk of output.
    pub fn read(&mut self, data: &[u8]) {
        let mut found = Vec::new();
        self.scan.feed(data, &mut found);
        for signal in found {
            match signal {
                // A bell under a standing ask (a CLI that rings with its prompt) keeps it.
                Signal::Bell if self.asked.is_some() => {}
                Signal::Bell => {
                    self.say(Activity::NeedsYou);
                    self.rang = true;
                }
                Signal::Osc(body) if self.route == Route::Osc => {
                    if let Some(said) = osc_state(&body) {
                        self.say(said);
                    }
                }
                Signal::Osc(_) => {}
            }
        }
    }
}

/// `data` is what a terminal sends by itself and no typing: focus, mouse moves, the wheel, a button let go, and its
/// answers to the program (cursor, status, device, colours). A button pressed is typing: a prompt can be clicked.
#[must_use]
pub fn only_reports(mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let Some(len) = report(data) else {
            return false;
        };
        data = &data[len..];
    }
    true
}

/// The length of the report `data` starts with.
fn report(data: &[u8]) -> Option<usize> {
    /// A move, or the wheel.
    const MOVES: u16 = 32 | 64;
    let rest = data.strip_prefix(b"\x1b")?;
    if let Some(osc) = rest.strip_prefix(b"]") {
        let end = osc.iter().position(|b| matches!(b, 0x07 | 0x1b))?;
        let mark = if osc[end] == 0x07 {
            1
        } else {
            osc[end..].starts_with(b"\x1b\\").then_some(2)?
        };
        return Some(2 + end + mark);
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
        return (button & MOVES != 0 || button & 3 == 3).then_some(4 + col + row);
    }
    let end = csi.iter().position(|b| (0x40..=0x7e).contains(b))?;
    let body = std::str::from_utf8(&csi[..end]).ok()?;
    let is = match csi[end] {
        b'I' | b'O' => body.is_empty(),
        b'M' => {
            let button = body.strip_prefix('<')?.split(';').next()?;
            button.parse::<u16>().ok()? & MOVES != 0
        }
        b'm' => body.starts_with('<'),
        b'R' => body.contains(';'),
        b'n' => body == "0",
        b'c' => body.starts_with('?'),
        _ => false,
    };
    is.then_some(3 + end)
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

/// The longest OSC body kept; the rest of a longer one is read and dropped.
const OSC_MAX: usize = 1024;

impl Scan {
    /// Bells (outside OSC) and OSC bodies in `data`, carried across chunks.
    fn feed(&mut self, data: &[u8], out: &mut Vec<Signal>) {
        for &b in data {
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
                    if body.len() < OSC_MAX {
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
        s.typed();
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
        s.typed();
        assert!(s.asked().is_none(), "input ends it");
        s.ask(AskKind::Permission, None);
        s.read(b"\x07");
        assert_eq!(
            s.asked().map(|a| a.id),
            Some(3),
            "a bell keeps a standing ask"
        );
        s.typed();
        s.read(b"\x07");
        assert!(
            s.asked().is_none(),
            "a bell alone is a needs-you that asks nothing"
        );
        assert_eq!(s.activity(false), Activity::NeedsYou);
        s.ask(AskKind::Permission, None);
        s.say(Activity::Working);
        assert!(s.asked().is_none(), "a later notify ends it");
        assert_eq!(
            s.refuses(InputGuard::Asking),
            Some(MAY_BE_ASKING_MESSAGE),
            "another tool of the same agent may have finished"
        );
        s.say(Activity::Done);
        assert_eq!(s.refuses(InputGuard::Asking), None, "its turn ended");
        s.say(Activity::NeedsYou);
        s.typed();
        assert_eq!(
            s.refuses(InputGuard::Asking),
            Some(MAY_BE_ASKING_MESSAGE),
            "a question its hooks reported without an ask, typed at"
        );
        s.say(Activity::Done);
        s.read(b"\x07");
        assert_eq!(s.refuses(InputGuard::Asking), Some(MAY_BE_ASKING_MESSAGE));
        s.typed();
        assert_eq!(
            s.refuses(InputGuard::Asking),
            None,
            "a finished agent that rang, typed at"
        );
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
}
