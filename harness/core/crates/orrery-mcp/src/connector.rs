//! The connector: the replaceable part of MCP (decision 0084 §2).
//!
//! Core keeps what makes a server safe — its `mcp.<server>` id, the policy
//! check, the audit, reconciling a changed tool list, connecting on first need
//! ([`register`](crate::register), [`McpHost`](crate::McpHost)). How a server is
//! reached is this trait. The default is [`Servers`], in process; an extension
//! named by `[mcp] connector = "<name>"` implements it over the wire instead.

use async_trait::async_trait;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::client::{McpPrompt, McpResource, McpTool, ToolResult};
use crate::error::McpError;
use crate::health::Servers;

/// Connect, list, call, disconnect: everything that differs between MCP
/// layers, and nothing that keeps a server safe.
#[async_trait]
pub trait McpConnector: Send + Sync {
    /// Reach `server` now, if it is not reached already.
    async fn connect(&self, server: &str) -> Result<(), McpError>;
    /// Its tools. May answer from a cache without connecting.
    async fn tools(&self, server: &str) -> Result<Vec<McpTool>, McpError>;
    /// Call one of its tools. Cancelling `cancel` (the call's own token)
    /// tells the server with `$/cancel`.
    async fn call(
        &self,
        server: &str,
        tool: &str,
        arguments: Value,
        cancel: &CancellationToken,
    ) -> Result<ToolResult, McpError>;
    /// Its prompts.
    async fn prompts(&self, server: &str) -> Result<Vec<McpPrompt>, McpError>;
    /// One prompt, filled in with `arguments`: what `prompts/get` answered.
    async fn prompt(&self, server: &str, name: &str, arguments: Value) -> Result<Value, McpError>;
    /// Its resources.
    async fn resources(&self, server: &str) -> Result<Vec<McpResource>, McpError>;
    /// Read one resource: what `resources/read` answered.
    async fn read(&self, server: &str, uri: &str) -> Result<Value, McpError>;
    /// Let it go. It stays discovered.
    async fn disconnect(&self, server: &str);
    /// Note that it has gone, so the next call reconnects. The default notes
    /// nothing.
    fn degraded(&self, server: &str, reason: &str) {
        let _ = (server, reason);
    }
}

#[async_trait]
impl McpConnector for Servers {
    async fn connect(&self, server: &str) -> Result<(), McpError> {
        Servers::connect(self, server).await.map(|_| ())
    }

    /// From the tool-metadata cache when the server is not connected and the
    /// cache has its declaration; otherwise asked, and kept.
    async fn tools(&self, server: &str) -> Result<Vec<McpTool>, McpError> {
        if let Some(tools) = self.cached_tools(server) {
            return Ok(tools);
        }
        self.list_and_keep(server).await
    }

    async fn call(
        &self,
        server: &str,
        tool: &str,
        arguments: Value,
        cancel: &CancellationToken,
    ) -> Result<ToolResult, McpError> {
        Servers::connect(self, server)
            .await?
            .call_tool_with(tool, arguments, cancel)
            .await
    }

    async fn prompts(&self, server: &str) -> Result<Vec<McpPrompt>, McpError> {
        Servers::connect(self, server).await?.list_prompts().await
    }

    async fn prompt(&self, server: &str, name: &str, arguments: Value) -> Result<Value, McpError> {
        Servers::connect(self, server)
            .await?
            .get_prompt(name, arguments)
            .await
    }

    async fn resources(&self, server: &str) -> Result<Vec<McpResource>, McpError> {
        Servers::connect(self, server).await?.list_resources().await
    }

    async fn read(&self, server: &str, uri: &str) -> Result<Value, McpError> {
        Servers::connect(self, server)
            .await?
            .read_resource(uri)
            .await
    }

    async fn disconnect(&self, server: &str) {
        Servers::disconnect(self, server);
    }

    fn degraded(&self, server: &str, reason: &str) {
        self.mark_failed(server, reason);
    }
}
