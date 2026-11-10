# Plan 51 · ACP in and out: Orrery in editors, other agents in Orrery

**Status.** Written 2026-11-07. The user asked for the build the same day: parts A and B built and tested
with the fixture agent, uncommitted; what is left is unticked below, each with what is missing.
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
Drawn so far on `design/harness/harness-components.dc.html#mods`: Claude Code and Pi sessions with their permission prompts in the ADE,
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
- [x] The fixture ACP agent: scripted answers, a tool call, a diff, a permission request
      (`orrery-ext-acp/examples/fixture_agent.rs`; also file reads and writes, cancel, cost, sign-in).

### A · `orrery acp` (decision 0125)

- [x] A1 · `initialize`, `session/new` with the editor's MCP servers, `session/prompt`, `session/cancel`
      (`orrery-cli/src/cmd/acp.rs`). Two departures, for the user to confirm: it is a command of the binary that
      hosts its sessions as `orrery serve` does and reaches them over a private pipe, not a package of its own
      (the user confirmed it on 2026-11-07: ACP is built in). Both sides use the SDK, `agent-client-protocol`
      5.0.0 pinned, as decision 0125 says (2026-11-08): its connection and its typed v1 messages. It forces
      `serde_json`'s `preserve_order`, so the workspace turns that on for every crate and every build agrees.
- [ ] A2 · The mapping in decision 0125 §3. Built: the answer, reasoning, tool calls with diffs, the plan,
      consent (the call's card keeps its title, the rule's reason is its body), usage; the model as
      `configOptions`, switched by `session/set_config_option` and saved as `/model` saves it; a Mode select
      (Ask permission first, Bypass permissions, Refuse instead of asking: the `consent` modes, switched while the session
      runs through `PolicyEngine::set_consent`, held to the managed ceiling, saved as `consent`); commands
      (`available_commands_update`): skills, MCP prompts, extensions' and an agent's commands, not the screens
      (`/tasks`, `/extensions`, `/ps`); `session/list` (the folder's stored threads, titled by their first
      message). Forms (ACP elicitation): `/model`, `/providers` and `/extensions`, whose installs run the
      terminal's `/extensions` batch (`ext_view::act`: fetch and verify, one consent, a card per extension, each
      failure apart). Not yet: Orrery's other screens (`/tasks`, `/ps`), which have no form. The older `session/set_model` is gone: the SDK's v1 has no such method.
