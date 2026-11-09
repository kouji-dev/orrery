//! What extensions put on the host's screen (decisions 0076, 0083): their
//! notices, their status segments, their keys and their own model calls.
//!
//! None of it is the extension's drawing: the host declares each one as data
//! and this client draws it in the house style, beside the host's own.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::{AguiEvent, Frame};
use orrery_cells::{Line, Seg, hfit, len, lr, sp, t};
use orrery_client::{SurfaceView, TurnView};
use orrery_proto::ui::{ExtStatus, Notice, NoticeLevel, Notices};
use orrery_proto::{InputMode, NodeKind, StackDir, Status, Surface, SurfaceKind, TextStyle};

use super::App;
use crate::event::Outgoing;

/// How long a notice stays on this client's clock before it dismisses it.
fn ttl(level: NoticeLevel) -> u64 {
    match level {
        NoticeLevel::Info => 5_000,
        NoticeLevel::Warn => 8_000,
        _ => 12_000,
    }
}

/// How an extension segment stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SegState {
    Running,
    Done,
    Failed(String),
}

/// An extension's own model call or agent (decision 0076 §3): AG-UI's
/// sub-agent, grouped here because the store keeps its messages flat.
#[derive(Clone, Debug)]
pub(crate) struct Segment {
    id: String,
    /// The run it opened in.
    turn: Option<String>,
    /// `<ext> · model`.
    label: String,
    /// What it was asked, shortened by the host.
    description: Option<String>,
    /// The call that caused it.
    parent: Option<String>,
    state: SegState,
    /// `220 in · 7 out`.
    usage: Option<String>,
}

/// `git.model` → `git · model`.
fn label_of(name: &str) -> String {
    name.rsplit_once('.')
        .map_or_else(|| name.to_owned(), |(ext, what)| format!("{ext} · {what}"))
}

fn usage_of(result: Option<&serde_json::Value>) -> Option<String> {
    let r = result?;
    let n = |k: &str| r.get(k).and_then(serde_json::Value::as_u64);
    match (n("input_tokens"), n("output_tokens")) {
        (Some(i), Some(o)) => Some(format!("{i} in · {o} out tokens")),
        _ => None,
    }
}

/// What a surface says, in a line or a few: the segment's answer.
fn said(kind: &SurfaceKind) -> Option<String> {
    match kind {
        SurfaceKind::Markdown { value, .. } | SurfaceKind::Text { value, .. } => {
            Some(value.trim().to_owned())
        }
        SurfaceKind::Stack {
            title: Some(title), ..
        } => Some(title.clone()),
        _ => None,
    }
}

/// Whether `spec` (`ctrl+g`, `f5`, `alt+r`) is the key pressed.
#[must_use]
pub fn key_matches(spec: &str, key: KeyEvent) -> bool {
    let spec = spec.trim().to_ascii_lowercase().replace('-', "+");
    let mut parts: Vec<&str> = spec.split('+').collect();
    let Some(name) = parts.pop().filter(|n| !n.is_empty()) else {
        return false;
    };
    let mut want = KeyModifiers::NONE;
    for p in parts {
        want |= match p {
            "ctrl" | "control" => KeyModifiers::CONTROL,
            "alt" | "meta" | "option" => KeyModifiers::ALT,
            "shift" => KeyModifiers::SHIFT,
            _ => return false,
        };
    }
    let mut got = key.modifiers & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT);
    let pressed = match key.code {
        KeyCode::Char(' ') => "space".to_owned(),
        KeyCode::Char(c) => {
            if c.is_uppercase() {
                got |= KeyModifiers::SHIFT;
            }
            c.to_lowercase().to_string()
        }
        KeyCode::F(n) => format!("f{n}"),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        KeyCode::PageUp => "pageup".into(),
        KeyCode::PageDown => "pagedown".into(),
        KeyCode::Delete => "delete".into(),
        KeyCode::Insert => "insert".into(),
        KeyCode::Backspace => "backspace".into(),
        _ => return false,
    };
    pressed == name && got == want
}

