//! The inline widgets' palette: roles, not colours.
//!
//! On a truecolor terminal each role is a Graphite design-system token
//! (`GRAPHITE`, built by `build.rs` from `ui/styles/tokens.json`, decision 0010
//! §4); on a terminal with sixteen colours it is the named ANSI colour it has
//! always been, and with no colour at all the widgets say it with glyphs.

use ratatui::style::{Color, Modifier, Style};

use orrery_platform::{Os, Terminal};
use orrery_proto::{DiffLineKind, Status, TextStyle};

/// Whether this terminal shows 24-bit colour: the same test as `detect_theme`
/// in `host.rs`, and `ORRERY_THEME=ansi-16` forces the named colours.
fn truecolor() -> bool {
    static TC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TC.get_or_init(|| {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        if var("NO_COLOR").is_some() || var("TERM").as_deref() == Some("dumb") {
            return false;
        }
        if var("ORRERY_THEME")
            .is_some_and(|t| matches!(t.to_lowercase().as_str(), "ansi-16" | "ansi16"))
        {
            return false;
        }
        var("COLORTERM").is_some_and(|c| c == "truecolor" || c == "24bit")
            || var("WT_SESSION").is_some()
            || var("TERM_PROGRAM").is_some()
            || <Os as Terminal>::TRUECOLOR_DEFAULT
    })
}

/// A Graphite token on a truecolor terminal, the named colour otherwise.
fn tok(rgb: u32, named: Color) -> Color {
    if truecolor() {
        Color::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    } else {
        named
    }
}

/// Which colours a terminal will honour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// `false` on a terminal that will not colour: every widget then has to say
    /// the same thing with glyphs. Not a fallback bolted on later — the
    /// degradation snapshots are taken with this off.
    pub colour: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self::colour()
    }
}

impl Theme {
    /// The ordinary terminal.
    #[must_use]
    pub const fn colour() -> Self {
        Self { colour: true }
    }

    /// A pipe, a CI log, a terminal with `NO_COLOR` set.
    #[must_use]
    pub const fn monochrome() -> Self {
        Self { colour: false }
    }

    fn paint(self, style: Style) -> Style {
        if self.colour { style } else { Style::default() }
    }

    /// How a run of text is meant.
    #[must_use]
    pub fn text(self, style: Option<TextStyle>) -> Style {
        let base = match style.unwrap_or(TextStyle::Plain) {
            TextStyle::Plain => Style::default(),
            TextStyle::Muted => Style::default().fg(tok(GRAPHITE.ink3, Color::DarkGray)),
            TextStyle::Emphasis => Style::default().add_modifier(Modifier::BOLD),
            TextStyle::Code => Style::default().fg(tok(GRAPHITE.ac, Color::Cyan)),
            TextStyle::Error => Style::default().fg(tok(GRAPHITE.er, Color::Red)),
            TextStyle::Success => Style::default().fg(tok(GRAPHITE.ok, Color::Green)),
            TextStyle::Warning => Style::default().fg(tok(GRAPHITE.at, Color::Yellow)),
            _ => Style::default(),
        };
        // Emphasis is a weight, not a colour, so it survives monochrome.
        if !self.colour && style == Some(TextStyle::Emphasis) {
            return Style::default().add_modifier(Modifier::BOLD);
        }
        self.paint(base)
    }

    /// A diff line's colour. The marker is the widget's, always drawn.
    #[must_use]
    pub fn diff(self, kind: DiffLineKind) -> Style {
        self.paint(match kind {
            DiffLineKind::Add => Style::default().fg(tok(GRAPHITE.ok, Color::Green)),
            DiffLineKind::Remove => Style::default().fg(tok(GRAPHITE.er, Color::Red)),
            DiffLineKind::Context => Style::default().fg(tok(GRAPHITE.ink2, Color::Gray)),
            _ => Style::default(),
        })
    }

    /// Secondary chrome: headers, rules, counts.
    #[must_use]
    pub fn muted(self) -> Style {
        self.paint(Style::default().fg(tok(GRAPHITE.ink3, Color::DarkGray)))
    }

    /// What is happening right now: the spinner, the input box's border. The
    /// violet of the app icon; bold where there is no colour.
    #[must_use]
    pub fn accent(self) -> Style {
        if self.colour {
            Style::default().fg(tok(GRAPHITE.accent, Color::Magenta))
        } else {
            Style::default().add_modifier(ratatui::style::Modifier::BOLD)
        }
    }

