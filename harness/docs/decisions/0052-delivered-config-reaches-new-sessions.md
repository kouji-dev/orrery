# 0052 · Configuration delivered to a running node reaches its next new session

**Status.** accepted
**Date.** 2026-10-16
**Amends.** nothing (makes decision [0045](0045-relay-and-the-ws-wire.md) §7's "new sessions use it" true for the provider)

## Context

A node fetches `/node/config` and merges it into the user layer while it
runs (decision 0045 §7, platform decision 0007). Each new session already
read the permission rules again from the layers, but the provider, its model
and the kernel's limits were read once, when the node started. Platform
plan 10's end-to-end run found it: a node started with no provider, given
Gemini in Orrery Cloud, still had none until `orrery node down && orrery node up`.

## Decision

1. **Every new session reads the layers as they are now**: the permission
   rules, the provider (`[provider]` / `[providers].default`), its model and
   the kernel configuration (`budget`, `retry`, `model`, …). This holds for
   `sessions.new`, a cloud `start_session` and a hibernated host session
   that wakes. No restart is needed.
2. **A flag still beats a file.** A node started with `--provider` keeps that
   provider for every session; `--max-turns` and `--budget` are put back over
   the layers read again.
3. **A running session keeps the provider it has.** Swapping it under a
   conversation would undo a `/model` choice the person made in that session
   and change the model mid-task without anyone asking. To move a running
   session, `/model` in it; to start on the new default, start a new session.
4. **A layer that no longer resolves** leaves the new session on what the
   node read at start, with a warning in the node's log; the node keeps
   running.

## Consequences

- `Hosting::refresh` (orrery-cli `cmd/node.rs`) replaces the policy-only
  refresh; `cmd::layered_provider` is the one place the layers turn into a
  provider and a kernel configuration without a flag.
- Test: `tests/cloud.rs`
  `a_provider_delivered_after_start_is_used_by_the_next_new_session`.

## Open questions

- Extensions, MCP servers and skills delivered later still need a restart;
  they load into the node's process, not per session.
