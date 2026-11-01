//! The names and pointers the mapping table stands on.
//!
//! Kept apart from [`crate::encode`] so that the *vocabulary* — what a custom
//! event is called, what a surface's JSON Pointer looks like — is one short
//! file that a TypeScript reader can check against their own without reading
//! the encoder's state machine.

use orrery_proto::SurfaceId;

/// The `Custom` name a consent prompt rides under.
pub const CONSENT_REQUEST: &str = "orrery.consent.request";

/// The `Custom` name a consent resolution rides under.
///
/// Emitted on replay for a prompt whose deadline lapsed while nobody was
/// attached: the client is told the answer, not asked the question.
pub const CONSENT_RESOLVED: &str = "orrery.consent.resolved";

/// The `Custom` name a turn's cancellation rides under.
pub const TURN_CANCELLED: &str = "orrery.turn.cancelled";

/// A watched extension state key changed (decision 0016): `{ watch, ext,
/// key, value }`.
pub const STATE_CHANGED: &str = "orrery.state.changed";

/// An extension's notice with no screen to draw it on (decision 0083 §2):
/// `{ ext, level, text }`. A drawing client gets the `notices` node instead.
pub const NOTICE: &str = "orrery.notice";

/// A surface placed or replaced (decision 0088): `{ id, placement, owner,
/// surface, text }`, plus `title`, `state` and `fallback` when set. `text` is
/// its text form (decision 0086), for a reader that draws nothing.
pub const PLACED: &str = "orrery.placed";

/// A placed surface removed (decision 0088): `{ id, owner }`.
pub const UNPLACED: &str = "orrery.unplaced";

/// A task started or changed (decision 0027): the whole row, as `value`.
pub const TASK: &str = "orrery.task";

/// The `Custom` name an animation definition rides under (decision 0043): the
/// whole [`orrery_proto::AnimDef`] as `value`. Sent once at attach, to clients
/// that draw; never on the kernel's json output.
pub const ANIM: &str = "orrery.ui.anim";

/// The `Custom` name live file changes ride under (platform plan 07): the
/// whole [`orrery_proto::SessionChanges`] as `value`. For drawing clients;
/// never on the kernel's json output.
pub const SESSION_CHANGES: &str = "orrery.session.changes";

/// The `seq` a frame outside the session's order carries. The session's own
/// numbering starts at 1, so a client that checks contiguity skips this one.
pub const OUT_OF_ORDER: u64 = 0;

/// An animation definition as the frame the host sends at attach.
///
/// # Panics
///
/// Never in practice: a definition is plain data and always serialises.
#[must_use]
pub fn anim_frame(def: &orrery_proto::AnimDef) -> crate::Frame {
    crate::Frame::new(
        OUT_OF_ORDER,
        crate::AguiEvent::Custom {
            name: ANIM.to_owned(),
            value: serde_json::to_value(def).expect("a definition serialises"),
        },
    )
}

/// A change set as the `Custom` event a client draws.
///
/// # Panics
///
/// Never in practice: the set is plain data and always serialises.
#[must_use]
pub fn changes_event(changes: &orrery_proto::SessionChanges) -> crate::AguiEvent {
    crate::AguiEvent::Custom {
        name: SESSION_CHANGES.to_owned(),
        value: serde_json::to_value(changes).expect("changes serialise"),
    }
}

/// The `Custom` name the person's message rides under (decision 0053): one
/// per prompt or steer a client sent, so every client of the session — a
/// second one, a late joiner, a resumed one — shows what was asked, not
/// only what came back. `value` is an AG-UI user message:
/// `{ id, role: "user", content, run_id, attachments, steer, by }`, where
/// `by` is its [`Origin`](orrery_proto::Origin) (decision 0076). The sender
/// matches it to its own echo by `run_id` (`id` is `<run>:user` for the
/// message that opened the run). Not on `run -p`'s output: nothing there is
/// sent by a client.
pub const USER_MESSAGE: &str = "orrery.user.message";

/// The person's message as the `Custom` event every client draws.
/// `attachments` are the files' names and kinds (`{ type, filename? }`), not
/// their bytes: the model's copy is in the store.
/// Sent by a person: see [`user_message_event_by`] for anyone else.
#[must_use]
pub fn user_message_event(
    id: &str,
    run_id: &str,
    text: &str,
    attachments: &[serde_json::Value],
    steer: bool,
) -> crate::AguiEvent {
    user_message_event_by(
        id,
        run_id,
        text,
        attachments,
        steer,
        &orrery_proto::Origin::Person,
    )
}

/// [`user_message_event`] with who sent it.
#[must_use]
pub fn user_message_event_by(
    id: &str,
    run_id: &str,
    text: &str,
    attachments: &[serde_json::Value],
    steer: bool,
    by: &orrery_proto::Origin,
) -> crate::AguiEvent {
    crate::AguiEvent::Custom {
        name: USER_MESSAGE.to_owned(),
        value: serde_json::json!({
            "id": id,
            "role": "user",
            "content": text,
            "run_id": run_id,
            "attachments": attachments,
            "steer": steer,
            "by": by,
        }),
    }
}

/// The root the shared state's surfaces hang off.
pub const SURFACES_ROOT: &str = "/surfaces";

/// The root the UI document hangs off (decision 0002). Its ops are written
/// relative to it, and put under it on the wire.
pub const UI_ROOT: &str = "/ui";

/// The key the UI document is under in a `STATE_SNAPSHOT`.
pub const UI_KEY: &str = "ui";

/// The key components' data is under in a `STATE_SNAPSHOT` (decision 0092
/// §4): `/data/<owner>/<id>`, a sibling of [`UI_KEY`].
pub const DATA_KEY: &str = "data";

/// Escape one JSON Pointer reference token (RFC 6901 §3).
#[must_use]
pub fn escape(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

/// The pointer to a whole surface.
#[must_use]
pub fn surface_pointer(id: SurfaceId) -> String {
    format!("{SURFACES_ROOT}/{}", escape(&id.to_string()))
}

/// The pointer to a field inside a surface.
#[must_use]
pub fn field_pointer(id: SurfaceId, path: &[String]) -> String {
    let mut out = surface_pointer(id);
    for seg in path {
        out.push('/');
        out.push_str(&escape(seg));
    }
    out
}

#[cfg(test)]
mod changes_tests {
    use super::*;

    #[test]
    fn changes_event_is_a_custom_under_the_name() {
        let ev = changes_event(&orrery_proto::SessionChanges::default());
        match ev {
            crate::AguiEvent::Custom { name, value } => {
                assert_eq!(name, "orrery.session.changes");
                assert_eq!(value["totals"]["files"], 0);
            }
            other => panic!("not custom: {other:?}"),
        }
    }
}
