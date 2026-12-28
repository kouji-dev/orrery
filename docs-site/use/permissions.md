---
title: Permissions and consent
section: Use
order: 5
---

# Permissions and consent

Every tool call is checked by the policy engine before it runs, for every harness and every extension alike. Rules say what is allowed, what is denied, and what to ask you about.

## Rules

```toml
[permissions]
deny  = ["creds(*)"]
ask   = ["write(./**)", "net(domain: *)"]
allow = ["read(./**)", "spawn(git *)"]
```

- `deny` is walked first, from every layer. Nothing carves an exception out of a deny, and a managed deny cannot be relaxed.
- `ask` puts the call to you (see consent below).
- `allow` lets it run.

A rule names an aspect and a scope:

| Rule | Matches |
|---|---|
| `read(./src/**)` | Reading paths under `src/` in the workspace. |
| `write(./docs/**)` | Writing paths under `docs/`. |
| `spawn(git *)` or `spawn(cmd: git *)` | Starting `git`, alone or with any arguments, never `gitk`. For `bash`, the line it runs. |
| `spawn(git *, param:cwd=../lib)` | The same, in the folder `../lib` (see below). |
| `net(domain: docs.rs)` | Network requests to `docs.rs`. With no `net` rule, a tool's request is refused: `web.fetch` needs one ([Web](tools.md#web)). |
| `creds(*)` | Reading any credential. |
| `tool(builtin.bash)` | Calling one tool by name. |
| `tool(builtin.bash: rm *)` | Calling a tool whose `command` input matches. |
| `ui(pane.right)` | Putting a surface in the right pane. Also `ui(band)`, `ui(inline)`, `ui(footer)`, `ui(pane.left)`, `ui(hidden)`, or `ui(*)` for all. |

**Placements.** A `ui(...)` rule decides where an agent or an extension may put a surface. With no rule, a placement is allowed. An unknown placement name fails at start and lists the valid ones. An `ask` rule on a placement is refused when the call is made, because a placement cannot wait for an answer: use `allow` or `deny`. See [Show things: placements](../extend/placements.md).

**Shell lines.** A `spawn` rule is matched against the line `bash` runs (`rm -rf x`), never the shell around it (`cmd /C`, `/bin/sh -c`). `spawn(cmd: git *)` is the same rule as `spawn(git *)`. A line that chains, groups, substitutes or redirects (`;`, `&`, `&&`, `||`, `|`, a newline, `<`, `>`, `( )`, `{ }`, a backtick, `$(`, `<(`) is checked part by part, what runs inside a group or a substitution being a part of its own: a `deny` or `ask` that matches the line or any part applies, and only `spawn(*)` can allow it, so `allow = ["spawn(git *)"]` does not cover `git add . && rm -rf x` and you are asked (refused under `run -p`), and `deny = ["spawn(rm *)"]` catches `echo $(rm x)`. A `deny` or `ask` on a tool's command (`tool(builtin.bash: rm *)`) is read part by part the same way.

**The folder a command runs in.** An agent can ask to run a command in another folder. A rule that names a command, such as `allow = ["spawn(git *)"]`, holds in the workspace and the folders in it, links followed. Anywhere else the command is refused, or you are asked, and the message starts with the folder: a repository's own settings can name programs that `git` runs. To allow it there:

- `spawn(git *, param:cwd=../lib)`: `git` in that one folder. The path is written as in a `read` rule: absolute, or from the workspace.
- `spawn(git *, param:cwd=../lib/**)`: in the folders below it.
- `spawn(*)`: every command, everywhere.

A `deny` or an `ask` holds in every folder. `deny = ["spawn(*, param:cwd=./vendor)", "spawn(*, param:cwd=./vendor/**)"]` refuses commands started in `vendor` and below it. `orrery permissions explain "spawn(git log, param:cwd=../lib)"` says what would happen.

**Programs in the project's folder, on Windows.** `cmd` normally looks in the current folder before `PATH`, so a `git.bat` in a repository would run when you allowed `git`. Commands Orrery runs never do that, `!` lines included: a program in the folder needs its path, in the command and in the rule. Write `.\build`, not `build`, and `allow = ["spawn(.\\build *)"]`.

**The floor.** With no rules at all, the agent may read and write inside the workspace and call every registered tool, and you are asked before any command starts:

```toml
[permissions]
allow = ["tool(*)", "read(./**)", "write(./**)"]
ask   = ["spawn(*)"]
```

