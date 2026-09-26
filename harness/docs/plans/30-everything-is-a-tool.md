# 30 · Everything is a tool — actions merge into tools

**Goal.** Extensions offer one callable concept, the tool, which may carry a
command. Actions are gone. Every call — from the model, a person, an
extension or a client — goes through the tool registry's dispatch with the
same checks. Decision
[0020](../decisions/0020-everything-is-a-tool.md).

**Covers.** Amends `plans/27` (step 5, the `ExtCtx` action registrations),
`plans/21` (commands), `plans/28` (the personas extension's actions).

**Crates and packages.**
- `orrery-ext-api`: `ToolDef.command`; `ExtCtx` loses actions and gains
  `ctx.tool` / `ctx.call`.
- `orrery-tools`: registry commands; dispatch for every caller.
- `orrery-agents`: remove `list_actions` and `call_action`.
- `orrery-host`, `orrery-host-rpc` (wire), `@orrery/ext` (Node SDK).
- `orrery-cli`: commands come from tools.
- Extensions: `orrery-ext-theme`, `orrery-ext-agent-personas`.
- `docs/reference/agent-tools.md`.

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 1 — capability rule | **Strengthened.** Calls that were actions — a person's command, an extension's call — now get a capability token too |
| Invariant 2 — communication rules | Strengthened. Every call is checked before dispatch and audited |
| Invariant 10 — extension API stable | Actions came with plan 27 and are unreleased: removing them breaks no released extension. `ToolDef.command` is additive (`#[non_exhaustive]`) |
| Invariant 12 — chrome is the host's | Unchanged. Commands are still drawn by the host from what tools declare |
| Decision 0003 — config is the setup | Unchanged. A command-driven tool that changes a setting still writes a config key |
| Decision 0008 §4 | Amended: `list_actions` and `call_action` leave the internal tools; `read_state` stays |
| Decision 0010 §2, §4, q4 | Amended and answered: one concept |
| Decision 0015 §3 | Theme actions become tools; `/theme [toggle]` keeps working |

**UX check.**
- **What a person sees:** unchanged. `/theme`, `/theme toggle` and the
  persona commands work as today; `/help` and the `/` popup list commands
  from the tools that declare one.
- **Failure:** a bad command argument fails with the tool's schema error,
  naming the field and the usage. A command meeting consent shows the
  consent bar, like a model call. The default rules allow the built-in
  harmless commands (theme) without asking.
- **80/40, mono:** unchanged.

**DX check.**
- **Discoverable:** `orrery ext show <id>` lists tools, marking each with its
  command. There is no "actions" section anymore.
- **Obvious names:** `ctx.tool(def)`, where `def` has a `command` field, and
  `ctx.call(tool, input)`.
- **Loud mistakes:**
  - a command name taken by a built-in or another tool fails at
    registration, naming both;
  - a command on a tool whose input cannot take command text fails,
    naming the tool.
- **Example:** the theme extension, rewritten, is the worked example; the
  Node SDK example gains a tool with a command.

---

## How it is built

Each step lands with its tests, run in both modes (the TUI through ConPTY,
and `run -p` / `--json` / `serve` + `attach`), with the fixture provider only.

1. **`ToolDef.command`.**
   - Optional command name, plus how its text maps to input: by default the
     text becomes the one string field of the schema.
   - Validated at registration.
   *Tests:* unit tests in `orrery-ext-api` — a valid command, a clash with a
   built-in, a tool whose schema cannot take text.
2. **`ExtCtx` registers tools.**
   - `ctx.tool(def)` returns a disposer and puts the tool in the tool
     registry, marked as the extension's.
   - `ctx.call(tool, input)` dispatches as `Subject::Extension(id)`.
   - Remove `expose`, `private`, `ActionDef`, `ActionHandler`, `ActionCtx`,
     `ActionInfo` and `ActionPolicy`.
   - A tool's handler reaches its extension's state the way an action's
     did.
   *Tests:* `offer` unit tests rewritten for tools — register, call, dispose,
   state access from a handler.
3. **One dispatch for every caller.**
   - A person's command dispatches through `Registry::dispatch` with
     `Subject::Person`.
   - An extension's call with `Subject::Extension`; a client's with
     `Subject::Client`.
   - Token, policy, consent, audit and budget apply to all of them.
   - Default rules allow the built-in extensions' harmless tools for the
     person.
   *Tests:* `orrery-harness/tests/offers_wired.rs` — a person's command is
   audited; an extension policy narrows a person's command; consent is
   asked for a person's command on a tool that requires it.
4. **Commands come from tools.**
   - `CommandRegistry` and `flows.rs` list and run extension commands from
     the tool registry's command-bearing tools.
   - `/help` and the popup list them.
   - Remove `CommandInfo` and `ctx.command`.
   *Tests:* `orrery-cli/tests/offers.rs` — `/theme`, `/theme toggle` down
   a pipe, and a bad argument naming the usage.
5. **Internal agent tools.**
   - Remove `list_actions` and `call_action` from `orrery-agents`.
   - Regenerate `docs/reference/agent-tools.md`.
   *Tests:* `the_reference_doc_matches_the_code`; an agent calls
   `theme.toggle` directly in a `run -p` fixture stream (replacing the old
   `call_action` test).
6. **The wire and the Node SDK.**
   - RPC: the guest's tools carry `command`; `offers.actions`,
     `offers.commands` and `action/call` go.
   - The Node SDK's `actions` become tools with an optional `command`.
   - Update `harness/protocol/context-api.json` where it names actions.
   *Tests:* `orrery-host-rpc/tests/offers.rs` rewritten; SDK tests; the
   context-API conformance tests.
7. **Extensions.**
   - Theme: `theme.toggle`, `theme.set`, and `theme.show` with command
     `/theme`; `/theme toggle` is `theme.toggle`'s command.
   - Agent personas: its actions become tools, and each persona's command
     is a tool command.
   *Tests:* the extensions' unit tests; the ConPTY `/theme` check in both
   clients.
8. **Docs.**
   - `running-locally.md` §9.
   - `plans/18-writing-an-extension.md`: tools only.
   - The manual-testing checklists (`extensions.md`) and `LOG.md`.
9. **Verify.**
   - `cargo xtask deps-check`, and clippy `-D warnings` on every crate this
     plan touched.
   - The ink and ratatui specs touching commands.

## Open questions

Decision 0020's open questions:
- context building, deferred;
- richer command parsing;
- personas as skills.

## State

Not started. Docs only, 2026-09-27.
