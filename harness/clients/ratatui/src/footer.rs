//! One line that says what this session is costing and what the keys do.
//!
//! # What it cannot show yet
//!
//! Token counts and cost live in `RUN_FINISHED.result`, which
//! [`SurfaceStore`](orrery_client::SurfaceStore) does not keep — it projects
//! surfaces, not usage. So the footer takes its numbers from whoever *does*
//! know, through [`Footer::usage`], and shows a dash until somebody tells it.
//! Reading them out of the frame here would mean this crate parsing an AG-UI
//! event, which is exactly what the plan's constraints forbid.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::theme::Theme;

/// The footer's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Footer {
    tokens: Option<u64>,
    /// In thousandths of a unit of currency, so no float lands in a render.
    cost_millis: Option<u64>,
    /// `execute`, `plan`, whatever the session is in.
    mode: String,
    /// Whether a turn is in flight, which changes what `^C` means.
    pub in_turn: bool,
    /// Whether any turn has reasoning to open: the hints say Ctrl+O then
    /// (decision 0005).
    pub thought: bool,
}

impl Footer {
    /// A footer in a named mode.
    #[must_use]
    pub fn new(mode: impl Into<String>) -> Self {
        Self {
            mode: mode.into(),
            ..Self::default()
        }
    }

    /// Tell it what the session has spent.
    pub fn usage(&mut self, tokens: u64, cost_millis: u64) {
        self.tokens = Some(tokens);
        self.cost_millis = Some(cost_millis);
    }

    /// The line, as text. Public because it is what the footer test asserts on.
    #[must_use]
    pub fn line(&self) -> String {
        let tokens = match self.tokens {
            Some(n) if n >= 1000 => format!("{}.{}k", n / 1000, (n % 1000) / 100),
            Some(n) => n.to_string(),
            None => "—".to_owned(),
        };
        let cost = match self.cost_millis {
            Some(m) => format!("${}.{:02}", m / 1000, (m % 1000) / 10),
            None => "—".to_owned(),
        };
        let stop = if self.in_turn { "^C cancel" } else { "^D exit" };
        format!(
            "tokens {tokens} · {cost} · {} · {stop}",
            if self.mode.is_empty() {
                "execute"
            } else {
                &self.mode
            }
        )
    }

    /// Draw it.
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.render_with(area, buf, theme, None);
    }

    /// Draw it, with the model in use on the right, where Claude Code keeps it.
    pub fn render_with(&self, area: Rect, buf: &mut Buffer, theme: &Theme, model: Option<&str>) {
        let left = self.hints();
        crate::widgets::put(buf, area, 0, &format!("  {left}"), theme.muted());
        let right = match (model, self.spent()) {
            (Some(model), Some(spent)) => format!("{model} · {spent}"),
            (Some(model), None) => model.to_owned(),
            (None, Some(spent)) => spent,
            (None, None) => "no model — /providers".to_owned(),
        };
        let width = usize::from(area.width);
        let len = right.chars().count();
        if len + left.chars().count() + 4 < width {
            let x = area.x + u16::try_from(width - len - 1).unwrap_or(0);
            crate::widgets::put(
                buf,
                Rect {
                    x,
                    width: u16::try_from(len + 1).unwrap_or(area.width),
                    ..area
                },
                0,
                &right,
                theme.muted(),
            );
        }
    }

    /// The keys that matter right now.
    #[must_use]
    pub fn hints(&self) -> String {
        let keys = if self.in_turn {
            "esc to interrupt · ^C cancel"
        } else {
            "/ for commands · ^D exit"
        };
        if self.thought {
            format!("{keys} · ctrl+o thinking")
        } else {
            keys.to_owned()
        }
    }

    /// Tokens and cost, once somebody has said what they are.
    fn spent(&self) -> Option<String> {
        let tokens = self.tokens?;
        let tokens = if tokens >= 1000 {
            format!("{}.{}k tokens", tokens / 1000, (tokens % 1000) / 100)
        } else {
            format!("{tokens} tokens")
        };
        Some(match self.cost_millis {
            Some(m) => format!("{tokens} · ${}.{:02}", m / 1000, (m % 1000) / 10),
            None => tokens,
        })
    }
}
