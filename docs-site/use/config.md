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

A misspelt key or a value of the wrong type fails at load with its file, its line and the keys that exist there:

```text
`toolTimeoutMS` is not a budget field: expected one of maxTurns, maxTokens, wallClockMs, maxUsd, maxMicroUsd, toolTimeoutMs
```

## Import from another harness

```bash
orrery import             # lists the harnesses it can import from
orrery import --from <id>
```

## Every key

See [Config keys](../reference/config-keys.md).

## Limits

- **The workspace is the project root:** `--workspace <path>`, or the first folder holding `.git` walking up from where you started, stopping before your home folder, or the folder you started in. A `.orrery/config.toml` between the root and the working folder is a project layer. See [Project instructions](instructions.md#the-project-root).
- **`AGENTS.md` is not configuration.** It is what the model reads: [Project instructions](instructions.md).
- **A save keeps the file as you set it up.** A command that writes `config.toml` replaces it whole, keeps its permissions (a `chmod 600` file stays `600`), and writes through a symlink to the file it points at. Comments and order are kept; a second `orrery` saving at the same moment can still overwrite the first's change.