- [x] A3 · `session/load` (replays the store's thread) and `session/resume` (the same, without the replay).
- [x] A4 · Surfaces placed in the thread as their text form; panes and the band left out.
- [ ] A5 · `acp-tck` v1: CONFORMANT (28 mandatory passing, the cancel tests on a turn that never ends too), with
      `ORRERY_HOME` on a fixture provider. Zed 1.27 by hand on 2026-11-08: an answer, the model picker and its
      saved choice, tool cards, the permission prompt (allow writes the file, refuse cancels it), stop, a thread
      reopened from the store by a new process. Found and fixed there: a command that starts no run never ended,
      stop with no run in flight never answered, a consent card lost its title. Not done: the pull request to the
      ACP registry (it needs a release with `orrery acp`).

### B · Other agents in Orrery (decision 0126)

- [x] B1 · `orrery install acp:<id>` from the registry: `npx` (through `pnpm dlx` when pnpm is there), `uvx`,
      binary builds as zips, `.tar`, `.tar.gz` or plain executables (SHA-256 checked, paths kept, execute bits
      kept), a `local` command from a `--index` file, the install's warning that the agent's tools are its own,
      the kind `agent` in lists and `--kind agent`. `.tar.bz2` and `.tar.xz` are refused with the fix.
- [x] B2 · The provider kind `agent`: one process per session (a pool keyed on the thread), only the person's new
      words (the kernel's notes left out), `ModelEvent::AgentCall`/`AgentCallDone` rows rather than tool calls.
- [ ] B3 · Built: text, reasoning, the agent's steps as rows under its name marked `external`, reported cost,
      its plan as a task list, its models in `/model` and `orrery models` (switched with
      `session/set_config_option`), its commands in `/`, run as typed. Not yet: its modes (Orrery has no picker
      for an agent's other options: design first), and the rows in the session store (a replay shows the answer,
      not the steps): that is a new turn kind in the store's format, which every reader of it learns, so it waits
      for a decision. Ink and `@getorrery/chat` draw the mark as any tool note; not checked in them.
- [x] B4 · The person's `[permissions]` rules answer an agent's permission request first, through a new
      check-only broker call (`broker/check`: allow, ask or deny, nothing granted; no rule at all is `ask`); what
      they leave is asked of the person (`person/ask`, the agent's own choices). File reads and writes and
      terminals (`terminal/*`, one brokered spawn each, output whole when it ends) go through the broker.
- [x] B5 · Bounds: the kernel races every pass against the wall clock, and a spend reported over the money or token
      cap stops the pass at the next thing it streams or after 2 s; the pass's token is cancelled, so an agent
      hears `session/cancel` and keeps its process. For every provider (a model whose last usage report crosses
      the cap still finishes).
- [x] B6 · An `auth_required` refusal is asked of the person when someone can answer: a sign-in the agent does
      itself is `authenticate`, and the session opens after it; a terminal sign-in opens the agent's own command in
      a new terminal window (cmd on Windows, Terminal on macOS, `x-terminal-emulator` on Linux), and the person
      sends again. With nobody to ask, the refusal names the command. The sign-in state's mockup is still to draw.
- [ ] B7 · `orrery mcp serve` with `ui.show`, after plan 50's step 3. Not started (plan 50 is in another branch).

### C · Docs and checks

- [x] Pages "Orrery in Zed and JetBrains" (`docs-site/use/editors.md`) and "Other agents in Orrery"
      (`docs-site/use/other-agents.md`); `reference/cli.md` (`orrery acp`, `orrery install acp:<id>`); no new
      config key; `node scripts/site/build-docs.mjs` passes. `orrery mcp serve` waits for B7.
- [x] Both modes with the fixture agent. Passing: bare `orrery` through ConPTY at 80 and 40 columns
      (`tests/conpty/acp_agent.py`), `orrery run -p` and `--json` (`tests/acp.rs`), `orrery acp` with an editor's
      pipes, consent, `session/load`, the model picker and the commands (`tests/acp.rs`), `serve` + `attach` on
      an agent (`tests/acp.rs`), the budget inside a turn (`tests/acp.rs`, `orrery-harness/tests/budget.rs`), the
      provider against the fixture (`orrery-ext-acp/tests/agent.rs`).
- [ ] By hand: Orrery in Zed (done, A5); Claude Code (`claude-agent-acp`) and Pi (`pi-acp`) in the TUI and in the
      ADE (not done: they sign in to paid accounts).

## Risks

- **Another agent's own tools escape Orrery's policy and budgets.** Install and the session say so; only the requests
  it hands to Orrery are policed.
- **ACP moves.** v2 is in progress and Zed already uses parts of it. We pin v1, and the SDK at an exact version
  (`=5.0.0`): its majors move fast.
- **`preserve_order` everywhere.** The SDK forces it; JSON objects keep insertion order in every build. The two
  hashes that need a stable form (`orrery-audit`, `offers_cache`) sort their keys themselves.
- **Depth.** Only what ACP carries; a vendor's extras need a native extension.
- **Unknown cost** for an agent that does not report usage, so a budget cannot stop it.
- **Sign-in differs per agent,** and the ADE's Agent mode has no terminal of its own.
- **A process per session** costs memory.
- **Size, estimated:** part A about 1,500 lines, part B about 3,000, plus fixtures. The protocol itself comes from the
  SDK.
