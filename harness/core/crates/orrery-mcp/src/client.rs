//! The MCP client: the handshake, the tool list, and a tool call.
//!
//! Deliberately thin. Everything that makes an MCP tool governable — the
//! namespace, the precedence, the policy check, the audit — is done by
//! [`register`](crate::register) against `orrery-tools`, because an MCP tool is
//! an ordinary [`ToolRef`](orrery_proto::ToolRef) and not a special case. This
//! module's whole job is to speak the protocol.

use std::sync::Arc;

/// How many pages a `*/list` follows before it gives up on the server.
pub const MAX_PAGES: usize = 1000;

use orrery_jsonrpc::{Peer, RpcError};

use crate::http::HttpSession;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::error::McpError;

/// The protocol revision this client asks for.
///
/// Open question 3, decided: **pin it, and accept a short list.** The spec
/// moves, so the client names one revision in `initialize`, accepts any in
/// [`SUPPORTED`], and refuses anything else by name rather than carrying on and
/// discovering the difference in production.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// Every revision this client will talk, newest first.
///
/// A server that answers with one of these is spoken to; anything else is
/// [`McpError::ProtocolVersion`]. Adding a revision here is a deliberate act
/// with a test behind it, which is the drift check plan 08 task 2 asks for,
/// spelled as a constant rather than a generator: MCP has no schema artefact in
/// this tree to diff against.
pub const SUPPORTED: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// `initialize`.
pub const INITIALIZE: &str = "initialize";
/// The notification that follows a successful `initialize`.
pub const INITIALIZED: &str = "notifications/initialized";
/// `tools/list`.
pub const TOOLS_LIST: &str = "tools/list";
/// `tools/call`.
pub const TOOLS_CALL: &str = "tools/call";
/// The notification a server sends when its tool set moves.
pub const TOOLS_LIST_CHANGED: &str = "notifications/tools/list_changed";
/// `prompts/list`.
pub const PROMPTS_LIST: &str = "prompts/list";
/// `prompts/get`.
pub const PROMPTS_GET: &str = "prompts/get";
/// `resources/list`.
pub const RESOURCES_LIST: &str = "resources/list";
/// `resources/read`.
pub const RESOURCES_READ: &str = "resources/read";

/// One argument a prompt takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptArgument {
    /// Its name.
    pub name: String,
    /// What it is for.
    #[serde(default)]
    pub description: String,
    /// Whether the prompt needs it.
    #[serde(default)]
    pub required: bool,
}

/// One prompt, as the server describes it. It becomes a command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpPrompt {
    /// Its name inside the server.
    pub name: String,
    /// What it does.
    #[serde(default)]
    pub description: String,
    /// What it takes.
    #[serde(default)]
    pub arguments: Vec<PromptArgument>,
}

/// One resource, as the server lists it. It can be read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpResource {
    /// Where it is.
    pub uri: String,
    /// What it is called.
    #[serde(default)]
    pub name: String,
    /// What it holds.
    #[serde(default)]
    pub description: String,
    /// Its media type, when the server says.
    #[serde(rename = "mimeType", default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

/// One tool, as the server describes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpTool {
    /// Its name inside the server. The short name; the namespace is ours.
    pub name: String,
    /// What it does, for the model.
    #[serde(default)]
    pub description: String,
    /// The JSON Schema for its input, as the server wrote it.
    #[serde(rename = "inputSchema", default = "empty_object")]
    pub input_schema: Value,
}

fn empty_object() -> Value {
    serde_json::json!({ "type": "object" })
}

/// What `initialize` came back with.
#[derive(Clone, Debug, PartialEq)]
pub struct InitializeResult {
    /// The revision the server settled on.
    pub protocol_version: String,
    /// What it calls itself.
    pub server_name: String,
    /// Its version.
    pub server_version: String,
    /// Whether it will tell us when its tool set moves.
    pub supports_tool_list_changed: bool,
    /// Everything it said, unread keys included.
    pub raw: Value,
}

/// What a `tools/call` came back with.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolResult {
    /// The content blocks, as sent.
    pub content: Vec<Value>,
    /// Whether the server is reporting a failure rather than an answer.
    pub is_error: bool,
    /// Everything it said.
    pub raw: Value,
}

impl ToolResult {
    /// Every text block, joined. The usual thing a caller wants.
    #[must_use]
    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter(|c| c.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|c| c.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("")
    }
}

/// One connected MCP server.
///
/// Cheap to clone the peer behind it, so a tool call and a health check can be
/// issued from different tasks over the same connection.
pub struct McpClient {
    channel: Channel,
    server: String,
    negotiated: Arc<Mutex<Option<String>>>,
}

