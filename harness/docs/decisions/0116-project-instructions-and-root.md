# 0116 · Project instructions, the project root and the base prompt

**Status.** accepted · 2026-11-06 (the user, in session; built by [plan 49](../plans/49-the-context-the-model-is-sent.md))
**Date.** 2026-11-06
**Amends.** [`plans/10`](../plans/10-config-layers.md) (the workspace root is found, not assumed);
`orrery-cli` `cmd/layers.rs`. Built on [decision 0115](0115-context-core-default-override.md).

## Context

Recorded from v0.3.2 against a local mock model:

- `AGENTS.md`, `CLAUDE.md` and a folder's own files never reach the model.
- The workspace is the folder Orrery started in (`cmd/layers.rs:274`). From `repo/sub/deep`, the project's
  config and skills are gone, it counts as a new untrusted workspace, and it creates a second `.orrery`
  with its own sessions. `ConfigPaths` already separates `workspace_root` from `cwd`; only the CLI sets
  them to the same folder.
- The whole base prompt is one sentence, with no working folder and no guidance.
- Two instruction files are in use among agents, `AGENTS.md` and `CLAUDE.md`. Agents read them from the working
  folder and every parent; some also read the user folder, and some read one only when the other is missing.

## Decision

### 1. The project root is found

1. `--workspace <path>` wins.
2. Otherwise walk up from the working folder to the first folder holding `.git`, a folder or a file, so
   a git worktree is its own root.
3. The walk stops before the home folder.
4. With no repository, the root is the working folder, as today.

The working folder stays where Orrery started: relative paths and `bash` run from it. The state folder is
`<root>/.orrery`. A `.orrery/config.toml` between the root and the working folder is a project layer, as
[`use/config.md`](../../../docs-site/use/config.md) already describes.

### 2. Instruction files

| Order | Where | Needs trust |
|---|---|---|
| 1 | `~/.orrery/AGENTS.md` | No |
| 2 | The root | Yes |
| 3 | Each folder from below the root to the working folder | Yes |

- **One file per folder:** the first of `instructions.files`, by default `["AGENTS.md", "CLAUDE.md"]`. An
  empty list reads none.
- **Nothing above the root is read.** A parent folder is outside what the person trusted.
- **They sit in the top,** each under its path, read when the session starts and at each checkpoint.
- **Size:** together at most `instructions.share` of the window, 10% by default. Past it the closest files
  are kept, the farthest are cut, and the cut says so to the model and in `/context`.

### 3. A folder's file when the model works there

When a file tool reads, writes or edits a path inside the root, the first file of `instructions.files` in
that path's folders that has not been loaded is appended to the log, once per checkpoint, labelled with
its path. It is not a change of the top. Rules by file path are not built now.

### 4. The base prompt

- **Default:** a short text kept in the host, measured on a local model before it is on. It says who it
  is, how to work, how to find tools and skills, and to report outcomes faithfully.
- **Environment in the top:** working folder, OS, shell, and whether it is a repository. They hold for the
  session.
- **The date goes in the log,** once at the start and again when it changes, so it never touches the cache.
- **Replace or add:** the key `systemPrompt` replaces the base and `systemPromptAppend` adds to it. The flags
  `--system-prompt` and `--append-system-prompt` set them for one run. A profile may set them too.

### 5. Sub-agents

A sub-agent gets the same base and instruction files, then its own prompt.

## Consequences

- **`orrery-config`:** a function that finds the root, used by `cmd/layers.rs`. `Setup` carries `cwd` beside
  `workspace`.
- **`orrery-harness`:** the default `TopBuilder` reads the files through the one discovery pass.
- **The trust screen** lists the instruction files it found (`H2-Sessions-27-trust`).
- **Costs and drawbacks:**
  - instruction files and a longer base add tokens to every call, at the cached price, which goes against
    "defaults cost nothing". A project with no file adds none; the base must earn its length by measurement;
  - a trust answer given for a subfolder no longer applies once its repository root is the workspace, so
    the person is asked once more;
  - a session kept in a subfolder's `.orrery` is found only with `--workspace <subfolder>`.
- **Edge cases:** a missing or unreadable file is skipped and said in the log and `/context`; a huge file is
  cut by `instructions.share`; a home folder that is itself a repository is not a project, as today.
- **Restrictions:** no `SYSTEM.md` file, no `@import`, and no `CLAUDE.local.md`.
- **Risk:** a repository's `AGENTS.md` can carry a prompt injection. The trust gate is the defence, and the
  file sits in `system` only because the person trusted the workspace.

## Open questions

- Whether a person wants `SYSTEM.md` as a file. Not built until asked.
- Rules by file path, as in a `.claude/rules` folder. Left for after the plan.
