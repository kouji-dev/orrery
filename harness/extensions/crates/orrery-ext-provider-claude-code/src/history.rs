//! Orrery's history on Claude Code's wire: tool names, replay frames, and
//! whether a request is a live process's exact next step (decision 0114 §6).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use orrery_proto::{CallId, ContentBlock, Message, MessageRole, Outcome, ToolDescriptor};
use orrery_provider::ProviderError;
use serde_json::{Value, json};

/// What every tool's wire name starts with.
pub const PREFIX: &str = "mcp__orrery__";
/// The API's limit on a tool name.
const MAX_NAME: usize = 64;

/// Orrery's tool names to the wire's and back: dots go, the prefix and the
/// 64-character limit hold, and two names that collapse to one stay two.
#[derive(Clone, Debug, Default)]
pub struct ToolMap {
    to_wire: HashMap<String, String>,
    from_wire: HashMap<String, String>,
}

/// The name after the prefix, in characters the API takes.
fn bare(name: &str, max: usize) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(max)
        .collect()
}

impl ToolMap {
    /// The map for this request's tools.
    #[must_use]
    pub fn new(tools: &[ToolDescriptor]) -> Self {
        let max = MAX_NAME - PREFIX.len();
        let mut map = Self::default();
        for tool in tools {
            let mut name = bare(&tool.name, max);
            let mut n = 1;
            while map.from_wire.contains_key(&name) {
                n += 1;
                let tail = format!("_{n}");
                name = format!("{}{tail}", bare(&tool.name, max - tail.len()));
            }
            map.from_wire.insert(name.clone(), tool.name.clone());
            map.to_wire.insert(tool.name.clone(), name);
        }
        map
    }

    /// Its name inside the MCP server: what `tools/list` says.
    #[must_use]
    pub fn inner(&self, name: &str) -> String {
        self.to_wire
            .get(name)
            .cloned()
            .unwrap_or_else(|| bare(name, MAX_NAME - PREFIX.len()))
    }

    /// Its whole wire name: what the model calls and `--allowedTools` allows.
    #[must_use]
    pub fn wire(&self, name: &str) -> String {
        format!("{PREFIX}{}", self.inner(name))
    }

    /// Back to Orrery's name, from either wire form.
    #[must_use]
    pub fn original(&self, wire: &str) -> String {
        let inner = wire.strip_prefix(PREFIX).unwrap_or(wire);
        self.from_wire
            .get(inner)
            .cloned()
            .unwrap_or_else(|| inner.to_owned())
    }
}

/// What `tools/list` answers.
#[must_use]
pub fn tool_list(tools: &[ToolDescriptor], map: &ToolMap) -> Value {
    let list: Vec<Value> = tools
        .iter()
        .map(|t| {
            let mut schema = t.input_schema.clone();
            if schema.is_object() && schema.get("type").is_none() {
                schema["type"] = json!("object");
            }
            json!({ "name": map.inner(&t.name), "description": t.description, "inputSchema": schema })
        })
        .collect();
    json!({ "tools": list })
}

/// An outcome as words: `(is_error, text)`.
#[must_use]
pub fn outcome_text(outcome: &Outcome) -> (bool, String) {
    match outcome {
        Outcome::Ok { value, surface } => (
            false,
            value
                .as_ref()
                .map(ToString::to_string)
                .or_else(|| surface.as_ref().map(|s| json!(s).to_string()))
                .unwrap_or_else(|| "ok".to_owned()),
        ),
        Outcome::Denied { reason, .. } => (true, format!("denied by policy: {reason}")),
        Outcome::Truncated {
            bytes_emitted,
            limit,
            surface,
        } => (
            false,
            format!(
                "{}\n\n[truncated: {bytes_emitted} bytes produced, {limit} allowed]",
                surface
                    .as_ref()
                    .map_or_else(String::new, |s| json!(s).to_string())
            ),
        ),
        Outcome::Cancelled { reason } => (true, format!("cancelled: {reason:?}")),
        Outcome::Unloaded { ext } => (true, format!("extension `{ext}` is no longer loaded")),
        Outcome::Failed { code, message } => (true, format!("{code}: {message}")),
        other => (true, format!("{other:?}")),
    }
}

