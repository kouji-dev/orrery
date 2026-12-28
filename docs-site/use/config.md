---
title: config.toml and layers
section: Use
order: 3
---

# config.toml and layers

**Configuration is the setup.** Whatever a command, a flow or the UI configures is a key in a `config.toml`, and writing that key by hand does exactly the same thing. There is no hidden state: the only things kept outside configuration are runtime state (OAuth tokens, sessions, trust answers).

## The layers

Settings come from five files, merged key by key. A closer layer wins, except where a managed value is a ceiling.

| Layer | File | Needs trust |
|---|---|---|
| Managed | `C:\ProgramData\Orrery\managed.toml`, `/Library/Application Support/Orrery/managed.toml` or `/etc/orrery/managed.toml` | No |
| Organisation | `~/.orrery/org.toml` | No |
| User | `~/.orrery/config.toml` | No |
| Workspace | `<workspace>/.orrery/config.toml` | Yes |
| Project | `.orrery/config.toml` in a folder below the workspace root | Yes |

Command-line flags sit on top of all of them for one run.

- **Managed** is written by an administrator. Nothing below it can lift a managed `deny`, a managed `consent` or `[registry] unpinned = "refuse"`.
- **User** is yours, in every project. Put providers and keys here.
- **Workspace** and **project** files are committed with the repository. They load only once you trust the workspace ([Workspace trust](../work-safely/trust.md)). They may name a secret's variable (`"$VAR"`), never the secret.

## Ask where a value came from

![Ask where a config value came from](../media/config-explain-set.mp4)

```bash
orrery config explain providers.ollama.model
```

```text
providers.ollama.model = "qwen3:4b" — user, C:\Users\you\.orrery\config.toml:5 — in force
```

Every key, the layer that set it, the file, the line, and whether it won. Run it whenever a setting seems not to apply.

## Write a key

```bash
orrery config set budget.maxTurns 40
orrery config set providers.groq.model llama-3.3-70b
orrery config set permissions.shell ask --layer workspace
orrery config unset budget.maxTurns
```

`config set` keeps the rest of the file as it is, comments included. The value is TOML (`true`, `42`, `["a"]`) or plain text. A value of the wrong type is refused and nothing is written. `--layer` is `user` (the default) or `workspace`.

## A starter file

```bash
orrery init
```

writes a commented `.orrery/config.toml` into the workspace with a starter `[permissions]` table. An empty file is also a valid configuration.

## Mistakes fail loudly

![Fail loudly on a misspelt config key](../media/config-init-error.mp4)

A name nothing reads, or a value of the wrong type, is said when Orrery starts, with its file and its line:

```text
/home/you/.orrery/config.toml:3: nothing reads `modle`; did you mean `model`?
/home/you/.orrery/config.toml:7: `retry.maxAttempts` takes a whole number from 0, so what is written there is not used
/home/you/work/app/.orrery/config.toml:9: a profile does not set `ui.motion`; write it outside `[profile.fast]`
```

A session shows the same lines above the input until your first message. `orrery config explain <key>` says it for one key.

What you write as a limit stops the start when it cannot be read, so it is never silently absent: a budget, a price, a share, a repeat limit, a window size, `[limits]`.

```text
`toolTimeoutMS` is not a budget field: expected one of maxTurns, maxTokens, wallClockMs, maxUsd, maxMicroUsd, toolTimeoutMs
```

`orrery config set` refuses a name nothing reads and a value the key cannot take, and writes nothing. It writes the type the key takes: `orrery config set budget.maxTurns 40` also repairs `maxTurns = "40"`.

## Import from another harness

```bash
orrery import             # lists the harnesses it can import from
orrery import --from <id>
```

## Every key

See [Config keys](../reference/config-keys.md).

## Limits

- **The workspace is the project root:** `--workspace <path>`, or the first folder holding `.git` walking up from where you started, stopping before your home folder, or the folder you started in. A `.orrery/config.toml` between the root and the working folder is a project layer. See [Project instructions](instructions.md#the-project-root).
- **Not every mistake is seen.** The keys under `[extensions.<id>]`, `[providers.<id>]`, `[mcp_servers.<name>]` and `[skills.<name>]` belong to the extension, provider, server or skill, so a wrong one there is not said. Neither is a wrong value for a key with rules of its own, such as `ui.motion` or a `[node]` key, until something reads it.
- **On a running node,** a file that does not read, or a limit in it that cannot be read, refuses each new session and each resume with the file and the line until it is corrected. Sessions already open go on with what they read. A session whose profile is gone resumes on the node's own settings, with no permission by that profile's name; one whose profile is there and wrong does not resume. A limit from Orrery Cloud that cannot be read is left out, with a line in the node's log; the one that was there stays, and the rest of the delivery is written.
- **Five at a time.** With more mistakes than five, the rest are counted. A wrong table is said once, not key by key.
- **The value is not in these lines**, only the key: it can be a secret. A budget or a price that stops the start is shown.
- **A key of a newer Orrery** is said by an older one, which starts all the same. `orrery config set` refuses it there: write it in the file by hand.
- **An untrusted project's file is not read,** so nothing is said about it.
- **`AGENTS.md` is not configuration.** It is what the model reads: [Project instructions](instructions.md).
- **A save keeps the file as you set it up.** A command that writes `config.toml` replaces it whole, keeps its permissions (a `chmod 600` file stays `600`), and writes through a symlink to the file it points at. Comments and order are kept; a second `orrery` saving at the same moment can still overwrite the first's change.
