//! What the binary's own voice looks like.
//!
//! # One decision, made once
//!
//! Colour is decided here and nowhere else. 156 `println!`s and 49
//! `eprintln!`s asked no questions before this, so there was no place to answer
//! them consistently — and a call site that reaches for a colour is a call site
//! that has to remember `NO_COLOR`, a pipe, and `--json`. One of them always
//! forgets.
//!
//! # The vocabulary is semantic, never a colour
//!
//! Call sites say [`command`], [`id`], [`path`] — what a thing **is**. They
//! never say "cyan". That is what lets the palette change in one edit, and what
//! stops `warn` in one command being the colour `ok` is in another.
//!
//! # Structure is the other half
//!
//! A message that wraps into a paragraph is a message nobody reads to the end.
//! [`Report`] lays a diagnostic out as **one thought per line** with the thing
//! you can type set apart from the prose about it:
//!
//! ```text
//! orrery: no model
//!   name one     orrery --provider ollama:qwen3:4b
//!   or ask       orrery --provider ?
//!   or configure a [provider] table in a config layer
//! ```
//!
//! # What is never coloured
//!
//! `--json` stdout, and anything that is not a terminal. A pipeline gets bytes
//! it can parse and a snapshot test gets the same string on every machine —
//! which is also why the 39 committed `--help` snapshots are unaffected by any
//! of this.

use std::io::IsTerminal;
use std::sync::OnceLock;

/// Whether this process may emit escape sequences at all.
///
/// Answered once: the environment does not change mid-run, and asking per line
/// would be 200 syscalls to reach the same conclusion.
static ENABLED: OnceLock<bool> = OnceLock::new();

/// A colour, named by what it is for rather than by what it looks like.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Ink {
    /// Something you can type. The reason this module exists.
    Command,
    /// A name the system knows: a provider id, an extension, a grant.
    Name,
    /// A filesystem path.
    Path,
    /// It worked.
    Good,
    /// It is not wrong, and you should know.
    Caution,
    /// It is wrong.
    Bad,
    /// Supporting prose. Present, not competing.
    Quiet,
    /// A column header or a section.
    Strong,
}

impl Ink {
    /// The 16-colour ANSI code. Sixteen rather than 256 because these are the
    /// ones a person's own terminal theme gets to define — a hard-coded
    /// 256-colour teal looks deliberate on one background and illegible on
    /// another.
    const fn ansi(self) -> &'static str {
        match self {
            Ink::Command => "\x1b[1;36m", // bold cyan
            Ink::Name => "\x1b[35m",      // magenta
            Ink::Path => "\x1b[34m",      // blue
            Ink::Good => "\x1b[32m",      // green
            Ink::Caution => "\x1b[33m",   // yellow
            Ink::Bad => "\x1b[31m",       // red
            Ink::Quiet => "\x1b[90m",     // bright black
            Ink::Strong => "\x1b[1m",     // bold
        }
    }
}

const RESET: &str = "\x1b[0m";

/// Turn colour off for the rest of the process.
///
/// `--json` calls this before it writes anything: its stdout is a stream
/// somebody is parsing, and an escape sequence in the middle of a JSON line is
/// a parse error rather than a nicety.
pub fn suppress() {
    let _ = ENABLED.set(false);
}

/// Whether colour is on.
///
/// The rules, in order, and each one is somebody's real setup:
///
/// - `NO_COLOR` set to anything — the [convention](https://no-color.org), and
///   it wins over everything, because a person who set it meant it.
/// - `CLICOLOR_FORCE` set to anything but `0` — a CI that renders escapes in
///   its log viewer and is not a tty.
/// - otherwise: only when **stdout is a terminal**.
#[must_use]
pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| {
        if std::env::var_os("NO_COLOR").is_some() {
            return false;
        }
        if std::env::var("CLICOLOR_FORCE").is_ok_and(|v| v != "0") {
            return true;
        }
        std::io::stdout().is_terminal()
    })
}

/// Wrap `text` in `ink`, or hand it back untouched.
fn paint(ink: Ink, text: &str) -> String {
    match enabled() {
        true => format!("{}{text}{RESET}", ink.ansi()),
        false => text.to_owned(),
    }
}

/// Something a person can type. `orrery providers add gemini`, `--provider ?`.
#[must_use]
pub fn command(text: &str) -> String {
    paint(Ink::Command, text)
}

/// A name the system knows: a provider id, an extension, a grant, a session.
#[must_use]
pub fn id(text: &str) -> String {
    paint(Ink::Name, text)
}

/// A filesystem path.
#[must_use]
pub fn path(text: &str) -> String {
    paint(Ink::Path, text)
}

/// It worked.
#[must_use]
pub fn good(text: &str) -> String {
    paint(Ink::Good, text)
}

