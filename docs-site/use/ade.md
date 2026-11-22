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
  without colour, and the header says the word: `●` running or working, `◆` needs you, `✓` done (its turn ended,
  it waits), `■` exited, `◌` its machine is out of reach. How a CLI's state is read is its launcher's `state`
  ([Launchers](../extend/launchers.md)). A remote agent adds `@machine`.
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
| `ctrl+space l` | Layout mode: move, widen, narrow or hide the blocks beside the tab ([Layout](#layout)). |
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
- **Orrery agent**: "Only for Orrery's own agent. Does nothing for the other agents in your tabs." It adds tools, providers,
  MCP servers or skills to Orrery's agent.

An extension that does both is in both groups. Installing asks one consent, drawn by the ADE and never by the
extension: its kind, what it may do, and what it adds to the screen. Writing a view of your own is
[Views](../extend/views.md). A [mod](../extend/mods.md) (a JSON surface, no code) draws in a block
beside the agent too, its feeds read through the node and its rules run by the ADE
([Beside an agent in the ADE](../extend/mods.md#beside-an-agent-in-the-ade)).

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

Writing `[layout]` by hand places the views; Layout mode writes the same keys. Every key is in
[Config keys](../reference/config-keys.md#config-adetoml).

## Layout

`ctrl+space l` outlines the blocks beside the tab; the one that moves is marked `✥`, and the bottom line says where
it is (`Changes: right, 39 columns`) with the moves as buttons.

| Keys | Does |
|---|---|
| `←` `→` `↓` | Move the block to the left, the right, or below. |
| `-` · `=` | Narrower · wider (columns at a side, rows below). |
| `h` | Hide it: written to `[layout] hidden`; Commands' **Show <view>** brings it back. |
| `tab` | The next block. |
| `enter` | Done: writes `[layout]` and `[layout.size]`. |
| `esc` | Undo every move since layout mode opened. |

Done writes to `<workspace>/.orrery/config-ade.toml` when that file already places views, else to
`~/.orrery/config-ade.toml`, keeping the file's comments.

## Machines

A machine is a label on a tab, not a separate place. `ctrl+space m` (or **Machines**) lists this computer and
every `[machines.<name>]`, each with how it is reached, its state (`● connected`, `◌ reconnecting`, `○ offline`),
its agents, and **Open**, **Reconnect** and **Remove**. Its agents sit in the tab bar beside the local ones, marked
`@<name>`, and the key bar shows every machine with its state.

**Add a machine** takes a name and the address you give `ssh` (`me@devbox.example`, or a `Host` from your SSH
config). The ADE runs `ssh <address> orrery --version` with your own SSH setup and stores no password:

- SSH fails: you see SSH's own error and the check to make (`ssh me@devbox.example` in a shell).
- Orrery is not there: you see the OS and the install command it would run; it runs over SSH only after you press
  **Install and connect**.
- Orrery answers: the machine is written to `config-ade.toml` as `[machines.<name>] ssh = "<address>"`, and the ADE
  connects: `ssh <address> orrery node up`, then `ssh <address> orrery node --stdio`, one connection per machine.

**New agent** lists the machines under **Where** (`←` `→`); an offline one cannot be picked. When a connection is
lost the tab stays, with one line that says the agent keeps running there and when the ADE tries again (after 1, 2,
5, 10, then 30 s), and **Retry now**. When it is back, the terminal replays what the machine kept.

**Remove** deletes `[machines.<name>]`. It is refused while that machine has running agents, and names them.

## Limits

- **SSH keys only.** The ADE runs `ssh` with `BatchMode=yes`: no password or passphrase prompt. Load your key in an
  agent (`ssh-add`), and accept a new host key once with `ssh <address>` in a shell.
- **Each connection is three SSH runs** (the version check when adding, `orrery node up`, then `--stdio`): a slow
  handshake is felt three times. A lost connection is retried eight times, then the machine shows offline until
  **Reconnect**.
- **`orrery` must be on the other machine's `PATH`** for a non-interactive SSH session; an install that only adds it
  in a login profile is not found.
- **The install command** is guessed from `uname -sm`; a machine without `uname` is taken for Windows.
- **Launchers are detected on this computer.** On another machine New agent offers every launcher, found or not,
  and asks for the folder there.
- **A machine added by hand** to `config-ade.toml` while the ADE runs is reached the next time it opens.
- **A hidden view stays hidden** (`[layout] hidden`) until **Show <view>** in Commands (`ctrl+space :`), or until
  you take it out of the list by hand. It keeps running while hidden.
- **A workspace file wins.** A `[layout]` in `<workspace>/.orrery/config-ade.toml` is over yours, so Layout mode
  writes there when it has one.
- **A linked view asking for more** (`[requires]` changed on save) waits in its block for **Allow and reload** or
  **Keep the last version**; every later save asks again until you allow it or change it back.
- **`run("agent.send", [agent, text])`** types into that agent's terminal as one paste, then Enter, with no prompt
  of its own: an extension's view can type into any agent tab. It relies on the CLI's bracketed paste.

- **The leader is taken from the agent.** `ctrl+space` reaches the agent only when pressed twice. A terminal that
  does not send `ctrl+space` needs another `[keys] leader`.
- **A tab's state is what the CLI tells**: the bell, OSC progress and notifications, or its hooks, as its launcher
  says. A CLI that tells nothing shows `running`; `needs you` lasts until your next key.
- **Kept output is bounded**: 256 KiB per terminal. After reopening, older output is gone. A restart of the node
  ends every agent; their tabs show as exited.
- **Views cost memory**: each runs in its own sandbox (up to 256 MB). A view that fails shows its error in its own
  block; the tabs keep working.
- **Images, video and web views** draw as empty boxes in a terminal.
- **The window** (`--window`) has no installer, updater or tray yet: it is the same binary, started with a flag.
  It draws the ADE's own screens; extensions' views draw in the terminal only for now.
- **Orrery's own agent** is drawn by the ADE itself, with the same catalog `orrery` draws. A turn that has finished
  stays as it was drawn when it finished, as `orrery`'s scrollback does: a block a later turn updates keeps its
  earlier state there. A harness that declares a full-screen layout keeps every turn live instead. An extension's own model call is one folded block, `<ext> · model`.
- **No colour** (`NO_COLOR`, or a terminal without it): every state keeps its shape and its word.
- **The older ADE** (the desktop app in [ADE](../ade/agent-mode.md)) stays installable at its last version while
  its features come back as extensions.
