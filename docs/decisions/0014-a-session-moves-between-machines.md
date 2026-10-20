# 0014 · A session moves between machines (handoff)

**Status.** accepted, settled with the user on 2026-10-17
**Date.** 2026-10-17
**Amends.** [0001](0001-one-runtime-many-machines.md) §3 for the workspace bundle a handoff stores
(after [0013](0013-cloud-keeps-every-session.md)); [0006](0006-sessions-in-containers.md) §7 ("work
leaves by commit and push") gains a second way out, the handoff bundle.

## Context

A person starts a task on their own computer, then wants it to keep running in the cloud, or the
other way round. Decision 0013 puts the conversation in Cloud. Moving the work also takes the code
that isn't committed yet, the profile the session ran with, and a single writer that changes hands.
Claude Code's "teleport" moves code through git and the conversation through its server-side
transcript.

## Decision

1. **A handoff moves four things, never a secret.**
   - The session log, which is already in Cloud (0013).
   - The workspace, as a bundle (§3).
   - The profile, by name. Its contents come through config sync, and its secrets from the vault or
     the target's own environment.
   - The session's metadata: cwd relative to the repository, model, todo and task state. These are
     entries in the log.
2. **Cloud runs it as a state machine:** `held(src, e)` → `handing_off(src→tgt, bundle)` →
   `held(tgt, e+1)`.
   - The source never releases the lease. Cloud moves it once it has checked that the bundle can be
     fetched.
   - A step that times out rolls the lease back to the source.
   - The steps are durable jobs, so a Cloud restart resumes them.
3. **The workspace bundle.**
   - It holds the base commit plus one WIP commit (tracked changes and untracked, non-ignored files),
     built with a temporary index.
   - It is packed as a `git bundle` of `base..snapshot`, encrypted with the account's session key and
     stored in Cloud. This is the default.
   - Pushing `refs/orrery/handoff/<session>` to the repository's remote instead is opt-in
     (`[handoff] via = "ref"`). The ref is deleted after the claim.
   - The person's branch and index are never touched. Sessions already work on `agent/<session>`.
4. **What a bundle refuses.**
   - Untracked files that match a secret pattern (`.env*`, `*.pem`, `id_*`, `credentials*`, …).
   - Any file over 100 MB.
   - A dirty submodule, and LFS objects.
   - Each refusal names the file and the fix: `.gitignore` it, or `--skip-untracked`.
   - The file list is shown in a consent prompt first (`[handoff] untracked = "ask" | "include" |
     "skip"`, default `ask`).
   - Ignored files a build needs are rebuilt on the target by `.orrery/environment.toml`.
5. **What doesn't move:** running processes, terminals, a tool call in flight. A handoff starts at a
   turn boundary. When a turn is running, the person chooses to wait for it or cancel it.
6. **Who may move a session.**
   - Only the same account, from a client that holds the `handoff` grant.
   - An online source agrees first. An offline source can be taken over once its lease has expired.
   - Every move is an audited `handoff` entry, and the source then shows "Moved to \<machine\> by
     \<client\> at \<time\>".
7. **Coming back works the same way.** Cloud to local is the same state machine. If the local tree
   changed since the session left, the handoff is refused with what changed, and nothing is
   overwritten.
8. **On the wire.**
   - A control request `session.handoff { to }`.
   - The old node closes its clients with `moved { machine, epoch }`.
   - Clients re-attach to the session id with their cursor (0013 §6).
   - No new transport.
9. **Both modes.**
   - TUI: `/handoff` with a machine picker.
   - Non-interactive: `orrery handoff <session> --to <machine> [--json]`.
   - The ADE and Cloud web each get a "Move to…" control.

## Consequences

- The node gains bundle creation and claiming, behind `cloud`. Cloud gains the handoff jobs and
  bundle storage.
- Mockups: `CloudApp-03-Session` (moved banner, offline state with "Move to cloud"), the ADE
  prototype's session header, the phone's session screen, and the TUI banner.
- Plan 12 builds it after the sync.
- Rules out: moving a session by copying `sessions.db`; two live writers; pushing to the person's
  branch.

## Open questions

- IDE-mode sessions (0011) don't move. Agent mode only.
- Moving a session between accounts (teams): left for the teams plan.
