# 0146 · The ADE's shell: tabs, layout, keys, machines, `config-ade.toml`

**Status.** accepted · 2026-11-22 (the user, in session, from the screens in `design/ade-terminal/`)
**Date.** 2026-11-22
**Amends.** invariant [12](../vision.md) (chrome is the host's: the blocks beside a tab are the person's); decision
[0003](0003-config-is-the-setup.md) (the ADE has its own file, under the same rules)

## Context

- The screens were drawn in `design/ade-terminal/ade-terminal.dc.html`: a title bar with tabs and three buttons, a
  header per tab, a key bar, panels for dialogs, views beside the agent.
- Invariant 12 keeps the chrome the host's so nothing fakes a prompt or reads the input. Views (decision 0142) sit
  beside an agent's tab, in blocks the person chooses.

## Decision

1. **The shell is the host's:** the title bar, the tab bar, the tab's header, the key bar, dialogs, the permission
   and secret prompts, and the agent's terminal. **The blocks beside a tab are the person's**, filled by views as
   the layout says. Invariant 12 is amended to say so.
2. **The ADE's setup is `config-ade.toml`**, beside `config.toml`: `~/.orrery/config-ade.toml` for the person,
   `<workspace>/.orrery/config-ade.toml` for a workspace, layered as `config.toml` is (decision 0003). The
   harness's `config.toml` is never written by the ADE. The layout is in it:

   ```toml
   [layout]
   right = ["changes:panel"]   # <extension>:<surface>, in order
   left  = []
   below = []

   [layout.size]
   right = 39                  # columns
   ```
   Layout mode in the app writes these keys; writing them by hand does the same.
3. **Keys.** One leader key, `ctrl+space` by default (`[keys] leader`), then one letter: `t` new agent, `1`–`9`
   a tab, `n`/`p` next and previous, `w` close, `e` extensions, `m` machines, `l` layout, `:` commands, `?` keys,
   `q` quit. Pressing the leader twice sends it to the agent. Every button on screen has a key.
4. **Tabs.** Closing a tab stops its agent, after asking when it is running. Quitting the app stops nothing.
   Under 100 columns a side view becomes an inner tab of the agent's tab.
5. **Machines.** `[machines.<name>] ssh = "user@host"`, in `config-ade.toml`. The app reaches a machine's node over SSH, using the
   person's own SSH config and keys (`ssh <host> orrery node --stdio`); Orrery stores no password. The relay stays
   the route for a machine with no open port.
6. **Commands.** `orrery` runs the harness, as today. `orrery --ade` opens the ADE in this terminal;
   `orrery --ade --window` in a window. In the ADE, the harness is an agent like any other (New agent → Orrery).

## Consequences

- `vision.md` §4 invariant 12 gets its "Amended by 0146" note.
- `reference/config-keys.md` gains a `config-ade.toml` section: `[layout]`, `[keys]`, `[machines.<name>]`.

**Limits.**
- `ctrl+space` is taken from the agent unless pressed twice; a terminal that does not send it needs another leader.
- SSH needs `orrery` installed on the other machine; the app offers to install it and asks first.

## Open questions

- Whether worktrees belong in the New agent dialog or in an extension (drawn as an extension).