/// Put the extensions' status segments on the footer's last row, in the gap
/// before the host's right-hand slots: `<ext> · <text>`, two spaces apart,
/// dropping from the right what does not fit, so the host's mode and model
/// are never pushed out (decision 0083 §3).
pub(crate) fn splice_status(rows: &mut [Line], segs: &[ExtStatus]) {
    let Some(row) = rows.last_mut() else { return };
    // `lr`'s gap: the widest unstyled run of spaces on the row.
    let Some((at, gap)) = row
        .iter()
        .enumerate()
        .filter_map(|(i, s)| match s {
            Seg::T(x, c) if c.is_empty() && !x.is_empty() && x.chars().all(|ch| ch == ' ') => {
                Some((i, x.chars().count()))
            }
            _ => None,
        })
        .max_by_key(|(_, n)| *n)
    else {
        return;
    };
    let room = gap.saturating_sub(4);
    let mut text = String::new();
    for s in segs {
        let next = if text.is_empty() {
            format!("{} · {}", s.ext, s.text)
        } else {
            format!("{text}  {} · {}", s.ext, s.text)
        };
        if len(&[t(next.as_str(), "d")]) > room {
            break;
        }
        text = next;
    }
    if text.is_empty() {
        return;
    }
    let n = len(&[t(text.as_str(), "d")]);
    let lead = isize::try_from(gap - n - 2).unwrap_or(0);
    row.splice(at..=at, [sp(lead), t(text, "d"), sp(2)]);
}

impl App {
    /// Follow the segments an extension opens and closes, and which
    /// messages and calls are theirs.
    pub(super) fn note_segment(&mut self, frame: &Frame) {
        match &frame.event {
            AguiEvent::SubagentStarted {
                subagent_run_id,
                name,
                description,
                parent_tool_call_id,
                ..
            } => self.segments.push(Segment {
                id: subagent_run_id.clone(),
                turn: self.store.live().map(|t| t.id.clone()),
                label: label_of(name),
                description: description.clone(),
                parent: parent_tool_call_id.clone(),
                state: SegState::Running,
                usage: None,
            }),
            AguiEvent::TextMessageStart {
                message_id,
                subagent_run_id: Some(seg),
                ..
            } => {
                self.segment_of.insert(message_id.clone(), seg.clone());
            }
            AguiEvent::ToolCallStart {
                tool_call_id,
                subagent_run_id: Some(seg),
                ..
            } => {
                self.segment_of.insert(tool_call_id.clone(), seg.clone());
            }
            AguiEvent::SubagentFinished {
                subagent_run_id,
                result,
                ..
            } => {
                if let Some(s) = self.segments.iter_mut().find(|s| &s.id == subagent_run_id) {
                    s.state = SegState::Done;
                    s.usage = usage_of(result.as_ref());
                }
            }
            AguiEvent::SubagentError {
                subagent_run_id,
                message,
                result,
                ..
            } => {
                if let Some(s) = self.segments.iter_mut().find(|s| &s.id == subagent_run_id) {
                    s.state = SegState::Failed(message.clone());
                    s.usage = usage_of(result.as_ref());
                }
            }
            _ => {}
        }
    }

