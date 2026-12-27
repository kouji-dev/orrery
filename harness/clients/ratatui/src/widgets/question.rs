//! A question, and — separately — a consent prompt.
//!
//! §6.2 is explicit that these are not the same thing, so they do not look the
//! same thing. A **question** is an extension's: it is attributed to whoever
//! asked, drawn inline with the rest of that turn's surfaces, and answering it
//! sends an `intent`. A **consent prompt** is the client's own chrome: minted by
//! the policy engine, drawn in a bordered bar of its own above the footer,
//! carrying a deadline. Nothing an extension emits can produce that bar — which
//! is the point, because an extension that could draw its own consent prompt
//! could phish for a `yes`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_proto::{Choice, Surface, SurfaceKind};

use crate::theme::Theme;

/// Which choice the cursor is on, and what has been picked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The cursor.
    pub at: usize,
    /// For `multi`, every value ticked.
    pub picked: Vec<String>,
}

type Parts<'a> = (&'a String, &'a Vec<Choice>, bool, Option<&'a String>);

fn parts(surface: &Surface) -> Option<Parts<'_>> {
    match &surface.kind {
        SurfaceKind::Question {
            prompt,
            choices,
            multi,
            default,
            ..
        } => Some((prompt, choices, *multi, default.as_ref())),
        _ => None,
    }
}

/// Draw it, with no attribution and the cursor at the top.
pub fn render(surface: &Surface, area: Rect, buf: &mut Buffer, theme: &Theme) {
    render_attributed(surface, None, &Selection::default(), area, buf, theme);
}

/// Draw it, attributed to whoever asked.
pub fn render_attributed(
    surface: &Surface,
    asked_by: Option<&str>,
    selection: &Selection,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
) {
    let Some((prompt, choices, multi, default)) = parts(surface) else {
        return;
    };
    let mut row = 0u16;
    // An id that names somebody is shown; a generated one names nobody, and a
    // line of hex tells a reader nothing. Its row is kept, as breathing room.
    if asked_by.is_some_and(is_generated) {
        row += 1;
    }
    let asked_by = asked_by.filter(|who| !is_generated(who));
    if let Some(who) = asked_by {
        super::put(
            buf,
            area,
            row,
            &super::elide(&format!("? asked by {who}"), area.width as usize),
            theme.muted(),
        );
        row += 1;
    }
    super::put(
        buf,
        area,
        row,
        &super::elide(prompt, area.width as usize),
        theme.text(Some(orrery_proto::TextStyle::Emphasis)),
    );
    row += 1;
    // A list longer than the room scrolls, keeping the cursor on screen: a
    // hosted provider lists dozens of models.
    let room = usize::from(area.height.saturating_sub(row)).max(1);
    let skip = selection
        .at
        .saturating_sub(room - 1)
        .min(choices.len().saturating_sub(room));
    for (n, choice) in choices.iter().enumerate().skip(skip) {
        if row >= area.height {
            break;
        }
        let cursor = if n == selection.at { ">" } else { " " };
        let ticked = if multi {
            if selection.picked.contains(&choice.value) {
                "[x] "
            } else {
                "[ ] "
            }
        } else {
            ""
        };
        let marker = if default == Some(&choice.value) {
            " (default)"
        } else {
            ""
        };
        super::put(
            buf,
            area,
            row,
            &super::elide(
                &format!("{cursor} {ticked}{}{marker}", choice.label),
                area.width as usize,
            ),
            theme.text(None),
        );
        row += 1;
    }
}

/// Whether an id is one the system minted — a UUID — rather than a name.
fn is_generated(id: &str) -> bool {
    id.len() == 36 && id.chars().filter(|c| *c == '-').count() == 4
}

/// The attribution line, the prompt and one line per choice.
#[must_use]
pub fn measure(surface: &Surface, _width: u16) -> u16 {
    let Some((_, choices, _, _)) = parts(surface) else {
        return 0;
    };
    u16::try_from(choices.len() + 2).unwrap_or(u16::MAX)
}

/// The answer a selection becomes on the wire.
#[must_use]
pub fn answer(surface: &Surface, selection: &Selection) -> Option<serde_json::Value> {
    let (_, choices, multi, _) = parts(surface)?;
    if multi {
        return Some(serde_json::json!({ "choices": selection.picked }));
    }
    let choice = choices.get(selection.at)?;
    Some(serde_json::json!({ "choice": choice.value }))
}

/// Whether the question still takes an answer.
#[must_use]
pub fn accepts_answer(prompt: &orrery_client::PromptView, remaining_ms: u64) -> bool {
    remaining_ms > 0 && prompt.resolved.is_none()
}
