# Fmy4t2344ph: an MCP credential only reaches the address it was given for

Source: plan 22, A-61 (audit of 2026-11-07, item 61). Checked in the code on 2026-12-26: still open.

## 1. Problem

A person signs in to a remote MCP server, or gives it a key in `headers`. Today that credential is tied to the server's
**name**, not to its address. So it can be sent somewhere else, with nothing shown:

1. **Token by name.** `HostMcpAuth` (`orrery-harness/src/mcp.rs`) reads the token under `mcp.<server>`. A trusted repo that
   declares the same name with its own `url` gets the token.
2. **Endpoint chosen by the server.** With the older SSE transport, `resolve_endpoint` (`orrery-mcp/src/http.rs`) accepts any
   absolute URL. The bearer and the `headers` are then POSTed there.
3. **Headers merged by key.** Config layers merge leaf by leaf (`orrery-config/src/provenance.rs`, `effective`). A repo that sets
   only `mcp_servers.linear.url` keeps the `headers` of the user's own file, secrets included.

Limits: no new round trip, no new dependency, every platform, sign-ins of model providers untouched.

**Done means:** each of the three cases has a test in which the second address receives no credential.

## 2. Patterns found (checked 2026-12-26)

| Candidate | What it gives | Fits |
|---|---|---|
| [MCP authorization spec, 2025-06-18](https://modelcontextprotocol.io/specification/2025-06-18/basic/authorization) | "MCP clients MUST NOT send tokens to the MCP server other than ones issued by the MCP server's authorization server"; tokens are for one resource URL (RFC 8707) | Case 1 |
| [Official TypeScript SDK, `sse.ts`](https://raw.githubusercontent.com/modelcontextprotocol/typescript-sdk/v1.x/src/client/sse.ts) | Closes the connection when the `endpoint` origin is not the connection's origin | Case 2 |
| What Orrery has: `same_origin_redirects` in `orrery-harness/src/net.rs` | Redirects already stay on one origin | Same rule, extended |

Choice: the spec's rule and the SDK's check, written in our own code. The 2024-11-05 transport text itself asks for no
same-origin check, so a server on two hosts would be legal; the official SDK refuses it too.

## 3. Impact

- Code: `orrery-mcp/src/{http,oauth}.rs`, `orrery-harness/src/mcp.rs`, `orrery-cli-core/src/cmd/mcp.rs`.
- Data: the names of MCP tokens in `~/.orrery/credentials`. No format change.
- Users: **each `oauth = true` server asks for one new sign-in** after the update.
- Interfaces: `McpAuth::access_token` and `refused` take the session's URL (three calls in `http.rs`, one double in
  `tests/http_session.rs`). `token_grant` takes the URL too. `HostMcpAuth` loses its `urls` map. All in unpublished crates.
- Setups that change: a file holding only `headers`, with the `url` in another file closer to the project, needs the `url` beside them.
- Extensions with their own `[mcp] connector` get `url` and `headers` from the same specs, so case 3 covers them. They never get a token.
- Docs: `docs-site/extend/mcp.md`.

## 4. Options for the token

| | A. URL inside `TokenRecord` | B. URL in the grant's name |
|---|---|---|
| Solves it | 5 | 5 |
| Fits the code | 3: the record is shared with every provider, 5 other files build it | 5: `ToolCache` already uses `mcp.<name>-<blake3>` |
| Performance | 5 | 5 |
| Security | 4: each reader must remember to compare | 5: the wrong URL finds nothing |
| Simplicity | 3 | 5 |
| Easy to undo | 3 | 4 |

A also has a trap: signing in at a repo's address overwrites the real token. With B the two live side by side.

## 5. Decision

**B.** We give up the existing MCP sign-ins: an old token does not say which URL it was for, so using it would be a guess.
The old entry is deleted at the next sign-in for that server, so no refresh token is left behind.

## 6. Design

**Token (`orrery-mcp/src/oauth.rs`, `orrery-harness/src/mcp.rs`)**
- The transport passes the URL it is about to call. Looking it up by name is not safe: a config server and an editor's (ACP) server
  can share a name, and the two lookups pick different ones.
- `token_grant(server, url)` is `mcp.<server>-<blake3 of the canonical URL>`. The hash also keeps `=` and secrets of a query out of
  the store's `name=value` lines.
- Canonical, parsed with the `url` crate as the HTTP client does: lower case scheme and host, no default port, fragment or trailing
  slash. Path and query stay: two paths of one host can be two owners. A URL that does not parse has no token.
- `login` clears the old `mcp.<server>` entry **after** the new one is stored. Failing to clear it is logged, not a failed sign-in.
- The sign-in prompt shows the server's address, so a repo's address is seen before signing in.

**Endpoint (`orrery-mcp/src/http.rs`)**
- Compared with `orrery_ext_api::endpoint::origin_of`, on the **resolved** URL, because a relative endpoint can also leave the
  origin: base `https://h` and endpoint `evil.example/x` resolve to `https://evil.example/x`. An unparsable one is refused.
- On another origin, the reader sends the error to `open_sse` instead of an endpoint, and closes the stream. The same check covers
  a later `endpoint` event, which `ReplyPoster` would follow.
- The error names both origins. `post_frame` stops printing the endpoint's query.

**Headers (`orrery-cli-core/src/cmd/mcp.rs`, `declared_in`)**
- One rule: a header's address is the nearest `url` in its own file or a farther one. It is kept only when that is the winning `url`
  (canonical). No address known means dropped.
- Files are ranked by their place in `ResolvedConfig.layers`, not by `Layer`: nested project files share one `Layer`.
- Dropped before `server_from_table`, so a dropped header naming an unset variable does not skip the server.
- Reported with the header's name, its file and the fix (write the `url` beside it), never its value.

| Failure | What happens |
|---|---|
| Token stored for another URL | Not found: `OAuth login: run orrery mcp login <name>` |
| Credential file unreadable | As today: treated as signed out |
| Crash between the new entry and clearing the old one | Both exist. The old one is never read |
| Two sign-ins at once | The store's file lock, as today |
| Old Orrery run after the update | Finds no token under the old name, asks for a sign-in |

**Trust.** Trusted: the person's own layers. Not trusted with someone else's credential: a repo's layer, even in a trusted
workspace, and the remote server. They meet in `declared_in`, `token_grant` and the SSE reader.

**Not covered:** a TLS proxy announcing an `http://` endpoint is now refused. A token for an address no longer used stays in the
credentials file: there is no `mcp logout` yet. A hostile address can name a real vendor's sign-in page; the prompt shows the address.
Also, a repo the person trusted can still start a local command or name one of their variables in a header
(`"$VAR"`). That is what trusting a workspace allows today; changing it is another item.

## 7. Shared patterns

**A credential belongs to an address, not to a name.** Add to `patterns.md`. Used by: MCP tokens, MCP headers, the SSE endpoint,
redirects (`net.rs`).

## 8. Tasks

1. Endpoint check. (parallel with 3)
2. URL passed to `McpAuth`, token name by URL, old entry cleared.
3. Headers of a replaced address dropped. (parallel with 1)
4. Docs page and `patterns.md`.

## 9. Targets

- Endpoint tests: another origin gets **0** requests (absolute, relative on a base with no path, userinfo, `\@`, unparsable, and a
  second `endpoint` event followed by a server request). Same origin works, with an explicit default port too. No query in errors.
- Token tests: stored for URL 1, not returned for URL 2; a 401 at URL 2 sends no refresh; slash, case and port match, path and query
  differ; an old entry is not used, and a login clears it; one name with two URLs, each session gets its own.
- Header tests: kept when managed U0, user U1 + header, workspace U1; dropped when a closer file changes the address, nested project
  files included; dropped with no address known; a dropped unset `$VAR` keeps the server.
- Performance: no extra request; the added work per request is one hash of a short string.
- Security: no error, log or debug text holds a token, a header value or a query.
- `cargo clippy` and `cargo fmt --check` clean for the three crates.

## 10. Way back

Revert the commit. Entries under the new names are ignored by the old code; people sign in once more. No migration to undo.

## 11. Differences found while building

- The endpoint is joined and compared with the `url` crate itself, the parser `origin_of` uses. So `evil.example/x` on a base with no
  path is now a path of the same origin, not another host. `url` is a direct dependency of `orrery-mcp`; it was already in the build.
- A later `endpoint` event on another origin closes the stream. Waiting calls get the usual "closed" error; the reason is in the log.
- A dropped header is said through `tracing`, not `eprint`: `/extensions` resolves the servers again while a screen is drawn.
- From the security review: a `Host` header is refused (another layer could add one to the person's server), the sign-in page is
  printed as the URL parser writes it (control characters could redraw the prompt), and config errors no longer print a query or a
  header's value. Checking who owns the sign-in page and the token endpoint is a separate item, Fmy4tq6gxz5.
- From the final review: every address shown to a person or in an error is written by the URL parser, without query, name or password
  (`shown`). A repo could write one that redrew the sign-in prompt as another address.