A path outside the workspace root does not match `./**`, so it is refused (one exception: [what the agent's own commands printed](#what-the-agents-own-commands-printed)). The floor is kept per aspect: an `allow` or `ask` that names an aspect replaces that aspect's floor (commands are different, see [Shell commands](#shell-commands)), so `ask = ["tool(builtin.write)"]` alone offers the agent that one tool and no other. Add `allow = ["tool(*)"]` to keep the rest. A `deny` only narrows the floor. `orrery permissions explain "spawn(bash)"` names `<built-in default>` and says Ask.

### Orrery's own folder

`~/.orrery` holds your settings, your sign-ins and what you trust, so an agent's file tools cannot reach those, whatever the rules say. This matters when you start `orrery` in your home folder, which contains it. `ORRERY_HOME` is closed too when you set it.

- **Still readable**, when your rules allow it: `AGENTS.md`, `agents/`, `extensions/`, `mods/`, `skills/`, `output/`, `tasks/` and `tmp/paste/`.
- `output/` and `tasks/` keep what earlier commands printed, from other sessions too: a key that a command printed can be read there when a rule allows it.
- **Read and write as in any workspace:** `node/workspaces/`, where a node's sessions work.
- **To change your settings**, use `orrery` or an editor. A project's own `.orrery` folder is not affected.

### What the agent's own commands printed

A long output is cut, and the whole of it is kept in `output/<session>/` of the state folder; a background task logs to `tasks/<session>/`. The agent may read its own session's files there without a rule, wherever that folder is. To refuse it:

```toml
[permissions]
deny = ["read(/home/me/.orrery/output/**)", "read(/home/me/.orrery/tasks/**)"]   # the full, real path: not through a link
```

- **A `deny` or an `ask` that matches decides.** Writing there needs a rule, as anywhere else.
- **`/clear` closes the old conversation's output** and opens the new one's. The logs of background tasks this process started stay readable.
- **Sub-agents without rules of their own, and extensions, can read it too,** a key that a command printed included.
- `orrery permissions explain` knows no session, so it says what your rules alone say.

### Shell commands

`builtin.bash`, a background task (`tasks.start`) and any tool that starts a process are asked about by default, because a command, once started, is not sandboxed (see Limits).

- **At a terminal** the consent bar shows the command line. `y` allows this one. `a` allows this exact line in this folder for the rest of the session, and the next command is asked again. `d` refuses the line in every folder; on an `ask` rule you wrote it refuses all the rule covers.
- **Under `orrery run -p`** nobody can answer, so the command is denied, and the message names the rule that allows it (`add [permissions] allow = ["spawn(git *)"] to your config.toml, or pass --consent always`).
- **A `!command` you type yourself** runs without asking: you typed it, so it is already your answer.
- **To allow a command**, name it. The others are asked, as before:

```toml
[permissions]
allow = ["spawn(git *)", "spawn(cargo test *)"]
```

- **To allow only what you name**, add `shell = "listed"`. Every other command is refused, never asked, and the message names the rule that would allow it. A list in a managed or an organisation's layer always works like this. The lists of all layers count together, so a project you trust can add an `allow`.
- **With `--consent always`** a list stays a list: once an `allow` or an `ask` names a command, the commands no rule names are refused, and so is a chained line without `spawn(*)`. Without such a rule every command runs.
- **Do not write `ask = ["spawn(*)"]` beside a list.** An `ask` you write is read before every `allow`, so the commands you allowed are asked too. A `config.toml` that an older `orrery init` wrote has it: take it out.

The shell tool stays offered while some command could start. `deny = ["spawn(*)"]`, or `shell = "listed"` with no `allow` or `ask` that names a command, takes it away.

`allow = ["spawn(*)"]` allows every command without asking, which was the default before 2026-11-12.

### Per-action keys

For the common cases, one word each:

```toml
[permissions]
shell   = "ask"     # tool(builtin.bash); "allow" also allows its commands, spawn(*);
                    # "listed": only the commands your rules name
network = "deny"    # net(domain: *)
commit  = "allow"   # tool(git.commit)
push    = "ask"     # tool(git.push)
pr      = "ask"     # tool(git.pr)
```

Each takes `allow`, `ask` or `deny`; `shell` takes `listed` too. They mix with the lists.

### One sub-agent or extension

Rules under `[permissions."agent:<name>"]` or `[permissions."ext:<id>"]` narrow that caller. They apply to its tool calls and to every file, command and network request those tools make.

```toml
[permissions."agent:critic"]
deny = ["write(**)"]          # the critic reads, never writes

[permissions."ext:notes"]
deny = ["write(./private/**)"]
```

A sub-agent's file has its own `allow` too, never wider than the agent's. For an extension's tools, only its `deny` rules narrow what they touch; what it may reach beyond that is what it was granted at install.

## Ask why

```bash
orrery permissions explain "write(./src/main.rs)"
orrery permissions explain "net(domain: docs.rs)" --subject ext:my-ext
```

```text
read(./notes.txt) for agent: Allow — `read(./**)` in the allow list
  by allow `read(./**)` [Project] <built-in default>:2
```

![Ask why a call is allowed or asked](../media/permissions-explain.mp4)

It names the rule, the layer, the file and the line. The argument is one call, not a pattern. `--subject` is `agent` (the default), `agent:<name>` for a sub-agent, or `ext:<id>` for an extension.

## Consent

When a call matches an `ask` rule, the run waits and a consent bar appears above the input:

![Answer a consent prompt](../media/consent-a-write.mp4)

| Key | Answer |
|---|---|
| `y` | Allow once. |
| `a` | Allow always, for this session: for a command that exact line in that folder, for anything else all the rule covers. |
| `n` | Deny. |
| `d` | Deny always, for this session: for a command no rule names that exact line, else all the rule covers. |
| `e` | Show the rule and its reason in words, when there is room. |
| `↓` · `↑` | The rest of a request longer than the window, and back. |
| `tab` | Give the question the keys while you are typing. `shift+tab` gives them back to your message. |
| `esc` | Deny and stop the turn. |

**It never takes the keys of a message you are typing.** With text in the input, letters and `enter` go on to your message (or to the list you have open), and the bar says `tab answer`. With an empty input it takes the keys half a second after it appears, or after your last key. A letter that is no answer starts a message.

**It shows the whole request before you can allow it.** A long command wraps. One that does not fit in the window says `rows 1-8 of 41`: go on with `↓`. Until its last row was on screen, `y`, `a` and `enter` allow nothing; `n`, `d` and `esc` deny at once. A character that would not show, such as one that reverses the text, is written out (`\u{202e}`). The line `workspace ~/shop` is your workspace (a long path loses its start); a command that runs in another folder, below the workspace too, says so first.

A prompt nobody answers is denied after 60 seconds. Any attached terminal or client that can draw the consent bar may answer; the first answer wins.

### Consent mode

What an `ask` rule does is the consent mode:

| Mode | Effect | Default |
|---|---|---|
| `once` | Ask the person. | At a terminal and under `serve`. |
| `always` | Allow without asking. When your rules name commands, one they do not name is refused. | Never. |
| `never` | Deny without asking, so CI cannot hang. | Under `run`. |

Set it per run with `--consent <once|always|never>`, or in a file as `consent = "..."` at the top level or in `[profile.<name>]`. The flag beats the profile. A managed `consent` is a ceiling neither can lift.

If no attached client can answer, the call is denied at once, and the message says why.

## The record

![Read the ledger of decisions](../media/ledger.mp4)

Every decision is audited, allowed or denied:

```bash
orrery ledger -n 20                       # the last 20 decisions, and which rule made each
orrery ledger --subject ext:my-ext
orrery ledger --rule "write(./**)"
orrery ledger --stream load               # what loaded, degraded or was refused
```

A run whose last tool call was denied exits with code 4.

## Limits

- While the terminal window is away, a question rings its bell and shows a notification (`Needs your approval`), in terminals that report focus and know OSC 9. It does not name the command, and it does not lengthen the 60 seconds.
- The 60 seconds of a question also run while you type, and while you read a long request.
- In a very small window (about 15 rows at 40 columns outside the full screen) there is no room for the request beside its keys: nothing can be allowed. Deny, or make the window larger.
- Another width cuts the request into other rows, so a long one starts again from its first row.
- `y` waits for the last row to be shown, not to be read. In the web chat and the desktop app the card shows the whole request, but the keys answer also when its end is below the window.
- `tab` does not give the question the keys in the first half second after it appears.
- A message you begin while a question is already on screen, with an empty input, is not protected in its first letter: `y`, `a`, `n`, `d` and `e` answer it.
- Quotes are not read when a shell line is split: `git commit -m "a; b"` counts as chained, so a narrow `allow` such as `spawn(git *)` does not cover it: you are asked, and `run -p` refuses it.
- A part is split on the characters alone, so `(`, `{` or `}` inside an argument (`git log --format={x}`) makes a line chained too: a narrow allow no longer covers it and you are asked. A variable expanded into a command (`$CMD x`) is not seen through.
- **An allowed command is not sandboxed.** Rules decide whether a process starts, not what it touches: once started it can reach the network and write outside the workspace, whatever `net(...)` and `write(...)` say. `curl https://example.com` and `echo x > /elsewhere/file` both work once `spawn` allows them. The broker bounds its time, its output and its process tree, nothing else.
- **A command can name another folder itself.** `git -C ../lib log` and `make -f ../lib/Makefile` run in the workspace, so `spawn(git *)` and `spawn(make *)` cover them. Only the folder the agent asks for is checked. Allow narrower lines (`spawn(git status)`) where that matters.
- A `param:cwd=` rule is about a folder the agent asks for: a command that asks for none runs where the session started, and no such rule matches it.
- A folder that is, or leads to, a network or device path is refused, unless the workspace itself is on that drive.
- Started in a subfolder that is its own workspace, `..` is outside it. A folder whose name holds `*`, `?`, `,` or a bracket gets no suggested rule.
- An agent over ACP runs commands in its own program: when a step it asks about names anything that may be outside the session's folder, you are asked, whatever `allow` says. A step it does not ask about is not seen.
- An extension's own program (see the default ask below) is not asked about its folder while only the default rules apply.
- A rule matches the text of a command, not what it does: `spawn(rm *)` does not stop `/bin/rm x`, `sh -c "rm x"` or a script that deletes files.
- The default asks before every command, so a long session asks often. `a` answers for one exact line: the same command with another argument is asked again. Write the commands you trust as `allow` rules.
- `a` compares text, not what the line does. When a script it names has changed, the same line runs the new script. The answer holds for the sub-agents too.
- **A session nobody watches** (a node, `serve` with no client) waits 60 seconds for each command your rules do not name, and a node puts a session to sleep after three. Set `shell = "listed"` or `consent = "never"` there, and allow the full path of a program an extension starts itself, such as `claude`.
- `shell = "listed"` is not in Cloud's settings page yet. An Orrery older than this setting refuses the file and names the key.
- Under `run -p` and in CI a command nobody allowed is denied, so a script that ran on the old default needs `allow = ["spawn(...)"]` or `--consent always`.
- `tool(<id>: <pattern>)` reads only a tool's `command` input. A tool without one never matches a rule with a pattern after the `:`.
- An `ext:<id>` `allow` or `ask` does not change what that extension's tools may touch; only its `deny` does. The caller's own rules still apply on top.
- The default ask is for commands an agent starts. An extension that starts its own program (the Claude Code provider starting `claude`) is not asked, when it declared `spawn` and you accepted that at install. Once your rules name commands, it is asked like any other, and with `shell = "listed"` it is refused until you allow its full path. To be asked there without a list, write the rule yourself: `ask = ["spawn(*)"]` in `[permissions]`, or a `deny` under `[permissions."ext:<id>"]`.
- **A command you allow can still read `~/.orrery`,** your stored keys included: only the file tools are kept out. Allow commands one by one when you work in your home folder.
- Orrery's own folder cannot be opened with a rule. In a session started in `~/.orrery` itself almost every file is refused: start it in a project. A `node.workspaces` you set to another place inside `~/.orrery` is closed: put it elsewhere.
- A file in `~/.orrery` that is a link counts as being where it points, so a `config.toml` linked into a dotfiles repository is protected only by that repository's rules. A hard link is not recognised, and neither is the folder mounted a second time under another path (a bind mount on Linux).
- **Links are followed first.** A rule is about the file a link leads to, and that file is the one read or written: the link itself stays. A `deny` or an `ask` also holds for the link's own name. For a linked folder that is reached through a second link, write the rule for the folder it leads to.
- A file whose name is not valid Unicode cannot be read or written: rename it.
- On Windows, a network or device path (`\\server\share\file`, `\\.\pipe\name`) or a stream of a file (`file.txt:name`) is refused for `read` and `write` whatever the rules say, before it is looked up. Copy the file into the workspace first. A new file whose name, or a folder in its path, ends in a space or a dot is refused too: Windows would drop that character and use another name.
- On Windows, a batch file that calls another one in the same folder by its bare name (`call helper`) stops finding it under Orrery: write `.\helper` or `%~dp0helper`. A `PATH` that itself holds `.` or a folder of the project is still searched. A rule on `git *` does not check which `git` your `PATH` finds.
- The record keeps a command's program and a digest of its whole line (`spawn(curl … blake3:…)`), never the line itself, which can hold a secret. `orrery permissions explain` shows the line you give it.
