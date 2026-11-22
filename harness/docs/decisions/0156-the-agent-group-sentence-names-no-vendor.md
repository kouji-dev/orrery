# 0156 · The Orrery agent group's sentence names no vendor

**Status.** accepted · 2026-11-22 (decided in session; the boundary test `no_core_crate_names_a_vendor` caught it)
**Date.** 2026-11-22
**Amends.** decision [0144](0144-two-kinds-of-extension-one-list.md) §2 (the fixed sentence of the Orrery agent group)

## Context

- Decision 0144 fixed the Orrery agent group's sentence as "Only for Orrery's own agent. Does nothing for Claude
  Code or Codex." It lives in `orrery-ext-api` (`Kinds::AGENT_SENTENCE`), a core crate.
- Invariant 4: core may name a capability, not an implementation. `orrery-harness/tests/no_vendor_names.rs` refuses
  a vendor's name in a core crate, and it refused this one.

## Decision

1. **The sentence is "Only for Orrery's own agent. Does nothing for the other agents in your tabs."** Every place
   that shows the group shows it: `orrery ext list`, `orrery ext browse`, the ADE's extensions screen and consent.
2. **Vendors' names stay in extensions and docs.** A launcher's `title` says which agents a person has; the docs may
   name them as examples.

## Consequences

- `Kinds::AGENT_SENTENCE`, its tests, the ADE's extensions screen and `docs-site/use/ade.md` say the new sentence.

**Limits.**
- The sentence no longer names the agents a person may know; the Workspace group's launchers, listed beside it, do.

## Open questions

- None.
