# 0117 · Skills: an index, and a load

**Status.** accepted · 2026-11-06 (the user, in session; built by [plan 49](../plans/49-the-context-the-model-is-sent.md))
**Date.** 2026-11-06
**Amends.** [`plans/13`](../plans/13-skills-mcp.md) (what the model is given);
[`architecture.md`](../architecture.md) §4.11. Built on [decision 0115](0115-context-core-default-override.md).

## Context

Recorded from v0.3.2 against a local mock model:

- **A project's skills do not load without a config file.** `discover_in` takes its roots from
  `resolved.layers`, only the config files that exist (`cmd/skills.rs:245`), while `resolved.manifest` is right.
- **Every skill's full body is in every call.** Six real skills cost about 13,350 tokens. As name and
  description they cost about 540. On a 16k window, "hi" was refused before any request.
- **The model gets no path,** so a skill's `references/` and `scripts/` are out of reach.
- `ScriptRunner` is used only by its own crate and tests, so `grant` runs nothing.
- `scope` is only ever asked for `main`.

Pi and Claude Code both send a short index and load the body when it is needed.

## Decision

### 1. Skills come from the one discovery pass

From `resolved.manifest`, so a layer needs no config file. A project with only `.orrery/skills/` works.

### 2. Where they are found

| Where | Needs trust |
|---|---|
| `~/.orrery/skills/`, `~/.agents/skills/` | No |
| `<root>/.orrery/skills/` | Yes |
| `.agents/skills/` in each folder from the working folder up to the root | Yes |

The closest wins by name. `.claude/skills` is not read: `.agents/skills` is the shared folder.

### 3. The top holds an index

Each entry is the name, the description and the path of its `SKILL.md`.

- **Budget:** `skills.indexShare` of the window, 1% by default. Past it, descriptions go first, from the last
  found, and the names stay. `/skills` shows which.
- **Per agent:** the index holds what `scope` lets that agent load.
- **Hidden:** `disable-model-invocation: true` keeps a skill out of the index. A person can still load it.
- With no skills, there is no section and the load tool is not offered.

### 4. Loading

- **The model:** core's `skill.load {name}` answers the body and the folder's path, and the answer is
  appended to the log. A second call answers that it is already loaded.
- **A person:** `/skill:<name> [args]` does the same, with the arguments added, and works for a hidden skill.
- A call for a skill outside `scope` is refused, naming the scope.

### 5. Unloading

A loaded skill stays until the next checkpoint. After it, the skills used since the last one are attached
again, up to 5,000 tokens each and 25,000 in all; a longer one is cut and keeps its path. The rest go back
to the index. Skills are never unloaded one at a time, because that is an edit in the middle of the log.

### 6. Scripts

The model has the folder's path and runs a script like any command, through `builtin.bash` and its rules.
`[skills.<name>] grant` stays parsed and shown, and its brokered route is not connected. The docs say so.

### 7. What a person sees

`/skills` shows each one as `loaded`, `in the index`, `name only` or `you only`, with the index's share of
the window. A load is one folded tool line with its size (`H2-Sessions-26-skills`, `H2-Agent-13-toolcard`).

## Consequences

- **`orrery-skills`, `cmd/skills.rs`:** discovery reads the manifest, and gains the `.agents/skills` roots.
- **`orrery-harness/src/skills.rs`:** `render` writes the index, per agent.
- **`orrery-tools`:** core's `skill.load`, offered only when there is a skill.
- **Every client:** the `/skill:` command and the two new states, in ratatui, Ink and `@getorrery/chat`.
- **Costs and drawbacks:**
  - a load is one more model call;
  - a model given only an index can miss a skill it should have read. This must be measured on a local model
    before it is called done;
  - a skill's body stays until a checkpoint, even after it stops mattering.
- **Edge cases:** a file that will not parse is one skill missing, said in the log and `/skills`; a skill
  deleted after the index was built answers that it is gone; two skills with one name, the closest wins.
- **Restrictions:** `.claude/skills` is not read, so a person moves those skills. `paths` in front matter is
  ignored for now. The format stays agentskills.io, with unknown keys kept and ignored.

## Open questions

- Whether scripts get a `skill.run` tool over `ScriptRunner`, or `grant` is retired.
- Whether `paths` in front matter should load a skill on its own.
