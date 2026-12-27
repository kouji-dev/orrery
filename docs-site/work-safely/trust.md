---
title: Workspace trust
section: Work safely
order: 1
---

# Workspace trust

A repository can carry its own Orrery configuration: `.orrery/config.toml`, extensions, agents, skills, MCP servers, and the `[[route]]` rules of its `orrery.toml`. Those can run code or choose the model. So **a workspace nobody has vouched for does not load any of it.**

Until you answer, every command says the workspace is not trusted, and only the managed, organisation and user layers apply.

## Decide

![Revoke and grant a workspace trust](../media/trust-cli.mp4)

```bash
orrery trust grant              # the current workspace (or the one --workspace names)
orrery trust grant ~/code/app
orrery trust revoke ~/code/app  # forget the answer: untrusted again
orrery trust list               # every stored answer, this workspace's and the endpoints'
```

Answers are stored in `~/.orrery/trust.toml`, never inside a workspace, so a project cannot vote itself trusted.

## How the answer is reached

In order, the first that applies:

1. A managed `trust.mode = "never"`: untrusted, and nothing closer can change it.
2. Your stored answer for this path.
3. `trust.auto = true` or `trust.mode = "always"` in the managed, organisation or user layer.
4. Otherwise: untrusted.

The trust decision is made from the managed, organisation and user layers alone, before anything in the workspace is read. An extension cannot influence the decision that governs whether it loads.

## What the question lists

Asked at a terminal, the question names what the answer is about: the project's config files, and what would reach the model, such as `AGENTS.md` and `.orrery/skills/ (2 skills)`. A repository with only an `AGENTS.md` is asked about too, because that text goes in the system prompt. Instruction files and skills load only in a trusted workspace.

The workspace is the [project root](../use/instructions.md#the-project-root). An answer given to a subfolder does not carry to its repository, so you are asked once more.

## What still works untrusted

Everything from your user layer: your providers, your extensions in `~/.orrery/extensions`, your skills, agents and `~/.orrery/AGENTS.md`. That is why setup guides put providers in `~/.orrery/config.toml`.

Running `orrery` from your home folder, or above it, has no workspace layer at all: its `.orrery` would be your user folder, and an `orrery.toml` there is not read. The agent's file tools [cannot reach your settings and sign-ins there](../use/permissions.md#orrerys-own-folder).

A workspace's own `.orrery/credentials` (where logins went before they moved to `~/.orrery/credentials`) is read only once you trust the workspace. A repo that commits one cannot sign your prompts with its token.

## Endpoints a key may go to

A provider's key goes to the hosts its manifest names. When a setup's `baseUrl` is somewhere else, the first request asks you, naming the key and the endpoint. Nothing is sent until you answer.

| Answer | What it does |
|---|---|
| Allow once | For this session. |
| Allow always | Kept: no later session asks. |
| Deny | Refused for this session. |
| Deny always | Kept: refused from now on, without asking. |

For a run nobody can answer, say it first:

```bash
orrery trust endpoint https://gateway.example.com          # the same as allow always
orrery trust forget-endpoint https://gateway.example.com   # ask again
orrery trust list                                          # workspaces and endpoints
```

Answers are stored in `~/.orrery/trust.toml`, under `[endpoints]`, and a `baseUrl` you type into `orrery providers add --base-url` or the setup flow counts as allow always.

### Limits

- **Nobody to ask means refused.** `orrery run`, `--consent never`, no answer in time, and a model list all refuse, and the error gives the command above. `--consent always` allows it for that run and keeps nothing.
- **A setup in a file now asks.** An Anthropic `baseUrl` written in `config.toml` used to go through. A CI job needs `orrery trust endpoint` once.
- **Per origin:** scheme, host and port. `http://` and `https://` are asked separately, and an origin allowed for one setup is allowed for all of them.
- **Not asked:** `localhost`, `127.0.0.1` and `[::1]`, where the key stays on this machine, and a provider whose manifest lets its key go anywhere, such as `openai-compat`.
- **Only the key asks.** A `"$VAR"` in a setup's `headers` or `query` is not covered when the setup has no key.
- **A provider linked into a custom build** dials by itself and does not ask.

## Secrets in a workspace file

A workspace file is committed, so it may only name a secret's variable (`apiKey = "$GEMINI_API_KEY"`). A literal secret there is refused, with the fix in the message.
