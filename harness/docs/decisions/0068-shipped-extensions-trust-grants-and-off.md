# 0068 · Shipped extensions: trusted by location, granted what they declare, turned off by a key

**Status.** proposed — taken while building plan 39 without the user; to confirm
**Date.** 2026-10-22
**Amends.** [decision 0066](0066-every-extension-is-a-process.md) open questions 1 and 2 (as
built); [plan 39](../plans/39-every-extension-a-process.md) T4.4, P7 and "Done when"

## Context

Once nothing is linked into `orrery` (plan 39 P9), the extensions that used to be compiled in
ship as executables in a read-only `extensions/` folder beside the binary (`Layer::Shipped`,
`ORRERY_SHIPPED_DIR` in tests). Linked, they were never asked for grants: their requests went
straight out. As processes they go through the broker and the policy engine like any other
extension, and a fresh home granted them nothing, so every provider was refused. A shipped
extension also could not be removed: `orrery remove` would have deleted part of the install.

## Decision

1. **Trusted by location.** An extension found in the shipped folder is ours and needs no
   install-time consent. An installed one with the same id shadows it (T4.4).
2. **Granted what it declares.** A shipped extension's declared `net` and `creds` count as
   granted (`orrery_broker::grant_for_shipped`, `PolicyEngine::check_granted`). A matching rule
   still decides: a `deny` always wins, and `ask` asks.
3. **What configuration names is granted.** A provider setup's configured `baseUrl` (its origin),
   its own credential grant (named setups included), and a fixture's configured `path` count as
   granted for that provider's requests, because config is the setup
   ([decision 0003](0003-config-is-the-setup.md)). A `deny` still wins.
4. **These grants belong to the extension, not the agent.** The main agent's tool ceiling does not
   cut a provider's own transport.
5. **Turned off by a key.** `[extensions.<id>] enabled = false` turns any extension off,
   shipped included, at the layer it is written in. `orrery remove <shipped id>` writes it and
   leaves the folder alone; `orrery install <id>` writes `enabled = true`. Writing the key by hand
   does the same. The default client (`ratatui`) is refused with the reason.
6. **Installed third-party extensions are unchanged:** their grants come from policy and consent.

## Consequences

- `orrery ext list` no longer shows shipped providers as degraded in a fresh home; `ext show`
  names the layer and says when an extension is turned off.
- A shipped executable is as trusted as `orrery` itself: the release archive is the unit that is
  verified, so it must be signed together (plan 39 Later: signing).

## Open questions

- Whether shipped extensions should instead be copied into `~/.orrery/extensions` on first run
  (0066 open question 2's other option).
- Whether a configured `baseUrl` on a *third-party* provider should also count as granted.
