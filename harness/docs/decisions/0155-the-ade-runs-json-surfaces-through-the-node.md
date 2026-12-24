# 0155 · The ADE runs JSON surfaces through the node

**Status.** accepted · 2026-11-22; amended by [0195](0195-the-desktop-app-replaces-orrery-ade.md) (not drawn by Orrery Desktop) (built in [plan 53](../plans/53-one-product-on-native-shell.md) F6; decided in session under the
user's instruction to take the decisions)
**Date.** 2026-11-22
**Amends.** decision [0124](0124-mods-a-surface-is-one-json-file.md) §6 (who fetches and reads a feed), §11 (`[requires]`
is written for an `http` feed the ADE runs); decision [0143](0143-the-client-runtime-getorrery-app.md) §3 (a node call
from a JSON surface, and `view.fetch`)

## Context

- Decision 0124 has the host run a mod's feeds, state and rules. In a session that host is the harness, which reads
  files under the person's policy and fetches with its own transport, checking only the feed's address rules.
- The ADE (plan 53) draws JSON surfaces beside an agent CLI, where no session runs. Its view calls go through the node
  of the focused agent's machine and are checked against the extension's `[requires]` (decision 0143), so they work
  on another machine.
- The node had `view.read`, `view.list` and `view.watch`, but no GET, and it refused any call from a surface that is
  not a view.

## Decision

1. **The ADE runs a JSON surface's feeds through the node,** as a view's calls: a `file` feed is `view.read` (a glob:
   `view.list` first), read again on `view.watch`'s change; an `http` feed is the new **`view.fetch`**
   `{url, headers}`, answered `{status, text, truncated}`. `ext` and `surface` are filled by the ADE.
2. **The node checks `view.fetch` against `[requires] net`** and the feed address rules of 0124 §6 (`https` to a
   public host, `http` to `localhost`, no user part, a literal host, no private address after resolving). A URL or a
   header still holding `${…}` is refused: the node places no credential yet.
3. **A node call may come from a JSON surface** (`[surface.<id>] path`) as well as a view; anything else is refused.
4. **The ADE runs rules and presses with 0124's limits,** from one shared crate (`orrery-mods`) the harness uses too:
   the same checks at load, the same feed shaping, state events and rule evaluation. State is kept in the same file a
   session keeps it in. `turn.start` and `turn.end` come from an agent CLI's `working` and `done` (decision 0151);
   `tool.after` does not fire there. `prompt.send` from a press asks before it types, as `agent.send` (0153).
5. **The ADE draws a JSON surface in its own shell,** never as a block that holds the keys: a press, used or not,
   leaves the keys with the agent.
6. **A mod file's `path` that leaves its extension's folder is refused,** by the harness and the ADE alike.

## Consequences

- **An extension with a JSON surface is in both groups** of decision [0144](0144-two-kinds-of-extension-one-list.md):
  its surface now draws in the ADE as well as in Orrery's agent, which ends 0144's limit ("Orrery agent only until
  the app draws JSON surfaces"). `Manifest::kinds()` counts it so.
- A mod with an `http` feed declares its hosts in `[requires] net` to run in the ADE; the shipped `pr-board` example
  does. A session still fetches without it.
- Install and `[requires]` consent now cover what the ADE fetches; the reach card stays the file's own account.
- `orrery-proto` gains `ViewRequest::Fetch` and the feed address helpers; `orrery-policy` gains `ViewAccess::Net`;
  `orrery-transport`'s `Views` takes a `Fetch`; the node fetches with the harness's transport.
- Docs: `docs-site/extend/mods.md` (Beside an agent in the ADE, Limits), `docs-site/use/ade.md`.

**Limits.**
- A credential in a feed is refused in the ADE until the node places credentials.
- `/settings` in the ADE is the user layer's `[extensions.<id>]` only; `/host` holds the focused tab, its machine and
  folder, not cost, git or turns.
- Feeds run while the surface is open, hidden or not; a missing file is looked at every 2 s.
- DNS is checked, then the request dials by name: rebinding in between is not caught (as in a session).

## Open questions

- Should a session also require `[requires] net` for a mod's `http` feed, so both hosts agree?
- Credentials on the node (`${/creds/…}` placed there, bound to `[requires] creds`).
