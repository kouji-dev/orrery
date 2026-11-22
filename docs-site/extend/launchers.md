---
title: Launchers
section: Extend
order: 18.6
---

# Launchers

The [ADE](../use/ade.md) knows no agent by itself. Every agent its New agent dialog offers comes from an extension
that declares a **launcher**: the command to run, how to tell it is installed, and where to install it. Orrery
ships five, and anyone can publish another.

| Extension | Launcher | Runs | Installed when |
|---|---|---|---|
| `claude-code` | Claude Code | `claude` | `claude --version` runs |
| `codex` | Codex | `codex` | `codex --version` runs |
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

`[requires] spawn` names the program: install shows it in the consent. Several `[[provides.launchers]]` may sit in
one extension (a CLI with two modes, say). A launcher puts the extension in the **Workspace** group: "Works with
every agent".

Try one without publishing: `orrery ext dev ./aider`, then `ctrl+space t` in the ADE ([Views](views.md#link-it-see-it-reload)
has the dev loop).

## What New agent lists

1. The launchers whose `detect` succeeds, by title.
2. The launchers whose `detect` fails, each with its `install` link.
3. **Other command…**, which runs any command, with no extension.

A launcher never opens a terminal by itself: the person picks it in New agent, and that is the consent.

## Limits

- **`detect` runs a process** on each opening of New agent, once per launcher, and gets 2 seconds. A slow CLI may
  show as not installed.
- **A wrong `command`** shows as not installed, with its `install` link: nothing says the name is misspelt.
- **No state from the CLI yet.** A tab knows running, exited and needs-you (the terminal bell); a CLI's own states
  (thinking, waiting for a tool), its sessions and resume come later, as more fields on the same table.
- **On another machine**, `detect` runs there, against that machine's `PATH`.
