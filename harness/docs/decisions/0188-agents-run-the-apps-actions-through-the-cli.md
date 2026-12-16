# 0188 · Agents run the app's actions through the CLI

**Status.** accepted
**Date.** 2026-12-16
**Amends.** nothing; it adds a caller (an agent CLI) to decision 0186's actions and a rule to consent.


## Context

Claude Code, Codex and the other agent CLIs run inside sessions and cannot ask the app for anything: open a file
beside them, show a page, list what the app can do. The actions of decision 0186 are described well enough for a
model to use, and decision 0187 tells a program which session it is.

## Decision

1. **Three commands**, for a person or an agent:
   - `orrery command list [--json]`: every listed action of the app and its extensions, with its description and
     input.
   - `orrery command show <id>`: one action in full.
   - `orrery command run <id> [--input '<json>']`: checks the input, runs it, prints the result as JSON.
   The node and the session come from decision 0187.
2. **The node relays the call to the app** that holds the action's handler. No window open: refused at once with
   "open Orrery", never left waiting.
3. **An action says whether it is exposed** to `orrery command`: `exposed = true` or `false`, in its descriptor
   (in code or under `[action.<id>]`). The default is `false`: an action nobody exposed is not listed, not shown
   and not run through the CLI; it still runs for extensions, menus and the palette.
4. **The app checks `exposed`**, never the caller (decision 0187 §7): a call to one that is not exposed is refused
   as an unknown action.
5. **No permission question, for now (de-scoped).** An exposed action runs when asked: the app does not ask the
   person, has no switch that turns agent access off, and remembers nothing per agent. A later decision adds that.
6. **Both modes**: `--json` output is stable for scripts; a refusal exits non-zero with the fix on stderr.

## Consequences

- **The author's `exposed` is the only guard.** An agent reads untrusted text (pages, files) that may tell it to
  run an action, and nothing asks the person first: an author exposes only what is safe to run unasked.
- Any program in a session can run an exposed action, not only an agent.
- An action declared only in code is not listed while its view is closed (decision 0186 §6).
- `reference/cli.md`, `docs-site/extend/views.md` and `manifest.md` (`exposed`), and a page
  for people on what agents can do in the app.

## Open questions

- Whether the same actions are offered to Orrery's own agent as tools.
- The permission layer of §5: asking the person, a switch, a log of calls.
