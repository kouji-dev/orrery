# 0060 · A profile carries its environment; `default` is the empty profile; MCP servers are named as extensions

**Status.** accepted, from platform decision [0017](../../../docs/decisions/0017-profiles-sync.md), 2026-10-17; §5 amended for extensions by [0108](0108-extensions-attach-on-reload.md) (an install attaches on `/extensions reload`; a removal at once).
**Date.** 2026-10-17
**Amends.** `orrery-config/src/profile.rs`'s `[profile.<name>]` (adds `env`); decision 0052 §3 is
kept.

## Context

The owner defines a profile as a set of skills, MCP servers, extensions and environment, which the
person configures, with only a default out of the box. `[profile.<name>]` already carries model,
extensions, interceptors, sub-agents, skills, permissions, consent and the audit sink. It has no
environment, and an empty name means "no profile", which has no name to show.

## Decision

1. **`env` is a table of references:** `[profile.<name>] env = { GITHUB_TOKEN = "$GITHUB_TOKEN" }`.
   - Literal values are allowed only in the user layer (decision 0003).
   - The process environment wins over the profile's.
   - On a container session, `env` is rendered through `render_session_config` as environment
     variables, never written into the session's config file.
2. **MCP servers are named in `extensions`** by their extension id (`mcp.jira`), as
   `[mcp_servers.<name>]` declares them. There is no second list.
3. **`default` is the empty profile.** Running without `--profile` is `default`. `orrery profile
   list` shows it, and `[profile.default]` may be written to give it content.
4. **Both routes.**
   - `/profile new | edit | use` extends the `/mcp` and `/skills` flows (`flows/manage.rs`).
   - `orrery profile list | show <name>` covers the non-interactive mode.
   - A hand edit of `[profile.*]` does the same thing (decision 0003).
5. **A live change applies at the next turn.** Installing or removing an extension, MCP server or
   skill calls the extension host's disposer (0010 §2, `orrery-host`'s `unload`) and loads the new
   set. A running session's provider changes only through `/model` (0052 §3).

## Consequences

- `Profile` gains `env`, and `select` reads it. The disposer is wired into the install and remove
  flows.
- Platform 0017 syncs `[profile.*]` with Cloud.

## Open questions

- Per-extension settings in a profile (platform 0012's open question).
