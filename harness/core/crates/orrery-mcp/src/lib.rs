//! The MCP client and server: an MCP server is an extension id like any other.
//!
//! # No second namespacing scheme
//!
//! A server registers as extension id `mcp.<server>`, so its tools are ordinary
//! [`ToolRef`](orrery_proto::ToolRef)s — `mcp.jira` + `create_issue` — and
//! inherit namespacing, layer precedence, ambiguity resolution, the visible
//! set, the policy check and the audit **unchanged**. There is no MCP-shaped
//! table anywhere in this crate; [`register`] puts tools into
//! `orrery-tools`' registry and stops.
//!
//! # Three decisions, straight from §4.11
//!
//! 1. **Namespaced like everything else** ([`register`]). A server whose tool
//!    collides with an extension's is a resolution event, not a failure.
//! 2. **Behind the same policy.** An MCP server is remote code with network
//!    access: it gets a grant, its calls are audited, and a managed layer can
//!    pin the allowlist. Nothing here can be called except through
//!    [`Registry::dispatch`](orrery_tools::Registry::dispatch).
//! 3. **The connection lifecycle is the core's** ([`health`]). Discovered at
//!    session start, always. Connected when first needed. A dead one degrades
//!    its tools rather than stalling turns.
//!
//! And the rule that keeps an approved manifest meaningful:
//! [`register::reconcile`] re-resolves a `list_changed` against policy and
//! either admits the new tool **and records it** or refuses it. It is never
//! silently available.
//!
//! # The connector is a part (decision 0084)
//!
//! How a server is reached — stdio, streamable HTTP, SSE, OAuth — is
//! [`McpConnector`]; [`Servers`] is the in-process default and `[mcp]
//! connector` names a replacement. Prompts become commands
//! ([`prompt_commands`]), resources can be read ([`readables`]), a
//! [`ToolCache`] lists a lazy server's tools without a handshake, and a
//! `deferred` server's tools are searchable rather than declared.
//!
//! Implementation plan: `harness/docs/plans/13-skills-mcp.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod cache;
pub mod client;
pub mod config;
pub mod connector;
pub mod error;
pub mod expose;
pub mod health;
pub mod http;
pub mod oauth;
pub mod register;
pub mod transport;

pub use cache::ToolCache;
pub use client::{
    InitializeResult, McpClient, McpPrompt, McpResource, McpTool, PROTOCOL_VERSION, PromptArgument,
    SUPPORTED, ToolResult,
};
pub use connector::McpConnector;
pub use error::McpError;
pub use expose::{McpServerHandle, serve};
pub use health::{Health, McpHost, ServerSpec, Servers};
pub use http::{HttpSession, NetAccess, NetGrant};
pub use oauth::McpAuth;
pub use register::{
    Admission, ListChangedWatch, PromptCommand, Readable, Reconciliation, ext_id, prompt_commands,
    readables, reconcile, register, register_server, tool_ref,
};
pub use transport::{HttpSpec, HttpTransport, StdioSpec, TransportSpec};