/// What a held `tools/call` is answered with.
#[must_use]
pub fn mcp_result(outcome: &Outcome) -> Value {
    let (is_error, text) = outcome_text(outcome);
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

fn block(b: &ContentBlock, map: &ToolMap) -> Result<Option<Value>, ProviderError> {
    Ok(match b {
        ContentBlock::Text { text } => {
            (!text.is_empty()).then(|| json!({ "type": "text", "text": text }))
        }
        ContentBlock::Image { media_type, data } => Some(json!({
            "type": "image",
            "source": { "type": "base64", "media_type": media_type, "data": data },
        })),
        ContentBlock::ToolUse { call, name, input } => Some(json!({
            "type": "tool_use",
            "id": call.to_string(),
            "name": map.wire(name),
            "input": input,
        })),
        ContentBlock::ToolResult { call, outcome } => {
            let (is_error, text) = outcome_text(outcome);
            Some(json!({
                "type": "tool_result",
                "tool_use_id": call.to_string(),
                "is_error": is_error,
                "content": [{ "type": "text", "text": text }],
            }))
        }
        // A replay loses thinking: it carries no signature here (decision 0114 §6).
        ContentBlock::Thinking { .. } => None,
        other => {
            return Err(ProviderError::BadRequest(format!(
                "this build cannot send a {other:?} block to Claude Code"
            )));
        }
    })
}

/// The history as `stream-json` input frames: consecutive messages of one role
/// merged, and only the last user frame asking for a model call.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] when the history does not end in a user
/// message with something in it.
pub fn frames(messages: &[Message], map: &ToolMap) -> Result<Vec<Value>, ProviderError> {
    let mut merged: Vec<(MessageRole, Vec<Value>)> = Vec::new();
    for m in messages {
        if !matches!(m.role, MessageRole::User | MessageRole::Assistant) {
            continue;
        }
        let mut blocks = Vec::new();
        for b in &m.content {
            blocks.extend(block(b, map)?);
        }
        if blocks.is_empty() {
            continue;
        }
        match merged.last_mut() {
            Some((role, into)) if *role == m.role => into.extend(blocks),
            _ => merged.push((m.role, blocks)),
        }
    }
    if !matches!(merged.last(), Some((MessageRole::User, _))) {
        return Err(ProviderError::BadRequest(
            "Claude Code needs a history that ends in a user message".to_owned(),
        ));
    }
    let last = merged.len() - 1;
    Ok(merged
        .into_iter()
        .enumerate()
        .map(|(i, (role, content))| match role {
            MessageRole::User if i == last => user_frame(content),
            MessageRole::User => json!({
                "type": "user",
                "shouldQuery": false,
                "message": { "role": "user", "content": content },
            }),
            _ => json!({
                "type": "assistant",
                "message": { "role": "assistant", "content": content },
            }),
        })
        .collect())
}

fn user_frame(content: Vec<Value>) -> Value {
    json!({ "type": "user", "message": { "role": "user", "content": content } })
}

/// A hash of these messages: the pool's "history matching what it holds".
#[must_use]
pub fn hash_messages(messages: &[Message]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for m in messages {
        serde_json::to_string(m)
            .unwrap_or_default()
            .hash(&mut hasher);
    }
    hasher.finish()
}

/// What a live process holds once a response has ended.
#[derive(Clone, Debug)]
pub struct Expect {
    /// The hash of the messages that response answered.
    pub prefix: u64,
    /// How many there were.
    pub len: usize,
    /// The response's text.
    pub text: String,
    /// Its tool calls, in order: Orrery's id, and `claude`'s.
    pub calls: Vec<(CallId, String)>,
}

/// How a live process continues.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// Answer its held tool calls: `claude`'s id and the MCP result.
    Answer(Vec<(String, Value)>),
    /// Send this user frame.
    Say(Value),
}

impl Expect {
    /// How this process continues to `messages`, when they are its exact next
    /// step. `None` means a fresh process and a replay.
    #[must_use]
    pub fn next(&self, messages: &[Message], map: &ToolMap) -> Option<Next> {
        if messages.len() < self.len + 2 || hash_messages(&messages[..self.len]) != self.prefix {
            return None;
        }
        let answer = &messages[self.len];
        if answer.role != MessageRole::Assistant {
            return None;
        }
        let mut text = String::new();
        let mut calls = Vec::new();
        for b in &answer.content {
            match b {
                ContentBlock::Text { text: t } => text.push_str(t),
                ContentBlock::ToolUse { call, .. } => calls.push(*call),
                _ => {}
            }
        }
        if text != self.text || calls != self.calls.iter().map(|(c, _)| *c).collect::<Vec<_>>() {
            return None;
        }
        let rest = &messages[self.len + 1..];
        if rest.iter().any(|m| m.role != MessageRole::User) {
            return None;
        }
        if self.calls.is_empty() {
            return Self::say(rest, map);
        }
        // Tool results and nothing else: text beside them cannot be said to a
        // process waiting on a tool.
        let mut answers = Vec::new();
        for b in rest.iter().flat_map(|m| &m.content) {
            let ContentBlock::ToolResult { call, outcome } = b else {
                return None;
            };
            let (_, id) = self.calls.iter().find(|(c, _)| c == call)?;
            answers.push((id.clone(), mcp_result(outcome)));
        }
        (answers.len() == self.calls.len()).then_some(Next::Answer(answers))
    }

