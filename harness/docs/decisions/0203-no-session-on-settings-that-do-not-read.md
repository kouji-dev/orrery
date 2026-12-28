# 0203 · A node opens no session on settings that do not read

**Status.** proposed · 2026-12-28
**Date.** 2026-12-28
**Amends.** [0052](0052-delivered-config-reaches-new-sessions.md) §4

## Context

By 0052 §4 a node whose layers no longer resolve starts the next session on what it read at its own start, with a line in its log. A person who adds a rule or a
limit, and a typing mistake with it, then gets sessions without either, and nothing on their screen says so. A session in a folder already refuses
(going on would drop the folder's `deny`). From now on a budget or a price that cannot be read stops the start too, so a
node would meet this more often.

## Decision

1. **A new session is refused** while the layers, its profile or its rules do not resolve, with the file and the line. The node keeps running, and sessions
   already open go on with what they read.
2. **A resumed session too.** Only when its profile is gone does it resume without that profile, as before.
3. **A limit Orrery Cloud delivers that cannot be read is left out**: the one that was here stays, the rest of the delivery is written, and the log says it.
   A wrong value in Cloud never keeps a node from fetching the correction.

## Consequences

- One mistake in the file stops every new session of a node until it is corrected. Before, work went on, on older rules.
- Only budgets and prices are left out of a delivery. Another wrong value from Cloud, such as an unknown field of an agent, still refuses new sessions.
- Tests: `orrery-cli/tests/node_sessions.rs` (`a_folder_whose_settings_do_not_resolve_is_refused_until_they_are_fixed`,
  `a_session_whose_profile_broke_does_not_resume_without_it`), `orrery-config/src/cloud.rs`
  (`a_limit_the_cloud_holds_wrong_is_left_out_and_the_rest_lands`).

## To go back

Reject this one and 0052 §4 holds again: `refresh_in` in `orrery-node/src/cmd/node.rs` logs and returns `Ok`.
