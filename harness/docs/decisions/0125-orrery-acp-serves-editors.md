# 0125 · `orrery acp`: Orrery serves the Agent Client Protocol to editors

**Status.** proposed · 2026-11-07 (from the user's session; accepted when the user validates [plan 51](../plans/51-acp-in-and-out.md))
**Date.** 2026-11-07
**Amends.** nothing. It builds on decisions [0037](0037-a-client-is-an-extension.md) (a client is an extension)
and [0086](0086-tier-2-fallback-then-text.md) §5 (the text form where nothing draws), and settles half of the ACP
note that platform decision [0011](../../../docs/decisions/0011-agent-mode-is-the-harness.md) recorded as "later".

## Context

- ACP (the Agent Client Protocol) is how editors run coding agents: JSON-RPC over stdio, the editor as the client,
  the agent as the server. Zed created it. It now has its own organisation, SDKs in Rust, TypeScript, Python, Kotlin
  and Java, a test kit, and a registry of 45 agents that editors read.
- Empryo serves ACP (`empryo acp`) to Zed and T3 Code with a full editor experience. DeepSeek Harness cut its ACP
  bridge back to automation after it "had become a second interactive product UI".
- Orrery's own clients talk to the harness over AG-UI. ACP carries a fixed set of content: text, reasoning, tool
  calls with diffs and terminals, plans, permission requests, forms, models and modes. It has no custom UI.

## Decision

1. **`orrery acp` is a client extension** (decision 0037), the same as `orrery --ui acp`. It serves ACP v1 over
   stdio: stdout carries JSON-RPC only, everything else goes to stderr. One process serves one workspace, the `cwd`
   of `session/new`.
2. **Built on the official Rust SDK,** `agent-client-protocol`, pinned. ACP v2 is taken by decision once it is
   stable.
3. **What crosses, and how.**

   | Orrery | ACP |
   |---|---|
   | The person's input | `session/prompt` (text, images, resources) |
   | The answer and the reasoning | `agent_message_chunk`, `agent_thought_chunk` |
   | A tool call and its result | `tool_call`, `tool_call_update`: title, kind, status, files; an edit as a `diff`; a command's output as text |
   | The task list | `plan` |
   | A consent prompt | `session/request_permission`: allow once, allow always, refuse once, refuse always |
   | A question to the person | A form when the editor advertises `elicitation.form`, else a permission request offering the choices |
   | Model, mode, effort | `configOptions` and `session/set_config_option` |
   | Slash commands | `available_commands_update` |
   | Saved sessions | `session/load` (replays the thread) and `session/resume` |
   | Esc | `session/cancel` |
   | Context use and cost | `usage_update` |

4. **The person answers consent in the editor.** The extension holds the `consent` grant (decision 0037 §5) and
   passes each prompt on. Invariant 12 holds: the editor is the person's own client.
5. **Tools run in Orrery,** under Orrery's policy. Version 1 asks the editor for no file or terminal work
   (`fs/*`, `terminal/*`).
6. **A2UI surfaces and mods travel as their text form** (decision 0086 §5). Panes, the band and attached lines are
   not sent.
7. **MCP servers the editor sends in `session/new`** are added to that session, under the folder's trust.
8. **Narrow on purpose.** Orrery's own extras (steering, sub-agents, cost) are not sent in version 1. Each is added
   later under `_meta.getorrery`, by decision, as Empryo does under `_meta.empryo`.
9. **Listed in the ACP registry,** so editors offer Orrery by name. Sign-in uses the registry's terminal method:
   `orrery` in a terminal, where the person sets up a provider.

## Consequences

- A new client extension, `acp`, in Rust, with fixtures; checked with the ACP test kit (`acp-tck`) and by hand in
  Zed.
- The core does not change, and neither does AG-UI inside the harness (platform decision 0011).
- Docs: a page "Orrery in Zed and JetBrains"; `orrery acp` in `reference/cli.md`.
- A pull request to `agentclientprotocol/registry`.
- Drawbacks:
  - In an editor, Orrery's mods, panes and A2UI surfaces are text only.
  - Consent is answered in two places: Orrery's rules first, then the editor's prompt.
  - ACP v2 is in progress, and Zed already uses parts of it behind a flag. Moving to it is a later change.

## Open questions

- Reading the editor's unsaved buffers through `fs/read_text_file`, as Zed offers.
- Which `_meta.getorrery` extras come first.
