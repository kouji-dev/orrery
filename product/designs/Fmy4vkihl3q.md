# MCP sign-in: the code only goes to the server whose page the person approved

Item Fmy4vkihl3q. Follows Fmy4t2344ph (credentials bound to an address).

## 1. Problem

- **Who:** a person signing in to an MCP server they do not fully trust, who also has an account at a vendor they do trust.
- **Today:** the MCP server (M) describes its own sign-in: which page to open, and where the code is exchanged. Nothing checks that both
  belong together. M names the vendor's real page and its own token address. The person sees the vendor's page, approves, and Orrery
  sends M the code and the PKCE verifier. M now has access to the person's vendor account.
- **Limits:** honest servers whose page and token address are on different hosts keep working; no new question; no extra request.
- **Done:** a code issued by one authorization server is never sent to another, wherever the vendor makes that detectable. Where it does
  not, the docs say so.

## 2. Patterns found (read 2026-12-26)

| Candidate | What it does | Fit |
|---|---|---|
| [RFC 8414 §3.3](https://www.rfc-editor.org/rfc/rfc8414.html) | The `issuer` in the metadata must be the one it was asked for | Required by MCP 2026-07-28. Alone it is not enough: M can be its own issuer and still name the vendor's page |
| [RFC 9207](https://www.rfc-editor.org/rfc/rfc9207.html), [SEP-2468](https://modelcontextprotocol.io/seps/2468-recommend-issuer-claim-for-auth.md) | The answer says who issued it (`iss`), the client compares | Required of clients by [MCP 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization); servers only SHOULD send it |
| Page on the issuer's origin, or `iss` | The [Rust SDK](https://github.com/modelcontextprotocol/rust-sdk/blob/main/crates/rmcp/src/transport/auth.rs) requires `iss` when the page is on another origin | Closes the direct attack where the vendor sends no `iss` |
| Every endpoint on one origin | Proposed in a [write-up](https://felixbillieres.github.io/posts/mcp-oauth-metadata-credential-theft) | Breaks Google, Vercel, Figma, Ramp, HubSpot, Close |
| What we have | The prompt shows the address | The vendor's real page is what makes the person approve |

**Chosen:** the first three together. No library: `rmcp` would replace our client for three comparisons.

### Measured on 38 public MCP servers

37 answered. `issuer` is the one asked for on all 37 (Google adds one last slash). The page is on another origin for four: Figma and Close
say they send `iss`; Box and Slack do not, and offer no registration, so Orrery cannot sign in to them today either.
**No server Orrery can sign in to today stops working.**

## 3. Impact

- `orrery-mcp/src/oauth.rs` (`AuthServer`, `discover`), `orrery-oauth/src/callback.rs` (`Code`), `orrery-harness/src/mcp.rs` (`login`).
- `Callback` is shared with provider sign-in: it only gains a field, and the error text loses control characters.
- Data on disk: unchanged. Tokens already kept stay valid.
- Docs: `docs-site/extend/mcp.md`. No mockup: only error texts.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo |
|---|---|---|---|---|---|---|
| A. Issuer check only | 2 | 5 | 5 | 2 | 5 | 5 |
| **B. Issuer check, `iss`, page on the issuer's origin or `iss`** | 4 | 5 | 5 | 5 | 4 | 5 |
| C. All endpoints on one origin | 4 | 2 | 5 | 4 | 5 | 5 |
| D. Ask the person when hosts differ | 2 | 3 | 5 | 2 | 3 | 5 |

## 5. Decision

B. What we give up: a server is refused when its page is on another origin and it does not say it sends `iss`, or when it publishes
another `issuer` than its own address, as a self-hosted one behind a proxy can. The survey covers public servers only. Said in the docs.

## 6. Design

1. `AuthServer` gains `authorization_response_iss_parameter_supported: Option<bool>` (a server may write `null`) (absent = `false`).
2. `discover`, for each metadata address in turn. One that is no metadata or fails a check is skipped (a catch-all page can
   answer the first), and the first reason is given if none is left. With no protected-resource metadata the issuer is the server's origin
   as the URL parser writes it, so upper case or `:443` in the config still matches. Origins are compared with `url::Url::origin()`, never as text.
   - a. `issuer` is the issuer asked for, one last slash aside. Missing or different: not used.
   - b. The page's address has no fragment. On the issuer's origin it has no parameter that `authorize_url` sets, nor `request` or
     `request_uri`, which make a vendor ignore ours. Elsewhere it has no parameter at all. (Survey: one server has any, on its own origin.)
   - c. The page is on the issuer's origin, unless the server says it sends `iss`. Refused before any page is opened.
3. `Code` gains `iss: Option<String>`, read from the redirect. A redirect with `code`, `state` or `iss` twice is refused: M can register a
   redirect address that already carries its own `iss`. A pasted bare code has no `iss`; MCP sign-in never pastes.
4. `AuthServer::issued(&self, iss: Option<&str>) -> Result<(), String>`, called by `login` before the code is sent anywhere. `iss` is
   compared with `issuer` as the metadata wrote it, character for character:

   | Server says it sends `iss` | `iss` present | `iss` absent |
   |---|---|---|
   | yes | must be equal | refused |
   | no | must be equal | accepted |

5. A refused sign-in (`error`) still ends the wait, whatever its `state`, since `wait` has no time limit. Its texts lose their control
   characters, and `error_description` is shown only when `state` is ours.
6. `token_request` takes the token address, so a renewal no longer makes up an `AuthServer`.

**When a part fails:** every refusal ends the sign-in with nothing kept and the code dropped. The message says which server asked for what,
and that the server must fix its metadata.

**Trusted:** the person's config, the URL parser. **Not trusted:** every byte of the metadata and of the redirect.

**From the security review:** an answer longer than 16 KB is not read in part (the vendor's `iss` could be the part cut off); a page
address with a user name, and an issuer whose path the parser changes (`/../`), are refused; addresses in errors go through `shown`; the
prompt says when the page is on another site, and who gets what is approved there.

**From the last review:** the protected-resource metadata is also looked for at the root of the server's origin (as MCP says), so a server
that only repeats its vendor's metadata is not refused; only the request line has to be whole, not the headers.

**Not covered:**
- M can name the vendor as its authorization server, honestly. The code goes to the vendor, and the vendor's token to M. Only the vendor
  can prevent it, by honouring `resource`. The prompt and the docs say so.
- M's own page can forward the browser to the vendor's page. If the vendor sends `iss`, it is caught. If not, no client can tell; the
  prompt shows M's address and the docs say to compare it with the page that opens.
- An issuer on a vendor's origin where M can publish files (`https://vendor/users/m`): issuer and page match. Only `iss` catches it.
- `resource` in the protected-resource metadata is not compared: Orrery never uses it (it sends the configured address), and Airtable
  answers with its origin only.
- A repo adding `X-Forwarded-Host` to a person's server, and servers that do not say they support PKCE: separate items.

## 7. Shared patterns

Extends "A credential belongs to an address, not to a name": a sign-in code belongs to the issuer that made it. Used by MCP sign-in only.
Provider sign-in has its addresses written in the extension, not chosen by a server.

## 8. Tasks

1. Tests and checks in `oauth.rs`.
2. `iss` and the error text in `callback.rs`.
3. `login`, with the end-to-end test.
4. Docs and `patterns.md`.

## 9. Targets

- Attack test through the real `login`: page at the vendor, token address at M. Token requests to M: **0**. Three forms: no `iss`
  announced; announced and the vendor's `iss` returned; announced and none returned.
- Forwarded page: the vendor's `iss` comes back unannounced. Refused, 0 token requests. The same with M's `iss` before it.
- Page with a fragment, or with `client_id` or `redirect_uri` already in it: refused before it is opened.
- Origins: `https://vendor@evil/`, `:443` and upper case are compared as the browser opens them.
- `discover`: issuer different, missing, with a last slash (accepted), another path (refused), wrong at the first address and right at the second (accepted); page on another port or scheme refused.
- Honest server, token address on another host: signed in.
- The survey script finds the same 37 servers accepted, except Box and Slack.
- `orrery-oauth` tests stay green. Requests per sign-in: unchanged, except one more when a server with a path has no
  metadata for it (its root is asked too, see section 6). Measured, 12 honest sign-ins each: median 110 ms before, 124 ms after, with
  overlapping ranges (88 to 203, 87 to 182).
- No secret or control character in any new message. clippy and fmt clean.

## 10. Way back

Revert the change: nothing on disk depends on it.
