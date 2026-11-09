---
title: Other agents in Orrery
section: Use
order: 9
---

# Other agents in Orrery

An agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com) (Claude Agent, Codex, Gemini CLI, Pi and the rest of the [ACP registry](https://agentclientprotocol.com/registry)) can run inside Orrery's chat. It is a provider of kind `agent`: you pick it like a model, and Orrery keeps the session, the thread, Esc and the store, while the agent runs its own model and its own tools.

## Install one

```sh
orrery install acp           # once: the program every ACP agent runs through
orrery install acp:pi-acp    # an agent, by its id in the ACP registry
```

`orrery install acp:<id>` reads the public ACP registry, writes a package for the agent and installs it like any extension: the same consent card, `orrery ext list`, and `orrery remove <id>`. The card says that the agent runs its own tools with your rights. An agent whose id is one of Orrery's own (`gemini`) installs as `<id>-acp` (`gemini-acp`), and that is its provider name.

| The registry says | Orrery starts it with |
|---|---|
| `npx` | `pnpm dlx <package>` when pnpm is on `PATH`, else `npx --yes <package>` |
| `uvx` | `uvx <package>` |
| `binary` | Downloaded for this machine, checked against the registry's SHA-256, and unpacked into the package when it is a `.zip`, `.tar` or `.tar.gz` (paths and execute bits kept) |

`--index <file>` reads another registry file instead, for a copy or an agent you are building. A local file may also name a `local` command:

```json
{ "agents": [{ "id": "my-agent", "name": "My agent", "version": "0.1.0",
  "description": "My agent, under development.",
  "distribution": { "local": { "cmd": "/path/to/my-agent", "args": ["--acp"] } } }] }
```

## Use one

```sh
orrery --provider pi-acp:default            # interactive
orrery run -p "fix the build" --provider pi-acp:default
```

Or make it the default in `config.toml`:

```toml
[providers]
default = "pi-acp"

[providers.pi-acp]
model = "default"
```

`default` is the agent's own choice of model. The agent's own models are listed too: `/model` and `orrery models` show them under its id (`pi-acp · <model>`), and picking one asks the agent to switch (`session/set_config_option`) before the next message. A model it does not offer fails with the list it does.

The agent's own commands join your `/` menu after its first turn, and run as typed: `/review the diff` is sent to the agent, which is how ACP runs one. A command of Orrery's of the same name wins.

## What you see

- The agent's answer and reasoning, as any model's.
- Each step it takes with its own tools as a tool row under its name (`pi-acp · Read src/lib.rs`), marked **external**: Orrery shows it and does not run it.
- Its permission requests answered by your `[permissions]` rules first: a step they allow is allowed once, one they refuse is refused once. What they leave (an `ask` rule, or no rule at all) is Orrery's question, with the choices the agent offers. "Always" answers stay with the agent.
- Its sign-in, when it needs one: Orrery asks, then signs in through the agent (a sign-in the agent does itself) or opens the agent's own sign-in command in a new terminal window; finish there and send again.
- Its plan, as a task list that updates in place.
- The cost it reports, as spend. An agent that reports none shows none.

In `/extensions` and `orrery ext browse` an installed agent has the kind `agent` (`orrery ext browse --kind agent`).

## What Orrery polices

- **File reads and writes the agent hands to Orrery** (`fs/read_text_file`, `fs/write_text_file`) go through Orrery's broker, under the package's grants (`$WORKSPACE/**`) and your rules, and are audited. A refusal goes back to the agent as an error.
- **Commands the agent hands to Orrery** (`terminal/create` and the rest) run through the broker as one spawn each, under the package's `spawn` grant and your rules. A command with no arguments that holds a space runs as a shell line.
- **Your rules for it** are `[permissions]` plus `[permissions."ext:<id>"]` under its id (`ext:gemini-acp`): a deny there refuses its reads, writes, commands and permission requests.
- **Its permission requests** are checked against your rules (`broker/check`) before you are asked. The steps Orrery recognises: a command (`execute`, from its `command`), a file it edits or reads (from its location or `path`), a host it fetches (from its `url`). Anything else is asked.
- **Every turn ends:** Esc, the wall clock (`[budget] wallClockMs`) and the cost it reports against `--budget` each send `session/cancel` in the middle of its turn; the agent's process is kept for the next one.

## Limits

- **The agent's own tools are outside Orrery's policy and budgets.** It runs them with your rights. Only what it hands to Orrery is policed.
- **A sub-agent's rules do not reach it.** Run as a sub-agent's provider, what it hands to Orrery is checked as the main agent's, and its own tools run as they always do; give it an `ext:<id>` deny instead.
- **Only what ACP carries.** A vendor's extras need a native extension (Claude Code has one: the `claude-code` provider).
- **Cost is unknown** for an agent that does not report it, so `--budget` cannot stop it; the wall clock still does.
- **A turn the agent fails is not tried again.** It may already have changed files or run commands before it failed, so Orrery says what it answered and stops; look, then send again.
- **Sign-in is the agent's own.** With a person to ask, Orrery offers to sign in (above); with nobody (`orrery run -p`, `serve` with no client), the turn fails with the agent's sign-in command. A terminal sign-in on Linux needs `x-terminal-emulator`; without it, run the command yourself.
- **A terminal's output comes whole, when the command ends:** `terminal/output` before then is empty, and the command's own environment variables are not passed (the broker takes none). `terminal/kill` stops Orrery waiting for it; the command itself runs on until it ends or the call's wall clock (`[budget] wallClockMs`) stops it.
- **Rules answer only what the request names.** A request with no command, path or url is asked of you; an allow from the rules is checked again when the agent then hands the action over.
- **One process per session**, kept alive between turns (up to eight per extension process). A process that is gone is started again, and told the conversation so far as text: its own memory of it went with the old process.
- **Not offered yet:** `.tar.bz2` and `.tar.xz` builds (unpack one yourself and add it with `local`), the agent's modes, and `orrery mcp serve` for the agent to show surfaces.
- **Its commands appear after its first turn**, and its models are listed from its last session, or from one opened only to ask (no prompt is sent; the listing waits up to 4 seconds, so a slow-starting agent may list only `default` the first time).
- **A replay shows its answers, not its steps:** the rows are drawn live and not kept in the session store.
- **Environment.** An agent gets only the allowlisted environment every extension gets, plus what its registry entry sets; an API key in your shell does not reach it.
- **Your machine only.** A session on another machine needs the agent installed there.

## Troubleshooting

| You see | Do |
|---|---|
| "needs `npx`, which is not on PATH" | Install Node.js (or pnpm), or `uv` for a `uvx` agent, then send again |
| "needs you to sign in first" | Run the command it names in a terminal, then send again |
| "speaks ACP vN" | Install a version of the agent that speaks ACP v1 |
| "the ACP extension is not installed" | `orrery install acp`, then the agent again |
| "unpacks .zip, .tar and .tar.gz only" | Unpack it yourself and add it from a local registry file with `local` |
| "opened in a new terminal window" | Finish signing in there, then send again |
| "has no model `x`" | Pick one it lists: `/model`, or `orrery models` |
