# Orrery patterns

Each shared pattern, when to use it, and where it is used.

## A credential belongs to an address, not to a name

- **What:** a token, a key or a header is looked up by the address it was given for, and never follows a request elsewhere.
- **When:** anything that sends a credential to an address a repo, a server or an extension can choose.
- **How:** `orrery_mcp::oauth::address_of` for a whole address, `url::Url::origin` for scheme, host and port.
  Compare parsed addresses, never text. No match means nothing is sent.
  What decides who answers there (`routes` in `cmd/mcp.rs`) is not a repo's to set for an address given outside it.
  Read what each file wrote (`Provenanced::all`, `keys_under`), not the merged table, which can forget it.
  A sign-in code belongs to the issuer that made it: `AuthServer::issued` is asked before the code goes anywhere.
- **Used by:** MCP tokens (`token_grant`), MCP headers (`drop_strays` in `cmd/mcp.rs`), the MCP SSE endpoint
  (`resolve_endpoint`), redirects (`same_origin_redirects` in `net.rs`), MCP sign-in (`login` in
  `orrery-harness/src/mcp.rs`).

## Orrery's own folder is closed to file tools

- **What:** settings, sign-ins and trust answers cannot be read or written by an agent's file tools, whatever the rules say.
- **When:** anything that opens a file whose path a model, a repo or an extension can choose.
- **How:** ask the policy engine; `outcome` refuses through `Homes` (`orrery-policy/src/home.rs`). Never compare the path yourself:
  links, `..` and case are settled by `real_path`. Open what `real_path` gives, never the path as written: `LocalBroker` does it
  for every tool. A new folder in Orrery's home is closed until it is added to `READABLE`, which only takes what holds no
  setting and no sign-in.
- **Limit:** an agent over ACP opens files in its own program; Orrery answers its question and cannot hold it to the answer.
- **Used by:** every file tool, ACP agents, skills' scripts and mods' feeds. Views have a stricter check of their own (`guarded` in `view.rs`).
