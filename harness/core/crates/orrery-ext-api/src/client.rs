//! `orrery-client/1`: the messages a client and the host exchange
//! (decision 0038).
//!
//! One framing (`orrery-jsonrpc`), one method set, whether the far end is a
//! child process, a socket or the other half of an in-process channel. Frames
//! go out as AG-UI events in `client/frames`; intents come back as
//! `control/*`; `state/watch` is decision 0016's watch.
//!
//! Events travel as JSON values here (each carries its own `seq`): this
//! crate does not depend on the AG-UI types, and a client in another language
//! reads them the same way.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::manifest::ClientGrant;

/// The version a client names in `client/attach`. Its own major (0038).
pub const PROTOCOL: &str = "orrery-client/1";

/// Every method of `orrery-client/1`.
pub mod method {
    /// Request, client to host: open the channel.
    pub const ATTACH: &str = "client/attach";
    /// Request, client to host: close it.
    pub const DETACH: &str = "client/detach";
    /// Notification, host to client: a batch of AG-UI events.
    pub const FRAMES: &str = "client/frames";
    /// Notification, host to client: no more frames.
    pub const END: &str = "client/end";
    /// Request: start a turn.
    pub const SUBMIT: &str = "control/submit";
    /// Request: stop the turn in flight.
    pub const CANCEL: &str = "control/cancel";
    /// Request: answer a consent prompt. Needs the `consent` grant.
    pub const CONSENT: &str = "control/consent";
    /// Request: a surface's answer.
    pub const INTENT: &str = "control/intent";
    /// Request: an action on a node of the UI document.
    pub const UI_INTENT: &str = "control/ui_intent";
    /// Request: run a command.
    pub const COMMAND: &str = "control/command";
    /// Request: frames were lost; resend from `since`.
    pub const REATTACH: &str = "control/reattach";
    /// Request: watch one state key of one extension.
    pub const WATCH: &str = "state/watch";
    /// Request: stop a watch.
    pub const UNWATCH: &str = "state/unwatch";
    /// Request: every extension's process, state and cost, and the kernel's
    /// (decision 0066 §9).
    pub const EXTENSIONS_STATUS: &str = "extensions/status";
}

/// The grant a method needs, or `None` when the method is not one a client
/// may call.
#[must_use]
pub fn required_grant(method: &str) -> Option<ClientGrant> {
    match method {
        method::CONSENT => Some(ClientGrant::Consent),
        method::ATTACH
        | method::DETACH
        | method::SUBMIT
        | method::CANCEL
        | method::INTENT
        | method::UI_INTENT
        | method::COMMAND
        | method::REATTACH
        | method::WATCH
        | method::UNWATCH
        | method::EXTENSIONS_STATUS => Some(ClientGrant::Draw),
        _ => None,
    }
}

/// Whether `held` covers `method` for extension `ext`.
///
/// # Errors
///
/// A sentence naming the method, the grant it needs and where to add it.
pub fn check(ext: &str, method: &str, held: &[ClientGrant]) -> Result<(), String> {
    let Some(need) = required_grant(method) else {
        return Err(format!("`{method}` is not a method of {PROTOCOL}"));
    };
    if held.contains(&need) {
        return Ok(());
    }
    let held_list = if held.is_empty() {
        "none".to_owned()
    } else {
        held.iter()
            .map(|g| g.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    Err(format!(
        "`{method}` needs the `{need}` grant, and extension `{ext}` holds: {held_list}. \
         Add \"{need}\" to `[grants] client` in its orrery.toml",
        need = need.as_str()
    ))
}

/// `client/attach` request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttachParams {
    /// [`PROTOCOL`].
    pub protocol: String,
    /// The session it means to draw, when it knows it (`ORRERY_SESSION`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Every element id it draws, the required-to-run set included. Empty
    /// means the manifest's `draws` stand.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    /// Terminal columns, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cols: Option<u16>,
    /// Terminal rows, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u16>,
    /// Resend from after this `seq` (a re-attach).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// The one-time secret in `ORRERY_TOKEN`, for a channel on a socket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

impl AttachParams {
    /// An attach with the protocol filled in.
    #[must_use]
    pub fn new() -> Self {
        Self {
            protocol: PROTOCOL.to_owned(),
            session: None,
            capabilities: Vec::new(),
            cols: None,
            rows: None,
            since: None,
            token: None,
        }
    }
}

impl Default for AttachParams {
    fn default() -> Self {
        Self::new()
    }
}

/// `client/attach` answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttachResult {
    /// [`PROTOCOL`].
    pub protocol: String,
    /// The grants the host holds this client to.
    pub grants: Vec<String>,
}

/// `client/frames` notification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FramesParams {
    /// AG-UI events, each with its `seq`, in order.
    pub frames: Vec<Value>,
}

/// `control/submit`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubmitParams {
    /// The prompt.
    pub text: String,
}

/// `control/consent`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsentParams {
    /// The prompt id.
    pub prompt: String,
    /// The answer.
    pub answer: orrery_proto::ConsentAnswerKind,
}

/// `control/intent`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntentParams {
    /// The surface.
    pub surface: String,
    /// What it produced.
    pub value: Value,
}

/// `control/ui_intent`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiIntentParams {
    /// The node.
    pub node: String,
    /// The action.
    pub action: String,
    /// Its value.
    #[serde(default)]
    pub value: Value,
}

/// `control/command`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandParams {
    /// `model`, `providers`, `help`.
    pub name: String,
    /// Its arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Value>,
}

/// `control/reattach`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReattachParams {
    /// The last `seq` it has.
    pub since: u64,
}

/// `state/watch`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WatchParams {
    /// The extension.
    pub ext: String,
    /// The state key.
    pub key: String,
}

/// `state/watch` answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WatchResult {
    /// The id every later change carries.
    pub watch: u64,
    /// The value now.
    pub value: Value,
}

/// `state/unwatch`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnwatchParams {
    /// The watch to stop.
    pub watch: u64,
}
