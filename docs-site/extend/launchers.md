---
title: Launchers
section: Extend
order: 18.6
---

# Launchers

The [ADE](../use/ade.md) knows no agent by itself. Every agent its New agent dialog offers comes from an extension
that declares a **launcher**: the command to run, how to tell it is installed, and where to install it. Orrery
ships seven, and anyone can publish another.

| Extension | Launcher | Runs | Installed when |
|---|---|---|---|
| `claude-code` | Claude Code | `claude` | `claude --version` runs |
| `codex` | Codex | `codex` | `codex --version` runs |
| `copilot` | GitHub Copilot | `copilot` | `copilot --version` runs |
| `cursor` | Cursor | `cursor-agent` | `cursor-agent --version` runs |
| `pi` | pi | `pi` | `pi --version` runs |
| `gemini` | Gemini CLI | `gemini` | `gemini --version` runs |
| `orrery` | Orrery | `orrery` (Orrery's own agent) | `orrery --version` runs |

They come with Orrery and are removed like any extension: `orrery remove codex`. Removing one only takes it out
of New agent; the CLI stays installed.

One extension per agent product: `claude-code` and `gemini` also carry a provider, so Orrery's own agent can use
your Claude Code login or the Gemini API. They are listed in both groups, Workspace and Orrery agent, and removing
one removes both its launcher and its provider.

## Write one

A launcher is data, no process:

```toml
[extension]
api     = "orrery-ext/2"
name    = "aider"
version = "0.1.0"
runtime = "none"

[listing]
title       = "Aider"
description = "Run Aider in a tab of the ADE, beside your other agents and their views."

[[provides.launchers]]
id      = "aider"
title   = "Aider"
command = "aider"
args    = []
detect  = ["aider", "--version"]
install = "https://aider.chat/docs/install.html"

[requires]
spawn = ["aider"]
```

| Key | Meaning |
|---|---|
| `id` | The launcher's id, unique within the extension. |
| `title` | What New agent and the tab show. |
| `command` · `args` | What runs in the agent's terminal, in the folder the person picks. `command` is a program on `PATH` or a path inside the package. |
| `detect` | A command run to tell whether the CLI is installed: exit code 0 means it is. Left out, the launcher is taken as installed. |
| `install` | An `https://` page that says how to install it, shown when `detect` fails. Any other address is refused at load. |
| `state` | How the ADE learns what the agent is doing: `bell`, `osc` (the default) or `hooks`. See [State](#state). Any other word is refused at load. |
| `resume` | How the CLI reopens a saved session: arguments added after `args`, `{session}` replaced by the session's id (`["--resume", "{session}"]`). See [Resume](#resume). Without `{session}` in it, it is refused at load. |
| `glyph` | Its icon where a list has no room for its title (the Projects panel): one character, the nearest to its logo, like `"✻"`. Left out, the first letter of `title`. More than one character is refused at load. |
| `color` | The glyph's colour, its brand's, as `#rrggbb` (`"#d97757"`). Left out, the text's colour. Any other form is refused at load. |
| `models` · `model` | The model ids the CLI takes, offered as **Model** in New agent, and the arguments a pick adds after `args`, `{model}` replaced by the id (`["--model", "{model}"]`). See [Model and effort](#model-and-effort). |
| `efforts` · `effort` | The same for the effort levels: **Effort** in New agent, `{effort}` replaced (`["--effort", "{effort}"]`). |

`[requires] spawn` names the program: install shows it in the consent. Several `[[provides.launchers]]` may sit in
one extension (a CLI with two modes, say). A launcher puts the extension in the **Workspace** group: "Works with
every agent".

Try one without publishing: `orrery ext dev ./aider`, then `ctrl+space t` in the ADE ([Views](views.md#link-it-see-it-reload)
has the dev loop).

## State

Each tab shows what its agent is doing: **running** (nothing said more), **working**, **needs you**, **done** (the
reply is finished; it waits for the next prompt) or **exited**. Needs you holds until you type in the tab; then the
last state the agent reported shows again. The launcher's `state` says where the states come from:

| `state` | Read from |
|---|---|
| `bell` | The terminal bell only: a bell is needs you. |
| `osc` (default) | The bell, and the escape sequences many CLIs print: OSC 9;4 progress (`1` or `3` working, `0` done, `2` or `4` needs you), and an OSC 9 or OSC 777 notification (needs you). |
| `hooks` | The bell, and the CLI's own hooks, which run `orrery node notify --state working\|needs-you\|done`. OSC is ignored, so the two never disagree. |

Every program in a terminal gets its terminal's id in `ORRERY_TERMINAL`, and `orrery node notify` reads it, so a
hook needs no id. Outside a node's terminal (the same CLI started by hand) `notify` does nothing.

Claude Code's launcher uses `hooks`: it passes `--settings` with hooks for that run only, which say working on
`UserPromptSubmit` and `PostToolUse`, needs you on a `Notification` for a permission or a question, and done on
`Stop`:

```toml
[[provides.launchers]]
id      = "claude"
title   = "Claude Code"
command = "claude"
args    = ["--settings", '{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"orrery node notify --state done","timeout":5}]}]}}']
state   = "hooks"
```

(Trimmed to one hook here; the shipped one has four.) A client of the node sees the state in `terminal.list` and in
`{"t":"terminal.state","terminal":"t-01","state":"working"}` frames on an attached connection.

## Resume

A saved agent (`[[agents]]` in `config-ade.toml`, brought over from the old ADE by `orrery ade import`) can carry
its CLI's `session`. Opened from New agent, it runs `command`, then `args`, then `resume` with `{session}` replaced:

```toml
[[provides.launchers]]
id      = "claude"
title   = "Claude Code"
command = "claude"
resume  = ["--resume", "{session}"]
```

runs `claude --resume 0b6c1f2e` in the agent's folder. A launcher without `resume`, or an agent without a
`session`, opens the CLI fresh in its folder, and New agent says so. The launchers of Claude Code, Cursor and
GitHub Copilot have it; Copilot's takes the id after `=` (`resume = ["--resume={session}"]`).

## Model and effort

A launcher may list the models and the effort levels its CLI takes. New agent then shows **Model** and **Effort**
(in the terminal, two rows that `m` and `e` change), each starting at **default**: nothing is added, and the CLI
runs on its own default. A pick adds its arguments after `args` and before a saved agent's `resume`:

```toml
[[provides.launchers]]
id      = "claude"
title   = "Claude Code"
command = "claude"
models  = ["fable", "opus", "sonnet", "haiku"]
model   = ["--model", "{model}"]
efforts = ["low", "medium", "high", "xhigh", "max"]
effort  = ["--effort", "{effort}"]
```

Picking `opus` and `high` runs `claude --model opus --effort high`. `{model}` and `{effort}` are replaced inside an
argument too: Codex's `effort = ["--config", "model_reasoning_effort={effort}"]`.

Refused at load, each with its fix: `models` without `model` (or the reverse), likewise `efforts` and `effort`;
`model` without `{model}`, `effort` without `{effort}`; an empty id, one with a space or a leading `-`, the same id
twice, or more than 40 ids in a list.

| Launcher | Model | Effort |
|---|---|---|
| Claude Code | `fable` `opus` `sonnet` `haiku` | `low` to `max` |
| Codex | the GPT-5.6 tiers and pinned versions | `low` to `xhigh` |
| Cursor · GitHub Copilot · Gemini CLI | the ids the old ADE offered | none |
| pi | none: yours are whatever your keys unlock | `off` to `max` (`--thinking`) |
| Orrery | none: they are the providers you set up | `off` to `high` (`--reasoning`) |

## What New agent lists

1. The launchers whose `detect` succeeds, by title.
2. The launchers whose `detect` fails, each with its `install` link.
3. **Other command…**, which runs any command, with no extension.

A launcher never opens a terminal by itself: the person picks it in New agent, or opens an agent they saved
(Resume or Run in the Projects panel), and that is the consent.

## Limits

- **Cursor and GitHub Copilot report no state of their own.** Their launchers set no `hooks`, so the ADE reads
  what their terminal says (`osc`): "needs you" shows only when the CLI rings or sets its title. Their `resume`
  arguments are the ones the CLIs document; neither CLI was installed where the launchers were written, so a
  resume that opens fresh is the CLI refusing the id, not the launcher.
- **`detect` runs a process** on each opening of New agent, once per launcher, and gets 2 seconds. A slow CLI may
  show as not installed.
- **`glyph` and `color` need the Orrery release that has them**: an older one refuses the manifest for an unknown
  key. The icon is a character in the terminal and in the window; a terminal without colour shows it in the text's
  colour, and one with 256 colours or fewer in the theme's nearest accent (orange as amber). Pick a character
  most fonts have, and not one the ADE draws as a status (`●` `◆` `✓` `■` `◌`): that mark would take your colour.
- **`models`, `model`, `efforts` and `effort` need the Orrery release that has them**: an older one refuses the
  manifest for an unknown key, as for `glyph`.
- **The lists are fixed when the launcher is written.** A model the CLI gains later is not offered until the
  launcher is updated, and one your account or plan cannot run fails in the CLI, not in New agent. There is no free
  text: run it with **Other command…** (`claude --model my-model`). Codex, GitHub Copilot, Gemini CLI and pi were not
  installed where theirs were written: their flags and ids come from the old ADE, not from the CLIs themselves.
- **An effort is offered for every model**, though a model may take fewer levels (Claude's Haiku takes none): the CLI
  says so when it starts.
- **Nothing is saved.** A saved agent (`[[agents]]`) keeps no model or effort: reopened, it runs as its CLI resumes
  it, unless you pick again.
- **Orrery's own agent on this computer** offers no model and no effort: it is drawn natively, not run with
  arguments. Its effort is `[providers.<name>] reasoning`; on another machine it is offered.
- **A wrong `command`** shows as not installed, with its `install` link: nothing says the name is misspelt.
- **On Windows**, a bare name in `detect` and `command` is looked up on `PATH` with `PATHEXT`, so npm's
  `claude.cmd` is found as `claude`.
- **States are what the CLI says.** A CLI that never rings, prints no OSC and has no hooks shows running; one that
  never clears its OSC progress stays working.
- **A session resumes only while the CLI still has it.** Claude Code keeps its own sessions; one it has lost opens
  as the CLI decides, usually fresh. `{session}` is replaced as a whole argument's text, never split, so an id
  holds no shell quoting.
- **A BEL that ends an escape sequence** (a title change) is not a bell; an OSC sequence over 1 KiB is read as far
  as 1 KiB.
- **Hooks run the node's own `orrery`.** The node puts its own folder first on the `PATH` of every terminal it
  starts, so `orrery node notify` is the program that hosts the terminal, whatever other `orrery` the machine
  holds (an old `cargo install`, an earlier release). A CLI that rebuilds its `PATH` before it runs a hook would
  find another one: an `orrery` without `node notify` fails the hook with exit code 2, which Claude Code reads
  as "block this prompt" on `UserPromptSubmit` and "keep going" on `Stop`. Remove or update that copy.
- **Hooks passed with `--settings` add to your own Claude Code hooks**; they do not replace them.
- **On Windows**, `claude.cmd` passes the settings through `cmd.exe`, so a launcher's JSON must hold no `|`, `&`,
  `<`, `>` or `^`.
- **On another machine** `detect` is not run: New agent offers every launcher there, found or not.
