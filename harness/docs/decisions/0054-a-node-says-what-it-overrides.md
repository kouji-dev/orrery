# 0054 · A node says which delivered keys it overrides, and takes a hand edit at once

**Status.** accepted
**Date.** 2026-10-16
**Amends.** decision [0045](0045-relay-and-the-ws-wire.md) §6 (when a node fetches `/node/config`), decision [0046](0046-sessions-in-containers-changes-git-permissions.md) §8 (the heartbeat's body; a session's banner)

## Context

Platform plan 10's live run on the dev stack found three things. `providers.default`
typed on the node (`ollama`) was kept over the one saved in Orrery Cloud — as platform
decision 0007 §4 says it must be — but nothing said so: Cloud said "sync to every
machine", the node logged nothing. Once the person removed it by hand, Cloud's value
arrived only at the next 5-minute refresh: a Cloud save already hints the node through
the relay, but an edit on the machine itself woke nothing. And Cloud web's session
header showed the node's `--workspace` and its branch, not the repository the session
was started on: the banner a node declared for every session read the node's own
workspace.

## Decision

1. **The heartbeat names what the machine overrides.** `POST /node/heartbeat` carries
   `overrides`: the dotted names of the delivered keys this machine's user layer keeps
   over the cloud's (`orrery_config::cloud::Applied::kept_local`), sorted. Names only,
   never a value. `[]` says none; a heartbeat without the field (an older node) leaves
   the last report. A change sends a heartbeat at once.
2. **The node logs it once per change**, at `warn`, naming the keys, the file and the
   way out: remove it there, or `orrery config unset <key>`. When nothing is overridden
   any more, one `info` line says so.
3. **Cloud says it where the key is set.** The control plane stores the list on the
   machine (`overrides` on `GET /machines`, `/machines/:id`); the web app says
   "`<machine>` overrides `<key>` locally — remove it there, or `orrery config unset
   <key>`" beside the agent defaults and the provider the key belongs to, and on the
   machine's page.
4. **A hand edit fetches at once.** Besides at start, every 5 minutes and on a relay
   `hint` (a Cloud save of a user or machine key hints every machine it reaches), a
   joined node looks at its user layer's `config.toml` every 2 s; a change made there
   (by hand or `orrery config`) fetches `/node/config` now, so a delivered key no longer
   overridden lands in seconds.
5. **A session on a repository names it.** Its banner's `workspace` is the repository
   the person named (`repo.repo`) and its `branch` the session's own
   (`repo.branch`, `agent/<session>`), for a new session and one resumed. A session
   with no repository keeps the node's workspace, as before.

## Consequences

- `orrery-relay`: `Cloud::heartbeat` and `heartbeat_body` take `overrides`.
- `orrery-cli`: `cmd::cloud::{overridden, override_notice, LOCAL_TICK}`;
  `Flows::set_place` / `flows::Place` for the banner; `Hosting::host_in` takes the
  session's `RepoInfo`.
- Control plane: migration `0011_machine_overrides`; the heartbeat refuses a list over
  256 names or a name with control characters.
- Tests: `tests/cloud.rs`
  `a_hand_key_over_a_delivered_one_is_reported_and_its_removal_is_taken_at_once`;
  `tests/node_sessions.rs` `a_session_on_a_repo_names_the_repo_and_its_branch_in_its_banner`;
  cloud `tests/production.rs` `a_heartbeat_names_the_delivered_keys_the_machine_overrides`;
  web `e2e/overrides.spec.ts`, and `e2e/real-stack.spec.ts` step 3b and the header in step 5.
- `run -p` / `--json` are unchanged: they neither heartbeat nor fetch.
- Invariants unchanged: no value or secret leaves the machine; the relay still carries
  no configuration (the hint names only what to fetch).

## Open questions

- Keys a workspace layer (`<workspace>/.orrery/config.toml`) sets over a delivered one
  are not reported: only the user layer is merged with the cloud's.
- A container session's banner comes from the `serve` inside its container and still
  names the container's workspace.
