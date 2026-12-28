---
title: Orrery in Zed and JetBrains
section: Use
order: 8
---

# Orrery in Zed and JetBrains

`orrery acp` serves the [Agent Client Protocol](https://agentclientprotocol.com) (ACP v1) to an editor. The editor starts it, sends your messages, and draws what Orrery says and does in its own agent panel. Your providers, rules, extensions and sessions are the ones `orrery` uses in a terminal.

## Set it up

Set up a provider first: run `orrery` in a terminal and pick a provider and a model. The editor has no setup screen of its own for Orrery.

**Zed.** In `settings.json`:

```json
{
  "agent_servers": {
    "Orrery": { "type": "custom", "command": "orrery", "args": ["acp"] }
  }
}
```

Then open the agent panel, press **+** and pick Orrery under External Agents. Zed keeps the model you pick in the entry (`default_config_options`). A dev build takes its own home: add `"env": { "ORRERY_HOME": "<folder>" }`.

With no provider set up yet, Zed offers **Set up Orrery**: it runs `orrery` in Zed's terminal, where you pick a provider and a model.

**JetBrains IDEs.** In the AI Assistant's agent settings, add a custom agent with the command `orrery` and the argument `acp`.

## What you see

| In Orrery | In the editor |
|---|---|
| The answer and the reasoning | The agent's message and its thinking |
| A tool call | A tool card with its title (`read src/lib.rs`), its kind, its file and its result |
| An edit | A diff of the lines the edit changed |
| A consent prompt | The editor's permission prompt: Allow once, Allow always, Refuse, Refuse always |
| The task list | The editor's plan |
| A surface in the thread | Its text form |
| Esc | The editor's stop button (`session/cancel`) |
| An answer cut off at the model's output limit, or one the model declined | The turn ends `max_tokens` or `refusal`, with what was said kept |
| A turn's tokens and cost | `usage_update` |

A thread you open again later (`session/load`) replays from Orrery's session store, so the editor shows the whole conversation. The editor's thread list (`session/list`) shows the folder's stored threads, newest first, each titled by its first message.

## The model picker

The editor's model picker lists every model your set-up providers serve, as `/model` does, with the one in use selected. Picking one (`session/set_config_option`) switches the thread from its next message, and saves the choice as `/model` does: `[providers] default` and the provider's `model` in `~/.orrery/config.toml`.

## The mode picker: asking or not

Beside the model, the editor shows **Mode**, Orrery's consent mode for the thread:

| Mode | What happens to a step your rules mark `ask` | `consent` |
|---|---|---|
| Ask permission first | It is asked in the editor, on the call's card | `once` |
| Bypass permissions | It runs without asking. A command your rules do not name is refused when they name others | `always` |
| Refuse instead of asking | It is refused without asking | `never` |

`allow` and `deny` rules answer as they always do, in every mode: a `deny` rule still refuses under Bypass permissions. Picking a mode switches the running thread from its next step and saves it as the `consent` key in `~/.orrery/config.toml`, so `orrery` in a terminal starts in that mode too. A managed config that caps `consent` refuses a mode above the cap, saying so.

## Commands

The editor's `/` menu is the harness's, as the terminal lists it:

| Command | In the editor |
|---|---|
| `/model` | A form listing every model; picking one switches the thread, as the model menu does |
| `/providers` | A form: the provider (the installed provider extensions), its API key (the key itself or a `$VARIABLE`), its model. Saved by `orrery providers add … --use`, the key on its stdin: it never enters the chat |
| `/providers add <kind> [key=value…]`, `/providers set <id> <key> <value>` | The same, typed; a key typed here must be a `$VARIABLE` |
| `/extensions` | A form to tick the extensions to install, then a second one with what each asks for (all ticked; untick to leave one out). A card per extension shows where it is; the thread then says what was installed and, for each that failed, why |
| `/extensions install <id> [<id>…]`, `enable <id>`, `disable <id>` | The same, typed. In an editor without forms, `/extensions` lists what is installed and what can be |
| `/<skill>` | The skill, by its name (`/readme-summary`) |

MCP prompts (`/mcp.<server>.<prompt>`), extensions' commands and an ACP agent's own commands are offered too, when the thread has them. A command that changes something without asking the model ends the message about a second after Orrery takes it.

## The Extensions menu

Beside the model and the mode, **Extensions** lists what is installed (`✓ Name`) and, after it, what the extensions list has to install (`Install Name`). Picking an `Install` entry installs it; picking an installed one says what it is. Typing filters the list. A new thread uses what was installed, without restarting the editor's agent.

## Rules and consent

- Tools run in Orrery, under Orrery's policy. Your `[permissions]` rules answer first; a call an `ask` rule matches is asked in the editor, on the call's own card (`write docs/notes.md`), with the rule's reason as its text.
- The MCP servers the editor sends with a new thread are added to that session, at the workspace layer, so the folder's trust decides.
- The session is in the folder the editor names (`cwd`), with its `.orrery/` folder for sessions. No worktree is made.

## Limits

- **Text only for Orrery's own UI.** Panes, the band, the footer, hidden surfaces and lines attached under a tool or a message are not sent. A surface in the thread arrives as its text form, in a paragraph of its own, a mod placed `inline` included: once, and again only when its text changes; a reopened thread does not replay it. A mod's rules and `prompt.stage` still run, but nothing it draws elsewhere reaches the editor.
- **`/mods:create` runs as a turn** in the editor (the `create-mod` skill); the mod it writes shows in a terminal; in the editor only as text, and only when it is placed `inline`.
- **Consent can be asked twice over:** Orrery's rules decide first, then the editor asks for what is left.
- **Screens with no form are not offered:** `/tasks`, `/ps`, `/context` and the rest of Orrery's screens. `/model`, `/providers` and `/extensions` are, as forms.
- **Installs are the terminal's `/extensions` batch:** each extension is fetched and verified first, one consent covers them all, and one that fails never stops the others. Remove one with `orrery remove <id>`.
- **An editor without forms cannot install:** nobody can be asked the consent, so each fails with `orrery install <id>` as its fix.
- **Only a folder or zip in `[registry] extensionSources` and a `github:` release zip install here;** any other source fails with `orrery install <id>` as its fix.
- **A fix may name a terminal key** (`r reads it again`): the text is the terminal's own.
- **Forms need an editor that draws them** (`elicitation`, as Zed does). Without, the typed forms of the commands work.
- **A key typed into a form is shown as typed** (ACP forms have no password field) and saved in your user config; a `$VARIABLE` keeps it out of every file.
- **A new thread takes as long as `orrery` takes to start** (its extensions start for the session), plus the model list.
- **The thread list** shows the newest 50 threads of the folder, with no paging.
- **Stop with nothing running yet** ends the message as cancelled; a model run that starts more than a second after a command is not that command's answer.
- **A permission card waits 60 seconds.** Unanswered, Orrery refuses the call, withdraws the card and tells the model not to retry until you ask; an editor that ignores the withdrawal leaves the card on screen, answering nothing.
- **The Extensions menu is one list,** installed first: Zed sorts a filtered list by match, and groups would repeat their headers.
- **Modes are a config option,** not ACP's older `session/set_mode`, which is refused. A prompt already on screen is not answered by a mode picked after it.
- **The model list** asks each provider, up to 4 seconds each, when a thread opens; one that does not answer in time lists only the model in use and the ones saved by hand.
- **One workspace per process.** Each editor window starts its own `orrery acp`.
- **ACP v1 only.** An editor that asks for another version is answered with v1. The older `session/set_model` is not offered: the picker uses `session/set_config_option`.
- **Checked:** the [ACP test kit](https://github.com/agentclientprotocol/acp-tck) passes (v1), and Zed 1.27 runs it by hand.
- **Not read:** the editor's unsaved buffers. Orrery reads files from disk.
- **A configuration file that does not parse** stops `orrery acp` before it answers; the editor shows that the agent exited. Run `orrery` in a terminal to see the error.
- **At a terminal**, `orrery acp` refuses (exit 2): it waits for an editor's messages, which a person would never type.

## Troubleshooting

| You see | Do |
|---|---|
| "Orrery has no model set up" | Run `orrery` in a terminal, pick a provider and a model, then start a new thread |
| The agent exits at once | Run `orrery` in the same folder to see the configuration error |
| `is not a session id` when a thread opens | The editor sent a part of the id or another form of it: it takes the exact `sessionId` that `session/new` or `session/list` gave |
| A thread from before does not open | `session/load` needs the same folder: its sessions are in `<folder>/.orrery` |
