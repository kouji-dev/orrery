//! The inline widgets' palette: roles, not colours.
//!
//! On a truecolor terminal each role is a Graphite design-system token
//! (`GRAPHITE`, generated below from `design/system/tokens.css`, decision 0010
//! §4); on a terminal with sixteen colours it is the named ANSI colour it has
//! always been, and with no colour at all the widgets say it with glyphs.

use ratatui::style::{Color, Modifier, Style};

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
            || cfg!(windows)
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

// <generated from design/system/tokens.css>
// Do not edit; run `node scripts/gen-palette.mjs` (decision 0010 §4).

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

/// The graphite palette.
pub const GRAPHITE: Rgb = Rgb {
    bg: 0x0d0e10,
    ink: 0xdee0e2,
    ink2: 0xb0b1b3,
    ink3: 0x8a8b8c,
    ink4: 0x68696b,
    ok: 0x57c98a,
    er: 0xe06c7a,
    at: 0xd9a441,
    lv: 0x3fb6c4,
    ch: 0x5e9cf5,
    ac: 0xc39afc,
    panel2: 0x1d1e20,
    panel3: 0x232427,
    accent: 0xa855f7,
    fill: 0xb082f7,
    on: 0x0d0d0f,
    add_bg: 0x000000,
    add_ink: 0x7fd7a5,
    del_bg: 0x000000,
    del_ink: 0xef8a95,
    st_running: 0x3fb6c4,
    st_blocked: 0xe06c7a,
    st_waiting: 0xd9a441,
    st_done: 0x57c98a,
    st_idle: 0x8a8b8c,
    st_offline: 0x68696b,
    vcs_added: 0x57c98a,
    vcs_modified: 0x5e9cf5,
    vcs_deleted: 0x8a8b8c,
    vcs_conflicted: 0xd9a441,
    vcs_untracked: 0x8a8b8c,
    vcs_ignored: 0x68696b,
    syn_kw: 0x569cd6,
    syn_str: 0xce9178,
    syn_num: 0xb5cea8,
    syn_com: 0x6a9955,
    syn_type: 0x4ec9b0,
    syn_fn: 0xdee0e2,
    syn_punc: 0xb0b1b3,
    term_body: 0xc9cacc,
};

/// The paper palette.
pub const PAPER: Rgb = Rgb {
    bg: 0xf2f2f2,
    ink: 0x3b3b3b,
    ink2: 0x515151,
    ink3: 0x6e6e6e,
    ink4: 0x8c8c8c,
    ok: 0x1e7d3e,
    er: 0xbf4240,
    at: 0x996100,
    lv: 0x00788b,
    ch: 0x1c6dc8,
    ac: 0x8d4dcc,
    panel2: 0xf2f2f2,
    panel3: 0xe4e4e4,
    accent: 0x8d4dcc,
    fill: 0x752cb3,
    on: 0xffffff,
    add_bg: 0xdde6e0,
    add_ink: 0x146b33,
    del_bg: 0xe9d2d2,
    del_ink: 0xa83234,
    st_running: 0x00788b,
    st_blocked: 0xbf4240,
    st_waiting: 0x996100,
    st_done: 0x1e7d3e,
    st_idle: 0x6e6e6e,
    st_offline: 0x8c8c8c,
    vcs_added: 0x1e7d3e,
    vcs_modified: 0x1c6dc8,
    vcs_deleted: 0x6e6e6e,
    vcs_conflicted: 0x996100,
    vcs_untracked: 0x6e6e6e,
    vcs_ignored: 0x8c8c8c,
    syn_kw: 0x0000ff,
    syn_str: 0xa31515,
    syn_num: 0x098658,
    syn_com: 0x008000,
    syn_type: 0x267f99,
    syn_fn: 0x3b3b3b,
    syn_punc: 0x515151,
    term_body: 0x3b3b3b,
};
// </generated>

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphite_matches_tokens_file() {
        let css = include_str!("../../../../design/system/tokens.css");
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
