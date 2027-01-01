---
title: Environment variables
section: Reference
order: 3
---

# Environment variables

A variable and the config key it stands for are the same setting. Where both exist, the variable wins for that one process.

## Using `orrery`

| Variable | Effect |
|---|---|
| `HOME` · `USERPROFILE` | Where `~/.orrery` is: your user layer, trust answers, extensions, skills and agents. |
| `ORRERY_THEME` | The palette the TUI starts in. |
| `NO_COLOR` · `TERM=dumb` | Draw in mono. |
| `ORRERY_GRAPHICS` | How the animated mark is drawn: `kitty`, `iterm2`, `sixel` or `none`. Overrides the terminal probe. |
| `ORRERY_REDUCED_MOTION` | `1` (or `true`): nothing on screen animates. For a shell that cannot edit config; `ui.motion` wins when set. See [Motion and screen readers](../use/tui.md#motion-and-screen-readers). |
| `ORRERY_SCREEN_READER` | `1` (or `true`): screen-reader mode, inline and mono, each state change one new line. Implies reduced motion. `ui.screenReader` wins when set. |
| `ORRERY_NODE_TOKEN` | The token `orrery attach` presents, instead of `--token`. |
| `ORRERY_NO_AUTOSTART` | `1`: `orrery node join` does not install the start-at-login. Same as `--no-autostart`. |
| `GITHUB_TOKEN` | A GitHub token `orrery install github:...` sends to GitHub: raises the 60-an-hour limit. Else `gh auth token` is used. Never stored. |
| `ORRERY_GITHUB_API` | Where `orrery install` and the first run reach GitHub's API instead of `https://api.github.com`: a URL, or a folder of recorded answers. For tests and mirrors; unset in normal use. |
| `ORRERY_HOME` | The folder used instead of `~/.orrery` for the user layer: `config.toml`, `extensions/`, trust, caches. Set it to keep a second Orrery (a build you are testing) apart from the installed one. A debug build of `orrery-desktop` uses `~/.orrery-dev` when it is not set. The workspace's own `.orrery/` is not affected. |
| `ORRERY_SHIPPED_DIR` | An extra folder of extensions, one `<id>/` each, read as the shipped layer; `acp:` installs also look for an agent's binary in its `acp/`. For tests and the Cloud node image; unset in normal use. |
| `ORRERY_TLS_CA` | A PEM file of extra certificate authorities, for the relay and the control plane. Same as `cloud.tls_ca`. |

## Provider keys

A provider reads the variables it declares when its own table has no `apiKey`, for example `GEMINI_API_KEY` or `ANTHROPIC_API_KEY`. `orrery providers status` shows which one a setup uses.

Any variable can be named from a config file as `"$VAR"`:

```toml
[providers.groq]
apiKey = "$GROQ_API_KEY"
```

## The installer

Read by `install.sh` and `install.ps1` only.

| Variable | Effect |
|---|---|
| `ORRERY_VERSION` | Install this version instead of the latest. |
| `ORRERY_INSTALL_DIR` | Where the binary goes. |
| `ORRERY_WITH_RELAY` | `1` then runs `orrery install relay` (a hidden extension, into `~/.orrery/extensions/relay`); the installer itself downloads the `orrery` binary only. |
| `ORRERY_RELAY` | Join this relay with a device code, then start the node at login. |
| `ORRERY_JOIN_ENV` | A cloud instance's join file: join without a device code. |
| `ORRERY_JOIN_KIND` | In a join file: `instance` (default) or `machine`, the kind of one-time token it holds. |
| `ORRERY_MANIFEST_URL` | The release manifest to read. |

## Set by `orrery` for what it starts

Read these in a client or extension; do not set them yourself.

| Variable | Meaning |
|---|---|
| `ORRERY_ENDPOINT` | The channel a client extension talks to the host on. |
| `ORRERY_TOKEN` | A one-time secret for that channel. |
| `ORRERY_CONFORMANCE` | `1` when `orrery install` starts a client in probe mode to check its fixtures. |
| `ORRERY_TERMINAL` | In every program the node runs in a terminal (a session in Orrery Desktop): that terminal's id, which `orrery node notify` reads. See [Launchers](../extend/launchers.md#state). |
| `ORRERY_SESSION` | In the same programs: the session's id (today the terminal's id). Child processes inherit it, so an agent you start by hand in a session's shell has it. `orrery command run` acts for it; `--session` overrides. Absent outside Orrery. |
| `ORRERY_NODE_ID` | Beside `ORRERY_SESSION`: the id of the node that started the terminal (its key's fingerprint, as `orrery node list` shows it). `orrery command` and the node commands reach that node; `--node` overrides. Limits: a terminal that outlives its node keeps a stale id, and its calls are refused with the fix until it is started again. Any program in the terminal can change both variables: they choose a target, they prove nothing. |
| `ORRERY_SESSION_PROOF` | In the same programs: what shows the node that a call of `orrery command run` comes from that session, for the actions that write in its name. Made by the node for that terminal, and good until the node restarts. No Orrery command prints it. See the limits below. |
| `ORRERY_ACCOUNT_VARS` | In a session on an [added account](../automate/wire.md#open-on-another-account): the names of the variables that moved its agent, and of the one its key is in when it has one, joined by `,`. `orrery node up` and `run` are refused where it is set: your own values are not there, and every session on your usual account would run without them. Start the node in a terminal outside Orrery, or in a session on your usual account. The desktop app opened there takes the agent's default folder for your usual one, and says so. Absent on the usual account. |
| `ORRERY_TERMINAL_RUN` | In the same programs: which run of which terminal they come from. A session's Stop names by it what detached and still runs ([End what it started](../automate/wire.md#end-what-it-started)); nothing is ended for it alone. Start a program without it and it is not named (`env -u ORRERY_TERMINAL_RUN setsid my-server &`; in PowerShell, `Remove-Item Env:ORRERY_TERMINAL_RUN` before `Start-Process`). While the program that started it runs, it still ends with the session. |

The commands of Orrery's own agent get `ORRERY_SESSION` (there, the id of its session), `ORRERY_NODE_ID` and
`ORRERY_SESSION_PROOF` too, when a client that chose the session's id started it, as Orrery Desktop does. `PATH` then
starts with the folder of the node's own `orrery`.

**Limits** of `ORRERY_SESSION_PROOF`
- It stops a wrong or an invented session, not a hostile program: one that runs with your rights can read another
  program's environment.
- Everything a session starts has it and speaks for that session: a script, a test, a second agent. An extension that has
  Orrery run a command for it can read it there. The MCP servers of Orrery's own agent, and extensions' own processes,
  do not get it; any agent CLI in a terminal passes it to the MCP servers it starts.
- Inside tmux, screen or zellij it is not used: their server keeps the variables of the session that started it, so a pane
  opened from another session would write as the first one. `ORRERY_SESSION` is as old there: `orrery command` reaches the
  first session unless you pass `--session`. Run it outside.
- An id a client chose for a session of Orrery's own agent is good once: after the session ended, the node refuses a new
  one under it until it restarts.
- `env` prints it into the conversation. It is worth nothing once the terminal is closed in the app or the node restarted.
- It is lost where the environment is cleaned: WSL, a container, `sudo`, an agent CLI set to pass only listed variables.
- A session in a container or on another computer cannot use it: its node has no window.
- A node of 0.6.1 or older sets none.

## Orrery Desktop

Read by `orrery-desktop` when it starts, with `ORRERY_HOME` above. The options do the same
([Orrery Desktop](../use/desktop.md#options)).

| Variable | Effect |
|---|---|
| `ORRERY_NODE` | The node it connects to (`http://127.0.0.1:<port>`), instead of this machine's. Same as `--node`. |
| `ORRERY_WORKSPACE` | The folder sessions start in, instead of the current one. Same as `--workspace`. |
| `ORRERY_HARNESS_BIN` | The `orrery` it runs (the node, installs), instead of the one beside it or on `PATH`. |
| `ORRERY_NODE_TOKEN` | The token a node on another machine issued (`orrery node token`). Same as `--token`. |

When your agent is Claude Code and [writes lines](../use/desktop.md#lines-your-agent-writes), the app looks at whether these are set, to say
who pays. It never shows or stores their value.

| Variable | The app says |
|---|---|
| `CLAUDE_CODE_USE_BEDROCK` · `CLAUDE_CODE_USE_VERTEX` · `CLAUDE_CODE_USE_FOUNDRY` · `ANTHROPIC_BASE_URL` | The text goes to the service it sets, and that service bills it. |
| `ANTHROPIC_API_KEY` · `ANTHROPIC_AUTH_TOKEN` | That key is billed, not your plan. |

**Limits**

- **Who pays is read from the variables Orrery Desktop was started with.** A key kept in Claude Code's own settings or sign-in is not seen, and counts as your plan.
- `GITHUB_TOKEN` does not open a private repository's zips: the download fails ([Install](../extend/install.md#limits)).
