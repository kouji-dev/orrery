# Orrery harness: what changed

Each `## X.Y.Z` section is that version's release page. A harness release refuses to start without its section. Write for the
person updating: what they see, can do, or must change now. The desktop app has its own: `clients/desktop/CHANGELOG.md`.

## 0.6.2

- `terminal.open` answers when the terminal started, as `terminal.list` does.
- A terminal's id has a part made at each start of the node (`t-5f0c9a1e-01`): one kept from before a restart names no terminal.
- Launchers name the tools their Allow and Deny keys answer: `orrery node asking --tools`. A launcher that declares
  `answers` needs this hook to keep its buttons.
- `orrery command run --input -` reads the JSON from standard input, up to 1 MB: quotes and line breaks no longer depend on
  the shell.
- The commands of Orrery's own agent can list and answer the session's threads in the app (`orrery.thread.list`,
  `orrery.thread.reply`; no other action): they get `ORRERY_SESSION`, `ORRERY_NODE_ID` and the node's
  own `orrery` first on `PATH`, as in a terminal.
- A session's programs get `ORRERY_SESSION_PROOF`: an action can tell a call from that session from one that only names it.
- `orrery command` with the `--session` of another session also says which one it runs in (`from`).
- `terminal.open` takes an `account`: the agent runs on another of your accounts, in that account's folder, and the answer
  names the variables taken away. `terminal.list` says each terminal's account.
- A manifest with two keys of a newer Orrery in one table loads, with a warning for each. It was refused.
- `orrery node up` and `orrery node run` are refused in a session on an added account: the node would keep that account's
  variables from your usual sessions. Run them in a terminal outside Orrery.
- An extension that asks for `run:files.write` is shown as one that writes files in the folders of your sessions.
- `orrery skills` installs, updates and removes Orrery's skill in the folders of your accounts too.
- A node started from a session's terminal no longer hands that session's variables to what it starts, `orrery node run`
  included.
- `sessions.new` refuses an id another session had since the node started. Ask with a new one.

## 0.6.1

- The first release of 0.6: 0.6.0 was tagged but its binaries were never published. Everything under 0.6.0 below is new here.
- The Rust SDK crates from `orrery-transport` on are published at 0.6.1; `orrery-transport` did not build on its own.
- The agent launchers (Codex, Copilot, Cursor, pi, Orrery) are packaged with the release.

## 0.6.0

**Breaking**

- The Ink client is retired. `orrery client new --from ink` is refused, and an installed Ink client gets no more fixes. Start
  from the terminal client instead (`orrery client new --from ratatui`), or write a view for Orrery Desktop.
- When your rules allow some commands, the others are asked now. They were refused. To keep them refused, add
  `shell = "listed"` under `[permissions]`. Nothing changes for a managed list, or under `run -p`.
- "Allow always" on a command allows that exact command in that folder for the session. It allowed every command. If your
  `config.toml` comes from `orrery init`, take `"spawn(*)"` out of its `ask` list, or the commands you allow are asked too.
- A budget or a price Orrery cannot read stops the start, with its line: `maxUsd = "3"`, a negative limit, `inputPerMillion = 0.5`.
  They were ignored, so there was no limit or no price.
- `orrery config set` refuses a name nothing reads.
- A node opens or resumes no session while your settings do not read. It says the file and the line.
- `limit` of the built-in `read` counts lines. It counted bytes.
- A run stops when the agent makes the same call with the same result again and again (`[tools] repeatLimit`).

**New**

- Orrery Desktop: every agent CLI you use in one window, with views from extensions. It uses this harness for its sessions.
- A misspelt key or a value of the wrong type in `config.toml` is said when Orrery starts, with its file, its line and the nearest name.
- A number works in a provider's settings: `contextLength = 32768`. It was ignored, and only the text `"32768"` counted.
- A rule such as `spawn(git *)` covers `git` alone too.
- A command that prints a lot keeps its exit code and the end of its output. Past 1 MiB a failed one looked cut and nothing more, and a long failure lost its last lines, where
  test summaries are. A command stopped by a signal (macOS, Linux) is a failure now, not a success.
- `write` no longer replaces a file that is not UTF-8 text (Windows-1252, UTF-16): every letter the agent could not see was lost. `read` says when a file is one.
- `edit` finds its text whatever the line endings, and keeps those of the file. On Windows an edit of several lines failed, or left both kinds.
- The agent can read the output Orrery kept for it, wherever that is. A rule that denies it still wins.
- An extension attached with `/extensions reload` works as in a new session: its guards are asked and it reads its settings. Before,
  its guards were never asked, and it could use the network after you refused that when you installed it for yourself. An open node or editor had the same
  gap for an extension installed after it started.
- The agent reads any part of a file, with `offset` and `limit` in lines, and its last line names the next call. In a small window it got the start and the
  end of a long file, and could not reach the middle without a shell command.
- `grep` searches one file when `path` is a file. It said "no match". A path that is not there is an error now, for `glob` too.
- A built-in tool names the arguments it does not take. `append` on `write` and `background` on `bash` are refused: they were dropped without a word.
- A cut output says which lines are left out. It could take more than its limit in text full of accents or quotes, and show a short text twice.
- A sub-agent that works longer than five minutes still delivers its report. The call that waited fails as before, and the report comes when it is done.
- An agent with `context: fork` reads the conversation in order. Its messages were mixed with those of the main agent, and a provider could refuse them.
- A sub-agent out of turns says that a message continues it. A message to one you stopped starts it again. It was lost.
- `orrery run --until "<command>"` goes on until that command passes.
- Orrery rings and notifies you when it asks a permission or a question while its window is away. Only the end of a turn did. It still waits 60 seconds.
- A session's id in another form (capitals, no dashes), or a part of it from an editor, no longer opens a second session in the place of the running one. An editor loads a thread by its exact id.
- Orrery tells your terminal what it is doing (working, asking, done, failed), for the terminals that read OSC 7501.
- A launcher can set variables for its CLI (`env`), and a hook can say that a reply failed (`orrery node notify --state failed`).
- `orrery machine`: the other computers Orrery Desktop reaches over SSH.
- `orrery command`: list, show and run what the desktop app and its extensions offer, from a session's terminal.
- `orrery skills install`: Orrery's own skill for the agent CLIs on this computer.
- `orrery ade import`: bring the setup of the old desktop app over.
- Extensions can ship launchers (an agent CLI the desktop app can start) and views in TypeScript or Rust.

**For extension authors**

- `orrery-view` is a new crate: views written in Rust.
- `ctx.agents.message` rejects for an agent someone stopped, and answers `resumed` when it started one again. A wait for an agent ends with its call:
  build with this version of `orrery-ext-sdk` or `@getorrery/ext`, or the report of a call cut at its limit is lost as before.
- `ctx.fs.read` starts at `offset`. It gave the start of the file each time. `ctx.fs.list` rejects for a folder that is not there and for a file:
  it answered an empty list. `MockBroker` does the same.
- `ctx.budget.result_bytes` says how large a result may be before the model gets only part of it.
- `orrery ext check` checks an extension before you publish it.
