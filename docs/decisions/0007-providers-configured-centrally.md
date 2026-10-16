# 0007 · Providers are configured in Orrery Cloud and delivered to the user's nodes

**Status.** accepted, settled with the user on 2026-10-12; §4 superseded for joined machines by [0012](0012-config-syncs-both-ways.md)
**Date.** 2026-10-12
**Amends.** `vision.md` §4 invariant 2 (reworded) and decision [0001](0001-one-runtime-many-machines.md)
§3 (the control plane "never holds provider keys").

## Context

The harness's providers (OpenAI, Anthropic, Gemini… as provider extensions) are configured per
machine in `config.toml`. With several instances, the user wants to set a provider once, in the web
app, and have an agent run anywhere given that configuration. That means the control plane must hold
the key and deliver it.

## Decision

1. **Providers, extensions and agents are configured in Orrery Cloud** and synced into each of the
   user's machines as `config.toml` keys. Writing the same keys by hand does the same thing (harness
   decision 0003).
2. **Keys are stored encrypted in the control plane** and delivered only to the user's own nodes,
   over the node's authenticated channel. They are never logged, never shown back in full, and never
   sent through the relay.
3. **The relay carries one thing: the session's AG-UI stream** between a node and the clients
   attached to that session. No configuration, no keys, no files.
4. **A key typed on the machine itself still works** and never leaves it. Central configuration is a
   convenience, not a requirement.
5. **Invariant 2 becomes:** *Secrets are never readable by the relay. The control plane stores them
   encrypted and hands them only to the user's own nodes. On a machine the user configures by hand,
   they stay on that machine.*

## Consequences

- The control plane gets a vault (envelope encryption, a KMS-held master key) and a config-sync
  channel to nodes.
- `vision.md` §4.2 is reworded as above.
- Connectors (GitHub, GitLab, MCP servers, skills) reuse the same vault when they come; see the
  open question.

## Open questions

- Connectors, MCPs and skills: one feature, later. How each provider's auth is handled scalably and
  securely (GitHub App installation tokens, OAuth refresh tokens, pasted API keys) is to be settled in
  its own decision.
