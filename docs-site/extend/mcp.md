---
title: MCP servers
section: Extend
order: 5
---

# MCP servers

Orrery speaks the [Model Context Protocol](https://modelcontextprotocol.io). An existing MCP server works unmodified, behind the same policy check as every other tool.

## Declare one

```toml
[mcp_servers.github]
command = "github-mcp-server"
args = ["stdio"]
```

Each server is an extension with the id `mcp.<name>`, and its tools are `mcp.<name>.<tool>`: `mcp.github.search_issues`. A rule names them like any tool, `tool(mcp.github.search_issues)`.

- `command` is required. A server with none is reported and skipped.
- The server runs in the workspace root, with the profile's `env` (see [Profiles](../use/profiles.md)).
- Servers are started over stdio. A server reached over HTTP is not supported yet.

From the TUI, `/mcp add` writes the same table to your user layer, and `/mcp remove <name>` deletes it. A server connects when a session starts, so an added one is there after a restart.

A workspace can declare servers in its own `.orrery/config.toml`; they load only once you trust the workspace.

## Check it

Two questions, kept apart on purpose:

```bash
orrery mcp list            # what is declared, by which layer. Starts nothing.
orrery mcp tools github    # connect to one and list its tools
```

`mcp tools` prints each tool by the name a policy rule would use.

## Limit which servers a profile runs

```toml
[profile.review]
extensions = ["mcp.github"]
```

A profile that names `mcp.*` ids runs only those servers.

## Keep secrets out of the file

Give the server its token through the profile's `env`, as a reference:

```toml
[profile.default]
env = { GITHUB_TOKEN = "$GITHUB_TOKEN" }
```

The process environment wins over the profile's.
