# 31 · The `agents` extension — core runs an agent

**Goal.** A person writes `.orrery/agents/code-reviewer.md` once. Then
`/code-reviewer review this`, or "review my code" to the main agent, runs
that agent attached to the current run. It works with a fresh context and
whatever its permissions allow, and its result comes back to the main thread.
Core provides only "run an agent"; the `agents` extension does the rest.
There is no "persona": an agent's instructions are its system prompt. Decision
[0021](../decisions/0021-the-agents-extension.md).

**Covers.** Reworks `plans/28` as built. Builds on plan 29 (lifecycle,
`join`) and **plan 30 (everything is a tool), which lands first**: this plan
registers only tools with commands.

**Crates and packages.**
- `orrery-ext-api`: `SpawnRequest.name`, `.system_prompt`, `.context`,
  `.attached`; the `Context` type.
- `orrery-agents`: the system prompt and context on the spawn.
- `orrery-kernel`: the agent's system prompt; `Fresh`. `run_persona` and
  the `PERSONA` task-local are renamed.
- `orrery-harness`: the facade.
- `orrery-ext-agent-personas` becomes `orrery-ext-agents`.
- `orrery-ext-subagents`: `agent` removed.
- `orrery-cli`: the create flow's rendering.
- Both clients: the attached agent's result block.
- `@getorrery/ext` (Node SDK).

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 1 — capability rule | Holds. An agent's tools and grant only narrow; every agent tool is a tool with the full checks (decision 0020) |
| Invariant 5 — dependency direction | Holds. `orrery-ext-agents` depends only on published crates |
| Invariant 6 — every loop terminates | Holds. An attached agent is bounded by the run budget, core's ceilings and the watchdog (plan 29) |
| Invariant 8 — roles | Holds. An agent definition is bound by the same path as a role |
| Invariant 10 — extension API stable | Holds. `SpawnRequest` is `#[non_exhaustive]`; plan 28's fields are renamed before any release |
| Invariant 13 — lineage | Holds. The agent is the caller's child in the lineage |
| Decision 0003 — config is the setup | `[extensions.agents]` and `dirs` are keys. `/agents create` writes a file, and writing that file by hand does the same |
| Decision 0013 | Amended by 0021: no persona concept, the extension's name, and who runs an agent file |
| Decision 0014 | Holds. A mechanism in core, a shape in the extension; passive resume |
| Decision 0020 | Every agent operation is a tool; commands are tool commands |

**UX check.**
- **First use:**
  - `/agents` with no files says where to put one, and offers
    `/agents create`.
  - `/agents create` asks name, description, tools and system prompt, one
    step at a time in the dock, like provider setup. Esc cancels, and
    nothing is written until the last step.
- **Running:**
  - `/code-reviewer review the last commit`, or "review my code", shows
    `code-reviewer-1` in the agents panel; the main agent's status reads
    `waiting on code-reviewer-1`.
  - Esc cancels both; steering still reaches the main agent.
- **Result:** a folded block in the thread, `code-reviewer · done · 12s ▸`,
  that opens to the agent's final message.
- **Failure:**
  - an unknown agent name lists those that exist;
  - an unbuilt context (`fork`) names the one that is built;
  - a bad agent file names the file, the line and the key.
- **80/40, mono:** the panel line truncates the task first; the result block
  folds to one line.

**DX check.**
- **Discoverable:** `orrery ext show agents` lists every agent tool with its
  command and file.
