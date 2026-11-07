# Plan 51 · ACP in and out: Orrery in editors, other agents in Orrery

**Status.** Written 2026-11-07 for the user's validation. Nothing is built, and nothing starts until the user says so.
**Goal.** Orrery runs inside Zed and JetBrains (`orrery acp`), and any agent in the ACP registry runs inside Orrery's
chat, in every client, under Orrery's consent.
**Covers.** Decisions [0125](../decisions/0125-orrery-acp-serves-editors.md) and
[0126](../decisions/0126-other-agents-through-acp.md). The ADE's side is platform decision
[0035](../../../docs/decisions/0035-agent-mode-draws-acp-agents.md) and platform
[plan 20](../../../docs/plans/20-ade-other-agents-through-acp.md), which come after part B.
**Builds on.** [Plan 50](50-a2ui-surfaces-and-mods.md), for the catalog another agent's activity is drawn with, and
`ui.show`. Part A does not need it.
**Mockups.** To draw in step 0: another agent's session (its label and mark, its tool rows, "not reported" cost),
its permission prompt and its sign-in state. Each says "not built · plan 51".
Drawn so far on `design/genui/index.dc.html`: Claude Code and Pi sessions with their permission prompts in the ADE,
the TUI and the phone, New session's Agent step, and Orrery inside an editor, each beside the ACP messages it sends.
The sign-in state is still to draw.
**Evidence.** Gathered 2026-11-07, in the session rather than the repo: Zed's client (`crates/agent_servers`,
`crates/acp_thread`, the crate `agent-client-protocol` 5.0), Empryo's `empryo acp` page, `pi-acp`, DeepSeek Harness's
note "ACP as an automation-only protocol", and Conductor's docs.

## Impact check

- **Levels touched:** Providers (the kind `agent`), Clients (`acp`), Extensions (install from the ACP registry),
  Permissions (consent for another agent's requests), UI (labels and marks).
- **Invariants:** none changes. 1, 6 and 13 hold at the boundary, as decision 0126 §8 says. 12 holds: the editor
  answers consent as the person's own client, and another agent's requests go through the host's prompt.
- **Decisions amended:** `plans/03`; platform 0011 §1 and §3.
- **What breaks:** nothing. Both parts add: a new client and a new provider kind.

### UX

| Check | Answer |
|---|---|
| What the person sees first | In Zed: Orrery in the agent list. In Orrery: the agent in the provider list and in the ADE's Agent step, then a chat like any other, its rows labelled with the agent |
| Keys | None new. Esc cancels the agent's turn (`session/cancel`) |
| Loading | "Starting <agent>…" while its process starts and answers `initialize` |
| Failure | An agent that will not start names its command and how to install it again; a failed sign-in says how to sign in |
| Empty | With no agent installed, the picker offers `/extensions`, filtered to agents |
| 80 and 40 columns | Its tool rows shorten like ours |
| No colour | The mark is a word, "external", not a colour |
| No flicker, jump or lost scroll | Its updates patch its rows in place |

**Against the best.** Zed for running agents, Empryo for serving editors. Different on purpose: another agent's
work is kept in Orrery's session and reachable from every client and machine, and its file and terminal requests go
through Orrery's policy.

### DX

- **Discoverable:** `orrery install acp:<id>`, the agents in `/extensions`, `orrery acp --help`.
- **Obvious names:** ACP's own (`session/prompt`, `configOptions`); ours only for the kind `agent` and `acp:<id>`.
- **A mistake fails with the fix:** a missing agent, a failed sign-in or an ACP version we do not speak each says
  what to do.
- **An example and a fixture:** a fixture agent that speaks ACP with scripted answers (no paid API), for both
  directions; `acp-tck` for part A.

## Steps

Order: part A first (small, no core change), then part B. Each step ends with its specs passing and its docs
written. Test rules are in the root `CLAUDE.md`: both modes, no paid API, one runner at a time, and only the specs
touched.

### 0 · Paper and mockups

- [x] Decisions 0125 and 0126 and platform decision 0035, proposed, and their rows in both `vision.md` files.
- [ ] The user validates; the decisions become accepted.
- [ ] Mockups, TUI first, then the ADE: another agent's session, its permission prompt, its sign-in.
- [ ] The fixture ACP agent: scripted answers, a tool call, a diff, a permission request.

### A · `orrery acp` (decision 0125)

- [ ] A1 · The `acp` client extension on the Rust SDK: `initialize`, `session/new` with the editor's MCP servers,
      `session/prompt`, `session/cancel`.
- [ ] A2 · The mapping in decision 0125 §3: the answer, reasoning, tool calls with diffs, the plan, consent,
      questions, config options, commands, usage.
- [ ] A3 · `session/load` and `session/resume` from Orrery's store.
- [ ] A4 · A2UI surfaces as their text form; panes and the band left out.
- [ ] A5 · `acp-tck` passing, checked by hand in Zed, and a pull request to the ACP registry.

### B · Other agents in Orrery (decision 0126)

- [ ] B1 · `orrery install acp:<id>` from the registry (`npx`, `uvx`, binary), listed with the kind `agent`, with its
      consent card.
- [ ] B2 · The provider kind `agent`: one process per session, only the new input, display items rather than tool
      calls.
- [ ] B3 · ACP updates drawn from the catalog and labelled; its config options and commands in the pickers and `/`.
- [ ] B4 · Permission requests to the consent prompt, answered first by `[permissions]` rules; file and terminal
      requests through the broker.
- [ ] B5 · Bounds: the wall clock and the reported budget cancel the turn.
- [ ] B6 · Sign-in: the agent's terminal method opened for the person, and the result checked.
- [ ] B7 · `orrery mcp serve` with `ui.show`, after plan 50's step 3.

### C · Docs and checks

- [ ] Pages "Orrery in Zed and JetBrains" and "Other agents in Orrery"; `reference/cli.md` (`orrery acp`,
      `orrery install acp:<id>`, `orrery mcp serve`); `reference/config-keys.md`; then
      `node scripts/site/build-docs.mjs`.
- [ ] Both modes with the fixture agent: bare `orrery` through ConPTY, `orrery run -p --provider <fixture agent>`,
      `--json`, `serve` + `attach`.
- [ ] By hand: Orrery in Zed; Claude Code (`claude-agent-acp`) and Pi (`pi-acp`) in the TUI and in the ADE.

## Risks

- **Another agent's own tools escape Orrery's policy and budgets.** Install and the session say so; only the requests
  it hands to Orrery are policed.
- **ACP moves.** v2 is in progress and Zed already uses parts of it. We pin v1.
- **Depth.** Only what ACP carries; a vendor's extras need a native extension.
- **Unknown cost** for an agent that does not report usage, so a budget cannot stop it.
- **Sign-in differs per agent,** and the ADE's Agent mode has no terminal of its own.
- **A process per session** costs memory.
- **Size, estimated:** part A about 1,500 lines, part B about 3,000, plus fixtures. The protocol itself comes from the
  SDK.