    fn say(rest: &[Message], map: &ToolMap) -> Option<Next> {
        let [one] = rest else { return None };
        let mut content = Vec::new();
        for b in &one.content {
            if matches!(b, ContentBlock::ToolResult { .. }) {
                return None;
            }
            content.extend(block(b, map).ok()?);
        }
        (!content.is_empty()).then(|| Next::Say(user_frame(content)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> ToolDescriptor {
        ToolDescriptor {
            name: name.to_owned(),
            description: String::new(),
            input_schema: json!({}),
            atomic: false,
        }
    }

    fn text(role: MessageRole, t: &str) -> Message {
        Message::text(role, t)
    }

    #[test]
    fn dots_go_and_come_back() {
        let map = ToolMap::new(&[tool("builtin.read")]);
        assert_eq!(map.wire("builtin.read"), "mcp__orrery__builtin_read");
        assert_eq!(map.original("mcp__orrery__builtin_read"), "builtin.read");
        assert_eq!(map.original("builtin_read"), "builtin.read");
    }

    #[test]
    fn the_limit_holds_and_collisions_stay_apart() {
        let long = "x".repeat(80);
        let (first, second) = (format!("{long}.a"), format!("{long}.b"));
        let map = ToolMap::new(&[tool(&first), tool(&second)]);
        let (a, b) = (map.wire(&first), map.wire(&second));
        assert_eq!(a.len(), 64);
        assert!(b.len() <= 64);
        assert_ne!(a, b);
        assert_eq!(map.original(&b), second);
    }

    #[test]
    fn replay_merges_roles_and_only_the_last_user_queries() {
        let out = frames(
            &[
                text(MessageRole::User, "one"),
                text(MessageRole::User, "two"),
                text(MessageRole::Assistant, "three"),
                text(MessageRole::User, "four"),
            ],
            &ToolMap::default(),
        )
        .unwrap();
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["shouldQuery"], false);
        assert_eq!(out[0]["message"]["content"].as_array().unwrap().len(), 2);
        assert_eq!(out[1]["type"], "assistant");
        assert!(out[2].get("shouldQuery").is_none());
    }

    #[test]
    fn thinking_is_left_out_and_a_history_ending_in_the_model_refuses() {
        let thought = Message {
            role: MessageRole::Assistant,
            content: vec![
                ContentBlock::Thinking {
                    text: "hmm".to_owned(),
                },
                ContentBlock::Text {
                    text: "said".to_owned(),
                },
            ],
        };
        let out = frames(
            &[
                text(MessageRole::User, "a"),
                thought.clone(),
                text(MessageRole::User, "b"),
            ],
            &ToolMap::default(),
        )
        .unwrap();
        assert_eq!(out[1]["message"]["content"].as_array().unwrap().len(), 1);
        assert!(frames(&[thought], &ToolMap::default()).is_err());
    }

    #[test]
    fn an_image_replays_as_an_image() {
        let out = frames(
            &[Message {
                role: MessageRole::User,
                content: vec![ContentBlock::Image {
                    media_type: "image/png".to_owned(),
                    data: "iVBORw0KGgo=".to_owned(),
                }],
            }],
            &ToolMap::default(),
        )
        .unwrap();
        assert_eq!(
            out[0]["message"]["content"][0]["source"]["media_type"],
            "image/png"
        );
    }

    #[test]
    fn an_edit_is_not_the_next_step() {
        let first = [text(MessageRole::User, "hi")];
        let expect = Expect {
            prefix: hash_messages(&first),
            len: 1,
            text: "hello".to_owned(),
            calls: Vec::new(),
        };
        let map = ToolMap::default();
        let good = [
            text(MessageRole::User, "hi"),
            text(MessageRole::Assistant, "hello"),
            text(MessageRole::User, "more"),
        ];
        assert!(matches!(expect.next(&good, &map), Some(Next::Say(_))));
        let edited = [
            text(MessageRole::User, "HI"),
            text(MessageRole::Assistant, "hello"),
            text(MessageRole::User, "more"),
        ];
        assert_eq!(expect.next(&edited, &map), None);
        let other_answer = [
            text(MessageRole::User, "hi"),
            text(MessageRole::Assistant, "bye"),
            text(MessageRole::User, "more"),
        ];
        assert_eq!(expect.next(&other_answer, &map), None);
    }

    #[test]
    fn held_tools_are_answered_only_by_their_results() {
        let call = CallId::new();
        let first = [text(MessageRole::User, "hi")];
        let expect = Expect {
            prefix: hash_messages(&first),
            len: 1,
            text: String::new(),
            calls: vec![(call, "toolu_1".to_owned())],
        };
        let assistant = Message {
            role: MessageRole::Assistant,
            content: vec![ContentBlock::ToolUse {
                call,
                name: "read".to_owned(),
                input: json!({}),
            }],
        };
        let result = ContentBlock::ToolResult {
            call,
            outcome: Outcome::Failed {
                code: "io".to_owned(),
                message: "nope".to_owned(),
            },
        };
        let answered = [
            first[0].clone(),
            assistant.clone(),
            Message {
                role: MessageRole::User,
                content: vec![result.clone()],
            },
        ];
        let map = ToolMap::default();
        let Some(Next::Answer(answers)) = expect.next(&answered, &map) else {
            panic!("the result answers the hold");
        };
        assert_eq!(answers[0].0, "toolu_1");
        assert_eq!(answers[0].1["isError"], true);
        let with_text = [
            first[0].clone(),
            assistant,
            Message {
                role: MessageRole::User,
                content: vec![
                    result,
                    ContentBlock::Text {
                        text: "and also".to_owned(),
                    },
                ],
            },
        ];
        assert_eq!(expect.next(&with_text, &map), None);
    }
}