- **Obvious names:**
  - the file header: `name`, `description`, `tools`, `model`, `effort`,
    `grant`, `context`;
  - core's API: `SpawnRequest { name, system_prompt, tools, grant, model,
    effort, context, attached }`.
- **Example:** `examples/code-reviewer.md` in the crate and a test fixture.
  The Node SDK example spawns an agent through `ctx.agents`.
- **Declarative:** an agent is a file.

---

## How it is built

Each step lands with its tests, in both modes (the TUI through ConPTY, and
`run -p` / `--json`), with the fixture provider only.

1. **Core: the agent's fields, `Context`, `attached`.**
   - `SpawnRequest` holds `name`, `system_prompt`, `tools`, `grant`,
     `model`, `effort`, `context: Context` and `attached: bool`. Plan 28's
     `agent` and `prompt` become `name` and `system_prompt`; plan 29's
     `joined` becomes `attached`.
   - Rename `run_persona`, the `PERSONA` task-local and any `persona` in
     code and docs: the agent's system prompt is composed like any agent's.
   - `Context::Fresh` is the default. `Fork` and `Summary` are refused,
     naming `fresh`.
   - The system prompt is recorded with the spawn entry.
   *Tests:* `orrery-harness/tests/personas.rs`, renamed `run_agent.rs` and reworked:
   - a fresh context has only the harness prompt, the agent's system
     prompt and the task;
   - only narrows;
   - attached returns the result, and cancel reaches it;
   - `fork` is refused naming `fresh`.
2. **Resume keeps the system prompt.** A restore record carries it, so an
   extension's `on_resume` that restores an agent gets it back.
   By default the creator is told it was interrupted (decision 0014).
   *Tests:* `orrery-harness/tests/resume.rs` — an interrupted attached agent
   is reported; a restored one has its system prompt.
3. **Rename the extension.** `orrery-ext-agent-personas` becomes
   `orrery-ext-agents`, with id `agents` and table `[extensions.agents]`. The
   parser, discovery, `dirs` and allowlist policy stay. The header gains
   `context`.
   *Tests:* the crate's unit tests, renamed; a header with `context: fork`
   parses.
4. **`agents.spawn`.**
   - A tool taking `{ name, task, context? }`.
   - Calls core's spawn with the agent's fields, `attached: true`.
   - Returns the agent's final message.
   - Registers the prompt section listing names and descriptions.
   *Tests:* `orrery-cli/tests/agents.rs` — a `run -p` fixture stream where
   the main agent calls `agents.spawn`, the child runs, and the result is
   the tool's output; an unknown name lists the agents.
5. **One tool with a command per agent.**
   - `agents.<name>`, command `/<name>`.
   - A clash with a built-in keeps the built-in and adds nothing;
     `/agents run <name> <task>` reaches it either way.
   *Tests:* `/code-reviewer …` down a pipe runs it; an agent named `model`
   is flagged and reachable through `/agents run model …`.
6. **`agents.list`** (`/agents`), and **`agents.create`** (`/agents
   create`, the guided flow).
   - The flow asks name, description, tools and system prompt in the dock;
     nothing is written before the last step.
   - Writes the file to the user layer, or the workspace when asked.
   - Non-interactive: `agents.create` takes all fields as input, so a
     script creates an agent in one call.
   *Tests:*
   - `/agents` lists, and in the empty state says what to do;
   - `/agents create` down a pipe answering each step writes the expected
     file, and the file alone reproduces the agent;
   - ratatui snapshots of the flow.
7. **Remove `spawn_agents { agent }`** from `orrery-ext-subagents`: running
   an agent file is `agents`'s job. An agent with `subagents` allowed can
   still call `spawn_agents` itself.
   *Tests:* `orrery-cli/tests/subagents.rs` updated; an agent that fans out
   has its children under it in the lineage.
8. **Clients: the result block.** An attached agent's result is a folded
   thread block in both clients (`code-reviewer · done · 12s ▸`), with a
   conformance fixture.
   *Tests:* ratatui snapshot, Ink test, `ui-agent-result.jsonl`; ConPTY in
   both clients.
9. **Docs and verify.**
   - `running-locally.md` §9b; the manual-testing checklists (`extensions.md`
     agents section, `runs-agents.md`) and `LOG.md`.
   - `cargo xtask deps-check`, and clippy `-D warnings` on touched crates.

## Open questions

Decision 0021's open questions:
- `Fork` and `Summary`;
- background agents;
- hot reload of a newly created agent (context building).

## State

> **Amended by decisions [0025](../decisions/0025-agents-as-built-settled.md)–[0028](../decisions/0028-quit-is-not-cancel.md); the follow-up build is [plan 32](32-tasks-briefs-resume.md).**

> **Amended by [decision 0023](../decisions/0023-an-agent-creates-agents.md):** `/agents create` runs an agent-creator instead of the dock form; `agents.create` with explicit fields stays; `/agent` is an alias.
>
> **0023 built, 2026-09-27:**
> - The creator: tool `agents.author` (commands `/agents create`, `/agent create`). Its prompt is `prompts/agent-creator.md`, told the harness's real tools (`AgentsFacade::tools`) and the two folders. Its tools are only read/grep/glob, `agents.ask-person` and `agents.write`.
> - Asking the person: `ToolCtx::ask_person` → the host's `PersonAsker`, the session's dock question; refused by name when non-interactive.
> - `agents.write` writes only a new, valid agent file into the two folders.
> - The dock form is gone (the `x-seed` pre-fill stays generic).
> - Tests: crate unit tests (the creator's spawn, write refusals, ask), CLI `tests/agents.rs` (creator writes, refusal then fix, the question through a pipe, non-interactive refusal, explicit fields).

Built, 2026-09-27, after plan 30's tool API. Each step landed with its tests;
both modes were run on the real binary: the ratatui and Ink TUIs through
ConPTY, and `run -p --json` and the stdin pipe, with the fixture provider only.
The choices the build had to make are decision
[0022](../decisions/0022-agents-as-built.md) (proposed).

| Step | Where | Tests |
| --- | --- | --- |
| 1 · core runs an agent | `SpawnRequest { name, system_prompt, tools, grant, model, effort, context: SpawnContext, attached }`; `SpawnSpec.system_prompt` / `.fresh`; `run_persona` → `Kernel::run_as_agent`, `PERSONA` → `AGENT_SYSTEM_PROMPT` (a plain section after the harness's); `joined` → `attached` (`SPAWN_ATTACHED`); the facade reads no definitions any more | `orrery-harness/tests/run_agent.rs` (was `personas.rs`): own run only, only narrows, fresh starts empty and fork sees the conversation, `summary` refused naming `fresh` and `fork` |
| 1b · fresh is fresh (0022) | `SessionStore::fresh_branch` (SQLite: a parentless branch); a fresh spawn runs on one, a fork forks as before | the same file |
| 2 · resume keeps the system prompt | `AgentEvent::Spawned` and `agent.spawned` carry `model` and `system_prompt`; `RestoredAgent` too; `restore` puts them back | `orrery-harness/tests/resume.rs` `a_restored_agent_gets_its_system_prompt_back` |
| 3 · rename | `orrery-ext-agent-personas` → `orrery-ext-agents`, id `agents`, feature `agents`, `[extensions.agents]`, `with_agent_files`; the header gains `context` | parser tests |
| 4 · `agents.spawn` | a tool for the model; attached spawn through core, `own_words` result, `with_surface` + `agent_result_surface`; the prompt section lists names and descriptions | extension unit tests; `orrery-cli/tests/agents.rs` (the main agent runs one, an unknown name is refused) |
| 5 · one tool per agent | `agents.<name>` with command `/<name>`; a clash keeps the tool without the command and `/agents` flags it; `/agents run <name> <task>`; a person's attached spawn opens a run when none is going (0022) | unit tests; CLI pipe test `/code-reviewer …` and `/agents run …` |
| 6 · list and create | `agents.list` (`/agents`), `agents.create` (`/agents create`): the host's generic bare-command form in the dock (0022), or all fields / `arg` JSON at once | unit tests (file reads back, bad name, exists, Claude Code tool name); CLI pipe test; flows `form_fields` unit test; ConPTY in both clients |
| 7 · `spawn_agents { agent }` removed | `orrery-ext-subagents` | `spawn_agents_names_no_agent_file` |
| 8 · the result block | `orrery.agent-result` in `orrery-cells` and `@getorrery/cells` (folded inside the call; unfolded with ctrl+o), conformance fixture `ui-agent-result.jsonl` (scenario count 28); tool surfaces travel through dispatch (`$surface`) | ratatui `an_attached_agents_result_is_a_folded_block_in_its_call` + conformance snapshot; Ink `draws an attached agent's result folded in its call` + conformance snapshot |
| 9 · verify | clippy `-D warnings` on every touched crate, `deps-check` | — |

Found and fixed on the way: typing a multi-word command's first word whole
(`/agents`) ran the longer one the host listed first (`/agents create`);
both clients now sort a command before the ones it leads.

**Not built, and why:**

- `Summary` context (0022 open question 1).
- Esc on a person's attached agent does not cancel the run opened for it
  yet (0022 open question 2).
- A new agent file is an agent from the next session (hot reload is
  context building, 0020 §3).
- `/agents` cannot flag a clash with a built-in command: the host hides such
  a command, and the extension cannot see the built-in list.
