# 0003 · Products, hosting and plans

**Status.** accepted, settled with the user on 2026-10-11; §4 (plans) superseded by [0005](0005-instances-and-pricing.md)
**Date.** 2026-10-11
**Amends.** nothing.

## Context

The platform needs names, a hosting model and a way to charge that do not split the code.

## Decision

1. **Orrery is the brand.** The products are:
   - **Orrery Harness**: the `orrery` runtime, the node and the TUI.
   - **Orrery ADE**: the desktop app.
   - **Orrery Cloud**: the control plane, the web app and the phone.
2. **Self-hosted and hosted, from the same code.** Anyone can run the relay and Orrery Cloud.
   The hosted service is that same software, run for the user.
3. **One account runs many machines and many cloud agents.** Teams come later, as their own plan.
4. **Plans limit counts, never features:** how many cloud machines, how many concurrent sessions,
   and teams. The runtime is the same in every plan.
5. **Each machine follows its own config.** Which agents and providers it uses, and its permission
   policy, come from that machine's `config.toml`. The user is notified on their phone for the
   sessions they are active in.

## Consequences

- Billing and plans live in the control plane only ([`plans/03`](../plans/03-cloud.md)).
- No feature flag in the harness may depend on the plan.
- The ADE keeps its binary and install folder (the 0.25.0 rename to `orrery-ade.exe` is separate);
  "Orrery ADE" is its product name.

## Open questions

- Prices and plan limits.
- Who runs cloud machines first ([`vision.md`](../vision.md) §6.2).
