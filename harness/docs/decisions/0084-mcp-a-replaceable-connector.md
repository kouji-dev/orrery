# 0084 · MCP: a replaceable connector, the default in process

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [plan 13](../plans/13-skills-mcp.md) (HTTP, SSE, OAuth, prompts and resources;
servers an extension declares)

## Context

`orrery-mcp` is core's MCP client:
- **Like any extension:** each server is extension `mcp.<server>`, behind the same policy and audit.
- **Lifecycle:** it connects on first need, and reconciles a changed tool list by recording it.
- **Narrow:** it speaks stdio only — an HTTP transport type exists, but no config key builds one —
  and has no OAuth, prompts, resources, sampling or elicitation.
- **Unwired:** `[provides] mcp` in a manifest parses and does nothing.

Another harness ships a whole MCP layer as an extension, adding these and lazy servers behind one
tool. The connection is what differs between such layers; the safety is not.

## Decision

1. **Core keeps what makes a server safe:**
   - its `mcp.<server>` id, grant, policy check and audit;
   - reconciling a changed tool list;
   - connecting on first need.
2. **The connector is a part** — connect, list tools, call, list prompts and resources,
   disconnect:
   - **core default:** `orrery-mcp`, **in process**;
   - **override:** `[mcp] connector = "<name>"`.
3. **The default gains:**
   - streamable HTTP and SSE: `[mcp_servers.<name>] url`, `headers`;
   - OAuth: `oauth = true`. Its tokens are runtime state the host keeps (decision 0003), never the
     connector's.
4. **A server's prompts become commands, and its resources can be read.**
   - **Sampling** goes through `model.complete` (decision 0075).
   - **Elicitation** goes through `person.ask` (decision 0083).
   - **Both** run under the server's own grant.
5. **An extension may declare servers** in its manifest: `[provides] mcp` is wired.
6. **`deferred = true`** on a server makes its tools searchable rather than declared
   (decision 0082).
7. **A tool-metadata cache**, as the offers cache does for extensions, lets a lazy server list its
   tools without a handshake at session start.

## Consequences

- `orrery-mcp`: HTTP and SSE transports, OAuth, prompts, resources, the metadata cache.
- `orrery-config`: `url`, `headers`, `oauth`, `deferred` under `[mcp_servers.<name>]`;
  `[mcp] connector`.
- `docs-site/extend/mcp.md`: "A server reached over HTTP is not supported yet" goes when HTTP
  lands.
- **Cost:** the default stays in process. An override adds one hop per MCP call.

## Open questions

None.
