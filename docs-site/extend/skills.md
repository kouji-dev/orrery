---
title: Skills
section: Extend
order: 6
---

# Skills

A **skill** is a `SKILL.md` file: front matter, then instructions for the model. Orrery takes the [agentskills.io](https://agentskills.io) format unchanged, so a skill written for another agent can be moved here as it is.

The model is given a short index: each skill's name, description and path. It loads a skill's body when the skill fits the task, so a skill it does not use costs one line.

## Add one

Put each skill in its own folder:

| Where | Applies to | Needs trust |
|---|---|---|
| `~/.orrery/skills/<name>/SKILL.md` | You, in every project. | No |
| `~/.agents/skills/<name>/SKILL.md` | You, in every project, shared with other agents. | No |
| `<root>/.orrery/skills/<name>/SKILL.md` | This project. | Yes |
| `.agents/skills/<name>/SKILL.md` in each folder from the project root down to the working folder | This project, shared with other agents. | Yes |

An extension can ship skills too: each name its `orrery.toml` lists in `[provides] skills`, at `<package>/skills/<name>/SKILL.md`. They come after every folder above, so a skill of yours with the same name wins. Orrery's own `builtin` ships `create-mod` ([Mods](mods.md#make-one-with-the-agent)).

The closest wins when two have one name. `<root>` is the [project root](../use/instructions.md#the-project-root). No config file is needed.

```markdown
---
name: review-checklist
description: The checklist to run before calling a change done.
---
1. The tests for the change pass.
2. ...
```

Or type `/skills add` in the TUI. The model sees a new skill from the next message.

## How a skill reaches the model

| Who | How | What happens |
|---|---|---|
| The model | The tool `skill.load { name }` | Its body and its folder are appended to the conversation. A second call answers that it is already loaded. |
| You | `/skill:<name> [args]` | The same, with your arguments added, as your next message. |

A loaded skill stays until the next [compaction](context-and-memory.md#compaction). After one, the skills used since the last are attached again, up to 5,000 tokens each and 25,000 in all; a longer one is cut and says where the rest is. The others go back to the index.

Scripts run as any command does: the model has the folder's path, and runs what is in it through `builtin.bash` and its [rules](../use/permissions.md).

To keep a skill out of the index, so only a person can load it, set `disable-model-invocation: true` in its front matter. A `skill.load` call for it is refused, naming `/skill:<name>`.

```toml
[skills]
indexShare = 0.01   # the index's part of the window; past it, descriptions go first
```

## Check them

![Check the skills the model can load](../media/skills.mp4)

```bash
orrery skills list                    # every skill found, and what its scripts may do
orrery skills list --agent reviewer   # only those this agent may load
orrery skills show review-checklist   # its front matter and body
```

In a session, `/skills` shows each one as `loaded`, `in the index`, `name only` or `you only`.

## Scope

```toml
[skills.review-checklist]
scope = ["main", "reviewer"]   # which agents may load it; empty means all
```

Each agent's index holds what its `scope` lets it load, and a call for another is refused, naming the scope. A skill cannot widen this from its own file.

## In a profile

```toml
[profile.review]
skills = ["review-checklist"]
```

## Limits

- **An extension's skills are read only when listed** in its `[provides] skills`, and not while it is turned off. Its skill is text: what the model does with it runs under your rules.

- **A model given only an index can miss a skill it should have read.** Say when to use it in the description: that is all the model has to go on. A small local model skipped it in most of our runs, whatever the wording; Claude loaded it first thing in each of ours. Use `/skill:<name>` when it has to apply.
- **A load is one more model call,** and a loaded skill stays until the next compaction, even after it stops mattering. Skills are not unloaded one at a time, since that would be an edit in the middle of the conversation.
- **`.claude/skills` is not read.** `.agents/skills` is the shared folder, so move those skills there.
- **Nothing above the project root is read,** except your own folders in your home.
- **An untrusted project's skills do not load,** and the trust question names them.
- **`[skills.<name>] grant` runs nothing.** It is parsed and shown; its brokered route is not connected. Scripts run through `builtin.bash`.
- **`paths` in front matter is ignored.** A skill never loads itself by file path.
- **`/skills add` writes to the user layer** only. A project's skill is added by creating its folder.
- **A skill added during a session changes the top of the prompt,** so the next call misses the provider's cache.
- A file that will not parse is one skill missing. It is said in the log, in `orrery skills list` and in the thread after `/skills add`. A skill deleted after the index was built answers that it is gone.
- On a small window the budget is small: at 1% of 16k, about two skills keep their descriptions, and the rest keep their names.
