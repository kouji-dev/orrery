---
title: CLI
section: Reference
order: 1
---

# CLI reference

`orrery --help` is the map, and every subcommand has its own `--help`. With no subcommand, `orrery` starts an interactive session.

## Global flags

These work on every subcommand.

| Flag | Meaning |
|---|---|
| `--profile <name>` | Which profile to resolve. |
| `--workspace <path>` | The project root. Defaults to the first folder holding `.git`, walking up from the current one and stopping before your home folder, else the current folder. |
| `--system-prompt <text>` | Replace the base system prompt, for this run. |
| `--append-system-prompt <text>` | Add to the base system prompt, for this run. |
| `--ui <id>` | Which client renders. |
| `--json` | Shorthand for `--ui json`: AG-UI events as JSON lines on stdout. |
| `--consent <once\|always\|never>` | What an `ask` rule does. |
| `-v` | Log level on stderr. Repeatable. |
| `--provider <id>:<model>[@<url>]` | The model for this run. `fixture:<file>` repeats, one per model pass. `--provider ?` lists the ids. |
| `--state-dir <path>` | Where sessions are stored. Defaults to `<workspace>/.orrery`. |
| `--continue` | Continue this workspace's latest session. |
| `--resume <id>` | Continue this session (an unambiguous prefix works). |
| `--max-turns <n>` | Stop the main agent after `n` model passes in a run. |
| `--budget <usd>` | Stop the main agent once a run has cost this much. |
| `--reasoning <off\|low\|medium\|high>` | How hard the model thinks in this run: overrides `[providers.<name>] reasoning` for the provider in use, without writing it. Another value exits 2 naming the four. |

## Sessions and runs

