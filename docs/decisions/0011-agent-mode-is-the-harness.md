# 0011 · Agent mode is the Orrery Harness; IDE mode is any CLI

**Status.** accepted; amendment of §1, §3 and the ACP note proposed by [0035](0035-agent-mode-draws-acp-agents.md)
**Date.** 2026-10-14
**Amends.** [plan 05](../plans/05-ade.md) ("its terminals stay for external agents" now means *in IDE mode*; the deck's
"every agent on one rail" now means *every harness session*); the owner's answers in
[plan 08](../plans/08-shared-design-system.md) §7 (Agent mode has no terminal) are now enforced, not only drawn.

## Context

Agent mode drew a terminal whenever the selected rail item was a CLI agent (Claude Code, Codex…), because
those run in a PTY and give the ADE screen bytes, not a stream it can draw as a chat. The chat only
appeared for harness sessions, behind "New harness session". The two modes also called their rail items
"agents" while meaning different things. The owner settled the product line on 2026-10-14.

## Decision

1. **Agent mode runs Orrery Harness sessions only, drawn as a chat.** No terminal, no CLI agent, whether
   the session is local or on another machine.
2. **The rail items are sessions in both modes, and the word means two things:**

   | | IDE mode | Agent mode |
   |---|---|---|
   | A session is | an agent (any CLI, `orrery` included) on a worktree | an Orrery harness session on a machine |
   | Where | this machine | this machine or any machine on the account |
   | Drawn as | terminal + editor | chat + changes column |
   | Row shows | the agent's icon, branch / worktree | the machine, state, cost, context |

3. **Agent mode lists every harness session on the person's machines, whoever started it** (TUI, Cloud,
   phone, ADE), as the platform's one-session-many-clients rule ([0001](0001-one-runtime-many-machines.md))
   requires. It never lists a CLI agent. CLI agents already running or saved show in IDE mode.
4. **Switching modes with a session selected.** A local session: IDE mode opens its workspace (the files,
   not a terminal on the session). A remote session: IDE mode is unavailable and says why.
5. **What a person does on a session runs on that session's node,** so a remote session works the same
   as a local one: Commit, Push and Open file are node-level requests on the session's workspace, made by
   the person (not agent tools: no consent prompt, audited as the person's). New sessions name their
   repository (`sessions.new {repo}`), so each gets its own worktree ([harness 0046](../../harness/docs/decisions/0046-sessions-in-containers-changes-git-permissions.md) §2); `session.worktree = false` opts out
   and works in the path in place.
6. **The harness core does not grow for this.** The kernel is the agent loop. The person's git and file
   actions, the worktree, install and version checks, and the relay live in the node, the transport and
   extensions (`orrery-ext-git` holds the git work, reached through the composition root, harness
   invariant 5). Bare `orrery` and `orrery run -p` / `--json` behave exactly as before, each proven by a
   test.
7. **The ADE ships without the harness and offers it.** The first time Agent mode opens with no harness,
   it offers to install it into `~/.orrery/bin` from the same release assets and checksums as
   `install.ps1` / `install.sh`; it states the harness versions it supports and, at connect, offers an
   update or says the ADE is too old. The path is the key `harness.bin` in the ADE's settings; setting it
   by hand does the same as the button.
8. **Dev runs dev.** `pnpm dev` builds the harness from the checkout and uses that binary, the dev node's
   home is under `.dev/`, and the dev ADE is `com.kouji.orrery.dev` (a dev-only config), so a dev build
   never meets the installed app's data or node. The release identifier and `Orrery.exe` do not change.

## Consequences

- The deck's rail, empty state, tickets and toolbar dialogs change (platform [plan 09](../plans/09-agent-mode-harness.md)).
- The node answers three more node-level requests on the session's workspace (read, commit, push), on
  every control path and through the relay, like `sessions.new` (harness 0046 §2).
- A person who only uses IDE mode never needs the harness.
- Rules out: a terminal in Agent mode; a CLI agent on the Agent mode rail; a git or file action on a
  remote session that runs on this machine.

## Later (recorded, not built)

- **ACP (Zed's Agent Client Protocol).** IDE mode as an ACP client (a Claude Code / Codex chat in IDE
  mode through the published adapters), and `orrery acp` as an ACP agent (Orrery inside Zed and
  JetBrains). Both are adapters at the edge; AG-UI inside the harness does not change.

## Open questions

- None blocking. The owner's answers of 2026-10-14 settled 1–5; 6–8 are this decision's defaults.
