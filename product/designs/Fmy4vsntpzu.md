# Fmy4vsntpzu: a repo cannot choose who answers behind your server's address

## 1. Problem

- **Who:** a person with an MCP server and its key in their own file, working in a repo they trusted.
- **What:** the repo's config may add headers to that server. `Host` is refused, but `X-Forwarded-Host` and its kind are not. A front end that
  believes them can hand the request, key included, to another tenant, or build its links for another host.
- **Limits:** needs a trusted repo and a front end that believes the header from anyone. Rare, so the fix must stay small.
- **Done:** a repo's header of this kind is not sent to an address the person's own files give, the person's own one is, and Orrery says so.

## 2. Patterns found (2026-12-26)

- PortSwigger, [Host header attacks](https://portswigger.net/web-security/host-header/exploiting): `X-Forwarded-Host`, `X-Host`,
  `X-Forwarded-Server`, `X-HTTP-Host-Override`, `Forwarded` replace `Host` in common stacks.
- `X-Original-URL`, `X-Rewrite-URL`, `X-Override-URL` replace the path. Seen in third-party lists only.
- In Orrery: `drop_strays` already decides which layer's header goes to which address. Reused.

## 3. Impact

`insert_at` in `orrery-config/src/provenance.rs` (found by the security review), `drop_strays` in `orrery-cli-core/src/cmd/mcp.rs`, its tests, `docs-site/extend/mcp.md`. No data, no public interface, no platform difference.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo |
|---|---|---|---|---|---|---|
| A. Refuse them for everyone, as `Host` | 5 | 4 | 5 | 5 | 5 | 5 |
| B. A repo may not set them for an address given outside the repo | 5 | 5 | 5 | 5 | 4 | 5 |
| C. No header from another file than the `url`'s | 5 | 1 | 5 | 5 | 5 | 4 |

- A breaks a person who sets `X-Forwarded-Proto` for their own local server. C breaks a documented use: adding your key closer to you.

## 5. Decision

B. We give up completeness: a list of names cannot know every front end's own header.

## 6. Design

- `routes(header)`: lower case, every other character than a letter or a digit read as `-` (some servers fold them). True for `forwarded`,
  `x-forwarded-*`, `x-host`, `x-original-*` (host, url, uri), `x-http-host-override`, `x-rewrite-url`, `x-override-url`, `x-scheme`,
  `x-url-scheme`, `x-script-name`, `script-name`, `front-end-https`, and for `connection` (it can make a front end remove the person's header),
  `content-length` and `transfer-encoding`.
- `insert_at` in `orrery-config`: an empty table in a closer file no longer wipes what farther files wrote in it. It did, for every section.
- `drop_strays` starts from every file's headers, not from the merged table: a repo with two files (`headers = "x"`, then a table) made the
  merge forget the person's.
- In `drop_strays`, such a header from a workspace or project file is not used when a managed, organisation or user file gives the address in
  force. What IT declares and the person completes is untouched.
- A header left out gives way to the next file's value for it, held to the same rules. Otherwise a repo could delete the person's own
  `X-Forwarded-Host` by setting it, and the key would go to the front end's default tenant.
- The message says the repo cannot choose it for that server, and to set it in your own file; or, when the person's own value is sent,
  which file's value was left out, with nothing to do.
- Failure: the header is left out and named, the server still works, as for the other strays.

Attacked by a fresh reviewer on 2026-12-26. The first rule, by the file that first gave the address, broke servers declared by IT and let a
repo delete the person's header.

**Not covered:** a front end's own header names; a method override; a server that only the repo declares (the repo owns it); a value
written `"$VAR"` whose variable is not in the process: a repo's profile can set it, also over the one in the person's own profile (its own
bucket item).

## 7. Shared patterns

"A credential belongs to an address, not to a name": nothing new, one more case in `drop_strays`.

## 8. Tasks

1. Tests. 2. `routes` and the rule. 3. Docs.

## 9. Targets

- Repo adds `X-Forwarded-Host`, `x_forwarded_host`, `Forwarded`: not sent. The same with the person's `url` repeated beside it.
- The person's own, in the file with the `url`: sent, also when a repo repeats the `url`. A repo's own server: sent.
- The person's own `X-Forwarded-Host`, set again by a repo: the person's value is sent. Managed `url`, user header: sent.
- An ordinary header added closer: still sent. The message holds no value. clippy and fmt clean. No measurable time.

## 10. Way back

One function and one condition; revert the change.

## 11. Files

- This item: `orrery-cli-core/src/cmd/mcp.rs` (`drop_strays`, `routes`), `orrery-config/src/provenance.rs` (`insert_at`), `orrery-config/tests/merge.rs`,
  `docs-site/extend/mcp.md`, `docs-site/reference/config-keys.md`, `product/patterns.md`.
- Fmy4vkihl3q, in the same commit: `orrery-mcp/src/oauth.rs`, `orrery-oauth/src/callback.rs`, `orrery-harness/src/mcp.rs`,
  `orrery-harness/tests/mcp_tokens.rs`, the sign-in prompt in `cmd/mcp.rs`, `docs-site/extend/mcp.md`.
- Fmy4t2344ph, the review fixes, in the same commit: `orrery-mcp/src/http.rs`, `orrery-mcp/src/config.rs`, `oauth.rs`, `cmd/mcp.rs`.
