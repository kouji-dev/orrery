//! An extension's own segment (decision 0076 §2): a model it called or an
//! agent it ran, parented to the call or turn that caused it.
//!
//! [`Segment::open`] puts `ext.segment.started` on the wire;
//! [`Segment::close`] writes the `ext.call` entry and puts
//! `ext.segment.settled` on the wire. A segment dropped unclosed closes
//! nothing: the caller closes it on every path.

use orrery_proto::{CallId, Event, Outcome, TurnId, Usage, Via};
use orrery_session::EntryKind;
use serde_json::Value;

use crate::facades::Ports;

/// How much of a prompt the opening event carries.
const PROMPT_CHARS: usize = 80;

/// One open segment.
#[derive(Debug)]
pub struct Segment {
    /// Its handle: AG-UI's `subagentRunId`.
    pub id: String,
    ext: String,
    via: Via,
    call: Option<CallId>,
    turn: Option<TurnId>,
    prompt: Value,
}

impl Segment {
    /// Open one for `ext`, under `call` or else `turn`; `prompt` is what it
    /// sent, `shown` the line a client draws for it.
    pub fn open(
        ports: &Ports,
        ext: &orrery_proto::ExtId,
        via: Via,
        call: Option<CallId>,
        turn: Option<TurnId>,
        prompt: Value,
        shown: &str,
    ) -> Self {
        let id = format!("{ext}.{}-{}", via_word(via), TurnId::new());
        ports.event(Event::ExtSegmentStarted {
            seq: ports.next_seq(),
            id: id.clone(),
            ext: ext.clone(),
            via,
            parent_call: call,
            parent_turn: if call.is_some() { None } else { turn },
            prompt: shorten(shown),
        });
        Self {
            id,
            ext: ext.to_string(),
            via,
            call,
            turn,
            prompt,
        }
    }

    /// Close it `outcome`, having answered `answer` for `usage`.
    pub fn close(
        self,
        ports: &Ports,
        recorder: &crate::resume::Recorder,
        outcome: Outcome,
        answer: Value,
        usage: Usage,
    ) {
        recorder.record(EntryKind::ExtCall {
            ext: self.ext,
            via: self.via,
            prompt: self.prompt,
            answer,
            usage,
            call: self.call,
            turn: if self.call.is_some() { None } else { self.turn },
        });
        ports.event(Event::ExtSegmentSettled {
            seq: ports.next_seq(),
            id: self.id,
            outcome,
            usage,
        });
    }
}

fn via_word(via: Via) -> &'static str {
    match via {
        Via::Model => "model",
        Via::Agent => "agent",
        _ => "input",
    }
}

fn shorten(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    if line.chars().count() > PROMPT_CHARS {
        format!(
            "{}…",
            line.chars().take(PROMPT_CHARS - 1).collect::<String>()
        )
    } else {
        line.to_owned()
    }
}