    /// The turn as drawn: each extension segment's messages and calls folded
    /// into one nested block under the call that caused it, never loose
    /// among the main loop's answer. `None` when the turn has none.
    pub(crate) fn segmented(&self, turn: &TurnView) -> Option<TurnView> {
        if self.segments.is_empty() {
            return None;
        }
        let member = |s: &SurfaceView| self.segment_of.get(&s.id).cloned();
        let mine: Vec<&Segment> = self
            .segments
            .iter()
            .filter(|seg| {
                seg.turn.as_deref() == Some(turn.id.as_str())
                    || turn
                        .surfaces
                        .iter()
                        .any(|s| member(s).as_ref() == Some(&seg.id))
            })
            .collect();
        if mine.is_empty() {
            return None;
        }
        let view = |seg: &Segment| {
            let members: Vec<&SurfaceView> = turn
                .surfaces
                .iter()
                .filter(|s| member(s).as_deref() == Some(seg.id.as_str()))
                .collect();
            segment_view(seg, &members)
        };
        let mut placed: Vec<&str> = Vec::new();
        let mut surfaces = Vec::with_capacity(turn.surfaces.len());
        for s in &turn.surfaces {
            if let Some(seg_id) = member(s) {
                if let Some(seg) = mine.iter().find(|g| g.id == seg_id)
                    && !placed.contains(&seg.id.as_str())
                {
                    placed.push(&seg.id);
                    surfaces.push(view(seg));
                }
                continue;
            }
            surfaces.push(s.clone());
            // A segment with nothing said yet sits under its call.
            for seg in mine
                .iter()
                .filter(|g| g.parent.as_deref() == Some(s.id.as_str()))
            {
                if !placed.contains(&seg.id.as_str())
                    && !turn
                        .surfaces
                        .iter()
                        .any(|x| member(x).as_ref() == Some(&seg.id))
                {
                    placed.push(&seg.id);
                    surfaces.push(view(seg));
                }
            }
        }
        for seg in &mine {
            if !placed.contains(&seg.id.as_str()) {
                surfaces.push(view(seg));
            }
        }
        Some(TurnView {
            surfaces,
            ..turn.clone()
        })
    }

    /// The host's notices still on screen, newest first: those this client
    /// has not let expire.
    pub(crate) fn notices(&self) -> Vec<Notice> {
        let Some(doc) = self.store.ui() else {
            return Vec::new();
        };
        let Some(NodeKind::Element { el, props }) = doc
            .nodes
            .get(&orrery_proto::NodeId(orrery_proto::ui::NOTICES.into()))
            .map(|n| &n.kind)
        else {
            return Vec::new();
        };
        if el != "toast" {
            return Vec::new();
        }
        serde_json::from_value::<Notices>(props.clone())
            .map(|n| n.toasts)
            .unwrap_or_default()
            .into_iter()
            .filter(|n| !self.notice_gone.contains(&n.id))
            .collect()
    }

    /// Start each new notice's clock.
    pub(super) fn note_notices(&mut self) {
        let now = self.now_ms;
        for n in self.notices() {
            self.notice_seen.entry(n.id).or_insert(now);
        }
    }

    /// Notices whose time is up: hidden here, and dismissed at the host so
    /// it stops keeping them.
    pub(super) fn expire_notices(&mut self) -> Vec<Outgoing> {
        let now = self.now_ms;
        let mut out = Vec::new();
        for n in self.notices() {
            let seen = *self.notice_seen.entry(n.id.clone()).or_insert(now);
            if now.saturating_sub(seen) >= ttl(n.level) {
                self.notice_gone.insert(n.id.clone());
                self.dirty = true;
                out.push(Outgoing::UiIntent {
                    node: orrery_proto::ui::NOTICES.into(),
                    action: "dismiss".into(),
                    value: serde_json::Value::String(n.id),
                });
            }
        }
        out
    }

    /// The notices as rows over the input, newest on top: `<source> ·
    /// <text>`, right-aligned like the client's own toasts; warn and error
    /// lead with `!` and `✗`, so they read without colour too.
    pub(crate) fn notice_lines(&self, w: usize) -> Vec<Line> {
        self.notices()
            .iter()
            .map(|n| {
                let (mark, cls) = match n.level {
                    NoticeLevel::Info => ("", ""),
                    NoticeLevel::Warn => ("! ", "at"),
                    _ => ("✗ ", "er"),
                };
                let line = vec![t(format!("{mark}{} · {}", n.source, n.text), cls)];
                if len(&line) + 2 < w {
                    lr(vec![], line, w, true)
                } else {
                    hfit(line, w)
                }
            })
            .collect()
    }

    /// The same, for the inline screen: text and its style.
    pub(crate) fn notice_texts(&self) -> Vec<(String, Option<TextStyle>)> {
        self.notices()
            .into_iter()
            .map(|n| match n.level {
                NoticeLevel::Info => (format!("  {} · {}", n.source, n.text), None),
                NoticeLevel::Warn => (
                    format!("  ! {} · {}", n.source, n.text),
                    Some(TextStyle::Warning),
                ),
                _ => (
                    format!("  ✗ {} · {}", n.source, n.text),
                    Some(TextStyle::Error),
                ),
            })
            .collect()
    }

