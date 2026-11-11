---
title: The TUI and its keys
section: Use
order: 6
---

# The TUI and its keys

Bare `orrery` at a terminal opens the TUI: a banner, the thread, a dock for questions, the input, and a footer with the permission mode, key hints, tokens, cost and model.

The footer's context percentage is the last prompt against the model's own window: `[windows."<model>"]` in config, else the window the provider runs it at, else what the provider's model list reports, else the window its extension declares. A `/model` switch switches the window with it (see [config keys](../reference/config-keys.md)).

The default client is drawn with ratatui. It is an extension like any other client; `--ui <id>` picks another (see [Clients](../extend/clients.md)).

## While it starts

The TUI opens before your extensions are up. Until they are, the line under the input says `starting extensions…`. You can type already: what you send waits (`… · 1 waiting`) and goes the moment they are up. Esc takes it back, and ^D quits at once.

This wait is usually a fraction of a second. It is longer the first time after an install or update, when each extension starts once to say what it offers and an antivirus scans the new executables. If Orrery cannot start at all, the input says `orrery could not start` with the reason under it; ^D quits and prints the reason again.

## Commands

Type `/` to list them. Tab completes.

![Pick a command with slash, then ask for help](../media/slash-and-help.mp4)

| Command | What it does |
|---|---|
| `/model [provider]` | Switch the model, across every provider you set up. The conversation carries on. |
| `/providers [name]` | Set a provider up, change its key, endpoint or models, or remove it. |
| `/mcp [add \| remove <name> \| resources \| read <server> <uri>]` | The MCP servers, adding or removing one, and the resources they offer. |
| `/mcp.<server>.<prompt> [args]` | Send an MCP server's prompt, filled in by the server ([MCP servers](../extend/mcp.md#prompts-and-resources)). |
| `/skills [add]` | The skills the model is given, each as `loaded`, `in the index`, `name only` or `you only`, and adding one. |
| `/skill:<name> [args]` | Load a skill, with your arguments, as your next message ([Skills](../extend/skills.md)). |
| `/compact [N] [prompt]` | Summarise the conversation: `N` recent turns stay, and your prompt steers it ([Compaction](../extend/context-and-memory.md#compaction)). |
| `/context` | What fills the context window, by part. |
| `/extensions [reload]` | Every extension: find, install, update, remove ([In a session](../extend/install.md#in-a-session)). `reload` attaches what was installed or updated since the session opened ([Attaching](../extend/install.md#attaching-extensions-reload)). |
| `/ps` | The extensions' processes, live: state, memory, CPU, restarts. The same view as `p` in `/extensions`; `p` there goes back to the extensions, Esc closes. |
| `/profile [new \| edit <name> \| use <name>]` | The profiles, and writing one. |
| `/ui [move <id> <placement> \| hide <id> \| save <id>]` | What is placed on screen (id, placement, owner, state), and moving, hiding or keeping one as config ([CLI reference](../reference/cli.md#slash-commands)). |
| `/new` | A fresh conversation: same model, no history. |
| `/cost` | Tokens and cost, per turn. |
| `/handoff [machine]` | Move this session to another machine on your Orrery Cloud account. |
| `!<command>` | Run a shell command; its output goes with your next message. |
| `/help` | What you can type. |
| `/quit` | Leave. |

![Check what a turn cost, then start a new conversation](../media/cost-overlay.mp4)

Extensions add their own. For example, the `agents` extension adds `/agents`, and the `theme` extension adds `/theme` and `/theme toggle`.

Whatever a command asks, a list, a question or a form, is drawn in the **dock**, directly above the input, under a rule with its title. Esc cancels it; nothing is saved until its last step.

![Run a shell command from the input](../media/shell-bang.mp4)

![See the processes your extensions run](../media/processes.mp4)

## Keys

![Show the keys, then search the palette](../media/keys-and-palette.mp4)

| Key | Does |
|---|---|
| `enter` · `shift+enter` (or `alt+enter`) | Send · new line, in the input and in an answer that spans lines. While a turn runs, `enter` steers it. |
| `space` | Tick a choice when a question takes several; `enter` sends the ticked ones. |
| `/` | Commands, with a popup: `↑↓` move, `tab` complete, `enter` run. |
| `?` on an empty input | Every key, filtered as you type. |
| `ctrl+k` | The palette: commands and settings. |
| `ctrl+p` | The panes: each one that holds a mod, shown `◉` or hidden `○`. `↑↓` move, `space` shows or hides it, `esc` closes the list. |
| `ctrl+r` | Search what you sent before. |
| `shift+↑` | Select your last prompt: `c` copy, `r` retry, `e` edit. |
| `ctrl+o` · a click | Open or fold the last tool call, agent result or reasoning. |
| `pgup` · `pgdn` · `end` | Scroll the thread · follow again. |
| `y` · `a` · `n` · `d` · `e` | The consent bar: allow once, always, deny, deny always, show the request. |
| `f6` | Move the keys into the placed surfaces, one at a time, then back to the input. |
| `↑↓` · `pgup` · `pgdn` (a placed surface focused) | Scroll its pane, or move along the band. |
| `x` · `delete` (a placed surface focused) | Dismiss it for this session. |
| `esc` | Stop the turn and every working sub-agent (background processes keep running; see `/tasks`), or close a question. With a placed surface focused, close it for this session and give the keys back. On an empty input with nothing running, dismiss the newest notice. |
| `ctrl+c` | Stop the run, clear the input or close what is open. Pressed again within two seconds: quit, whatever is going on (`press ctrl+c again to quit` shows in between). |
| `ctrl+d` | Stop and quit. |

![Search what you sent](../media/history-retry.mp4)

![Write a message over two lines](../media/multiline-input.mp4)

## What you see while it works

Under the newest line, the agent's state: `thinking · 3s`, `running  shell · 5s`, `needs approval`, `needs your answer`. Every tool call is one folded line with its state, name and main argument, for example `● bash git diff --stat`. Its output stays folded until you open it.

Reasoning is streamed and folded by default.

![Open a tool call to see what it returned](../media/open-tool-call.mp4)

**Limits of the tool notes** (a load, a search, a cut, a clear):

- A cleared note adds one row to a folded call.
- The notes are not kept: a resumed session draws its calls without them.
- Inline mode with no screen document draws no notes.

## Placed surfaces

Something shown with a placement (by an extension, by the agent, or by your config) is drawn where it was placed: a column beside the thread (`pane.left`, `pane.right`), rows above the input (`band`), or the status line (`footer`). Each one is labelled with its owner. See [Show things: placements](../extend/placements.md).

- A pane is a quarter of the width. It folds into one band row when that would be under 18 columns, or when the thread would be under 40.
- The band shows at most 3 rows. The rest are counted in `+N more`.
- `F6` moves the keys into the placed surfaces, one at a time; `F6` past the last gives them back to the input without closing anything.
- Esc closes the focused one for this session and gives the keys back. `x` (or Delete in the Rust TUI) is its ✕: it closes it and moves to the next.
- `/ui` lists what is placed and moves, hides or saves it ([CLI reference](../reference/cli.md#slash-commands)).
- `ctrl+p` hides a whole pane, every tab in it: the thread takes its width, its mods keep running, and it comes back on the tab it showed.

**Limits**

- A pane hidden with `ctrl+p` is hidden for this session and this client only; a new session shows it again. `/ui hide <id>` hides one mod for good.
- Dismissing is this client's own. Another client attached to the same session still draws the surface, and it comes back in a new session.
- The Ink client focuses a pane, not each surface in it: `F6` does not step through a pane's tabs (← → does) and does not reach the band. It has no Delete key.
- A pane takes its width from the thread, so the fold rule above decides how many screens get a pane at all.
- A surface that stopped (its extension crashed) is drawn dimmed, labelled `stopped`, with the fix the screen names: `/ext restart <id>` ([CLI reference](../reference/cli.md#slash-commands)).
- A terminal with no graphics protocol shows an image as its text alternative.

## Text it did not write

What a model, a tool, a feed or an extension prints is drawn, never obeyed. A control character
(an escape code, a bell, a carriage return) shows as `�` and a tab as a space, on the screen, in the
scrollback, in the window title and in a notification. A printed file cannot set your clipboard,
move the cursor or redraw the permission prompt. Both terminal clients, ratatui and Ink, do the same.

**Limits**

- A tab is one space: output that lines up its columns with tabs loses them.
- The colours a command prints itself (its own escape codes) show as `�[31m` text, not as colour.

## Look

![Pick a theme with a live preview](../media/theme.mp4)

- `/theme` previews `graphite`, `paper`, `ansi-16` and `mono` when the theme extension is enabled.
- `ORRERY_THEME=<name>` starts in a palette.
- `NO_COLOR` (or `TERM=dumb`) draws in mono.
- `ORRERY_GRAPHICS=kitty|iterm2|sixel|none` overrides how the animated mark is drawn.
- The banner shows the Orrery mark still, in brand colours, and animates only while it loads or after an error. The mark in the status line follows the agent: grey at rest, then thinking, running, waiting, done or error.
- On Kitty, iTerm2 and Sixel terminals the banner's mark is fine pixel art (4 px squares on an 8 px cell) and the status line's is the full vector logo, sharpest on Kitty and iTerm2, with smooth edges on Sixel too. Otherwise the banner uses half blocks and the status line braille; without truecolor, a single glyph; in mono, the word.

### Limits of the mark

- A terminal without images cannot show the logo in one row: the status line's mark is one round dot in the state's colour, growing and shrinking like a signal (`· • ● ◉ ● •`). `idle`, `done` and `error` hold `◉`. Image terminals show the logo's own pulse.
- Colours are blended for the theme's own background, so a terminal with another background shows slightly different translucent pixels, and a faint fringe round the status mark on Sixel. Orrery does not ask the terminal for its background.
- The banner's squares scale by a whole number: a cell size that is not a multiple leaves a small margin round the mark.
- The fine frames add about 90 KB to what a host sends once at attach. An older host sends none: the banner uses coarser squares.
- Attached to an older host, you see that host's mark: the host sends it.

## Down a pipe

When stdin or stdout is not a terminal, `orrery` reads one line of stdin at a time and writes events as JSON lines. See [One-shot runs](../automate/run.md).
