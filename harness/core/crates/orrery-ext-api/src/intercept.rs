//! Interceptors an extension answers from its own process (decision 0081).
//!
//! Five points: `tool.before`, `tool.after`, `context.build`, `memory.recall`
//! and `provider.before`. In-process interceptors stay sync; one from a
//! process is async with a timeout, awaited after the in-process chain at the
//! same point. Each is declared in the offers with a [`InterceptMode`] and an
//! [`InterceptFilter`], so the host calls only what matches; rules that can be
//! data are [`InterceptRule`]s, applied in process with no call.
//!
//! Types only: the handler trait and its registration come with the registry
//! (plan 40 W2.1).

use orrery_proto::Outcome;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::context::{ContextPass, EntryId};

/// A kernel point a process may intercept. The payload is fixed per point, so
/// a `tool.before` handler cannot answer with a model request.
pub trait WirePhase: 'static {
    /// The kernel's name: `tool.before`.
    const NAME: &'static str;
    /// Whether an interceptor at this point may deny.
    const ALLOWS_DENY: bool;
    /// What it is handed, and what a rewrite answers.
    type Payload: Serialize + DeserializeOwned + Send + Sync;
}

/// Before a tool call runs, and before the policy check: deny, rewrite or
/// answer it.
#[derive(Copy, Clone, Debug)]
pub struct ToolBefore;
/// After a tool call settles, before it is appended: rewrite the result.
#[derive(Copy, Clone, Debug)]
pub struct ToolAfter;
/// While a pass is built: add edits (decision 0080).
#[derive(Copy, Clone, Debug)]
pub struct ContextBuild;
/// What automatic recall returned, before its `Recalled` row: filter, redact.
#[derive(Copy, Clone, Debug)]
pub struct MemoryRecall;
/// Before the request is sent: its options only, never its messages or tools.
#[derive(Copy, Clone, Debug)]
pub struct ProviderBefore;

impl WirePhase for ToolBefore {
    const NAME: &'static str = "tool.before";
    const ALLOWS_DENY: bool = true;
    type Payload = ToolCallPayload;
}
impl WirePhase for ToolAfter {
    const NAME: &'static str = "tool.after";
    const ALLOWS_DENY: bool = false;
    type Payload = ToolSettled;
}
impl WirePhase for ContextBuild {
    const NAME: &'static str = "context.build";
    const ALLOWS_DENY: bool = false;
    type Payload = ContextPass;
}
impl WirePhase for MemoryRecall {
    const NAME: &'static str = "memory.recall";
    const ALLOWS_DENY: bool = false;
    /// The recalled entries, as the memory extension answered them.
    type Payload = Vec<Value>;
}
impl WirePhase for ProviderBefore {
    const NAME: &'static str = "provider.before";
    const ALLOWS_DENY: bool = false;
    type Payload = RequestOptions;
}

/// The names of the five points, in the order a pass meets them.
pub const PHASES: [&str; 5] = [
    ContextBuild::NAME,
    ProviderBefore::NAME,
    ToolBefore::NAME,
    ToolAfter::NAME,
    MemoryRecall::NAME,
];

/// A `tool.before` payload: the call about to run.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCallPayload {
    /// `<ext>.<name>`.
    pub tool: String,
    /// Its input, already validated against the schema.
    #[serde(default)]
    pub input: Value,
}

impl ToolCallPayload {
    /// A call to `tool` with `input`.
    #[must_use]
    pub fn new(tool: impl Into<String>, input: Value) -> Self {
        Self {
            tool: tool.into(),
            input,
        }
    }
}

/// A `tool.after` payload: the call as it settled.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolSettled {
    /// `<ext>.<name>`.
    pub tool: String,
    /// The input it ran with.
    #[serde(default)]
    pub input: Value,
    /// How it went.
    pub outcome: Outcome,
}

impl ToolSettled {
    /// `tool` ran with `input` and ended in `outcome`.
    #[must_use]
    pub fn new(tool: impl Into<String>, input: Value, outcome: Outcome) -> Self {
        Self {
            tool: tool.into(),
            input,
            outcome,
        }
    }
}

/// What `provider.before` may change: the request's options, never its
/// messages or tools.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RequestOptions {
    /// The output ceiling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    /// As an agent definition spells it: `low`, `medium`, `high`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Where the provider may cache, within the stable prefix only. Its shape
    /// is the provider layer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<Value>,
    /// Attachments to leave out of this request, by the entry that holds them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omit_attachments: Vec<EntryId>,
}

/// What an interceptor does, declared at registration: it decides where it
/// runs when several share a point.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InterceptMode {
    /// May rewrite (and may deny while it does): runs in the chain, in layer
    /// order, closest first.
    Rewrite,
    /// Only allows or denies: runs with the other gates, in parallel, after
    /// the chain.
    Gate,
}

/// Which calls reach an interceptor. The host evaluates it, so an unmatched
/// call costs no round trip.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterceptFilter {
    /// Tool globs, as a scope's `tools`. Empty: every tool.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// Agents: `main`, a persona glob. Empty: every agent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
}

/// A rule the host applies in process (decision 0067 §1): no call at all.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum InterceptRule {
    /// Refuse calls to these tools, saying why.
    Refuse {
        /// Tool globs.
        tools: Vec<String>,
        /// Why, in words a person can act on.
        reason: String,
    },
    /// Fill an input field the model left out: `/timeout` on `builtin.bash`.
    Default {
        /// The tool.
        tool: String,
        /// A JSON pointer into its input.
        pointer: String,
        /// The value to fill it with.
        value: Value,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rules_modes_and_filters_round_trip() {
        let rules = vec![
            InterceptRule::Refuse {
                tools: vec!["builtin.web*".into()],
                reason: "offline".into(),
            },
            InterceptRule::Default {
                tool: "builtin.bash".into(),
                pointer: "/timeout".into(),
                value: json!(30),
            },
        ];
        let json = serde_json::to_value(&rules).unwrap();
        assert_eq!(json[0]["t"], "refuse");
        assert_eq!(json[1]["pointer"], "/timeout");
        let back: Vec<InterceptRule> = serde_json::from_value(json).unwrap();
        assert_eq!(back, rules);

        assert_eq!(
            serde_json::to_value(InterceptMode::Gate).unwrap(),
            json!("gate")
        );
        let filter: InterceptFilter = serde_json::from_str("{}").unwrap();
        assert_eq!(filter, InterceptFilter::default());
    }

    #[test]
    fn payloads_round_trip_and_the_phases_have_their_names() {
        let settled = ToolSettled::new(
            "a.b",
            json!({ "x": 1 }),
            Outcome::Failed {
                code: "c".into(),
                message: "m".into(),
            },
        );
        let back: ToolSettled =
            serde_json::from_value(serde_json::to_value(&settled).unwrap()).unwrap();
        assert_eq!(back, settled);
        let options: RequestOptions = serde_json::from_str(r#"{"effort":"low"}"#).unwrap();
        assert_eq!(options.effort.as_deref(), Some("low"));
        assert_eq!(
            serde_json::to_value(RequestOptions::default()).unwrap(),
            json!({})
        );
        assert_eq!(
            PHASES,
            [
                "context.build",
                "provider.before",
                "tool.before",
                "tool.after",
                "memory.recall"
            ]
        );
        const { assert!(ToolBefore::ALLOWS_DENY && !ToolAfter::ALLOWS_DENY) };
    }
}