| Command | Does |
|---|---|
| `orrery -i <prompt>` | Open the interactive session and send `<prompt>` as its first message, as if typed. Long form `--prompt-interactive`. |
| `orrery run -p <prompt> [--attach <path>]… [--until <command> [--tries <n>]]` | One turn, print the final text, exit. With `--until`, go on until the command passes, at most `--tries` times (10): exit 0 once it did, 1 when it never did ([how](../automate/run.md#go-on-until-a-command-passes)). A prompt that starts `/mcp.<server>.<prompt>` is filled in by that MCP server first. One that starts `/skill:<name>` or `/mods:create` loads that skill, the words after it as the message; a skill that is not there exits 2 before any request. With `--json`, an extension's notice is `CUSTOM orrery.notice`. |
| `orrery serve [--listen <addr>]` | Start a kernel, print its endpoints, keep running. |
| `orrery acp` | Serve the Agent Client Protocol (v1) on stdin and stdout, for an editor such as Zed or a JetBrains IDE, which starts it. At a terminal it exits 2. See [Orrery in Zed and JetBrains](../use/editors.md). |
| `orrery attach [<target>] [--token <t>] [--since <seq>] [-p <prompt>]` | Attach to a running kernel, or open [a session of the app](../automate/serve-attach.md#a-session-of-the-app) by its name. |
| `orrery attach --list [<machine>/ \| <url>]` | List what runs there and can be opened. With `--json`, `{ "terminals": [...], "sessions": [...] }`. Exits 2 when no node runs. |
| `orrery replay <session>` | Re-emit a stored session as events. |
| `orrery session list` | List stored sessions. |
| `orrery session show <id> [--agent <name>]` | Show one session, or a sub-agent's thread. |
| `orrery session compact <id> [--keep <n>] [--prompt <text>]` | Summarise its history now, as `/compact` does. Its model call uses the provider in force. |
| `orrery session rm <id> [--yes]` | Delete one session, and the tool output kept with it. |
| `orrery context [<session>]` | What fills a session's context window, by part. Defaults to the latest. Calls no model. |

**Limits** (`-i` and `--reasoning`)
- `-i` is a flag, not a positional `orrery "<prompt>"`: a positional would turn `orrery install` into a subcommand and a typo like `orrery instal` into a prompt sent to the model. A typo stays a usage error.
- `-i` takes no subcommand (`orrery -i x run …` exits 2), and needs a terminal: down a pipe or with `--json` it exits 2 naming `orrery run -p` and `echo "<prompt>" | orrery --json`.
- With `--continue` or `--resume` on a run that was cut off, that run carries on first and the `-i` prompt joins it.
- A client installed as a package (`--ui <id>`) gets the prompt once its session is built, not before.
- `--reasoning` is for this process only: switching model with `/model` builds the provider from configuration again and drops it. `config.toml` is never written; set `reasoning` under `[providers.<name>]` to keep it.
- `--reasoning` changes nothing for `fixture:` and for a provider with no reasoning control; `orrery node` and `serve` sessions read the key from configuration.

## Orrery Desktop and its machines

| Command | Does |
|---|---|
| `orrery ade import [--check] [--from <file>] [--skip] [--json]` | Bring the old ADE's projects and agents into your `config-ade.toml` as [`[[projects]]` and `[[agents]]`](config-keys.md#config-adetoml), and write `[migration] old-ade = "imported"`. It reads the old ADE's `orrery.db` in its usual place (`%APPDATA%\com.kouji.orrery` on Windows, `~/Library/Application Support/com.kouji.orrery` on macOS, `$XDG_DATA_HOME` or `~/.local/share` + `/com.kouji.orrery` on Linux), or the one `--from` names. `--check` counts what would come over and changes nothing; with no database it says `found: false`. `--skip` brings nothing and writes `old-ade = "skipped"`, so Orrery Desktop stops asking. Running it again brings only what is new. `--json`: `{ found, file, projects, agents, skipped: [{ name, why }], imported: { projects, agents }, migration }` (`projects` and `agents`: what the database holds; `imported`: what was added, or would be with `--check`; `migration`: `"imported"`, `"skipped"` or `null`). |
| `orrery ade import --source cmux [--check] [--from <file>] [--skip] [--json]` | The same from cmux (macOS): its workspaces as `[[projects]]` and the terminals running an agent as `[[agents]]` (the agent's `kind` is the launcher, its `sessionId` the `session`), then `[migration] cmux = "imported"`. It reads the newest `session-*.json` in `~/Library/Application Support/cmux` (not a `-previous` or `.schema-v*` copy), or the file `--from` names, on any system. `--source` takes `old-ade` (the default) or `cmux`. `--check` never fails on the file: `--json` adds `source`, `state` (`found`, `none`, `os`, `unreadable`, `format`), `problem` (what is wrong, and what to do), `version`, `savedAt` (RFC 3339), `savedSecs`, `behind` (`{ browsers, hosts, previews, names }`), and per row what the desktop needs (`old.projects[]`: `group`, `layout`, `tab`; `old.agents[]`: `id`, no `launcher` for a shell). An import with a problem exits with it and the fix. `--skip` writes `cmux = "skipped"`. In Orrery Desktop, Settings › Migrations does the same as sessions in folders. |
| `orrery-desktop [--home <dir>] [--node <url>] [--workspace <dir>] [--token <token>] [--dev <checkout>]` | [Orrery Desktop](../use/desktop.md), on Windows and macOS. `--home` is the Orrery home (`ORRERY_HOME`), `--node` the node to connect to (this machine's, started when missing, by default), `--workspace` the folder sessions start in (the current one by default), `--token` a token another machine's node issued. Each has its [variable](environment.md#orrery-desktop). `--dev` compiles its screens from an Orrery checkout and loads them again when a file is saved (for working on the app; `pnpm desktop:dev` runs it). On any other system it exits and says to run `orrery` in a terminal. |
| `orrery machine add <name> <ssh-address> [--no-check]` | Save another computer Orrery Desktop reaches over SSH: `[machines.<name>] ssh` in your `config-ade.toml`. First it runs `ssh <ssh-address> orrery --version` and, when that fails, says why and the fix (ssh missing, the machine unreachable, `orrery` not installed there). `--no-check` saves without connecting. A machine joined to a relay is refused, with the two ways out: `--no-check` saves one it cannot reach, and still refuses a joined one that answers. The address is what `ssh` takes: `me@box`, a `Host` from your SSH config, `ssh://me@box:2222`. A name is letters, digits, `-` and `_`; adding a name again replaces its address. |
| `orrery machine list [--json]` | The machines, from your file and the workspace's (the workspace's wins). `--json`: `[{ name, ssh }]`. |
| `orrery machine remove <name>` | Forget a machine: its table leaves your file. A machine set in the workspace's file is named there, with the file to edit. |
| `orrery node --stdio --machine <name or id>` | One connection on stdin and stdout to a machine of your account, through the relay: one JSON message a line each way, no session opened. It is how Orrery Desktop reaches a relayed machine (`orrery node --stdio`, without `--machine`, is this machine's own node, for SSH). Refused with the fix when you are not signed in (`orrery login <relay>`), the machine is unknown (`orrery machines`) or offline, or the relay cannot be reached. |
| `orrery node leave` | Forget this machine's enrolment with its relay: the link stops, the node stops and no longer starts at login. The configuration the cloud delivered stays in `config.toml`, and the machine stays on the account until it is removed in the web app. Not joined: says so, exit 0. |

**Limits**
- Quitting Orrery Desktop leaves its sessions running in the node; `orrery node down` stops them.
- `orrery machine add` checks with `ssh -o BatchMode=yes`: a machine that asks for a password fails the check. Set
  up a key, or save it with `--no-check`. The check waits up to 10 seconds to connect.
- `orrery machine` writes only your file (`~/.orrery/config-ade.toml`); writing the key by hand does the same.
- `orrery machine` (Orrery Desktop's SSH machines) is not `orrery machines` (your Orrery Cloud machines).
- `orrery ade import` only reads the old database, read-only; the old ADE keeps working. With the old ADE running,
  what it has not written yet is not seen: run the import again later.
- An agent whose folder is gone, or with no CLI recorded, stays behind and is named in the output. A project is
  known by its path and an agent by its folder: renaming one by hand is safe, but the next import adds the old
  name again if its folder is no longer in your file.
- Tickets, comments, models, efforts and the old ADE's extensions stay behind. `orrery ade import` writes only your
  file, never a workspace's.
- `--source cmux` without `--from` works on macOS only; elsewhere it answers `state: "os"` ("cmux runs on macOS only").
- cmux's file is only read, while cmux may be writing it: what it had not saved yet is not seen. Only `version = 1`
  is read: a newer one says "cmux saved this in a newer format (version N): update Orrery, then import again".
- Dates: cmux's `createdAt` as Swift's reference-date number or an ISO 8601 string; neither, the file's time.
- From cmux, `[[agents]]` need an agent and are known by their folder: a plain shell stays out, and two terminals in
  one folder come as one. The desktop app's import brings both, and a two- or three-pane split as one tab (split
  sizes are not kept). Browser tabs and previews stay behind, counted. An agent's conversation comes only when cmux
  recorded it (`cmux hooks setup`).

## The node

| Command | Does |
|---|---|
| `orrery node up [--install] [--listen <addr>]` | Start this machine's node in the background. |
| `orrery node down [--uninstall]` | Stop it. |
| `orrery node status` | Whether it runs, where, and its sessions. Exits 1 when no node runs. |
| `orrery node list [--json]` | The nodes this machine knows: each id (its key's fingerprint), whether it runs, its process and address, and which is the default (`*`). `--json`: `{"nodes": [{id, default, running, pid, http, version}], "default": id}`. Limit: one node per Orrery home today; several nodes on one machine take one `ORRERY_HOME` each. |
| `orrery node default [<id>]` | Print the default node's id, or make `<id>` the default (writes [`node.default`](config-keys.md#node-and-session)). The default is the node a command reaches when neither `--node` nor `ORRERY_NODE_ID` names one; the first node started becomes it. Without an id and with no default yet: exits 1 and says how to set one. An id this machine does not know is refused (exit 2) with `orrery node list`. |
| `orrery node token [--name <name>]` | Issue a token for a client on another machine. |
| `orrery node run [--listen <addr>]` | Run the node in the foreground. |
| `orrery node --stdio` | Carry one connection between stdin and stdout and this machine's node, one JSON message per line: how Orrery Desktop reaches a machine (`ssh <host> orrery node --stdio`). It starts the node when none runs, so nothing else is needed on that machine. |
| `orrery node notify --state <working\|needs-you\|done\|failed> [--terminal <id>] [--ask permission] [--text <words>] [--stdin]` | Tell the node what the agent in one of its terminals is doing: what an agent CLI's hooks run ([Launchers](../extend/launchers.md#state)). The terminal is `$ORRERY_TERMINAL` when `--terminal` is not given; outside a node's terminal it does nothing. `failed`: its reply failed, so it needs you and asks nothing. `--ask permission` (with `--state needs-you` only) says the needs-you is a permission prompt, which the desktop's Needs you can answer with the launcher's [`answers`](../extend/launchers.md#answers); `--text` gives its words, kept to 300 characters; `--stdin` reads the hook's JSON from stdin and takes the words from it: `message` for `--ask` when `--text` is not given, `prompt` and `tool_name` (the tool that finished) with `working`, `last_assistant_message` with `done` ([Read what was said](../automate/wire.md#read-what-was-said)). It reads at most 1 MiB and waits half a second; JSON that does not read, or comes later, is no words, and the state is sent all the same. Stdin is never read without `--stdin`. Prints nothing; a failure, `--ask` without `--state needs-you` included, says why on stderr and exits 1, never 2. |
| `orrery node asking --tools <names> [--terminal <id>]` | Say which tool the agent is about to ask a permission for: what a CLI's hook runs before its prompt ([Launchers](../extend/launchers.md#answers)). The terminal is `$ORRERY_TERMINAL` when `--terminal` is not given; outside a node's terminal it does nothing. Reads `tool_name` from the hook's JSON on stdin, at most 1 MiB, and waits half a second. `--tools` is a comma-separated list of the tools whose prompt the launcher's `answers` keys answer; only those get Allow and Deny. JSON that does not read, or names no tool, gets no buttons. Prints nothing and exits 0, so it decides nothing for the CLI. An older `orrery` does not know it and exits 2. |
| `orrery node join [<relay>] [--cloud <url>] [--name <name>] [--env-file <path>] [--force] [--no-autostart]` | Enrol this machine with Orrery Cloud through a relay, once: joined already prints `already joined as <name>` and exits 0 (`--json`: `{"already": true}`). `--force` pairs again as a new machine. It installs the autostart unless `--no-autostart`. See [Orrery Cloud](../use/cloud.md). |

### Which node and which session

`orrery command` (below) acts for a node and, to run an action, a session. The node is the first that is named, most specific first:

1. `--node <id>`;
2. `ORRERY_NODE_ID`, which a node sets in every terminal it starts ([Environment](environment.md#set-by-orrery-for-what-it-starts));
3. `node.default`.

The session is `--session <id>`, else `ORRERY_SESSION`. Nothing falls back silently. A named node that is gone, one that is not running, a terminal that outlived its node (a stale `ORRERY_NODE_ID`) and a missing session are each refused with exit 2 and the fix on stderr.

## The app's actions

What an agent, a script or a person typing in a session can ask the app to do ([What agents can do in the app](../automate/agents-in-the-app.md)).

| Command | Does |
|---|---|
| `orrery command list [--node <id>] [--json]` | Every action extensions exposed, with its title and description. `--json` prints what the node answered, for a script. |
| `orrery command show <id> [--node <id>]` | One action in full: its description, the extension it comes from, its input and what it returns. |
| `orrery command run <id> [--input '<json>'] [--node <id>] [--session <id>]` | Run it for a session and print its result as JSON. `--input` is a JSON object (default `{}`); single quotes keep the shell off it. `--input -` reads it from standard input. |

```bash
orrery command run orrery.session.list
orrery command run orrery.session.rename --input '{"id":"s-k3m9x2aa","name":"stripe-retry"}'
orrery command run orrery.session.create --input '{"agent":"codex","prompt":"Fix the double refund."}'
orrery command run orrery.session.remove --input '{"id":"s-k3m9x2aa"}'
orrery command run orrery.session.rename --input - < rename.json
```

Use `--input -` for text with quotes or line breaks: every shell quotes those differently.

`--session` is the terminal that asks (`t-5f0c9a1e-01`); the `id` in the input is the saved session's, from [`orrery.session.list`](../automate/agents-in-the-app.md#sessions).

Exit codes: `2` a usage mistake (a bad `--input`, no node, no session), `4` refused by the node or the app (no window open, an unknown or unexposed action, an input that does not fit, no answer in time), `6` the node could not be reached. Every refusal prints the fix on stderr.

**Limits**
- `--input -` takes at most 1 MB of UTF-8, with or without a byte order mark. With nothing piped in (standard input is a terminal) it is refused, exit 2. A pipe that never closes keeps the command waiting.
- Windows PowerShell 5.1 may turn letters with accents into `?` in a pipe: write them as `\u00e9`, or use PowerShell 7.
- A run in a session's own terminal also shows the node [`ORRERY_SESSION_PROOF`](environment.md#set-by-orrery-for-what-it-starts). With another `--session` or `--node` it does not, and an action that writes in the session's name refuses it. Nor does it inside tmux, screen or zellij, which cannot tell which session it is: run it outside.
- With another session's `--session`, the app is told which session the command runs in, and what that one may not do stays refused. A program that clears `ORRERY_SESSION` does not say it.
- The Orrery app must be open on this machine: with no window the call is refused at once. Only this machine's node is reached.
- A window takes up to 1 second to be reachable after it connects, and up to 15 seconds after a node restarts. A call in that time can be refused; run it again.
- The session is a terminal id shown in a window's tabs; one the app does not show is refused.
- `list` and `show` wait up to 10 seconds, `run` up to 40.
- Only actions with `exposed = true` are listed, shown or run. An action that is not exposed answers as unknown.
- Nothing asks the person before an exposed action runs, unless the action asks by itself (`orrery.feedback`; [`orrery.session.create` and `remove`](../automate/agents-in-the-app.md#limits-of-create-and-remove)). There is no switch or log: any program in a session can run an exposed action.

## Orrery Cloud

| Command | Does |
|---|---|
| `orrery login <relay> [--cloud <url>] [--name <name>]` | Sign this terminal in with a device code. |
| `orrery logout` | Forget this terminal's sign-in. |
| `orrery machines` | Your machines, and whether each is online. |
| `orrery sessions` | The sessions on your machines. |
| `orrery handoff <session> --to <machine> [--include-untracked \| --skip-untracked]` | Move a session to another machine, with its uncommitted work. |

## Providers, models, profiles

| Command | Does |
|---|---|
| `orrery providers [list]` | Every provider kind and every setup. |
| `orrery providers add <kind> [flags]` | Set one up. One of Orrery's own that is not installed is installed first (network needed). See [Providers and models](../use/providers.md). |
| `orrery providers remove <name>` | Forget a setup and its sign-in. |
| `orrery providers status [<name>]` | Whether each setup has a key. Exits 5 when one needs one. |
| `orrery models` | Every model your setups serve. |
| `orrery models add <provider> <model> [--use]` | Add a model id to a setup. |
| `orrery profile list` | Every profile, `default` first. |
| `orrery profile show <name>` | One profile, env values masked. |

## Configuration and trust

| Command | Does |
|---|---|
| `orrery config explain <key>` | Where a key's value came from, and why it does not count when it does not (`unused` in `--json`). |
| `orrery config set <key> <value> [--layer user\|workspace]` | Write one key. A name nothing reads, or a value the key cannot take, is refused with exit 2 and nothing is written. |
| `orrery config unset <key> [--layer user\|workspace]` | Remove one key. |
| `orrery init [--profile <name>]` | Write a starter `.orrery/config.toml`. |
| `orrery import [--from <harness>]` | Import configuration from another harness. |
| `orrery trust grant [<path>]` | Trust a workspace. |
| `orrery trust revoke [<path>]` | Forget the answer for a workspace. |
| `orrery trust endpoint <url>` | Let keys go to an endpoint that is not their provider's own host. |
| `orrery trust forget-endpoint <url>` | Forget the answer for an endpoint, so the next request asks again. |
| `orrery trust list` | Every stored answer, workspaces and endpoints. |
| `orrery permissions explain <call> [--subject <s>]` | Which rule decides a call. |

## Extensions

| Command | Does |
|---|---|
| `orrery install <source> [--to user\|workspace] [--user] [--link] [--yes] [--force] [--index <path>] [--json]` | Install an extension. Each step it reaches goes to stderr as it starts (`orrery: downloading <source>…`, then `verifying`, `installing`; a folder has no download). With `--json` each step is one JSON line on stderr instead, `{"step":1,"of":3,"verb":"downloading","id":"jira"}`, which the desktop app shows as progress: `of` is 2 for a folder, 3 otherwise; `id` is the id asked for (a path's folder name), not yet the manifest's. Limits: other stderr lines (errors, notices) stay plain text, so skip what does not parse; stdout is unchanged; a failed step ends the lines early and the exit code says how it ended; turning a turned-off extension back on prints no step. At a terminal it asks once, `Install it? [y/N]`, showing what it requests and each mod's reach card; `--yes` grants everything without asking, and with neither a terminal nor `--yes` the requests are denied. One of Orrery's own ids from any other source is refused, `--force` or not. `<source>` is an id (`jira`, `jira@0.4.0`, or one of Orrery's own such as `relay`), `github:owner/repo[#id][@version]` or a GitHub URL (the repository's release zips, hash-checked against `SHA256SUMS`; several extensions need `#id`), `npm:<pkg>`, `acp:<id>` (an agent from the ACP registry, run as the provider `<id>`, or `<id>-acp` when `<id>` is one of Orrery's own; `--index` reads another registry file; see [Other agents in Orrery](../use/other-agents.md)), or a path: an extension folder, a release zip, or a folder of extensions with `#id`, each checked like a release install (`--link` to use a folder in place); another git URL still clones. `crate:` is refused with the fix. `GITHUB_TOKEN` or `gh auth` raises GitHub's 60-an-hour limit. See [Install and manage](../extend/install.md). When it succeeds, the open Orrery window reloads its extensions ([below](#reload-in-the-open-window)). |
| `orrery ext pack [DIR] [--lang <name>] [--target <triple>] [--out <dir>]` | Check `DIR/orrery.toml` (default `.`) and write its release zip `<id>-<version>[-<target>]-<lang>.zip` into `--out` (default `.`). `--lang` picks a `[lang.*]` table (default: compiled, node, python); `--target` is a compiled language's triple (default this machine's), refused for any other. It packs only: nothing is built or uploaded. See [Publish](../extend/publish.md#what-a-pack-leaves-out). It leaves out `.git`, the output folder, `target/` for a compiled language, every `[pack] exclude` pattern, and `node_modules` when no Node program runs (views only), and says so on stderr: `left out node_modules (no Node program): N files`. A grant path outside the workspace, or a pattern that leaves out a file the manifest names, is refused with the fix. Limits: links are skipped, never followed (a named file that is a link is refused); a left-out folder is counted up to 100 000 files (`100000+`); checks the program by name, not that it runs; a file over 4 GiB is refused. |
| `orrery ext check [DIR] [--json]` | Check an extension folder (default `.`, or an `orrery.toml`) without installing, linking or starting it: the manifest, every `[requires] read`/`write` path ([Manifest](../extend/manifest.md#requires)), the `[listing]` text, that each file the manifest names (views, panes, mods, the program) is a plain file in the folder, and that `ext pack` keeps it. Every problem is one line with its fix, then a count; a clean folder prints `ok: <id> checks clean`. Exits 0 when clean, 1 on any problem. `--json`: one line, `{ ok, id, problems: [..], notes: [..] }`. Limits: a manifest that does not parse stops at its first refusal; views are not compiled (the app compiles them when it loads them: `orrery ext dev`); nothing in the folder is run, so a program that fails at start is `ext test`'s to find. |
| `orrery remove <name> [--from user\|workspace] [--user] [--purge-config]` | Remove one. Its `[extensions.<name>]` table in your user `config.toml` is kept, so installing it again picks its settings back up; `--purge-config` deletes that table too (only that one, from the user layer). One of Orrery's own (`git`, `builtin`, a provider…) is turned off with `[extensions.<id>] enabled = false` instead, its folder and its table kept whatever is passed; `orrery install <id>` turns it back on. `ratatui` is refused. When it succeeds, the open Orrery window reloads its extensions ([below](#reload-in-the-open-window)). |
| `orrery ext list [--watch] [--json]` | Every extension in `~/.orrery/extensions` and the project's `.orrery/extensions`: ID, VERSION, FROM, RUNTIME, STATE, PID, MEM, CPU, UP, RESTARTS, RESIDENT (from 90 columns; `--json` always has it), and a totals line. Under 90 columns, CPU, UP and RESIDENT are dropped. A copy hidden by the project's is listed as `shadowed` under it. `--watch` redraws every second. |
| `orrery ext browse [query] [--updates] [--kind k] [--tag t] [--sort name|added|updated] [--json]` | One list of every extension, installed or not: what `ext list` knows merged with the list (`extensions.json` from `orrery-releases`, or a `.json` `[registry] index`). Each row is marked in a glyph and a word: `● installed` (or `● unloaded` when turned off), `○ available`, `↑ update <version>` when the list has a newer version. Columns ID, VERSION, STATE, KINDS, ABOUT (author and description, or `comes with Orrery`); 60 to 89 columns drop KINDS, under 60 only ID and STATE. Then the totals, and a line when the list is not fresh. `--updates` keeps only the updates; a query keeps rows whose id, description, author, keywords or kinds contain it; `--kind` (client, provider, session-store, tools, commands, ui, agents, agent for an [ACP agent](../use/other-agents.md); another word is refused) and `--tag` (a keyword, any case) narrow further; `--sort added` or `updated` puts the newest first and undated rows last (default: installed first, then by id). `--json`: `{ list: { source, age_secs, offline, failed }, extensions: [rows], totals: { all, installed, updates, unloaded } }`, each row `{ id, version, kinds, author?, description?, installed, loaded, builtin, update?, mark, subtitle, keywords?, source?, repository?, added?, updated?, npm?, capabilities? }` (`npm` the package the list names, `capabilities` the `[requires]` keys it asks for, each only when the list entry has it). |
| `orrery ext ps [--watch] [--json]` | One row per running process, the kernel first (with `orrery node up`). |
| `orrery ext show <name>` | Its folder, the copy it shadows, and what it registered. |
| `orrery ext test [<name\|path>]` | Run an extension's tests against the mock broker. |
| `orrery ext dev <path>` | Link the extension in `<path>` into the home in use instead of copying it, after the checks and the consent of `orrery install`. It is loaded from its folder and listed `dev`; Orrery Desktop reloads its views when its files change, and its process restarts. A change to its `[requires]` asks the consent again. See [Views](../extend/views.md#link-it-see-it-reload). Limits: a folder on this machine only; files imported from outside the folder do not trigger a reload. When it succeeds, the open Orrery window reloads its extensions ([below](#reload-in-the-open-window)); so do `--off` and `--rebuild`. |
| `orrery ext dev --off <id>` | Remove the link. The folder is left alone. |
| `orrery ext dev --rebuild <id>` | Build a linked extension's Rust views again (`cargo build --target wasm32-wasip2 --release` in each `rust` crate, the `.wasm` copied to `entry`), without linking again; Orrery Desktop reloads a `.wasm` that changed. A failed build prints cargo's error, keeps the last good `.wasm` and exits non-zero. Refused when `<id>` is not linked or has no Rust view. See [Views in Rust](../extend/views.md#in-rust). |
| `orrery ext new <name> [--lang node\|rust\|python]` | Scaffold an extension in `./<name>`: its `orrery.toml` (id, version, `[listing]` title and a placeholder description), one tool `hello` that greets, a test and a README with the run, test and install commands ([Write your first extension](../extend/first-extension.md#or-start-from-a-scaffold)). `--lang` defaults to `node`. Refused when the folder exists, or when the name is not lowercase words joined by `-` (2 to 32 characters, not `orrery-…`), each with the fix. Nothing is built or installed. |
| `orrery ext new <name> --view rust\|tsx` | Scaffold a Workspace extension with one view for Orrery Desktop and no process: `orrery.toml` with `[surface.panel]`, and either `views/panel.tsx` or a Rust crate in `views/panel/` (`Cargo.toml` asking for `orrery-view` at this `orrery`'s version, `src/lib.rs` with a `View` and its test) built to `views/panel.wasm`. Same name and folder rules as `--lang`, which it replaces. Nothing is built: `orrery ext dev ./<name>` builds and links it ([Views in Rust](../extend/views.md#in-rust)). |
| `orrery client new --from ratatui <name>` | Scaffold your own client in `./<name>`: a Cargo project on the ratatui client library, with one example component, its `orrery.toml` and a README ([Build your own client](../extend/your-own-client.md)). Refused when the folder exists, or when the name is not lowercase letters, digits and dashes. `--from ink` is retired and refused. |
| `orrery ui preview <surface> [--name <id>] [--data <file>] [--width <n>] [--mono] [--fixture <file>] [--now <ms>]` | Draw an A2UI surface headless, as the TUI draws it, and print it ([Preview a surface](../extend/components.md#preview-a-surface)). `<surface>` is a mod file, a `createSurface` message or `{catalogId, components}` file, `<ext>.<id>` from an installed extension, or an `orrery.toml` with `--name` (a `[surface.<id>]`). A mod file is checked as the host loads it and its reach card goes to stderr; a mistake exits 2 naming the JSON path and the fix, a path that resolves to nothing is a warning and exits 0. `--data` is laid over the starting data model. `--width` 20 to 500, default 80. `--fixture` also writes a conformance scenario. `--now` sets "now" for `formatRelative` and `formatDate`. Limits: feeds are not fetched; the size limits are not checked; colour is ANSI-16, plain text in a pipe or with `NO_COLOR`; nothing is focused or interactive. |
| `orrery mcp list` | Declared MCP servers. Starts nothing. |
| `orrery mcp tools <server>` | Connect to one and list its tools. |
| `orrery mcp login <server>` | Sign in to a server declared with `oauth = true`: opens the authorization page, catches the answer on a local port, and keeps the token outside the config. |
| `orrery skills list [--agent <name>]` | Discovered skills. |
| `orrery skills show <name>` | One skill. |
| `orrery skills install [--agent <id>]… [--yes]` | Write Orrery's own skill, and a short marked block in the instructions file, for the agent CLIs on this machine (Claude Code, Codex, GitHub Copilot, pi, Gemini CLI), so they know `orrery command`. Always your user-level folders, never a project. Asks which agents unless `--agent` (repeatable) or `--yes` (every agent found) answers; with no terminal and neither, exits 2 and shows both. Saves the answer as [`skills.install`](config-keys.md#skills). Run again, it writes nothing new. |
| `orrery skills update [--agent <id>]…` | Write the current text where Orrery's skill is installed, the folders of your accounts included. |
| `orrery skills uninstall [--agent <id>]… [--yes]` | Remove exactly what `install` wrote. Asks first unless `--agent` or `--yes`. |
| `orrery skills status [--json]` | For each agent CLI found, and each of [your accounts](../extend/launchers.md#account) of it whose folder is there: not installed, installed, update available, changed by you (kept), or markers damaged. `--json`: one object a line, every known agent. |

**`skills install` limits**
- It writes into other tools' folders, in your real home folder even when `ORRERY_HOME` is set: a dev build writes the real agent folders, and only the `skills.install` key stays in `ORRERY_HOME`. An agent is found when its own folder exists there.
- Where it writes: Claude Code `~/.claude/skills` and `~/.claude/CLAUDE.md`; Codex `~/.agents/skills` and `~/.codex/AGENTS.md`; GitHub Copilot `~/.copilot/skills` and `~/.copilot/copilot-instructions.md`; pi `~/.pi/agent/skills` and `~/.pi/agent/AGENTS.md`; Gemini CLI `~/.gemini/skills` and `~/.gemini/GEMINI.md`. Cursor is not supported.
- `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`, `GEMINI_CLI_HOME` and the like are ignored: the default folders are the ones written, and those of the accounts in your `config-ade.toml`.
- `install`, `update` and `uninstall` do an agent and all its accounts; `--agent` cannot name one account. In `--json` an account's line has `account`, its name. A Codex account gets its `AGENTS.md` only, as every one reads the same skills folder. A Gemini account gets both in `.gemini` inside its folder, where Gemini CLI reads them. An account's key is never asked for. An account whose folder is gone is skipped, and one that breaks a rule is named by `status`.
- Codex reads user skills only from `~/.agents/skills`, which pi and Gemini CLI also read: with Codex installed, those two see the skill twice, under one name and with the same text.
- Orrery edits only between one `<!-- orrery:start -->` line and one `<!-- orrery:end -->` line. A file with a marker missing or doubled is refused (that agent only) with the fix; text you wrote inside the markers is overwritten; an instructions file that `uninstall` leaves empty is deleted.
- A skill file you changed is kept and said, by install, update and uninstall; delete it to get Orrery's text back.
- An agent installed later is picked up at the next install, or at a desktop start when the key is `"all"`.
- The block tells the agent to do nothing when `ORRERY_SESSION` is not set, so it costs the agent a few lines outside Orrery.

**`ext browse` limits**
- Read-only: it installs, updates and removes nothing; `orrery install <id>` does.
- The list is fetched each time (cached by ETag under `~/.orrery/registry/index-cache/`). Offline, the cached copy is used and a line says how old it is; with nothing cached it exits 6 and names `orrery install <source>`, which needs no list.
- A built-in (one that comes with Orrery) is never marked `update`: it updates with Orrery.
- An update is a newer semver in the list than the installed manifest's. An extension installed from a git URL or a folder that the list does not have is listed as installed, never as an update.
- A signed `.toml` `[registry] index` has no descriptions to list: `ext browse` reads Orrery's public list instead, unless the managed layer forbids it, which is refused with the fix.
- Kinds of an extension the list does not have come from its manifest (`provides`): a provider, session store, client, tools (MCP included), commands, UI, agents.

### Reload in the open window

When `orrery install`, `orrery remove` or `orrery ext dev` (`--off`, `--rebuild` too) succeeds, it asks the open Orrery window to read the extension folders again, as `orrery command run orrery.extensions.reload` does, through the node `orrery command` reaches (`--node` is not taken: `ORRERY_NODE_ID`, else `node.default`). When the window reloaded, one line says so on stderr: `reloaded in the open Orrery window`. Stdout and the exit code are unchanged.

**Limits**
- No node, or no window open on it: nothing happens and nothing is said; the app picks the change up at its next start.
- Any terminal of this computer works, in a session or not. One left open from before the node was restarted (its `ORRERY_NODE_ID` names a node that is gone) reaches nothing, and the command says so: open a new terminal, or press Refresh in Add-ons.
- The node relays to one window: the one showing the terminal's session (`ORRERY_SESSION`), else the one that connected last. Another open window keeps its list until it reloads.
- Best effort: a node or window older than Orrery desktop 0.30.21 has no such action, and the command stays silent. It waits at most a few seconds for the answer.
- With `--json` the window is still told, but no line is written: stderr holds JSON lines there.
- A failed install, remove or link tells nothing.
- Add-ons in the app runs `orrery install` itself, so the window reloads twice there: harmless.

## Registry (administrators)

| Command | Does |
|---|---|
| `orrery registry init --index <path> [--key <path>] [--key-id <id>] [--expires <instant>]` | Make a signing key and an empty index. |
| `orrery registry add --index <path> --id <id> --version <v> --source <src>` | Pin one version. `src` is `crates-io:<name>`, `npm:<name>` or `url:<url>`. |
| `orrery registry sign --index <path> --key <path>` | Sign every pin, then the document. |
| `orrery registry verify --index <path> [--key <hex>]` | Check an index the way an install does. |

## Records, workflows, evals

| Command | Does |
|---|---|
| `orrery ledger [--session <id>] [--subject <s>] [--rule <r>] [--stream load\|audit\|telemetry] [-n <n>]` | What was decided, and by which rule. |
| `orrery telemetry [--session <id>] [-n <n>]` | Model requests and routing decisions. |
| `orrery workflow check <file>` | Typecheck a workflow. Starts no kernel. |
| `orrery workflow run <file> [--max-tokens <n>]` | Run one. |
| `orrery eval run <suite> [--profile <a,b>] [--model <a,b>] [--format <f>]` | Run an evaluation suite. |
| `orrery eval compare <run-a> <run-b>` | Compare two runs. |
| `orrery eval replay <run> --case <id>` | Re-open one case. |

## Slash commands

Typed in a session; [The TUI](../use/tui.md#commands) lists them all.

| Command | What it does |
|---|---|
| `/extensions` | Opens the list of every extension ([In a session](../extend/install.md#in-a-session)). Down a pipe, it names `orrery ext list` and `orrery ext ps`. |
| `/extensions reload` | Attaches what is installed and not attached, restarts what was updated, detaches what was removed, and says what changed, by id. Installing attaches nothing by itself; a removal detaches at once ([Attaching](../extend/install.md#attaching-extensions-reload)). |
| `/ps` | Opens the processes view of `/extensions` (what `p` shows there): one row per process, the kernel's first. Down a pipe, it names `orrery ext ps`. |
| `/ext restart <id>` | Stops the extension's process, forgets its crashes and starts it again. What it placed, marked `stopped`, is live again. `/ext` alone prints the usage. |

**Limits**
- Only a process extension loaded in this session: a linked one runs in the harness and has no process, and an unknown id is refused, naming `orrery ext list`.
- If it crashes again while starting, the reply says why and the surfaces stay `stopped`; `orrery ext show <id>` has its output.
- `restart` is the only subcommand.
- Down a pipe (`orrery run -p`) slash commands are not run: restart from a session (the TUI, or `serve` + `attach`).

The ones about sessions:

| Command | What it does |
|---|---|
| `/resume` | Lists this workspace's other sessions, newest first (first prompt, last used, turns); Enter switches to one in place, Esc closes ([Sessions](../use/sessions.md#from-inside-a-session-resume)). |
| `/resume <id>` | Switches at once; an unambiguous prefix of the id is enough. |

**Limits**
- Refused during a turn or while sub-agents work: finish or stop it with Esc first.
- The earlier turns are not drawn again, and a cut-off run, sub-agents and extension state are not restored: that is `orrery --resume <id>`.
- Down a pipe (`orrery run -p`) it is refused: use `orrery --resume <id> run -p "..."`.

The ones about the context:

| Command | What it does |
|---|---|
| `/compact [N] [prompt]` | Summarise the conversation: `N` recent turns stay, and the prompt steers it and goes in the top until the next compaction. |
| `/context` | What fills the window, by part. |
| `/skill:<name> [args]` | Load a skill, with your arguments added, as your next message. Reaches a skill hidden from the model. |

**Limits**
- During a turn `/compact` waits for the turn to end, and Esc takes it back.
- Down a pipe (`orrery run -p`) they are not run: use `orrery session compact` and `orrery context`, or `serve` + `attach`.

The ones that write configuration:

| Command | What it does |
|---|---|
| `/mods:create [what it shows]` | Make a mod with the agent: it asks what it shows and where, sketches it for you to confirm, asks where to keep it (this project or you everywhere), then writes and checks its file and says where. Loads the built-in `create-mod` skill ([Mods](../extend/mods.md#make-one-with-the-agent)). |
| `/ui` | Lists what is placed now: id, placement (`inline`, `footer`, `band`, `pane.left`, `pane.right`, `hidden`), owner (`ext:<id>`, `agent`, `config`) and state (`live`, `loading`, `stopped`). |
| `/ui move <id> <placement>` | Writes `[ui.placements."<id>"] placement = "<placement>"` to the user `config.toml`, and moves it in this session at once. |
| `/ui hide <id>` | The same with `placement = "hidden"`. |
| `/ui save <id>` | Writes where `<id>` is now, so the next session places it there too. |

Writing the key by hand does the same from the next session on.

**Limits**
- Text subcommands only: the `m`, `h` and `s` keys of the designed list are not built yet.
- An id is a config key per id, not per owner: two owners using the same id both move.
- An id holding a `"` cannot be written, and is refused with that reason.
- `save` needs the id placed now; `move` and `hide` take an id that is not placed yet.
- The move in this session lasts until the session ends; the key is what persists. Remove the key (`orrery config unset 'ui.placements."<id>".placement'`) to give the owner its choice back.
- Closing one surface for this session only (dismiss) is not a `/ui` subcommand.

## Exit codes

`0` ok · `1` task failed, or `--until` never passed · `2` usage · `3` budget · `4` denied · `5` needs a key or sign-in · `6` kernel or transport failure, an agent that went in circles, or a default the first run could not install · `130` Ctrl+C during the first run's install.
