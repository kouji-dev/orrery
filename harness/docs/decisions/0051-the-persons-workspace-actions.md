# 0051 · The person's own read, commit and push run on the session's node; `session.worktree`

**Status.** accepted, from platform decision [0011](../../../docs/decisions/0011-agent-mode-is-the-harness.md) §5–6, as platform [plan 09](../../../docs/plans/09-agent-mode-harness.md) C and D built it on the harness side
**Date.** 2026-10-14
**Amends.** decision [0046](0046-sessions-in-containers-changes-git-permissions.md) §2 (three more node-level requests beside `sessions.new`; a host session on a repository may work in it in place) and §7 (the git extension also holds the person's own commit and push, as a library, not as tools); decision [0045](0045-relay-and-the-ws-wire.md) §2 (a reply may carry a `code`)

## Context

Agent mode draws a harness session as a chat, on this machine or another
one. Its Commit, Push and Open file buttons acted on a CLI agent's worktree
through the ADE's own git code, so on a harness session — and on any remote
one — they had nothing to act on. The agent's `git.commit` / `git.push` are
tools under the permission lists (0046 §7); a person pressing Commit is not
the agent and should not be asked their own consent. Every session on a
repository got a worktree; there was no way to work in the repository itself.

## Decision

1. **Three node-level requests on a session's workspace,** answered by the
   node that holds the session, on every control path (`POST /control`, the
   pipe, the WebSocket, through the relay), beside `sessions.list` and
   `sessions.new`:

   | Request | Answer |
   |---|---|
   | `{"t":"workspace.read","id","session","path"}` | `{ path, text, bytes }` |
   | `{"t":"workspace.commit","id","session","message","paths?"}` | `{ sha }` |
   | `{"t":"workspace.push","id","session"}` | `{ ok, output }` |

   - `read`: the path is relative to the workspace (an absolute path inside
     it is taken); one that leaves it, by `..` or by a link, is refused
     (`outside_workspace`); at most 1 MiB (`too_large`); UTF-8 text only
     (`binary`); never a directory.
   - `commit`: `paths` absent commits every change (new, modified, deleted:
     `git add -A`); present, only those paths. Nothing staged is
     `nothing_to_commit`; git with no name or e-mail is `no_identity`, the
     message naming the two `git config` lines.
   - `push`: to the upstream when there is one, else `git push
     --set-upstream origin HEAD` (`origin`, or the only remote). A refusal by
     the remote is a value, `ok: false` with git's words; no remote at all is
     `no_remote`. `GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never` and a 120 s
     limit: nothing waits on a prompt nobody can see.

2. **They are the person's, not the agent's.** No tool call, no policy
   token, no consent prompt (invariants 1 and 2 are about extensions and
   tool calls; none is involved). The node audits each in
   `<state>/audit/person.jsonl` as `person.action { action, session, input
   (digest), outcome, code? }`, which `orrery ledger` lists as `person`. The
   agent's own `git.commit` / `git.push` stay tools, gated as 0046 §7 says.

3. **Errors are values with a stable code.** `orrery_proto::WorkspaceErrorCode`
   (`bad_request`, `no_session`, `no_workspace`, `unavailable`,
   `outside_workspace`, `not_found`, `not_a_file`, `too_large`, `binary`,
   `not_a_repository`, `nothing_to_commit`, `no_identity`, `no_remote`,
   `git_missing`, `git`, `io`), with a message that says the fix. On a pipe
   or WebSocket the reply carries it: `{"t":"reply","ok":false,"error":"…",
   "code":"too_large"}`; over HTTP the refusal is `422`, the body the
   message, the code in the `x-orrery-code` header.

4. **Where the work lives (invariant 5).** The git and file work is
   `orrery-ext-git`'s `workspace` module: plain functions, not verbs of the
   bundle. The node reaches them through `orrery-harness::workspace`, the
   composition root; `orrery-transport` holds the routing and a
   `WorkspaceOps` trait the node supplies (`Sessions::with_workspace`), and
   names no extension. A build without `git-tools` answers `unavailable`.
   The kernel, the policy engine and the broker do not change. The
   extension half of `orrery-ext-git` still acts only through the broker;
   the library half runs `git` in the node's process because the node, not
   an extension, is acting, for the person.

5. **Each session names its workspace.** `NodeSession.workspace` is the
   directory on the node's disk the requests act on: a host session's
   worktree (or the node's workspace), a container session's clone (from
   the host side), a hibernated session's recorded workspace. A request on
   a session the node does not hold is `no_session`; on one with no
   workspace, `no_workspace`.

6. **`session.worktree`** (decision 0003: a key in `[session]`, written by
   hand or by the cloud's `/node/config` merge into the user layer):

   | Key | Default | Meaning |
   |---|---|---|
   | `session.worktree` | `true` | a host session started on a repository gets its own worktree on `agent/<session>` (0046 §2); `false`: it works in the repository named, in place (a path where it is, a URL in the node's clone), on what is checked out |

   With `false` no worktree or branch is made, `sessions.end` removes
   nothing, and a `branch` other than the one checked out is refused, naming
   the key. A value that is not a boolean stops `node run` / `serve`, naming
   the key. A container session always gets its own clone (0046 §2).

7. **The standalone harness does not change.** Bare `orrery`, `orrery run -p`
   and `--json` never see these requests: the json output carries the
   kernel's turn events only, as before.

## Consequences

- `orrery-proto`: `workspace` module (`WorkspaceRequest`, `WorkspaceFile`,
  `WorkspaceCommitted`, `WorkspacePushed`, `WorkspaceErrorCode`,
  `WorkspaceFailure`, `READ_CAP_BYTES`), in `@orrery/protocol` through
  `cargo xtask typegen`; `@orrery/client` gains request builders and
  `workspaceRead` / `workspaceCommit` / `workspacePush` over any transport,
  and a refusal rejects with a `ControlError` carrying `code`.
- `orrery-transport`: `Reply.code`, `WorkspaceOps`, `Sessions::with_workspace`,
  `NodeSession.workspace`, `http::CODE_HEADER`.
- `orrery-audit`: `AuditEvent::PersonAction`.
- `orrery-config`: `SessionSettings::worktree`.
- `orrery-cli`: `PersonActions` on `node run` and `serve`;
  `node_sessions::prepare_in_place`.
- Rules out: the ADE committing or pushing a harness session's workspace
  with its own git code; a consent prompt for the person's own commit; a
  read outside the workspace.

## Open questions

- `orrery config` has no `set` yet (only `explain`), so the command route to
  `session.worktree`, as to every `[node]` / `[session]` key, is the file.

- A push by the person does not set `orrery.session.changes`'s `pushed` yet
  (the agent's `git.push` does, decision 0047); the ADE reads `{ok}`.
- `workspace.read` reads the working tree only: no file at a revision, no
  diff. The changes column's diff is still the client's.