/// What a client talks over.
enum Channel {
    /// A child process's pipes, or any other byte stream.
    Peer(Peer),
    /// A server reached by `url`.
    Http(Arc<HttpSession>),
}

impl std::fmt::Debug for McpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpClient")
            .field("server", &self.server)
            .field("connected", &self.is_connected())
            .finish_non_exhaustive()
    }
}

impl McpClient {
    /// A client over an established connection.
    #[must_use]
    pub fn over(peer: Peer, server: impl Into<String>) -> Self {
        Self {
            channel: Channel::Peer(peer),
            server: server.into(),
            negotiated: Arc::new(Mutex::new(None)),
        }
    }

    /// A client over a server reached by `url`.
    #[must_use]
    pub fn over_http(session: Arc<HttpSession>, server: impl Into<String>) -> Self {
        Self {
            channel: Channel::Http(session),
            server: server.into(),
            negotiated: Arc::new(Mutex::new(None)),
        }
    }

    /// The server's name, without the `mcp.` prefix.
    #[must_use]
    pub fn server(&self) -> &str {
        &self.server
    }

    /// Whether the connection is still there.
    ///
    /// False the moment the far side goes away, not when the last handle is
    /// dropped — which is what lets [`health`](crate::health) degrade a dead
    /// server's tools instead of a turn waiting out its budget.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        match &self.channel {
            Channel::Peer(peer) => peer.is_connected(),
            Channel::Http(http) => http.is_connected(),
        }
    }

    /// The revision `initialize` settled on, once it has run.
    #[must_use]
    pub fn negotiated_version(&self) -> Option<String> {
        self.negotiated.lock().clone()
    }

    /// The underlying peer, for a caller that needs to send something this
    /// module has not been taught. `None` for a server reached by `url`.
    #[must_use]
    pub fn peer(&self) -> Option<&Peer> {
        match &self.channel {
            Channel::Peer(peer) => Some(peer),
            Channel::Http(_) => None,
        }
    }

    /// The handshake: `initialize`, then `notifications/initialized`.
    ///
    /// # Errors
    ///
    /// [`McpError::ProtocolVersion`] when the server answers with a revision
    /// outside [`SUPPORTED`], and [`McpError::Rpc`] or [`McpError::Malformed`]
    /// when the call itself fails.
    pub async fn initialize(&self) -> Result<InitializeResult, McpError> {
        let raw = self
            .call(
                INITIALIZE,
                serde_json::json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": { "tools": {} },
                    "clientInfo": { "name": "orrery", "version": env!("CARGO_PKG_VERSION") },
                }),
            )
            .await?;

        let theirs = raw
            .get("protocolVersion")
            .and_then(Value::as_str)
            .ok_or_else(|| McpError::malformed(&self.server, INITIALIZE, "no `protocolVersion`"))?
            .to_owned();
        if !SUPPORTED.contains(&theirs.as_str()) {
            return Err(McpError::ProtocolVersion {
                server: self.server.clone(),
                theirs,
                ours: SUPPORTED.to_vec(),
            });
        }

        let info = raw.get("serverInfo");
        let result = InitializeResult {
            supports_tool_list_changed: raw
                .pointer("/capabilities/tools/listChanged")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            server_name: info
                .and_then(|i| i.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            server_version: info
                .and_then(|i| i.get("version"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            protocol_version: theirs.clone(),
            raw,
        };
        *self.negotiated.lock() = Some(theirs.clone());

        // The spec says the client confirms. A server that waits for it and
        // never gets it answers nothing afterwards.
        match &self.channel {
            Channel::Peer(peer) => peer.notify(INITIALIZED, serde_json::json!({})),
            Channel::Http(http) => {
                http.set_protocol(&theirs);
                http.notify(INITIALIZED, serde_json::json!({})).await?;
            }
        }
        Ok(result)
    }

    /// The server's tools, as it describes them.
    ///
    /// # Errors
    ///
    /// [`McpError::Rpc`] or [`McpError::Malformed`].
    pub async fn list_tools(&self) -> Result<Vec<McpTool>, McpError> {
        let raw = self.call(TOOLS_LIST, serde_json::json!({})).await?;
        let tools = raw
            .get("tools")
            .cloned()
            .ok_or_else(|| McpError::malformed(&self.server, TOOLS_LIST, "no `tools` array"))?;
        serde_json::from_value(tools)
            .map_err(|e| McpError::malformed(&self.server, TOOLS_LIST, e.to_string()))
    }

    /// Call one of its tools.
    ///
    /// # Errors
    ///
    /// [`McpError::Rpc`] when the server refuses, [`McpError::Malformed`] when
    /// it answers with something the spec does not describe.
    pub async fn call_tool(&self, name: &str, arguments: Value) -> Result<ToolResult, McpError> {
        self.call_tool_with(name, arguments, &CancellationToken::new())
            .await
    }

    /// [`Self::call_tool`] under the call's own token: cancelling it sends
    /// the server `$/cancel` (a stdio server; an HTTP one stops when dropped).
    ///
    /// # Errors
    ///
    /// As [`Self::call_tool`].
    pub async fn call_tool_with(
        &self,
        name: &str,
        arguments: Value,
        cancel: &CancellationToken,
    ) -> Result<ToolResult, McpError> {
        let raw = self
            .call_with(
                TOOLS_CALL,
                serde_json::json!({ "name": name, "arguments": arguments }),
                cancel,
            )
            .await?;
        Ok(ToolResult {
            content: raw
                .get("content")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            is_error: raw.get("isError").and_then(Value::as_bool).unwrap_or(false),
            raw,
        })
    }

    /// The server's prompts, every page.
    ///
    /// # Errors
    ///
    /// [`McpError::Rpc`] or [`McpError::Malformed`].
    pub async fn list_prompts(&self) -> Result<Vec<McpPrompt>, McpError> {
        self.list_all(PROMPTS_LIST, "prompts").await
    }

    /// One prompt, filled in: its `messages` and `description`, as sent.
    ///
    /// # Errors
    ///
    /// [`McpError::Rpc`] when the server refuses (a missing required
    /// argument, most often).
    pub async fn get_prompt(&self, name: &str, arguments: Value) -> Result<Value, McpError> {
        self.call(
            PROMPTS_GET,
            serde_json::json!({ "name": name, "arguments": arguments }),
        )
        .await
    }

    /// The server's resources, every page.
    ///
    /// # Errors
    ///
    /// [`McpError::Rpc`] or [`McpError::Malformed`].
    pub async fn list_resources(&self) -> Result<Vec<McpResource>, McpError> {
        self.list_all(RESOURCES_LIST, "resources").await
    }

    /// Read one resource: its `contents`, as sent.
    ///
    /// # Errors
    ///
    /// [`McpError::Rpc`] when the server refuses.
    pub async fn read_resource(&self, uri: &str) -> Result<Value, McpError> {
        self.call(RESOURCES_READ, serde_json::json!({ "uri": uri }))
            .await
    }

    /// A paginated `*/list`, followed to the last page, at most [`MAX_PAGES`].
    async fn list_all<T: serde::de::DeserializeOwned>(
        &self,
        method: &str,
        field: &str,
    ) -> Result<Vec<T>, McpError> {
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let params = match &cursor {
                Some(c) => serde_json::json!({ "cursor": c }),
                None => serde_json::json!({}),
            };
            let raw = self.call(method, params).await?;
            let page = raw.get(field).cloned().ok_or_else(|| {
                McpError::malformed(&self.server, method, format!("no `{field}` array"))
            })?;
            let page: Vec<T> = serde_json::from_value(page)
                .map_err(|e| McpError::malformed(&self.server, method, e.to_string()))?;
            out.extend(page);
            cursor = raw
                .get("nextCursor")
                .and_then(Value::as_str)
                .map(str::to_owned);
            if cursor.is_none() {
                return Ok(out);
            }
        }
        Err(McpError::malformed(
            &self.server,
            method,
            format!("more than {MAX_PAGES} pages: the server's `nextCursor` never ends"),
        ))
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value, McpError> {
        self.call_with(method, params, &CancellationToken::new())
            .await
    }

    async fn call_with(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, McpError> {
        match &self.channel {
            Channel::Peer(peer) => peer
                .call(method, params, cancel)
                .await
                .map_err(|e: RpcError| McpError::rpc(&self.server, e)),
            Channel::Http(http) => http.call(method, params).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PROTOCOL_VERSION, SUPPORTED, ToolResult};

    #[test]
    fn the_pinned_version_is_one_we_accept() {
        assert!(SUPPORTED.contains(&PROTOCOL_VERSION));
        assert_eq!(SUPPORTED[0], PROTOCOL_VERSION, "newest first");
    }

    #[test]
    fn text_joins_only_the_text_blocks() {
        let result = ToolResult {
            content: vec![
                serde_json::json!({ "type": "text", "text": "a" }),
                serde_json::json!({ "type": "image", "data": "…" }),
                serde_json::json!({ "type": "text", "text": "b" }),
            ],
            is_error: false,
            raw: serde_json::Value::Null,
        };
        assert_eq!(result.text(), "ab");
    }
}
