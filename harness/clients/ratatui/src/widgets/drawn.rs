//! `chart`, `raster` and `image` (decision 0090): drawn by `orrery-cells`, the
//! same rows the fullscreen screen draws, painted in this widget's theme.
//! Without colour the cells crate draws the patterns and labels itself.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_cells::from::{Local, surface_lines};
use orrery_proto::Surface;

use crate::paint::{Paint, ThemeKind};
use crate::theme::Theme;

fn rows(surface: &Surface, width: u16, theme: &Theme) -> Vec<orrery_cells::Line> {
    surface_lines(
        surface,
        &Local::default(),
        usize::from(width),
        !theme.colour,
    )
}

/// Draw it.
pub fn render(surface: &Surface, area: Rect, buf: &mut Buffer, theme: &Theme) {
    let kind = if theme.colour {
        ThemeKind::Graphite
    } else {
        ThemeKind::Mono
    };
    let paint = Paint::new(kind, 0);
    for (y, l) in (area.y..area.y + area.height).zip(rows(surface, area.width, theme)) {
        paint.row(&l, area.x, y, area.width, buf);
    }
}

/// As tall as its rows.
#[must_use]
pub fn measure(surface: &Surface, width: u16) -> u16 {
    u16::try_from(rows(surface, width, &Theme::colour()).len()).unwrap_or(u16::MAX)
}
