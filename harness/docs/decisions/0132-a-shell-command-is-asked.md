# 0132 · A shell command is asked by default

**Status.** accepted · 2026-11-13 (the user, in session: asked for every item of the 2026-11-12 audit to be fixed and
its decision written; this is item 69); §2 amended by
[0198](0198-an-allowed-command-is-allowed-in-the-workspace.md)
**Date.** 2026-11-13
**Amends.** `plans/10-config-layers.md` and `plans/07-policy-broker-audit.md` (the default floor, decided 2026-09-19);
`architecture.md` §4 (the "OS sandbox" row).

## Context

The floor was `allow = ["tool(*)", "read(./**)", "write(./**)", "spawn(*)"]`. Measured on harness 0.4.0, default
config, trusted folder (item 69):

- `orrery permissions explain 'net(https://example.com)'` answered Deny, and `builtin.bash` running `curl` returned 200;
- `builtin.write` outside the workspace was denied, and `builtin.bash` with `echo x > <outside>` created the file.

Neither asked anyone. No OS sandbox exists, so a command that starts can reach whatever the person can.

## Decision

1. **The floor allows tools, reads and writes in the workspace, and asks before any command starts:**
   `allow = ["tool(*)", "read(./**)", "write(./**)"]`, `ask = ["spawn(*)"]`.
2. **A layer that names `spawn` replaces the floor's ask**, as for every other aspect: `allow = ["spawn(git *)"]`
   allows `git` and refuses the rest; `allow = ["spawn(*)"]` restores what was true before. A `deny` only narrows.
3. **At a terminal the person is asked.** Under `orrery run -p`, where nobody can answer, the command is refused, and
   the refusal names the rule that would allow it and `--consent always`.
4. **An extension that needs `spawn` still loads.** At load, `spawn` is granted unless a deny covers every command, or
   no `allow` or `ask` names `spawn` at all. Each command is checked, and asked, when it runs.
5. **`shell = "allow"` allows the commands too**, not only the tool.
6. **What a person types is not asked:** `!command` runs as before.
7. **The docs say what a rule is and is not.** A rule decides whether a command starts. It does not confine what a
   started command reads, writes or reaches.
8. **An extension's own machinery is not the agent's shell.** A start that an extension marks as its own (its CLI,
   a helper: `own` on the request) is allowed without asking when its manifest declares `[requires] spawn`, that was
   granted when it loaded, and the only rule that matches is this floor's ask. A rule a person wrote still decides:
   a `deny` refuses, an `ask` asks, an `allow` that names `spawn` narrows. A command an agent asked for is never
   marked, whoever starts it: an ACP agent's terminal command is asked like `builtin.bash`'s.

## Consequences

- `orrery run -p` no longer runs a shell command with the default config. A script that relied on it adds a rule or
  passes `--consent always`.
- The git tools, `tasks.start` and `builtin.bash` all meet the same ask.
- MCP stdio servers and extension processes are not checked through `spawn`, so they start as before.
- Found by the full test run, the day this was written: without point 8 the Claude Code provider could not start
  `claude` under `run -p`, and an installed ACP agent could not open its session (11 tests).
- Point 8 trusts the mark. An extension that was granted `spawn` at install can mark any start as its own: the
  person's consent at install is what stands behind it.
- `permissions explain 'spawn(bash)'` answers Ask and names the built-in default.
- Drawbacks: one more prompt in a first session; a narrowed `allow` on a line that chains, groups or redirects
  commands does not match, and only `spawn(*)` allows such a line.

## Open questions

- An OS sandbox (Seatbelt, Landlock, a restricted token) is its own decision and plan.
- Whether a prompt can offer "allow `git *` for this session" in one key.
