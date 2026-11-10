---
title: Project instructions
section: Use
order: 3.5
---

# Project instructions

Write what the model should know about a project in `AGENTS.md`. Orrery reads it when a session starts and sends it with every call.

```markdown
# AGENTS.md
Run the tests with `pnpm test`. Never edit generated files in `dist/`.
```

## Which files

![Make the model follow AGENTS.md](../media/instructions.mp4)

| Order | Where | Needs trust |
|---|---|---|
| 1 | `~/.orrery/AGENTS.md` | No |
| 2 | The project root | Yes |
| 3 | Each folder from below the root down to the working folder | Yes |

Each folder counts one file, the first of `instructions.files`:

```toml
[instructions]
files = ["AGENTS.md", "CLAUDE.md"]   # the default; an empty list reads none
share = 0.10                         # their part of the window; past it, the farthest are cut
```

Started in `repo/src/api`, Orrery reads `repo/AGENTS.md`, `repo/src/AGENTS.md` and `repo/src/api/AGENTS.md`, each under its path, in that order.

**A folder you work in later.** When the model reads, writes or edits a file in a folder with its own `AGENTS.md`, that file joins the conversation, once per compaction, labelled with its path.

`/context` shows which files are in force, and which were cut.

## The project root

| Order | What decides |
|---|---|
| 1 | `--workspace <path>` wins. |
| 2 | Otherwise, walking up from where you started, the first folder holding `.git`, a folder or a file, so a git worktree is its own root. The walk stops before your home folder. |
| 3 | With no repository, the folder you started in. |

The session database, the trust answer and `<root>/.orrery/config.toml` all belong to the root. The working folder stays where you started: relative paths and `bash` run from it. Started outside `--workspace`, the working folder is the root instead.

## The base prompt

Orrery sends a few lines saying how to work, then where the session runs: the working folder, the operating system, the shell and whether it is a repository. Today's date goes in the conversation, once and again when it changes, so it never misses the cache.

To replace or add to it:

```toml
systemPrompt = "You are a careful reviewer. Change nothing."   # replaces the base
systemPromptAppend = "Answer in French."                       # adds to it
```

```bash
orrery --system-prompt "..." --append-system-prompt "..." run -p "..."   # for one run
```

A profile may set them too. An extension can answer the whole of it: [Context, compaction and memory](../extend/context-and-memory.md#replace-the-top).

![Add to the system prompt for one run](../media/append-system-prompt.mp4)

## When it changes

The instructions are read when a session starts and at each compaction. A change to `AGENTS.md` reaches the model then, not on the next message: the top of the prompt stays still so the provider's cache holds.

## Limits

- **An untrusted project's files are not read.** The trust question names them; `~/.orrery/AGENTS.md` still applies. A repository's `AGENTS.md` can carry a prompt injection, and trust is the defence.
- **Nothing above the root is read.** A parent folder is outside what you trusted.
- **Every file costs its tokens on every call,** at the cached price. A project with no file adds none.
- **Past `instructions.share`, the closest files stay and the farthest are cut.** The cut says so, to the model and in `/context`.
- **A missing file is skipped. An unreadable one is skipped and named:** `/context` lists it as `(could not be read)`, the model is told in the same section of the top, and a warning goes to the log.
- **Moving the root.** A session kept in a subfolder's `.orrery` is found only with `--workspace <subfolder>`. A trust answer given to a subfolder does not carry to its repository, so you are asked once more.
- **A home folder that is itself a repository is not a project.**
- **There is no `SYSTEM.md`, no `@import` and no `CLAUDE.local.md`,** and no rules by file path.
- **Sub-agents get the same base and files,** then their own prompt.
