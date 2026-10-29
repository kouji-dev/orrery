//! The provider-neutral conversation.
//!
//! Deliberately small. Anything one provider wants and another has never heard
//! of is built in the provider crate, from these; carrying it here would make
//! every consumer of the protocol learn one vendor's vocabulary.

use serde::{Deserialize, Serialize};

use crate::frame::Outcome;
use crate::ids::CallId;

/// Who said it.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MessageRole {
    /// The harness, setting the frame.
    System,
    /// The person, or a tool result being handed back.
    User,
    /// The model.
    Assistant,
}

/// One piece of a message.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum ContentBlock {
    /// Prose.
    Text {
        /// The text.
        text: String,
    },
    /// An image, inline and base64. A provider without an `images` capability
    /// rejects a message carrying one rather than dropping it silently.
    Image {
        /// The IANA media type, e.g. `image/png`.
        media_type: String,
        /// Base64, without a data-URL prefix.
        data: String,
    },
    /// The model asking for a tool.
    ToolUse {
        /// The call this block opens.
        call: CallId,
        /// The fully-qualified tool name, `<ext>.<name>`.
        name: String,
        /// The arguments, already validated against the tool's schema.
        input: serde_json::Value,
    },
    /// What happened.
    ///
    /// Carries the same [`Outcome`] the `tool.settled` frame carries — one
    /// shape for "what happened", whether it is being shown to a person or fed
    /// back to a model. That is what makes a denial identical in the transcript
    /// and on the wire, instead of a rendered apology in one and a structured
    /// value in the other.
    ToolResult {
        /// The call this block closes.
        call: CallId,
        /// How it went.
        outcome: Outcome,
    },
    /// Reasoning the provider exposed.
    ///
    /// Kept rather than dropped: every current provider emits it, the
    /// transcript is the audit record, and a turn tree that silently discards
    /// what the model was thinking cannot be replayed faithfully.
    Thinking {
        /// The reasoning text.
        text: String,
    },
}

/// One part of what a person attached to a message: AG-UI 1.0's
/// `ContentPart`, verbatim (decision 0050).
///
/// What a client **sends**, not what a model is shown: the kernel resolves
/// each part into [`ContentBlock`]s before the turn runs (text inline, an
/// image as an image block where the provider reads images) and refuses the
/// rest by name. A file's name rides in `metadata.filename`.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ContentPart {
    /// Text.
    Text {
        /// The text.
        text: String,
        /// Identifies this part within its message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// Anything else about it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<serde_json::Value>,
    },
    /// An image.
    Image {
        /// Where its bytes are.
        source: PartSource,
        /// Identifies this part within its message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// Anything else about it: `filename`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<serde_json::Value>,
    },
    /// Audio.
    Audio {
        /// Where its bytes are.
        source: PartSource,
        /// Identifies this part within its message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// Anything else about it: `filename`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<serde_json::Value>,
    },
    /// Video.
    Video {
        /// Where its bytes are.
        source: PartSource,
        /// Identifies this part within its message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// Anything else about it: `filename`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<serde_json::Value>,
    },
    /// A document: any file that is not one of the above.
    Document {
        /// Where its bytes are.
        source: PartSource,
        /// Identifies this part within its message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// Anything else about it: `filename`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<serde_json::Value>,
    },
}

impl ContentPart {
    /// A file, inline: an `image` part for `image/*`, a `document` otherwise.
    #[must_use]
    pub fn file(name: &str, mime_type: &str, base64: String) -> Self {
        let source = PartSource::Data {
            value: base64,
            mime_type: mime_type.to_owned(),
        };
        let metadata = Some(serde_json::json!({ "filename": name }));
        if mime_type.starts_with("image/") {
            Self::Image {
                source,
                id: None,
                metadata,
            }
        } else {
            Self::Document {
                source,
                id: None,
                metadata,
            }
        }
    }

    /// `metadata.filename`, when the sender named the file.
    #[must_use]
    pub fn filename(&self) -> Option<&str> {
        let metadata = match self {
            Self::Text { metadata, .. }
            | Self::Image { metadata, .. }
            | Self::Audio { metadata, .. }
            | Self::Video { metadata, .. }
            | Self::Document { metadata, .. } => metadata.as_ref(),
        };
        metadata?.get("filename")?.as_str()
    }
}

/// Where a media part's bytes are: AG-UI 1.0's `PartSource`.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PartSource {
    /// Carried inline.
    Data {
        /// The bytes, base64.
        value: String,
        /// What they are.
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
    /// Referenced by URL. The kernel never fetches one (decision 0050 §3).
    Url {
        /// The URL.
        value: String,
        /// What it is, when known.
        #[serde(rename = "mimeType", default, skip_serializing_if = "Option::is_none")]
        mime_type: Option<String>,
    },
    /// A handle a provider issued.
    File {
        /// The handle, opaque.
        value: String,
        /// Who issued it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        provider: Option<String>,
        /// What it is, when known.
        #[serde(rename = "mimeType", default, skip_serializing_if = "Option::is_none")]
        mime_type: Option<String>,
    },
}

/// One turn of the conversation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Message {
    /// Who said it.
    pub role: MessageRole,
    /// What they said.
    #[serde(default)]
    pub content: Vec<ContentBlock>,
}

impl Message {
    /// A message that is one run of text.
    #[must_use]
    pub fn text(role: MessageRole, text: impl Into<String>) -> Self {
        Self {
            role,
            content: vec![ContentBlock::Text { text: text.into() }],
        }
    }
}
