---
title: Launchers
section: Extend
order: 18.6
---

# Launchers

[Orrery Desktop](../use/desktop.md) knows no agent by itself. Every agent its New session dialog offers comes from an extension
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
of New session; the CLI stays installed.

One extension per agent product: `claude-code` and `gemini` also carry a provider, so Orrery's own agent can use
your Claude Code login or the Gemini API. They are listed in both groups, Workspace and Orrery agent, and removing
one removes both its launcher and its provider.

## Write one

A launcher is data, no process:

```toml
[extension]
api     = "orrery-ext/2"
name    = "mytool"
version = "0.1.0"
runtime = "none"

[listing]
title       = "My Tool"
description = "Run My Tool in a tab of Orrery Desktop, beside your other agents and their views."

[[provides.launchers]]
id      = "mytool"
title   = "My Tool"
command = "mytool"
args    = []
detect  = ["mytool", "--version"]
install = "https://example.com/mytool"

[requires]
spawn = ["mytool"]
```

| Key | Meaning |
|---|---|
| `id` | The launcher's id, unique within the extension. |
| `title` | What New session and the tab show. |
| `command` · `args` | What runs in the agent's terminal, in the folder the person picks. `command` is a program on `PATH` or a path inside the package. |
| `detect` | A command run to tell whether the CLI is installed: exit code 0 means it is. Left out, the launcher is taken as installed. |
| `install` | An `https://` page that says how to install it, shown when `detect` fails. Any other address is refused at load. |
| `state` | How the app learns what the agent is doing: `bell`, `osc` (the default) or `hooks`. See [State](#state). Any other word is refused at load. |
| `resume` | How the CLI reopens a saved session: arguments added after `args`, `{session}` replaced by the session's id (`["--resume", "{session}"]`). See [Resume](#resume). Without `{session}` in it, it is refused at load. |
| `continue` | The arguments, added after `args`, that pick up the CLI's last conversation in the directory (`["--continue"]`). Left out, the session has no Continue. See [Continue](#continue). |
| `glyph` | Its icon where a list has no room for its title: one character, the nearest to its logo, like `"✻"`. Left out, the first letter of `title`. More than one character is refused at load. |
| `color` | The glyph's colour, its brand's, as `#rrggbb` (`"#d97757"`). Left out, the text's colour. Any other form is refused at load. |
| `models` · `model` | The model ids the CLI takes, offered as **Model** in New session, and the arguments a pick adds after `args`, `{model}` replaced by the id (`["--model", "{model}"]`). See [Model and effort](#model-and-effort). |
| `efforts` · `effort` | The same for the effort levels: **Effort** in New session, `{effort}` replaced (`["--effort", "{effort}"]`). |
| `env` | Variables the CLI is started with: `env = { PI_PROGRAM_STATUS = "1" }`. Letters, digits and `_` in a name. `PATH` and `ORRERY_*` are refused at load: Orrery sets them. |
| `ask` | How the CLI answers one question with no tools, for the lines Orrery Desktop writes. Left out, it is never asked. See [Ask](#ask). |

**Real marks.** Orrery Desktop draws the agent's own logo instead of its
`glyph` for these launcher ids: `claude` (Claude Code, in its orange), `codex`, `cursor`, `copilot`, `gemini`, `pi`,
`opencode` (in the text's colour, dimmed when the session is not running or the CLI is not installed), and `orrery`
(Orrery's Monogram). It does so in the session tabs, the pane's agent chip, the New session dialog's Run
cards and the Welcome screen. Any other id, a launcher you write included, keeps its `glyph` on
its `color`'s tint.

`[requires] spawn` names the program: install shows it in the consent. Several `[[provides.launchers]]` may sit in
one extension (a CLI with two modes, say). A launcher puts the extension in the **Workspace** group: "Works with
every agent".

Try one without publishing: `orrery ext dev ./mytool`, then `ctrl+space t` in the app ([Views](views.md#link-it-see-it-reload)
has the dev loop).

## State

Each tab shows what its agent is doing: **running** (nothing said more), **working**, **needs you**, **done** (the
reply is finished; it waits for the next prompt) or **exited**. Needs you holds until you type in the tab; then the
last state the agent reported shows again. Keys that only move (arrows, Home, End, paging, Tab) answer nothing, but take Allow and Deny away. The launcher's `state` says where the states come from:

| `state` | Read from |
|---|---|
| `bell` | The terminal bell only: a bell is needs you. |
| `osc` (default) | The bell, and the escape sequences many CLIs print: OSC 9;4 progress (`1` or `3` working, `0` done, `2` or `4` needs you), and an OSC 9 or OSC 777 notification (needs you). A CLI that sends its own status record is read from that alone: see [below](#status-record). |
| `hooks` | The bell, and the CLI's own hooks, which run `orrery node notify --state working\|needs-you\|done\|failed`. OSC is ignored, so the two never disagree. |

Every program in a terminal gets its terminal's id in `ORRERY_TERMINAL`, and `orrery node notify` reads it, so a
hook needs no id. Outside a node's terminal (the same CLI started by hand) `notify` does nothing. The same
programs also get `ORRERY_SESSION` and `ORRERY_NODE_ID` ([Environment](../reference/environment.md#set-by-orrery-for-what-it-starts)).

Claude Code's launcher uses `hooks`: it passes `--settings` with hooks for that run only, which say working on
`UserPromptSubmit` and `PostToolUse`, needs you on a `Notification` for a permission or a question, which tool asks on
`PermissionRequest` ([Answers](#answers)), done on `Stop`, and failed on `StopFailure` (needs you, and asks nothing):

```toml
[[provides.launchers]]
id      = "claude"
title   = "Claude Code"
command = "claude"
args    = ["--settings", '{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"orrery node notify --state done","timeout":5}]}]}}']
state   = "hooks"
```

(Trimmed to one hook here; the shipped one has seven.) A client of the node sees the state in `terminal.list` and in
`{"t":"terminal.state","terminal":"t-01","state":"working"}` frames on an attached connection.

With `hooks`, a question stays while other tools of the same agent report working, and Esc or Ctrl+C typed in the tab ends
working: no hook has to say it.

### Status record

Some CLIs print what they are doing themselves, as [OSC 7501](https://www.superlogical.com/rex/docs/build/program-status):
`ESC ] 7501 ; state=working:app=mytool BEL`. With `state = "osc"` Orrery reads it:

| The CLI prints | The session shows |
|---|---|
| `state=working` | working |
| `state=blocked`, with `kind=permission`, `question` or `auth` | needs you, with its `msg` (base64) as the question, after `It says:` |
| `state=error` | needs you |
| `state=done` | done |
| `state=idle`, `state=clear` | running |

After the first one, its bell and other notifications are ignored until `state=clear` or a new shell prompt (OSC 133;A). pi
sends it (its launcher turns it on with `env`), and so does `orrery` in a terminal. Codex and GitHub Copilot are reported to send
it too; not tried here.

## Answers

A launcher whose CLI asks permission in its own dialog can let the desktop's **Needs you** list answer it: **Allow**
and **Deny** type the keys `answers` names into the terminal, as if the person pressed them. The CLI's dialog stays
on screen; nothing else changes.

```toml
[[provides.launchers]]
id      = "claude"
title   = "Claude Code"
command = "claude"
state   = "hooks"
answers = { permission = { allow = "1", deny = "\u001b" } }
```

The keys are TOML strings, typed as written: `"\u001b"` is Esc, `"\r"` is Enter. Each is 1 to 16 bytes, and both are
required; a missing or longer one is refused at load, naming the field.

The list offers Allow and Deny only when the CLI said the needs-you is a permission, with its hook:

```sh
orrery node notify --state needs-you --ask permission --stdin
```

`--stdin` reads the hook's JSON and takes its `message` as the question the list shows (`--text "<words>"` gives it
instead).

Allow and Deny show only for the tools you list. Add a hook that runs this when your CLI is about to ask, and list the
tools whose prompt you have tried with your `allow` key:

```sh
orrery node asking --tools Bash,PowerShell,Edit,Write,NotebookEdit,WebFetch
```

It reads `tool_name` from the hook's JSON on stdin, prints nothing and exits 0, so it decides nothing for the CLI. Names
are compared whole. A permission with no listed tool named for it has no buttons and is answered in the conversation: a
plan, a question, an MCP server's tool, or a hook that is missing, late or off.

Claude Code's launcher runs `asking` on `PermissionRequest`, in the background, with the list above, and `notify` on its
`permission_prompt` notification. Its `elicitation_dialog` (a question) stays a plain needs you, answered in the
conversation. Every other launcher has no `answers`: its needs you is answered in the conversation.

Answered keys are typed only while that question is still the one asked: if the person typed in the tab, the CLI
asked something else, or the agent moved on, nothing is typed and the list says the question is gone.

## Resume

A saved agent (`[[agents]]` in `config-ade.toml`, brought over from the old ADE by `orrery ade import`) can carry
its CLI's `session`. Opened from New session, it runs `command`, then `args`, then `resume` with `{session}` replaced:

```toml
[[provides.launchers]]
id      = "claude"
title   = "Claude Code"
command = "claude"
resume  = ["--resume", "{session}"]
```

runs `claude --resume 0b6c1f2e` in the agent's folder. A launcher without `resume`, or an agent without a
`session`, opens the CLI fresh in its folder, and New session says so. The launchers of Claude Code, Cursor and
GitHub Copilot have it; Copilot's takes the id after `=` (`resume = ["--resume={session}"]`).

## Continue

A desktop session that runs an agent can be started two ways: **Start** runs `command` and `args`, a fresh
conversation; **Continue** (the history icon on the sidebar's row and the pane, and Continue last conversation in its
menu) adds `continue`, so the CLI picks up its last conversation in the session's directory:

```toml
[[provides.launchers]]
id       = "claude"
title    = "Claude Code"
command  = "claude"
continue = ["--continue"]
```

runs `claude --continue` in the session's directory. A session that carries its CLI's own `session` (imported from the
old ADE) continues with `resume` and that id instead, when the launcher has `resume`. A shell session, and a session
whose launcher has neither, shows no Continue.

| Launcher | `continue` |
|---|---|
| Claude Code · Cursor · GitHub Copilot · pi · Orrery | `["--continue"]` |
| Codex | `["resume", "--last"]` |
| Gemini CLI | `["--resume", "latest"]` |

## Model and effort

A launcher may list the models and the effort levels its CLI takes. New session then shows **Model** and **Effort**, each starting at **default**: nothing is added, and the CLI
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

## Ask

Orrery Desktop can have a person's agent write [the line of a folder or a session](../use/desktop.md#lines-your-agent-writes).
It starts the launcher's own `command` once for each question, gives the text on standard input and reads the answer from
standard output. A launcher says how with `[provides.launchers.ask]`, right after its other keys. This is Claude Code's:

```toml
[provides.launchers.ask]
args     = [
  "-p", "Answer the request on standard input.", "--output-format", "json",
  "--tools", "", "--disallowedTools", "mcp__*", "--strict-mcp-config",
  "--setting-sources", "", "--disable-slash-commands",
  "--no-session-persistence", "--permission-mode", "dontAsk",
]
system   = ["--system-prompt", "{system}"]
format   = "json"
text     = "/result"
error    = "/is_error"
usage    = { input = "/usage/input_tokens", output = "/usage/output_tokens", cached = "/usage/cache_read_input_tokens", written = "/usage/cache_creation_input_tokens", cost = "/total_cost_usd" }
ready    = ["auth", "status"]
sends-to = "Anthropic"
tiers    = { simple = { model = "haiku", effort = "low" }, intelligent = { model = "opus", effort = "high" } }

[provides.launchers.ask.env]
CLAUDE_CODE_DISABLE_FILE_MENTIONS = "1"   # and more: a text with @/path must not make it read that file
```

| Key | Required | Meaning |
|---|---|---|
| `args` | Yes | What makes the CLI answer one question **with every tool off**. The launcher's own `args` and `env` are not used: its hooks must not run. Its `model` and `effort` arguments are added after. |
| `sends-to` | Yes | The company the text goes to, 2 to 40 characters. The person reads it before they say yes. |
| `system` | No | Where Orrery's fixed instruction goes, `{system}` replaced. Left out, it is the first thing on standard input. |
| `format` | No | `"text"` (default): the whole output is the answer. `"json"`: one JSON object, or a list whose last one holds the answer. |
| `text` · `error` | With `json` | JSON pointers to the answer, and to the true or false that marks an error. |
| `usage` | No | With `json`, pointers to `input`, `cached`, `written` and `output` tokens, and to `cost` in dollars. The three input counts must not overlap. Left out, Orrery counts the tokens from the text's length and shows no price. |
| `ready` | No | Arguments that exit with 0 when the person is signed in. Not the program's name: it is always `command`. Left out, it is taken as signed in. |
| `env` | No | Variables for a question. `PATH` and `ORRERY_*` are refused. |
| `tiers` | No | The model and effort you propose for `simple` and `intelligent` work: each one of your `models` and `efforts`. |

Orrery starts it in an empty folder, without its own variables, and ends it with all it started after `timeout` seconds. A
mistake is refused at load and names the launcher, the key and the fix.

**Turn the tools off for real.** The text can come from a repository's readme: a CLI that still reads files or runs commands
would do it for whoever wrote that readme. When you cannot turn everything off, leave `ask` out. The person is told that
Orrery cannot check a launcher that is not its own.

To have lines for your CLI's sessions too, give their words from its hooks: `orrery node notify --state working --stdin` reads
`prompt`, and `--state done --stdin` reads `last_assistant_message`, from the JSON the hook gets
([Read what was said](../automate/wire.md#read-what-was-said)).

| Launcher | `ask` | Gives its sessions' words |
|---|---|---|
| Claude Code | Yes | Yes |
| Codex · Gemini CLI · Cursor · GitHub Copilot · pi · Orrery | Not yet | No |

## Account

*Optional.* Some CLIs keep their settings, their conversations and their sign-in in one folder, and read which one from a variable. A
launcher that says so lets the person give each account a folder of its own, and run them at the same time. This is Claude
Code's, shortened, in a table of the launcher's `id` beside the launchers:

```toml
[provides.accounts.claude]
folder = "CLAUDE_CONFIG_DIR"
usual  = "~/.claude"
ready  = ["auth", "status"]
signed-out = '"loggedIn": false'
unset  = ["ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN"]
```

| Key | Required | Meaning |
|---|---|---|
| `folder` | Yes | The variable that moves the folder, **the sign-in included**. A CLI whose sign-in stays elsewhere would show two names for one account: give it `key`, or leave the table out when it reads none. |
| `usual` | Yes | The folder without the variable, from the home folder: `~/…`. No account may use it, be in it or hold it. |
| `ready` | No | Arguments that exit with 0 when that folder is signed in, cost nothing and change nothing. Not the program's name: it is always `command`. Left out, nobody knows before it runs. |
| `signed-out` | With `ready` | What `ready` prints when that folder is signed out, whatever the spaces between. A failure that does not print it is no answer: Orrery says it could not check, and adds no account on it. |
| `unset` | No | The variables that would win over the folder's sign-in, 64 at most. They are taken away from a session on an added account, never from one on the usual account. |
| `key` | No | The variable the CLI reads a key from, before any sign-in it keeps. With it each added account says where its own key comes from, and Orrery puts the key in this variable at each start. `ready` is then never asked of an added account: what it says of a folder is not what a key signs in to. |
| `key-example` | No | What the dialog shows in the empty field, one line of 80 characters at most: `gh auth token --user NAME`. Only with `key`. |

GitHub Copilot's, shortened:

```toml
[provides.accounts.copilot]
folder = "COPILOT_HOME"
usual  = "~/.copilot"
key    = "COPILOT_GITHUB_TOKEN"
key-example = "gh auth token --user NAME"
```

`PATH`, `HOME`, `USERPROFILE`, `NODE_OPTIONS`, `LD_*`, `DYLD_*` and `ORRERY_*` are refused in `folder`, `key` and `unset`, and so is a name that is in `env` too. The manifest names no
account and holds no key: the accounts are the person's, in [`config-ade.toml`](../reference/config-keys.md#config-adetoml).

| Launcher | `folder` | `ready` | `key` | `unset` |
|---|---|---|---|---|
| Claude Code | `CLAUDE_CONFIG_DIR` | `auth status` | None | Its keys, tokens and base address, and the switches to a cloud's sign-in |
| Codex | `CODEX_HOME` | `login status` | None | Its two keys and its two federation variables; read in its source, not tried |
| pi | `PI_CODING_AGENT_DIR` | None: it has no such command | None | The key variables of its providers page |
| GitHub Copilot | `COPILOT_HOME` | None | `COPILOT_GITHUB_TOKEN` | The variables of a model provider of your own; not tried |
| Gemini CLI | `GEMINI_CLI_HOME` | None | `GEMINI_API_KEY` | Its other key, and the switches to Google Cloud's sign-in; not tried |
| Orrery · Cursor | None | | | |

## What New session lists

1. The launchers whose `detect` succeeds, by title.
2. The launchers whose `detect` fails, each with its `install` link.
3. A shell of the machine, with no extension. Any other command runs in it.

A launcher never opens a terminal by itself: the person picks it in New session, or opens an agent they saved
(Resume or Run on it), and that is the consent.

## Limits

- **A key newer than the reader's Orrery is dropped with a warning,** and the launcher still loads: there it is never asked,
  has one account, or misses what the key gives. Orrery 0.6.1 and older drop one such key of a launcher and refuse the
  manifest when it has two. `[provides.accounts]` is a table of its own for that reason, and does not count.
- **A key that `[provides.accounts.<launcher>]` does not know drops that whole table,** with a warning: the agent then has one
  account. A misspelled `unset` kept aside alone would let the shell's own key pay under the other account's name. An Orrery from before `key` drops the table of a launcher that has it.
- **A key is in the environment of everything the agent runs.** A CLI that reads its key from a file or a prompt alone cannot
  have accounts this way.
- **`unset` is a list you keep:** a CLI that starts to read a new variable wins over the folder until the list has it. A
  sign-in of the computer (AWS, Google Cloud, Azure) is not taken away.
- **`ask` needs the Orrery release that has it** (Orrery Desktop 0.30.22): an older one never asks it.
- **An `ask` counts only from the person's own extensions** and Orrery's: one that comes with a repository is never asked. Two extensions
  that declare the same launcher id are both refused, saying to remove one.
- **An answer over 64 KB or an output over 1 MB is refused,** and a question over 32 KB is not sent.
- **Who pays is known for Anthropic only:** with another `sends-to` the person reads that their own plan is used.
- **Cursor and GitHub Copilot were not seen to report a state of their own** (a Copilot that sends the status record is read from it). Their launchers set no `hooks`, so the app reads
  what their terminal says (`osc`): "needs you" shows only when the CLI rings or sets its title. Their `resume`
  arguments are the ones the CLIs document; neither CLI was installed where the launchers were written, so a
  resume that opens fresh is the CLI refusing the id, not the launcher.
- **`detect` runs a process** on each opening of New session, once per launcher, and gets 2 seconds. A slow CLI may
  show as not installed.
- **`glyph`**: pick a character
  most fonts have, and not one the app draws as a status (`●` `◆` `✓` `■` `◌`): that mark would take your colour.
- **The real marks are fixed in the app**, keyed by launcher id. A launcher cannot ship its own logo: an id that is
  not in the list keeps its `glyph`, and a third-party launcher that reuses one of the ids (`pi`, say) gets that
  agent's logo. The marks are single-colour (only Claude Code keeps its brand colour) and are drawn as vectors, so
  they stay sharp at every size; with no colour the mark is still drawn, in the text's colour.
- **The lists are fixed when the launcher is written.** A model the CLI gains later is not offered until the
  launcher is updated, and one your account or plan cannot run fails in the CLI, not in New session. There is no free
  text: type the command in a shell session (`claude --model my-model`). Codex, GitHub Copilot, Gemini CLI and pi were not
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
- **`continue` needs the Orrery release that has it**: an older one shows no Continue.
- **Continue is the CLI's own "last conversation"**: the most recent one in that directory, whoever started it. Two
  sessions in the same directory running the same CLI continue the same conversation; a CLI that keeps none there
  starts fresh. Claude Code's, Cursor's and pi's flags were read from their `--help`; Codex's, Copilot's and Gemini
  CLI's from their documentation (they were not installed where this was written).
- **Orrery's own agent on this computer** is drawn natively and takes no arguments: its Continue opens as Start does.
- **A session resumes only while the CLI still has it.** Claude Code keeps its own sessions; one it has lost opens
  as the CLI decides, usually fresh. `{session}` is replaced as a whole argument's text, never split, so an id
  holds no shell quoting.
- **A BEL that ends an escape sequence** (a title change) is not a bell; an OSC sequence is read as far as 4 KiB, and a
  longer status record is ignored whole.
- **A question of a status record ends with the next record,** not when you type. A program killed while it asked, in a shell
  that marks no prompt, stays in needs you: press Ctrl+C in the tab.
- **A status record never offers Allow and Deny**: any program can print one. A record with an `id` (a sub-agent) is
  ignored. Printed text can also fake a state, or silence that terminal's bell until `state=clear`.
- **Orrery does not answer a CLI that asks whether the terminal knows the record.** Claude Code asks, so it stays on its hooks;
  pi is told with `PI_PROGRAM_STATUS`, from pi 1.1.0.
- **Esc is read as the end of working** for a CLI with `hooks`. When it only closed a menu, the tab shows running until the
  next report; a report sent just before Esc can bring working back until the next one.
- **`env` needs the Orrery release that has it**: an older one starts the CLI without the variables.
- **Hooks run the node's own `orrery`.** The node puts its own folder first on the `PATH` of every terminal it
  starts, so `orrery node notify` is the program that hosts the terminal, whatever other `orrery` the machine
  holds (an old `cargo install`, an earlier release). A CLI that rebuilds its `PATH` before it runs a hook would
  find another one: an `orrery` without `node notify` fails the hook with exit code 2, which Claude Code reads
  as "block this prompt" on `UserPromptSubmit` and "keep going" on `Stop`. Remove or update that copy.
- **Hooks passed with `--settings` add to your own Claude Code hooks**; they do not replace them.
- **On Windows**, `claude.cmd` passes the settings through `cmd.exe`, so a launcher's JSON must hold no `|`, `&`,
  `<`, `>` or `^`.
- **On another machine** `detect` is not run: New session offers every launcher there, found or not.
- **`answers` keys are the CLI's own**, and can change with its version. Claude Code's (`1` for Yes, Esc to decline)
  were seen in its dialog, not read in its docs: a version that renumbers the dialog makes Allow pick another
  option. Update the launcher when the CLI changes.
- **Only `permission` can be answered.** A question, a choice or free text is answered in the conversation.
- **Typed only while the question stands.** Any key typed in the tab but one that only moves, `done` or the process's
  exit ends it; an answer after that types nothing.
- **A letter typed beside a prompt that stays open ends its question** for Orrery. A permission that comes right after it gets
  Allow, which then answers the prompt on the screen: look at the tab first when you typed in it.
- **Allow and Deny go when another tool of the agent reports**, when you press a key that moves in the prompt, or when a second permission arrives beside an open one: nobody
  can tell then which question is on the screen. The row stays, and opens the session.
- **Buttons need `asking`.** A launcher with `answers` and `--ask permission` alone gets none.
- **The list is kept by hand:** a new tool of the CLI has no buttons until you try it and add it.
- **The node takes the word of what runs in the terminal,** as with `notify`. A person still presses Allow.
- **A hook that is lost** leaves the tool named before it standing.
- **One more short process** runs for each permission request.
- **`asking` needs the Orrery release that has it:** an older `orrery` exits 2. Run it only from a hook that does not
  block on exit 2, such as Claude Code's `PermissionRequest` in the background. Never add it to `UserPromptSubmit` or
  `PreToolUse`.
- **A CLI with no hook for its prompt cannot say what it asks**: its needs you comes from the bell or OSC and offers
  no Allow or Deny. A bell after the hook keeps the question standing.
- **`answers` and `--ask` need the Orrery release that has them**: an older one shows no buttons, and an older `orrery node notify` refuses `--ask` (its hook fails; Claude Code shows the error and goes on).