    /// The client's own chrome, which a surface may never borrow.
    #[must_use]
    pub fn chrome(self) -> Style {
        self.paint(Style::default().fg(tok(GRAPHITE.accent, Color::Magenta)))
    }

    /// The marker that stands in for a status when there is no colour.
    #[must_use]
    pub fn status_glyph(status: Option<Status>) -> &'static str {
        match status {
            Some(Status::Pending) => "·",
            Some(Status::Running) => "▸",
            Some(Status::Done) => "✓",
            Some(Status::Failed) => "✗",
            Some(Status::Cancelled) => "⨯",
            _ => " ",
        }
    }
}

// The palettes below are built by `build.rs` from `ui/styles/tokens.json`
// (decision 0010 §4); there is no committed copy of the colours.

/// A truecolor palette: 0xRRGGBB per role.
#[derive(Clone, Copy, Debug)]
pub struct Rgb {
    /// --term-bg
    pub bg: u32,
    /// --ink
    pub ink: u32,
    /// --ink-2
    pub ink2: u32,
    /// --ink-3
    pub ink3: u32,
    /// --ink-4
    pub ink4: u32,
    /// --sem-add
    pub ok: u32,
    /// --sem-del
    pub er: u32,
    /// --sem-attn
    pub at: u32,
    /// --sem-live
    pub lv: u32,
    /// --sem-change
    pub ch: u32,
    /// --accent-ink
    pub ac: u32,
    /// --panel-2
    pub panel2: u32,
    /// --panel-3
    pub panel3: u32,
    /// --accent
    pub accent: u32,
    /// --accent-fill
    pub fill: u32,
    /// --accent-on
    pub on: u32,
    /// tinted row on paper, none on graphite
    pub add_bg: u32,
    /// --code-add-ink
    pub add_ink: u32,
    /// tinted row on paper, none on graphite
    pub del_bg: u32,
    /// --code-del-ink
    pub del_ink: u32,
    /// --st-running
    pub st_running: u32,
    /// --st-blocked
    pub st_blocked: u32,
    /// --st-waiting
    pub st_waiting: u32,
    /// --st-done
    pub st_done: u32,
    /// --st-idle
    pub st_idle: u32,
    /// --st-offline
    pub st_offline: u32,
    /// --vcs-added
    pub vcs_added: u32,
    /// --vcs-modified
    pub vcs_modified: u32,
    /// --vcs-deleted
    pub vcs_deleted: u32,
    /// --vcs-conflicted
    pub vcs_conflicted: u32,
    /// --vcs-untracked
    pub vcs_untracked: u32,
    /// --vcs-ignored
    pub vcs_ignored: u32,
    /// --syn-kw
    pub syn_kw: u32,
    /// --syn-str
    pub syn_str: u32,
    /// --syn-num
    pub syn_num: u32,
    /// --syn-com
    pub syn_com: u32,
    /// --syn-type
    pub syn_type: u32,
    /// --ink
    pub syn_fn: u32,
    /// --ink-2
    pub syn_punc: u32,
    /// --term-body
    pub term_body: u32,
}

include!(concat!(env!("OUT_DIR"), "/palette.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphite_matches_tokens_file() {
        let css = include_str!("../../../../ui/styles/tokens.css");
        assert!(css.contains("--accent: #a855f7;"));
        assert_eq!(GRAPHITE.accent, 0xa855f7);
        assert!(css.contains("--sem-add: #57c98a;"));
        assert_eq!(GRAPHITE.ok, 0x57c98a);
        assert!(css.contains("--sem-del: #e06c7a;"));
        assert_eq!(GRAPHITE.er, 0xe06c7a);
        assert!(css.contains("--term-bg: #0d0e10;"));
        assert_eq!(GRAPHITE.bg, 0x0d0e10);
    }

    #[test]
    fn monochrome_has_no_colour() {
        assert_eq!(
            Theme::monochrome().text(Some(TextStyle::Error)),
            Style::default()
        );
        assert_eq!(Theme::monochrome().muted(), Style::default());
    }

    #[test]
    fn colour_theme_paints_roles() {
        let st = Theme::colour().text(Some(TextStyle::Error));
        assert!(st.fg.is_some());
    }
}