/// Not wrong, but you should know.
#[must_use]
pub fn caution(text: &str) -> String {
    paint(Ink::Caution, text)
}

/// Wrong.
#[must_use]
pub fn bad(text: &str) -> String {
    paint(Ink::Bad, text)
}

/// Supporting prose: present, not competing.
#[must_use]
pub fn quiet(text: &str) -> String {
    paint(Ink::Quiet, text)
}

/// A heading or a column header.
#[must_use]
pub fn strong(text: &str) -> String {
    paint(Ink::Strong, text)
}

/// What `--version` says, beyond the number.
///
/// # Why this is not just a version
///
/// The providers are behind cargo features and off by default, because each
/// links a TLS stack and the default build must pull none. That is a good
/// default and an invisible one: the failure it produces is
/// `this build has no `gemini` provider`, hours after the build, from a binary
/// that looks identical to one that would have worked. Somebody eventually
/// asks "which orrery is this?" and there was no way to answer.
///
/// `-V` stays the bare `orrery <version>`, because that is what scripts parse.
/// `--version` is the long form and says what this binary can actually do.
#[must_use]
pub fn long_version() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| {
        // Compile-time, so asking costs nothing and cannot disagree with what
        // was linked. A runtime registry walk would be more precise and would
        // parse every manifest to answer `--version`.
        // Asked of the facade, which is the one crate entitled to name the
        // crates it links. Asking here with `cfg!` would be this crate naming
        // vendors, and `no_vendor_names` caught exactly that.
        let features = orrery_harness::features::compiled_providers();

        // clap prints the binary name and the version itself, then this on the
        // lines below it. Repeating them here is how `orrery orrery 0.0.0`
        // happens.
        let mut rows: Vec<(&str, String)> = vec![(
            "features",
            match features.is_empty() {
                true => quiet("none - the fixture provider, and nothing that opens a socket"),
                false => good(&features.join(", ")),
            },
        )];
        if features.is_empty() {
            rows.push((
                "add one",
                command("cargo build -p orrery-cli --features <provider>"),
            ));
        }
        rows.push(("what it can reach", command("orrery --provider ?")));

        // Padded on the LABEL, which is never painted, so the columns line up
        // whatever the colour setting - the same rule `Report::render` follows
        // and for the same reason.
        let width = rows.iter().map(|(l, _)| l.len()).max().unwrap_or(0);
        // clap renders `{bin name} {long_version}`, so this starts with the
        // number and the name is already on the line.
        let mut out = format!(
            "{}
",
            env!("CARGO_PKG_VERSION")
        );
        for (label, value) in rows {
            out.push_str(&format!(
                "  {}  {value}
",
                quiet(&format!("{label:<width$}"))
            ));
        }
        out
    })
}

/// The same palette, as clap wants it.
///
/// # Why clap has to be told
///
/// `--help`, `--version` and every usage error - "unrecognized subcommand",
/// "invalid value for `--ui`" - are generated by clap, not by any `println!`
/// in this crate. Styling the 205 call sites and leaving these plain means the
/// first thing a person sees, and every message they get for typing something
/// wrong, is the one part that looks unfinished.
///
/// The mapping is the point: a flag in help text is a thing you can **type**,
/// so it gets [`Ink::Command`] - the same bold cyan a `Report` step gets. A
/// value placeholder is a name, so it matches [`id`]. An error is
/// [`Ink::Bad`]. Nothing here invents a colour that the rest of the binary
/// does not already use.
///
/// Colour is still clap's own decision to make at parse time - it uses the
/// same tty and `NO_COLOR` rules through `anstream`, which is why the 39
/// committed help snapshots stay plain: a test harness is not a terminal.
#[must_use]
pub fn clap_styles() -> clap::builder::Styles {
    use clap::builder::styling::{AnsiColor, Effects, Style};

    let command = Style::new()
        .fg_color(Some(AnsiColor::Cyan.into()))
        .effects(Effects::BOLD);

    clap::builder::Styles::styled()
        // Section titles: "Options:", "Commands:".
        .header(Style::new().effects(Effects::BOLD))
        .usage(Style::new().effects(Effects::BOLD))
        // A flag or a subcommand: something you type.
        .literal(command)
        // `<PATH>`, `<NAME>` - a name the system will know.
        .placeholder(Style::new().fg_color(Some(AnsiColor::Magenta.into())))
        .error(
            Style::new()
                .fg_color(Some(AnsiColor::Red.into()))
                .effects(Effects::BOLD),
        )
        .valid(Style::new().fg_color(Some(AnsiColor::Green.into())))
        .invalid(Style::new().fg_color(Some(AnsiColor::Yellow.into())))
}

