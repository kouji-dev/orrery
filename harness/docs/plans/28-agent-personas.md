# 28 · Agent personas — Markdown files become agents the main agent can delegate to

**Goal.** A person drops `code-reviewer.md` into `.orrery/agents/`, and the
main agent can delegate to it by name. The sub-agent then runs with that
file's instructions, tools, model and effort, and can only narrow what its
spawner has. The files are read by an extension, `agent-personas`, which
adapts them to the agent API. Decision
[0013](../decisions/0013-agent-personas-from-files.md).

**Covers.** Amends `plans/10` (discovery), `plans/27` (spawn request, the
sub-agent extension's argument resolution). Builds on plan 27, which is built.

**Crates and packages.** `orrery-proto` (`RoleAgentDef`), `orrery-config`
(discovery), `orrery-ext-api` (`SpawnRequest`, `PolicyHandler`),
`orrery-agents` (`SpawnSpec`, the child's prompt), `orrery-harness` (facade
wiring), `orrery-ext-subagents` (`agent` argument), new
`orrery-ext-agent-personas`, `orrery-host-rpc` and `@getorrery/ext-sdk` (fields
on the wire), `orrery-cli` (`/agents`).

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 1 — capability rule | Holds. A persona's `tools` and `grant` go through `bind_scope` (intersect, never widen); an allowlist is a narrowing policy after the engine |
| Invariant 5 — dependency direction | Holds. The new extension depends only on published crates (`orrery-proto`, `orrery-ext-api`) |
| Invariant 8 — roles | Holds. A persona is an agent definition, bound by the same path as a workflow role |
| Invariant 10 — extension API stable | Holds. Every new field is on a `#[non_exhaustive]` type; `PolicyHandler` gains a defaulted method |
| Invariant 13 — spawn only narrows | Holds. A persona is one more source of narrowing |
| Decision 0003 — config is the setup | `[extensions.agent-personas]` and `dirs` are keys; the persona files are content, like skills |
| Decision 0010 §6 — argument resolution | Extended: call → persona → config → default; caps unchanged |
| The tree split under discussion | Independent: the adapter uses `ctx.agent` and `SpawnRequest.agent` only (0013 §4) |

**UX check.**
- **First frame:** unchanged. `/agents` lists personas: name, layer, one-line
  description, tools. At 40 columns the description goes first, then the
  tools.
- **Using one:** the person says "have the code reviewer look at this". The
  main agent calls `spawn_agents { agent: "code-reviewer", … }`, and the
  agents panel shows `code-reviewer-1`, not `sub-1`.
- **Empty:** no persona files → `/agents` says where to put one
  (`~/.orrery/agents/<name>.md` or `.orrery/agents/<name>.md`) and shows the
  header to write.
- **Failure:** a bad file fails the extension's load, naming the file, the
  line and the key. The rest of the harness still starts, and `orrery ext show
  agent-personas` shows the error. An unknown persona name is refused, listing
  the names that exist. A command outside the allowlist is denied with
  "`code-reviewer` may run `builtin.bash` only for: git diff *, …".
- **Mono / no colour:** the list is plain columns.

**DX check.**
- **Discoverable:** `orrery ext show agent-personas` lists every persona it
  registered, with its file. The generated `docs/reference/agent-tools.md`
  documents `spawn_agents`'s `agent` argument.
- **Obvious names:** the header keys are Claude Code's (`name`,
  `description`, `tools`, `model`), plus `effort` and `grant`. A Claude Code
  file whose tool names differ fails loudly, naming the tools that exist.
- **Example and fixture:** `code-reviewer.md` ships in the crate's
  `examples/` and in a test fixture.
- **Declarative:** a persona is a file; no code.

---

## How it is built

Each step lands with its tests, run in both modes (the TUI through ConPTY; `run
-p` / `--json` / `serve`), with the fixture provider only.

1. **The definition grows.** `RoleAgentDef` gains `description`, `prompt`,
   `model` and `effort`, with builder methods. `bind_scope` is unchanged; the
   new fields do not affect scope. The RPC `offers` and the Node SDK types
   carry them; regenerate the protocol types.
   *Tests:* `offer` unit test round-trips a full definition; `host-rpc`
   offers test; SDK type test.
2. **A spawn names a persona.** `SpawnRequest.agent` and `SpawnSpec.prompt`.
   The facade looks the name up among the registered definitions and fills
   the unset fields: tools, grant, model, effort, and name as the id prefix.
   The child's system prompt is the harness prompt plus `## <name>` and the
   body. An unknown name is refused with the list of names.
   *Tests:* `orrery-harness/tests/agents.rs` — a persona narrows tools, its
   text is in the child's prompt and not in the parent's, an unknown name is
   refused, and a persona asking for a tool the parent lacks gets none.
3. **`spawn_agents` takes `agent`.** Resolution is call, then persona, then
   `[extensions.subagents]`, then the default. Caps still stop the run. The
   tool's description lists the argument.
   *Tests:* `orrery-cli/tests/subagents.rs` — a fixture stream spawns
   `code-reviewer`; a call's `model` beats the persona's; the persona's beats
   the config's.
4. **The policy sees the agent.** `PolicyHandler::deny_for(agent, subject,
   tool, input)`, whose default calls `deny`. `NarrowingGate` passes
   `CallCtx.agent`.
   *Tests:* `offers_wired.rs` — a policy that refuses one agent and allows
   another.
