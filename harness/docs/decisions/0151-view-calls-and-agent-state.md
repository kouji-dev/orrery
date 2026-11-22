# 0151 · A view calls its extension's process; a launcher says how its agent's state is read

**Status.** accepted · 2026-11-22 (decided in session while building [plan 53](../plans/53-one-product-on-native-shell.md) wave 3)
**Date.** 2026-11-22
**Amends.** decision [0143](0143-the-client-runtime-getorrery-app.md) §5 (how `call` reaches the process, and what
it may call); decision [0145](0145-the-node-hosts-terminals.md) §5 (richer states, and how they arrive); decision
[0148](0148-every-agent-cli-comes-from-an-extension.md) §5 (the first field a launcher adds)

## Context

- Decision 0143 §5 says a view's `call(method, params)` reaches the extension's own process, without saying what a
  process offers a view or how the node knows before starting it.
- A process's tools are offered to Orrery's model. A method a view calls (an editor asking for diagnostics) should
  not have to be one, and the node must refuse an undeclared one without starting anything.
- Decision 0145 left `needs-you` a guess from the bell, and every OSC sequence ends with a BEL: a title change set it.
- Claude Code reports what it does through hooks; other CLIs emit OSC 9;4 progress or OSC 9 / 777 notifications.

## Decision

1. **`view.call {ext, surface, method, params}`** is a node request beside the other `view.*`. Its reply's `value` is
   what the method returned.
2. **A process declares what its views may call** in `[provides] calls = ["diagnostics", "hover"]`. A call names a
   tool the process serves, with that tool's input, and travels as the same `tool/call` the host sends a model's
   call (decision 0066), with the caller `view:<surface>`. `calls` is not a contribution: no ledger row, no group.
3. **The node refuses with why and the fix** when the extension has no process (`runtime` other than `process`,
   `node` or `python`) or `calls` does not list the method. Nothing starts.
4. **The node starts the process on its first call** through the host the harness uses (`host_for`), parks it when
   idle and keeps it while `resident` says so. While a call runs, the process may read files through the host as
   its `[requires] read` allows; every other broker request is denied.
5. **A launcher says how its state is read:** `state = "bell" | "osc" | "hooks"` in `[[provides.launchers]]`, unset
   meaning `osc`. The app passes it as `terminal.open`'s `state`.
   - `bell`: a bell is `needs-you`.
   - `osc`: the bell, OSC 9;4 progress (`1`, `3` working; `0` done; `2`, `4` needs-you), and OSC 9 (not ConEmu's
     numbered commands) and OSC 777 `notify` as `needs-you`.
   - `hooks`: the bell, and what the CLI's hooks report; OSC is ignored so the two never disagree.
   - A BEL that ends an OSC sequence is never a bell.
6. **Hooks report with `orrery node notify --state working|needs-you|done`**, which sends `terminal.notify` to the
   node. Every terminal's process gets its id in `ORRERY_TERMINAL`; outside one, `notify` does nothing. It prints
   nothing and never exits 2, which a hook reads as "block".
7. **States:** `running`, `working`, `needs-you`, `done`, `exited`. `needs-you` holds until the next input, then the
   last reported state shows. `terminal.list` carries the state; a change goes to every attached connection as
   `{"t":"terminal.state","terminal":…,"state":…}`, and one is sent after each attach's replay.
8. **Claude Code's launcher** passes `--settings` with hooks for this run only: `UserPromptSubmit` and `PostToolUse`
   say working, `Notification` (`permission_prompt`, `elicitation_dialog`) says needs-you, `Stop` says done.

## Consequences

- `orrery-proto`: `ViewRequest::Call`, `TerminalRequest::Notify`, `StateRoute`, `TerminalState::{Working, Done}`,
  `TerminalFrame::State`. `orrery-policy`: `ViewAccess::Call`, `check_access`. `orrery-transport`: `ExtCalls`.
- `lsp` declares `calls = ["diagnostics", "hover"]`, so the editor view reaches it.
- The app reads a launcher's `state` into `terminal.open`, shows `working`, `done` and `needs-you` on the tab, and
  listens for `terminal.state`.

**Limits.**
- The node's process for an extension is its own; a session that loaded the same extension runs another.
- A method's answer waits for the process, up to the call's ceiling; there is no streaming.
- A view-callable method is also a tool the process registers, so a session that loads the extension offers it to
  the model too. A guest that should keep a method from the model answers it without listing it in its tools.
- `notify` needs `orrery` on the agent's `PATH`. An older `orrery` without it exits 2 on the unknown command, which
  Claude Code's `Stop` hook reads as "keep going".
- Hooks in `--settings` add to the person's own Claude Code hooks; they do not replace them.
- OSC 9;4 is a convention, not a standard: a CLI that never clears its progress stays `working`.

## Open questions

- An SDK helper that serves a view's call without offering it to the model.
