# 0017 · Profiles, MCP servers and skills are part of the synced configuration

**Status.** accepted, settled with the user on 2026-10-17
**Date.** 2026-10-17
**Amends.** [0012](0012-config-syncs-both-ways.md) (the synced sections); plan
[11](../plans/11-config-sync.md) (its section list, which refuses anything else with 400).

## Context

A profile is a named set of skills, MCP servers, extensions, permissions and environment (harness
decision 0060). Today config sync carries only `providers`, `extensions`, `agents` and `permissions`.
A profile written on one machine never reaches the others, and a pod can't be given one by name.

## Decision

1. **Sync gains `profile`, `mcp_servers` and `skills`**, both ways, under 0012's rules: compared at
   join, saved to Cloud by a flow, a hand edit asked about.
2. **A profile's `env` syncs only as references.** `"$VAR"` and vault references are allowed. A
   literal value is refused, with "use `$VAR` or a key in the vault" (harness decision 0003: literal
   secrets only in a user layer, and sync must not turn one into a shared one).
3. **A session runs one profile, by name.** A new session from any screen names it, and so does a
   handoff (0014 §1) or a pod claim (0015 §3). The default is `default`.
4. **Changing a profile reaches running sessions on their next turn** (harness 0052 §3 still holds
   for the provider, which only `/model` moves).

## Consequences

- `cmd/cloud.rs`'s section list and `cloud/server/src/routes/config.rs` both gain the three sections.
- Cloud web gains a profile picker on New session.
- Plan 12 builds it after handoff.

## Open questions

- Per-extension settings (0012's open question) are still open.