/// A diagnostic, laid out one thought per line.
///
/// # Why not a sentence
///
/// Because the sentence it replaces was this, on one line, wrapped by the
/// terminal wherever it happened to run out:
///
/// ```text
/// orrery: no model. Name one with `--provider <id>:<model>`, ask
/// `--provider ?` what this build has, or put a `[provider]` table in a config
/// layer. Nothing is assumed: a default model would be somebody's money spent
/// without being asked
/// ```
///
/// Everything a person needs is in there and none of it is findable. A
/// [`Report`] puts the headline on its own line and each way forward on its
/// own, with the part you type set apart from the part explaining it.
pub struct Report {
    headline: String,
    lead: Ink,
    steps: Vec<(String, String)>,
    notes: Vec<String>,
}

impl Report {
    /// Something went wrong.
    #[must_use]
    pub fn failure(headline: impl Into<String>) -> Self {
        Self {
            headline: headline.into(),
            lead: Ink::Bad,
            steps: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Something worth knowing, that did not stop anything.
    #[must_use]
    pub fn warning(headline: impl Into<String>) -> Self {
        Self {
            headline: headline.into(),
            lead: Ink::Caution,
            steps: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Something worked.
    #[must_use]
    pub fn success(headline: impl Into<String>) -> Self {
        Self {
            headline: headline.into(),
            lead: Ink::Good,
            steps: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// A way forward: what it achieves, and the thing you type to do it.
    ///
    /// `what` is prose and `command` is typed, so they are coloured
    /// differently — which is the whole point. A person scanning for something
    /// to paste finds it without reading.
    #[must_use]
    pub fn step(mut self, what: impl Into<String>, command: impl Into<String>) -> Self {
        self.steps.push((what.into(), command.into()));
        self
    }

    /// A line that explains rather than instructs. No command.
    #[must_use]
    pub fn note(mut self, text: impl Into<String>) -> Self {
        self.notes.push(text.into());
        self
    }

    /// Render it, without printing.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = format!(
            "{} {}\n",
            paint(self.lead, "orrery:"),
            paint(Ink::Strong, &self.headline)
        );
        // One column for the prose, so the commands line up and read as a list
        // of things to paste rather than a paragraph with backticks in it.
        let width = self.steps.iter().map(|(w, _)| w.len()).max().unwrap_or(0);
        for (what, cmd) in &self.steps {
            out.push_str(&format!(
                "  {:<width$}  {}\n",
                paint(Ink::Quiet, what),
                command(cmd),
                // The padding is computed on the UNPAINTED text: escape bytes
                // have no width on screen but plenty in a `String`, so padding
                // the painted form indents by the length of the colour codes.
                width = width + (paint(Ink::Quiet, "").len())
            ));
        }
        for note in &self.notes {
            out.push_str(&format!("  {}\n", paint(Ink::Quiet, note)));
        }
        out
    }

    /// Print it to stderr, which is where a diagnostic belongs: stdout is the
    /// command's answer and may be being parsed.
    pub fn eprint(&self) {
        eprint!("{}", self.render());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule a pipeline depends on. If this breaks, `--json` stops parsing
    /// and every snapshot test drifts by a machine's terminal settings.
    #[test]
    fn nothing_is_painted_when_colour_is_off() {
        // `enabled()` latches, and tests share a process, so exercise `paint`'s
        // contract through the branch rather than the global.
        let plain = "orrery providers add acme";
        if !enabled() {
            assert_eq!(command(plain), plain);
            assert_eq!(id(plain), plain);
            assert!(
                !Report::failure("no model")
                    .step("ask", plain)
                    .render()
                    .contains('\x1b')
            );
        }
    }

    /// A report reads as lines, not as a paragraph.
    #[test]
    fn a_report_is_one_thought_per_line() {
        let text = Report::failure("no model")
            .step("name one", "orrery --provider acme:small")
            .step("or ask", "orrery --provider ?")
            .note("nothing is assumed: a default model would be money spent unasked")
            .render();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "headline, two steps, one note: {text}");
        assert!(lines[0].contains("no model"));
        assert!(lines[1].contains("acme:small"));
        assert!(lines[3].contains("unasked"));
    }

    /// Padding is computed on the text a person sees, not on the bytes.
    #[test]
    fn columns_line_up_whatever_the_colour_setting() {
        let text = Report::failure("x")
            .step("a", "one")
            .step("longer label", "two")
            .render();
        let plain: Vec<String> = text.lines().skip(1).map(strip_ansi).collect();
        let starts: Vec<usize> = plain
            .iter()
            .filter_map(|l| l.rfind("  ").map(|i| i + 2))
            .collect();
        assert!(
            starts.windows(2).all(|w| w[0] == w[1]),
            "the commands share a column: {plain:?}"
        );
    }

    fn strip_ansi(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for c in chars.by_ref() {
                    if c == 'm' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }
}
