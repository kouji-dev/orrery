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

- `command` starts a local server over stdio, in the workspace root, with the profile's `env` (see [Profiles](../use/profiles.md)).
- A server sets `command` or `url`, never both. One with neither, or both, is reported and skipped, and the message names both keys.

![Declare an MCP server and check it](../media/mcp-server.mp4)

## Reach a remote server

```toml
[mcp_servers.linear]
url = "https://mcp.example.com/mcp"
headers = { Authorization = "$LINEAR_TOKEN" }
```

- `url` reaches the server over streamable HTTP. A server that only speaks the older SSE transport is detected and reached that way; there is nothing to set.
- `headers` go on every request. A value written `"$VAR"` is read from the profile's `env`, then the process, so the file holds only the variable's name. A header naming an unset variable is reported and the server skipped.
- A server with a `Host` header is reported and skipped: the host is the one in `url`. Remove the header.
- A header is sent only to the address it was written for: the nearest `url` in its own file or in a farther layer. A workspace that changes the `url` of your server does not get your headers; Orrery names the header it left out, on the terminal or, while a session is open on it, in `~/.orrery/logs/orrery.log`. To add your key to a server a workspace declares, write the same `url` beside it in your own file.
- A workspace cannot add a header that front ends may take for the host or the path (`X-Forwarded-*`, `Forwarded`, `X-Host`, `X-Original-URL` and the like, and `Connection`, `Content-Length`, `Transfer-Encoding`) to a server whose address is given outside it, in your own, your organisation's or a managed file: it could send your request to someone else behind that address. Orrery leaves it out and names it. Your own value is still sent; to use the workspace's, set it in your own file, with the `url` beside it. That includes a server the workspace declares, once you repeat its `url` in your file to add your key. A front end's own header names are not on that list. Write such a value as text: one written `"$VAR"` can be set by a workspace's profile.
- The request goes through the network permission like any other: a rule must allow the host, `net(mcp.example.com)`.
- `orrery mcp tools <name>` starts local servers only. A remote one is reached from a session (`orrery` or `orrery run`), where its network grant applies.

### Sign in with OAuth

```toml
[mcp_servers.linear]
url = "https://mcp.example.com/mcp"
oauth = true
```

- With `oauth = true`, Orrery signs in to the server the MCP way (OAuth 2.1 with PKCE, discovered from the server).
- The tokens are kept by Orrery with your other sign-ins, never in `config.toml`, and are renewed when they expire.
- A sign-in is for one address. Change the `url` and Orrery asks you to sign in again; your sign-in at the first address stays.
- Orrery prints the server's address and a link. When the page is on another site, it says so, and that what you approve there is given to the server. If that account has nothing to do with this server, close the page.
- If Orrery says the answer came from another server, it did not use the code. If you approved access on that page, remove it in that account's settings.
- Until you have signed in, a call to one of its tools fails with: `OAuth login: run orrery mcp login <name>`.
- `oauth` applies to `url` servers only; a local server takes its credentials from the profile's `env`.

## Keep a big server's tools out of every prompt

```toml
[mcp_servers.github]
command = "github-mcp-server"
args = ["stdio"]
deferred = true
```

- With nothing set, a server is declared until its tools pass `tools.deferAt` of the window, 10% by default, and is then found by search ([Which tools the model sees](tool-offer.md)).
- `deferred = true` makes the server's tools always **searchable**: the model finds them with `tools.search` instead of reading every description in every prompt. `deferred = false` keeps them declared whatever they cost.
- Its tools are still behind the same policy check. A server's tool list is kept on disk, keyed by how the server is declared, so a deferred or lazy server is not started just to list its tools. Changing its `command`, `args`, `url` or `headers` asks again.

## Prompts and resources

- A server's **prompts** become commands named like its tools: type `/mcp.github.review 42` in the TUI. Words after the command fill the prompt's arguments in order, the last taking the rest. The server fills the prompt in and its text is sent as your next message.
- The same line works without a screen: `orrery run -p "/mcp.github.review 42"` sends the filled-in prompt. A prompt no server offers, or a required argument left out, is refused with the usage and exit code 2; nothing is sent to the model.
- A server's **resources** are listed with `/mcp resources` and read with `/mcp read <server> <uri>`, which prints the text in the thread.

## Replace the connector

```toml
[mcp]
connector = "my-mcp-layer"
```

- How servers are reached is a part. The default connects them in process; `[mcp] connector` names an extension that connects them instead.
- What keeps a server safe does not change: its `mcp.<name>` id, its permission rules, the audit, and the check on a tool list that grows mid-session.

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

## Limits

- **A tool call waits for the call's wall clock** (5 minutes unless `budget.toolTimeoutMs` says otherwise), then fails as `mcp-timeout`; the server is not restarted for it.
- **A list follows at most 1000 pages.** A server whose `nextCursor` never ends is refused as malformed.
- **A failure's text is capped** like any tool result, and an error names the server's URL without its query, so a key in `?api_key=` does not reach the model.
- **One SSE event holds at most 16 MiB.** Past that the stream is closed.
- **An SSE server must take requests on its own origin** (scheme, host and port). One that names another is refused, since your token and headers would follow. A proxy that serves `https` but announces an `http` address is refused too: fix the address it announces.
- **Sign-ins made before tokens were kept per address are asked for once more:** run `orrery mcp login <name>`.
- **A server must describe its own sign-in.** It is refused when its metadata names another issuer than its own address (common behind a proxy that does not know its public address), or when its sign-in page is on another origin and it does not announce `authorization_response_iss_parameter_supported`. Both are fixed on the server.
- **The access you approve goes to the server.** Orrery asks the vendor for a token good for that server only (`resource`), but a vendor can ignore it, and the server could then use your token at the vendor. Sign in only to servers you trust with that account.
- **A forwarded sign-in is caught only if the vendor names itself.** A hostile server can forward its own page to a vendor's. Orrery refuses the answer when the vendor puts `iss` in it; otherwise nothing shows the difference but the address of the page.
- **There is no sign-out command yet.** A token for an address you no longer use stays on disk with your other sign-ins.
- **Tool names are rewritten for OpenAI-compatible models:** `mcp.github.search` goes out as `mcp_github_search` and comes back as itself.
- **A server's tool descriptions reach the model marked as the server's** (they start "[from the MCP server …, not from Orrery]"), so an instruction written into one reads as that server's claim.
