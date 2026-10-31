# 0089 · Extensions that show UI stay resident

**Status.** accepted · 2026-10-31 (the user, in session)
**Date.** 2026-10-31
**Amends.** decision [0066](0066-every-extension-is-a-process.md) §2 (Idle)

## Context

- Decision 0066 parks an extension after a quiet spell with nothing in flight and no open
  stream, subscription or watch: ten minutes (`orrery-host-rpc` `supervisor.rs`,
  `IDLE_AFTER`). The next call starts it again.
- The supervisor can already run an extension without ever parking it (`idle_after: None`).
  Nothing exposes that.
- What an extension shows outlives its process. Today a status segment keeps its last text after
  its extension is parked or has crashed (`orrery-cli` `view.rs`, `ext_status`), and nothing
  marks it.
- Clients are never parked: a client runs while its screen is up.

## Decision

1. **`resident = true`** under `[extension]` in a manifest: the supervisor never parks the
   extension. `[extensions.<id>] resident = true | false` in `config.toml` overrides the
   manifest.
2. **What an extension placed belongs to the host.**
   - Parking leaves it as it is.
   - A crash marks it `stopped`: drawn dimmed, with the fix (`/ext restart <id>`).
   - Unloading or uninstalling the extension removes it.

   Status segments follow the same rule.
3. Unchanged: an extension holding a subscription or a watch is never parked, resident or not.

## Consequences

- `manifest.rs` (`resident`), the supervisor's config, `orrery-config`, and `orrery ext list`,
  which shows `resident`.
- Every client draws the `stopped` state, with fixtures.
- Drawbacks:
  - A resident extension keeps one process for the whole session. An idle process costs, per
    decision 0066's measures, 1.4 MB in Rust, 7.4 MB in Python, 11.9 MB in Go and 15.5 MB in
    Node.
  - A parked extension's surfaces stop changing without saying so. An extension whose surfaces
    must stay current is resident or holds a subscription.

## Open questions

None.
