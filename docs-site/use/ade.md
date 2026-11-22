---
title: The ADE: agents in tabs
section: Use
order: 6.5
---

# The ADE: agents in tabs

`orrery` runs Orrery's own agent. `orrery --ade` opens the ADE: one app that runs any agent CLI (Claude Code, Codex,
pi, Gemini CLI, Orrery itself, or a command you type) in tabs, with extensions' views beside them. It draws in the
terminal you started it from.

```bash
orrery --ade            # in this terminal
orrery --ade --window   # in a window of its own
```

The agents run in the node (`orrery node`), not in the app: quitting the ADE stops nothing, and opening it again
brings every tab back, on the first agent that needs you.

## The first run

The first screen asks two things: which agent, and which folder. Agents found on this computer come first; the
others are listed with the page that installs them. **Other command…** runs any command. Nothing else is installed
by itself: the same screen offers Changes, a view of the folder's changed files, and installs it only if you pick it.

Each agent comes from a launcher extension ([Launchers](../extend/launchers.md)). Orrery ships one for Claude
Code, Codex, pi, Gemini CLI and Orrery; an agent whose CLI is not on your `PATH` shows its install link instead.

## The screen

- **The title bar:** the Orrery mark, one tab per agent, and three buttons: **New agent**, **Extensions**,
  **Machines**.
- **A tab** shows its number, a status shape, the agent and its folder: `1 ● claude · shop`. The shape reads
  without colour: `●` running, `◆` needs you (the agent rang the bell), `✓` exited. A remote agent adds
  `@machine`.
- **The tab's header** says where the agent runs and its state. Below it, the agent's own terminal, untouched:
  every key goes to it except the leader.
- **The key bar** at the bottom lists the keys that work now.
- **Views** sit in blocks beside the agent (left, right, below) or in tabs of their own. They follow the focused
  tab: another agent, another folder, another machine.

At 80 columns the three buttons fold into `+` and `⋯`, and other tabs shrink to their number and shape. Under 100
columns a side view becomes an inner tab of the agent's tab. At 40 columns the title bar keeps the active tab only.

## Keys

One leader key, `ctrl+space`, then one letter. Every other key belongs to the agent in the tab.

| Keys | Does |
|---|---|
| `ctrl+space t` | New agent. |
| `ctrl+space 1`…`9` | Go to that tab. |
| `ctrl+space n` · `p` | Next tab · previous tab. |
| `ctrl+space w` | Close the tab. A running agent asks first: closing a tab stops its agent. |
| `ctrl+space e` | Extensions. |
| `ctrl+space m` | Machines. |
| `ctrl+space l` | Layout mode: move, widen, narrow or hide the blocks beside the tab. **Not built yet:** it says so; edit `[layout]` by hand meanwhile. |
| `ctrl+space :` | Commands: every action by name, with its key; an extension's commands under its name. |
| `ctrl+space ?` | Every key. |
| `ctrl+space q` | Quit the ADE. The agents keep running. |
| `ctrl+space ctrl+space` | Send `ctrl+space` to the agent. |

The leader is `[keys] leader` in `config-ade.toml`.

## Extensions in the ADE

The Extensions screen (`ctrl+space e`) lists every extension in two groups, the same list `orrery ext browse`
shows:

- **Workspace**: "Works with every agent". It adds views, commands or a launcher to the ADE (Changes, a CI board,
  Claude Code).
- **Orrery agent**: "Only for Orrery's own agent. Does nothing for Claude Code or Codex." It adds tools, providers,
  MCP servers or skills to Orrery's agent.

An extension that does both is in both groups. Installing asks one consent, drawn by the ADE and never by the
extension: its kind, what it may do, and what it adds to the screen. Writing a view of your own is
[Views](../extend/views.md).

## `config-ade.toml`

The ADE's setup is its own file, beside `config.toml`, and the ADE never writes `config.toml`:

- `~/.orrery/config-ade.toml`, yours;
- `<workspace>/.orrery/config-ade.toml`, for one workspace, layered over yours as `config.toml` is
  ([config.toml and layers](config.md)).

```toml
[layout]
right = ["changes:panel"]   # <extension>:<surface>, in order
left  = []
below = []

[layout.size]
right = 39                  # columns

[keys]
leader = "ctrl+space"

[machines.build-box]
ssh = "me@build-box"
```

Writing `[layout]` by hand places the views; Layout mode, once built, writes the same keys. Every key is in
[Config keys](../reference/config-keys.md#config-adetoml).

## Machines

A machine is a label on a tab, not a separate place. `[machines.<name>] ssh = "user@host"` names one; the ADE
reaches its node with your own SSH setup (`ssh <host> orrery node --stdio`) and stores no password. Its agents sit
in the tab bar beside the local ones, marked `@<name>`.

**Not built yet:** reaching a machine over SSH from the ADE. Until then `[machines.<name>]` is read and checked, and the Machines screen lists this computer only.

## Limits

- **The leader is taken from the agent.** `ctrl+space` reaches the agent only when pressed twice. A terminal that
  does not send `ctrl+space` needs another `[keys] leader`.
- **`needs you` is a guess**: it comes from the agent ringing the terminal bell. A CLI that never rings shows
  running.
- **Kept output is bounded**: 256 KiB per terminal. After reopening, older output is gone. A restart of the node
  ends every agent; their tabs show as exited.
- **Views cost memory**: each runs in its own sandbox (up to 256 MB). A view that fails shows its error in its own
  block; the tabs keep working.
- **Images, video and web views** draw as empty boxes in a terminal.
- **The window** (`--window`) has no installer, updater or tray yet: it is the same binary, started with a flag.
  It draws the ADE's own screens; extensions' views draw in the terminal only for now.
- **Orrery's own agent** runs in a tab drawn by its terminal client, as `orrery` draws it; its chat is not yet drawn
  by the ADE itself.
- **No colour** (`NO_COLOR`, or a terminal without it): every state keeps its shape and its word.
- **The older ADE** (the desktop app in [ADE](../ade/agent-mode.md)) stays installable at its last version while
  its features come back as extensions.
