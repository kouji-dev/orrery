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

**On the desktop**, [the desktop app](desktop.md) (`orrery-desktop`) is this ADE drawn for a window: proportional
type, icons, panes you drag, menus, system notifications (`[notifications]`), a dark, light or system theme
(**Settings → Appearance**, `[look] theme`) and its own updates. Same node, agents, extensions and
`config-ade.toml`: an agent started in one shows in the other. The views it adds to the old ADE's features are on
[The ADE's own extensions](ade-extensions.md), [Cost](cost.md) and [Backlog](backlog.md).

## The first run

The first screen asks two things: which agent, and which folder. Agents found on this computer come first; the
others are listed with the page that installs them. **Other command…** runs any command. Nothing else is installed
by itself: the same screen has **Browse extensions**, where a view such as Changes is installed only if you pick it.

Each agent comes from a launcher extension ([Launchers](../extend/launchers.md)). Orrery ships one for Claude
Code, Codex, Cursor, GitHub Copilot, pi, Gemini CLI and Orrery; an agent whose CLI is not on your `PATH` shows its install link instead.

## Coming from the old ADE

The first time `orrery --ade` starts on a computer where the old ADE kept its data, it asks one question before
anything else: **Bring over your projects and agents?**, with how many it found and which agents it leaves behind
because their folder is gone. **Bring them over** (`enter`) writes them into your `config-ade.toml` as
`[[projects]]` and `[[agents]]` and says what came: `✓ 22 projects and 67 agents brought over; the Projects panel
lists them`. **Not now** (`esc`) records the no. Either way `[migration] old-ade` is set and it never asks again;
`orrery ade import` does the same from a shell ([CLI](../reference/cli.md)).

What comes over: each project's name and folder, and each agent's name, project, CLI, folder, branch and Claude
Code session. Tickets, comments, models, efforts and the old ADE's own extensions stay behind.

The **Projects** panel comes with Orrery, on the left: each project with its agents. It is there from the start,
even before an import (empty, it says how to import); hide it with its **✕** like any view. Enter on an agent opens
**New agent** filled in with it: its CLI picked, its folder set, and one line saying what Start does:

- **resumes its session**: its launcher can resume ([Launchers](../extend/launchers.md), `resume`) and it has a
  session; Claude Code's can.
- **opens fresh: <CLI> cannot resume**: its launcher has no `resume`; it starts new in its folder.
- **<folder> is gone** or **<CLI> has no launcher on this computer**: says what to do, and Start is refused.

Nothing opens until you press Start.

### Limits

- **Only where the old ADE kept its data:** `%APPDATA%\com.kouji.orrery` (Windows), `~/Library/Application
  Support/com.kouji.orrery` (macOS), `~/.local/share/com.kouji.orrery` (Linux). Anywhere else:
  `orrery ade import --from <file>`.
- **Read-only, never moved:** the old ADE keeps working. What it had not written yet when you import is not seen;
  run `orrery ade import` again later, it adds what is new and keeps what is there.
- **A session resumes only while the CLI still has it**; one it has dropped opens as the CLI says, usually fresh.
- **An agent whose CLI has no launcher installed** is listed and cannot be opened until its launcher is.
- **Names are made unique** at import (`-2`); renaming one by hand is safe, the next import adds the old name again.
- **Nothing syncs back**, and nothing comes by itself: a project or agent made in the old ADE later needs another
  `orrery ade import`.
- **The ADE reads `[[projects]]` and `[[agents]]` at start and after an import**; one written by hand while it runs
  shows the next time it opens.
- **The question needs the harness beside the ADE** (`orrery`): an older one without `ade import` asks nothing.

## The screen

- **The title bar:** the wordmark `◉rrery` (the mark is its O), a `beta` badge and the version (`v0.5.0`), then
  one tab per agent, and three buttons: **New agent**, **Extensions**, **Machines**. The version is the ADE's
  own; it gives way first when the tabs need the room. With no colour the badge reads `[beta]`.
- **A tab** is a box one row tall, as the buttons are: a thin line over it and one at its right, a blank apart
  from the next tab. The shown tab's lines are in the accent, on the accent's tint, its name bold in the accent;
  the others' lines are dim. The lines over the tabs take the first row of the screen, above the title bar.
  Without colour the lines stay and the shown tab's name is bold.
- **A tab** shows its number, a status shape, the agent and its folder: `1 ● claude · shop`. The shape reads
  without colour, and the header says the word: `●` running or working, `◆` needs you, `✓` done (its turn ended,
  it waits), `■` exited, `◌` its machine is out of reach. How a CLI's state is read is its launcher's `state`
  ([Launchers](../extend/launchers.md)). A remote agent adds `@machine`. A view or a file opened from an extension
  (Changes, Files) gets a tab of its own too.
- **Click a tab** to show it; **click its `✕`** to close it. Closing an agent's tab stops the agent. One that is working, that needs
  you, or whose CLI reports no state (shown `running`) asks first, as `ctrl+space w` does; an idle or finished one
  closes at once. A view's or a file's tab closes at once.
- **The tab's header** says where the agent runs and its state. Below it, the agent's own terminal, untouched:
  every key goes to it except the leader.
- **The key bar** at the bottom lists the keys that work now.
- **Views** sit in blocks beside the agent (left, right, below) or in tabs of their own. They follow the focused
  tab: another agent, another folder, another machine.
- **A pane shows one view at a time.** When two extensions put a view in the same pane, the pane's header lists
  both names as tabs, the shown one in bold: click a name, or `ctrl+space ]` and `ctrl+space [`.
- **An extension can add a line over the key bar** (Performance does), and open a **popup** over the workspace,
  which dims behind it: `esc` or a click outside closes it.
- **What has the keys shows in the accent**: the rule under the agent's header when the agent has them, or a view's
  edge and title. Click a view to give it the keys, click the agent to give them back. Closing a screen (New agent,
  Extensions…) gives them back to the agent.

Under 100 columns the three buttons fold into `+` and `⋯`, the version goes, other tabs shrink to their number and
shape, and a side view becomes an inner tab of the agent's tab. Under 60 columns the title bar keeps the mark `◉`
alone (no wordmark, no badge) and drops `⋯` and every `✕`: the shown tab keeps its name, the others their number and shape.
Every tab carries its name and `✕` while they all fit; when they do not, the others shrink to their number and shape
and only the shown tab has its `✕` (click a tab, then its `✕`).

## Keys

One leader key, `ctrl+space` by default ([`keys.leader`](../reference/config-keys.md#config-adetoml)), then one
letter. The key bar prints the leader you set. Every other key belongs to the agent in the tab.

| Keys | Does |
|---|---|
| `ctrl+space t` | New agent. |
| `ctrl+space 1`…`9` | Go to that tab. |
| `ctrl+space n` · `p` | Next tab · previous tab. |
| `ctrl+space w` | Close the tab. A working agent, or one whose state is not known, asks first: closing a tab stops its agent. |
| `ctrl+space e` | Extensions: `↑` `↓` choose, `tab` · `shift+tab` the next · previous filter (All, Workspace, Orrery agent, Installed), `i` install or update, `r` read the list again, `esc` close. |
| `ctrl+space m` | Machines. |
| `ctrl+space ]` · `[` | Next view · previous view of a pane that holds several: the pane whose view has the keys, else the first that holds several (right, left, below). |
| `ctrl+space g` | Show or hide the views, an extension's line over the key bar included. |
| `ctrl+space l` | Layout mode: move, widen, narrow or hide the blocks beside the tab ([Layout](#layout)). |
| `ctrl+space :` | Commands: every action by name, with its key; an extension's commands under its name. |
| `ctrl+space ?` | Every key. |
| `ctrl+space q` | Quit the ADE. The agents keep running; on that screen `s` stops every agent, then quits. |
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
| `h` | Hide it: written to `[layout] hidden`; Commands' **Show <view>** brings it back, `ctrl+space g` all of them. |
| `tab` | The next block. |
| `enter` | Done: writes `[layout]` and `[layout.size]`. |
| `esc` | Undo every move since layout mode opened. |

Done writes to `<workspace>/.orrery/config-ade.toml` when that file already places views, else to
`~/.orrery/config-ade.toml`, keeping the file's comments.

## Machines

A machine is a label on a tab, not a separate place. `ctrl+space m` (or **Machines**) lists this computer and
every other machine, each with how it is reached (`local`, `ssh <address>`, `relay <the relay's name>`), its state
(`● connected`, `◌ reconnecting`, `○ offline`), its agents, and **Open**, **Reconnect** and **Remove**. Its agents sit
in the tab bar beside the local ones, marked `@<name>`, and the key bar shows every machine with its state. An
agent started on a machine by anyone (another ADE there, a person) shows here as a tab: agents live on the
machine, not in the ADE.

**Two ways to reach a machine, one per machine:**

| | SSH | The relay |
|---|---|---|
| Use it when | the machine's agents need not be seen anywhere else | its agents are to be seen in every ADE you sign in, the web and the phone |
| You do | **Add a machine** here, or `orrery machine add <name> <address>` | on that machine: `orrery node join <relay>`, once; here: `orrery login <relay>`, once |
| It needs | an SSH server there that takes your key | a relay you can both reach; nothing open on the machine |
| Who sees the traffic | the two computers | the relay can read it |

A machine joined to a relay is not added over SSH: Add a machine and `orrery machine add` ask it, and refuse with
the reason and the two ways out (sign in here to see it listed, or `orrery node leave` there to use SSH). A machine
that is in both lists anyway (it joined after you added it) is shown once, as relayed; its SSH entry is marked
`unused`, with the command that removes it.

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

**Remove** deletes `[machines.<name>]`. It is refused while that machine has running agents, and names them. A
relayed machine has no Remove here: it is the relay's (`orrery node leave` on that machine takes it off).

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
- **The tabs' top line costs one row.** A terminal cannot draw a line on a row that holds text, so the lines over
  the tabs take the first row of the screen, with no tab or with many. They are block characters (`▁`, `▕`): a
  font without them shows its own stand-in.
- **Which view a pane shows is not kept.** Each time the ADE opens, a pane shows its first view in the layout's
  order. Layout mode shows every view of a pane, stacked, so each can be moved. Under 100 columns the views are
  inner tabs of the agent's tab and `ctrl+space ]` `[` do nothing visible.
- **An agent's output reaches its terminal once a frame** (every 16 ms), not chunk by chunk: what you type is
  echoed up to a frame later. Written chunk by chunk, a long stream of output (a build's log, a model's answer)
  made the ADE hold about a gigabyte more each second it lasted, and drew one to four frames a second.
- **What the ADE itself costs** (a debug build, one agent): about 35 MB with no view, 5 to 8 MB more for a JSX
  view and about 20 MB for a Rust view. It stayed near 45 MB through 240,000 lines of agent output. Many agents
  and many hours together are not measured.
- **A screen takes the keys from a view**: when a view opens New agent (enter in Projects), the screen has them,
  and they go back to the agent when it closes, not to the view.
- **After the leader the key bar lists every key on one row**, in short words and without the machines; under
  about 115 columns its end is cut (`ctrl+space ?` lists them all).
- **Extensions:** one in both groups is listed in each, and its consent says both groups' sentences; a group's
  filter shows that group alone. Update reinstalls the extension. A list without groups shows its extensions
  under Other.
- **Relayed machines:** the list is read when the ADE starts, when Machines opens and every 30 seconds while it
  is open, so a machine that joins shows up to 30 seconds late. Without a sign-in, or with an `orrery` built
  without the relay, only SSH machines are listed, with no message. This computer is never listed through the
  relay. A relayed machine next to you still goes through the relay.
- **Not checked across two real computers**: both routes are proved from this computer to Linux containers set up
  as separate machines (`conpty/ade_machines.py`), not to a Mac, and not over a real network or firewall.
- **A popup closes** when a screen or Layout mode opens; while it is open, clicks outside it only close it. One
  popup at a time. Under 40 columns or 8 rows it does not open. In a window (`--window`) nothing dims
  behind it.
- **An extension's line costs a row** of the agent's terminal each, and cannot be moved.
- **A hidden view stays hidden** (`[layout] hidden`) until **Show <view>** in Commands (`ctrl+space :`), until
  `ctrl+space g` (which shows every hidden view again and empties the list), or until you take it out of the list
  by hand. It keeps running while hidden.
- **A workspace file wins.** A `[layout]` in `<workspace>/.orrery/config-ade.toml` is over yours, so Layout mode
  writes there when it has one.
- **A linked view asking for more** (`[requires]` changed on save) waits in its block for **Allow and reload** or
  **Keep the last version**; every later save asks again until you allow it or change it back.
- **`run("agent.send", [agent, text])`** types into that agent's terminal as one paste, then Enter, with no prompt
  of its own: an extension's view can type into any agent tab. It relies on the CLI's bracketed paste.

- **In a terminal, the ADE types for you.** It sends each key to the agent as xterm does (arrows, ctrl and alt
  combinations, F1 to F12), following the agent's bracketed paste and application cursor modes. A key xterm sends
  differently in another mode reaches the agent in xterm's normal form. In a window (`--window`) the agent's
  terminal takes the keys itself.
- **The mouse on the agent is the agent's.** When its CLI reads the mouse (Claude Code does), a click, a drag, the
  wheel and the pointer's moves reach it at the cell under the pointer, in the encoding it asked for: its own
  buttons and folds work. A CLI that does not read the mouse gets nothing but the wheel, which scrolls back. The
  ADE knows what a CLI asked for from what it printed since the ADE attached; a mode set in a sequence cut
  between two reads is missed until it is set again.
- **Faint text is grey.** What a CLI prints as faint (a placeholder, a hint) is drawn in the muted grey when its
  colour is the default or white; faint text in another colour keeps that colour at full strength.
- **No colour, no accent.** With `NO_COLOR`, a view that has the keys shows a bold title; no bold title means the
  agent has them.
- **True colour draws the ADE's own theme.** In a true-colour terminal (`COLORTERM=truecolor`, Windows Terminal,
  and on Windows any console that says nothing about its colours: one opened from a shortcut says nothing)
  the ADE paints its graphite page, ink and accents itself, whatever your terminal's theme. Muted and dim text
  are the design's two greys; the lighter secondary grey (a description, an inactive tab's name) is drawn as the
  muted one: a terminal gets two greys under the ink, not three. An agent's own ANSI colours take that palette
  too; what it draws in RGB stays as it is, except a neutral grey, which reads as muted text.
  A primary button shows as a tint while the pointer is on it.
- **Fewer colours use your terminal's theme.** With 256 or 16 colours the bars, chips and accents are your
  terminal's own grays and ANSI colours; `NO_COLOR` draws none. To keep your terminal's theme in a true-colour
  terminal (a light one, say), start the ADE with `NSH_TUI_COLORS=256`
  ([environment](../reference/environment.md)). Outside Windows a terminal that sets neither `COLORTERM` nor a
  `256color` `TERM` gets 16 colours; a Windows console older than Windows 10 1703 cannot draw true colour and
  needs `NSH_TUI_COLORS=16`.
- **The leader is taken from the agent.** `ctrl+space` reaches the agent only when pressed twice. A terminal that
  does not send `ctrl+space` needs another `[keys] leader`.
- **A tab's state is what the CLI tells**: the bell, OSC progress and notifications, or its hooks, as its launcher
  says. A CLI that tells nothing shows `running`; `needs you` lasts until your next key.
- **Kept output is bounded**: 256 KiB per terminal. After reopening, older output is gone. A restart of the node
  ends every agent; their tabs show as exited.
- **Views cost memory**: each runs in its own sandbox (up to 256 MB). A view that fails shows its error in its own
  block; the tabs keep working.
- **Images, video and web views** draw as empty boxes in a terminal.
- **The window** (`--window`) is the same program started with a flag: what differs there (the tray, updates,
  what a popup does not dim) is on [The ADE in a window](ade-window.md).
- **Orrery's own agent** is drawn by the ADE itself, with the same catalog `orrery` draws. A turn that has finished
  stays as it was drawn when it finished, as `orrery`'s scrollback does: a block a later turn updates keeps its
  earlier state there. A harness that declares a full-screen layout keeps every turn live instead. An extension's own model call is one folded block, `<ext> · model`.
- **No colour** (`NO_COLOR`, or a terminal without it): every state keeps its shape and its word, buttons show as
  `[Start]`, and a panel is framed instead of shaded.
- **One palette.** The ADE draws Orrery's Graphite colours (its own backgrounds for the bars, panels and buttons),
  whatever your terminal's theme. A light terminal theme still gets the dark bars.
- **A tab's `✕` needs a mouse**: a terminal that sends no clicks closes tabs with `ctrl+space w` only. Under 60 columns
  no tab has a `✕`.
- **The older ADE** (the desktop app in [ADE](../ade/agent-mode.md)) stays installable at its last version while
  its features come back as extensions.
