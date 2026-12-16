# 0187 · A session's programs know their session and their node; a machine has a default node

**Status.** accepted
**Date.** 2026-12-16
**Amends.** the node (`orrery node …`): today one per machine, reached as "this machine's node". `ORRERY_TERMINAL` stays.


## Context

A program a session starts gets `ORRERY_TERMINAL`, its terminal's id, which `orrery node notify` reads. Nothing
tells it its session. A machine runs one node, so no command says which. An agent that asks the app to do
something (decision 0188) must say from which session, whether Orrery started it or the person typed its name in a
shell session.

## Decision

1. **`ORRERY_SESSION`** is set in every terminal a session starts: the session's id. Child processes inherit it,
   so an agent typed by hand in a shell session has it too.
2. **A node has an id**, and **`ORRERY_NODE_ID`** is set beside `ORRERY_SESSION`: the node that started the
   terminal.
3. **A machine may run more than one node.** One is the default: the first started, until
   `orrery node default <id>` names another. The default is a key in `config.toml`; the command writes that key and
   writing it by hand does the same (decision 0003). `orrery node default` prints it and `orrery node list` marks it.
4. **Which node a command reaches**, most specific first: `--node <id>`, then `ORRERY_NODE_ID`, then the default.
5. **Which session**: `--session <id>`, then `ORRERY_SESSION`. An action that needs one and finds none is refused
   with both ways to give it.
6. **Nothing falls back silently.** A default node that is not running, an id of a node that is gone, or a node
   that does not hold the session named: each is refused with the fix.
7. **The ids choose the target; they prove nothing.** Any program in the terminal can read or change them, so the
   node checks permission itself (decision 0188).

## Consequences

- `reference/environment.md` gains the two variables, `reference/cli.md` the commands, `reference/config-keys.md`
  the key.
- A terminal that outlives its node keeps a stale `ORRERY_NODE_ID`: its calls fail with the fix until it restarts.
- Outside Orrery both variables are absent: commands that need a session ask for `--session`.
- Several nodes on one machine is new work in the node (its files, its port, its record of who started it), not
  only a variable.

## Open questions

- What a node's id is made from (stable across restarts), and where two nodes of one home keep their state.
