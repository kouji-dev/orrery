# 0059 · Cloud mode is the CLI's `cloud` feature

**Status.** accepted, from platform decision [0013](../../../docs/decisions/0013-cloud-keeps-every-session.md), 2026-10-17
**Date.** 2026-10-17
**Amends.** decision 0045 §6 (the cloud commands stay in the CLI, now behind a feature).

## Context

The owner wants Cloud behaviour to be something you add: standalone `orrery` keeps history local, and
a cloud unit makes sessions sync. A real extension can't do this today:

- `cmd/cloud.rs` uses `orrery-relay`, `orrery-transport` and `orrery-config`, which are all
  `publish = false`.
- `cargo xtask deps-check` rule 2 lets an extension depend only on published core crates.
- Vision invariant 2 forbids an extension from holding a socket or a secret.

## Decision

1. **`orrery-cli` gains a `cloud` cargo feature.** It covers:
   - `node join`, `login`, `machines`, `sessions`, `attach <m>/<s>`, `handoff`;
   - the relay link, config sync and session replication (platform 0013).
2. **Shipped binaries build with `cloud`.** Being joined is what turns it on at run time. A build
   without the feature is a standalone harness with none of this code.
3. **Without the feature, a cloud command names the missing feature**, e.g. "this build has no
   `cloud` feature; install the release build". It never fails silently.
4. **An extension remains the target** once `orrery-ext-api` offers the seams (a store observer, a
   host-held connection). Moving there takes its own decision.

## Consequences

- `Cargo.toml` gains the feature, and `cmd/cloud.rs`, `cmd/node.rs`'s relay link and the sync code
  sit under `#[cfg(feature = "cloud")]`.
- The release build and CI enable it. The `deps-check` rules are unchanged.

## Open questions

- Which seams `orrery-ext-api` needs to host it as an extension.