5. **Discovery finds `agents/`.** `ItemKind::Agent` with directory `agents`,
   `*.md` files, in the one pass with the layer each file came from, gated
   on workspace trust like skills. Paths only; no parsing.
   *Tests:* `orrery-config` discover tests — user and workspace files are
   both found, an untrusted workspace's are not.
6. **The extension.** `extensions/crates/orrery-ext-agent-personas`:
   - Parse the front matter (YAML subset: scalars, lists, comma strings) and
     the body.
   - Register each persona with `ctx.agent`, and a prompt section listing
     names and descriptions.
   - For each tool with an allowlist, register a narrowing policy scoped to
     that persona's agents; `readonly` is a shipped preset.
   - Handle `dirs`. When the same name appears in two layers, the workspace
     wins.
   - Errors name the file, the line and the key.
   *Tests:* unit tests on the parser (Claude Code headers parse; an unknown
   key, a missing description and a bad tool fail by name); unload removes
   every persona and policy; `ext show` lists them.
7. **`/agents`.** A command, registered by the extension, lists the personas.
   When there are none, it shows where to put one and the header to write.
   Non-interactive: `orrery ext show agent-personas` gives the same list, and
   `--json` gives it as data.
   *Tests:* ratatui snapshot of the list and of the empty state;
   `orrery-cli/tests/offers.rs` for the `ext show` output.
8. **End to end.**
   - `run -p` with a fixture stream: the main agent delegates to
     `code-reviewer`, which calls `builtin.bash` with `git diff` (allowed),
     then `rm` (denied, naming the allowlist).
   - The same flow in the real TUI through ConPTY, with the agents panel
     showing `code-reviewer-1`.
   - The file alone reproduces it: no flow writes anything (decision 0003).
9. **Verify and document.**
   - `cargo xtask deps-check`, and clippy `-D warnings` on every crate this
     plan touched.
   - `running-locally.md` gains a personas section.
   - The agent-tools reference is regenerated.

## Open questions

The ones decision 0013 leaves open: the main agent as a persona, hot reload,
more allowlist presets, and a `/agents new` flow.

## State

> **Reworked by [decision 0021](../decisions/0021-the-agents-extension.md) and [plan 31](31-the-agents-extension.md):** the extension becomes `agents`, an agent file is run through core by `agents.spawn` (not `spawn_agents { agent }`), and "persona" is dropped as a concept — an agent's instructions are its system prompt, with one command per agent and `/agents create`.

Built, 2026-09-26. Each step landed with its tests; both modes were run on the
real binary (ConPTY for ratatui and Ink, `run -p --json` and the stdin pipe),
fixture provider only.

| Step | Where | Tests |
| --- | --- | --- |
| 1 · the definition grows | `orrery-proto` `roles.rs` (`description`, `prompt`, `model`, `effort`; serde), RPC `OffersWire.agents`, Node SDK `agents` | `roles` unit test, `orrery-host-rpc/tests/offers.rs`, `ext-sdk/test/sdk.test.mjs` |
| 2 · a spawn names a persona | `SpawnRequest.agent` / `.prompt` / `.grant`; the facade fills unset fields from the definition and forces the persona's name as the id prefix; `SpawnSpec.prompt`; kernel `run_persona` + the `PERSONA` task-local (a `## <name>` section after the harness prompt) | `orrery-harness/tests/personas.rs` |
| 3 · `spawn_agents` takes `agent` | call → persona → `[extensions.subagents]` → default, reported as ``from agent `<name>` ``; unknown names refused, listing what exists | `orrery-ext-subagents` unit test, `orrery-cli/tests/subagents.rs` |
| 4 · the policy sees the agent | `PolicyHandler::deny_for` (defaults to `deny`); `NarrowingGate` passes `scope.agent` | `offers_wired.rs` (allowlist on a real dispatch) |
| 5 · discovery finds `agents/` | `ItemKind::Agent`, `*.md` only, closest layer wins per name, workspace only when trusted; the harness hands `$found` / `$workspace` to the extension | `orrery-config` discover tests |
| 6 · the extension | `extensions/crates/orrery-ext-agent-personas` (parser, registration, prompt section, allowlist policy with the `readonly` preset, `dirs`) | 10 unit tests |
| 7 · `/agents` | registered by the extension; `ext show agent-personas` | `orrery-cli/tests/subagents.rs` |
| 8 · end to end | `run -p --json` delegates to `code-reviewer-1`; ratatui and Ink list personas and show `code-reviewer-1` in the agents panel | CLI tests; ConPTY run |
| 9 · verify | clippy `-D warnings` on every touched crate, `deps-check` | — |

**Not built, and why:**

- **Resume of a persona's instructions.** A persona child restored by
  `--continue` keeps its model but not its `## <name>` section: the restore
  record has no field for it, and plan 29 moves restoring into each
  extension's `on_resume`.
- **The end-to-end allowlist denial goes through `offers_wired.rs`**, not a
  `run -p` with the child calling bash: the fixture's passes are shared by the
  main agent and the child, so which one gets a pass is a race.
- **`spawn_agents` is not in `docs/reference/agent-tools.md`**: that file lists
  core's internal agent tools; `spawn_agents` is the sub-agent extension's.
- Decision 0013's open questions stay open.