    /// The footer's extension segments.
    pub(crate) fn ext_status(&self) -> Vec<ExtStatus> {
        self.store
            .ui()
            .and_then(|doc| {
                doc.nodes.values().find_map(|n| match &n.kind {
                    NodeKind::Footer { ext_status, .. } => Some(ext_status.clone()),
                    _ => None,
                })
            })
            .unwrap_or_default()
    }

    /// Whether the answer being typed spans lines: Shift+Enter or Alt+Enter
    /// adds one, and Enter sends it, as in the composer (decision 0083 §1).
    pub(crate) fn input_multiline(&self) -> bool {
        self.store.ui().is_some_and(|doc| {
            doc.nodes.values().any(|n| {
                matches!(
                    n.kind,
                    NodeKind::Input {
                        multiline: true,
                        ..
                    }
                )
            })
        })
    }

    /// A key an extension bound (decision 0083 §4): at the prompt, with
    /// nothing else holding the keys, it runs the command. Never one of the
    /// reserved keys, however the binding spells it.
    pub(crate) fn ext_key(&self, key: KeyEvent) -> Option<Vec<Outgoing>> {
        if self.overlay.is_some() || self.prompt().is_some() || self.asking().is_some() {
            return None;
        }
        let doc = self.store.ui()?;
        let keys = doc.nodes.values().find_map(|n| match &n.kind {
            NodeKind::Input {
                keys,
                mode: InputMode::Prompt,
                ..
            } => Some(keys),
            _ => None,
        })?;
        let bound = keys.iter().find(|b| {
            orrery_proto::ui::reserved_key(&b.key).is_none() && key_matches(&b.key, key)
        })?;
        Some(vec![Outgoing::Command {
            name: bound.command.clone(),
            args: None,
        }])
    }
}

/// One segment as a sub-agent's block: `<ext> · model` over what it was
/// asked, what it answered and what it used; folded to its header once it
/// ended. A failed one is its header alone, in red.
fn segment_view(seg: &Segment, members: &[&SurfaceView]) -> SurfaceView {
    let answer: Vec<String> = members.iter().filter_map(|s| said(&s.kind)).collect();
    let mut text: Vec<String> = Vec::new();
    text.extend(seg.description.clone());
    text.extend(answer);
    if let SegState::Failed(message) = &seg.state {
        text.push(message.clone());
    }
    text.extend(seg.usage.clone());
    let (state, status) = match &seg.state {
        SegState::Running => ("running", Status::Running),
        SegState::Done => ("done", Status::Done),
        SegState::Failed(_) => ("error", Status::Failed),
    };
    let muted = |value: String| Surface {
        id: None,
        status: None,
        kind: SurfaceKind::Text {
            value,
            style: Some(TextStyle::Muted),
        },
        requester: None,
    };
    let fallback = match &seg.state {
        SegState::Failed(message) => Surface {
            id: None,
            status: Some(Status::Failed),
            kind: SurfaceKind::Text {
                value: format!("✗ {} · {message}", seg.label),
                style: Some(TextStyle::Error),
            },
            requester: None,
        },
        _ => {
            let mut children: Vec<Surface> = Vec::new();
            children.extend(seg.description.clone().map(muted));
            children.extend(members.iter().map(|s| crate::testing::as_surface(s)));
            children.extend(seg.usage.clone().map(muted));
            Surface {
                id: None,
                status: Some(status),
                kind: SurfaceKind::Stack {
                    dir: StackDir::Column,
                    title: Some(seg.label.clone()),
                    collapsed: seg.state != SegState::Running,
                    children,
                },
                requester: None,
            }
        }
    };
    SurfaceView {
        note: None,
        code: None,
        id: seg.id.clone(),
        status: Some(status),
        kind: SurfaceKind::Custom {
            kind: orrery_cells::from::AGENT_RESULT_KIND.into(),
            payload: serde_json::json!({
                "name": seg.label,
                "state": state,
                "text": text.join("\n"),
            }),
            fallback: Some(Box::new(fallback)),
        },
        requester: None,
    }
}
