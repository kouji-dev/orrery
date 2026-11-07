# 0126 · Other agents in Orrery: an ACP agent is a provider of kind `agent`

**Status.** proposed · 2026-11-07 (from the user's session; accepted when the user validates [plan 51](../plans/51-acp-in-and-out.md))
**Date.** 2026-11-07
**Amends.** [`plans/03`](../plans/03-provider-layer.md) (the provider layer gains a kind whose one pass is a whole
turn). It builds on decisions [0083](0083-asking-and-telling-the-person.md) (asking the person through host-drawn
elements), [0114](0114-claude-code-login-orrery-agent.md) (a provider that keeps a process) and
[0122](0122-a2ui-is-the-ui-format.md), and settles the other half of platform decision
[0011](../../../docs/decisions/0011-agent-mode-is-the-harness.md)'s ACP note. It names invariants 1, 6 and 13 and
keeps them (§8).

## Context

- The user wants agents that speak ACP (Claude Code, Codex, Gemini CLI, Pi and the rest of the registry) in Orrery's
  chat, in every client.
- An ACP agent runs its own loop, its own model and most of its own tools. It tells the client what happens, asks it
  for permission, and may ask it to read or write files and run commands.
- Nobody we studied runs other agents through ACP inside a harness. Zed speaks ACP with nothing in between;
  Conductor runs each vendor's CLI natively. Orrery already runs Claude Code natively, as a model under its own loop
  (decision 0114).

## Decision

1. **Installed from the ACP registry.** `orrery install acp:<id>` reads the registry and installs the agent the way
   its entry says (`npx`, `uvx` or a binary). It is listed in `/extensions` beside ours with the kind `agent`, and its
   consent card says that the agent runs its own tools with the person's rights.
2. **A provider of kind `agent`.** One extension, `acp`, speaks ACP as a client, on the official Rust SDK, for every
   installed agent. Each installed agent is a named provider (`--provider <agent-id>`, or the ADE's Agent step). A
   session keeps one agent process for its life.
3. **One pass is one whole turn of the agent.** The kernel keeps the session, the thread, the caps, Esc and the
   session store. The agent keeps its context, its model and its tools; Orrery's context builder and compaction do not
   apply to it.
4. **What it says is drawn from our catalog** ([decision 0123](0123-our-catalog-in-a2ui-format.md)) and labelled
   with the agent (decision 0076).

   | ACP | Drawn as |
   |---|---|
   | `agent_message_chunk`, `agent_thought_chunk` | The answer, the reasoning |
   | `tool_call`, `tool_call_update` | A tool row with the agent's title, kind, status and files, marked as the agent's own |
   | A `diff` | `Diff` |
   | A `terminal` | `Command` |
   | `plan` | `Task` |
   | `available_commands_update`, `configOptions` | The `/` commands and the model and mode pickers, for that session |
   | `usage_update` | The context meter and the cost; "not reported" otherwise |

5. **Its permission requests are the host's consent prompt.** `[permissions]` rules answer what they match: a deny
   refuses once, an allow allows once. The rest asks the person. "Always" answers stay with the agent.
6. **What it hands to Orrery runs under Orrery's policy.** The client advertises file reads, file writes and
   terminals. Each such request goes through the broker with the session's grant and is audited; a refusal goes back
   to the agent as an error.
7. **It can show surfaces.** `session/new` gives the agent an `orrery` MCP server (`orrery mcp serve`, a stdio server
   that reaches the session over the node's private socket) offering `ui.show`
   ([decision 0122](0122-a2ui-is-the-ui-format.md) §6). What it places is labelled with the agent.
8. **The invariants hold at the boundary.**
   - **1, capabilities:** the extension's grant is to start that agent (`spawn`), as the `claude-code` extension is
     granted `claude`. What the agent does inside its own process is its own; install and the session say so.
   - **6, every loop terminates:** Orrery's predicate bounds every turn: a wall clock, and the budget when the agent
     reports usage. Past either, Orrery sends `session/cancel` and ends the turn.
   - **13, lineage:** the agent is a leaf of Orrery's tree; its own sub-agents live inside it.
9. **Native stays where depth matters.** ACP is the broad route. A vendor that needs more gets a native extension,
   as Claude Code has (decision 0114).

## Consequences

- The provider layer gains the kind `agent`: a provider that keeps a process, receives only the new input, and
  streams display items rather than tool calls.
- New: the `acp` extension, `orrery install acp:<id>`, `orrery mcp serve`, and the agent's marks in ratatui, Ink
  and `@getorrery/chat`, mockups first.
- Docs: a page "Other agents in Orrery"; `reference/cli.md`; the consent card's wording.
- Drawbacks:
  - Most of another agent's tools run outside Orrery's policy and budgets.
  - We get only what ACP carries; a vendor's extras need a native extension.
  - Cost is unknown for an agent that does not report usage, so a budget cannot stop it.
  - Agents sign in their own way, often in a terminal. The ADE's Agent mode has none, so it opens one outside.
  - Each session keeps a process alive.

## Open questions

- Whether a person may require that an agent hands all file and terminal work to Orrery, and refuse agents that
  will not.
- Sessions on another machine or in Cloud: the agent runs on the session's node, so it must be installed there.
- ACP v2 (message ids, session lists) once it is stable.
