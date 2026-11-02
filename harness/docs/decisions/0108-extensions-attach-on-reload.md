# 0108 · An installed extension attaches on `/extensions reload`; a removal detaches at once

**Status.** accepted · 2026-11-02 (the user, in session)
**Date.** 2026-11-02
**Amends.** decision [0060](0060-profiles-carry-env.md) §5 for extensions (MCP servers and skills
keep it), and [0100](0100-finding-installing-and-updating-from-the-harness.md) §4 (the summary).

## Context

A running session picked up an extension set changed by itself or another process: every 2 s and
before each turn. Tools and slash commands followed; the providers an extension serves did not (they
were read once, when the session was built), so an installed provider never showed in `/providers`.
Attaching by itself also meant a session changed under a person without being asked.

## Decision

1. **Installing attaches nothing.** An install or an update, from the list, `orrery install` in another
   terminal, the node (ADE, Cloud) or a hand edit of `config.toml`, takes effect in a running session
   only on `/extensions reload`. A new session starts with everything installed.
2. **`/extensions reload`** brings the session to what is installed now, in one step:
   - attaches what is installed and not attached (and retries what failed to start);
   - restarts what was updated (its manifest reads otherwise than when it was attached);
   - detaches what was removed;
   - then says what changed, by id: `Attached: anthropic, git.`, `Restarted (updated): …`,
     `Detached: …`, `Did not start: … orrery ext ps says why`; or that nothing needed it.
   - Everything an extension serves follows: its tools, its slash commands and its providers
     (`/providers`, `/model`, a switch).
3. **A removal detaches at once**, wherever it is done: `x` in the list, turning one off, `orrery
   remove` or a hand edit. A session looks every 2 s for a removed extension only, so its files are
   let go (Windows) and its tools are gone from the next call.
4. **The list says how.** A batch that installed, updated or turned something on ends its summary
   with `Type /extensions reload to attach them.`; closing the list with something still unattached
   says it once more as a notice.
5. `/extensions` with anything else after it fails, naming the two forms.

## Consequences

- What runs in a session changes only when the person asks, or when they removed something.
- `/providers` lists the providers of attached extensions: a new one appears after the reload.
- Drawbacks: one more step after an install; a session left open keeps the old version of an
  updated extension until the reload.
- Limits:
  - Removing the extension that serves the model in use leaves the session on a provider that is
    gone: the next turn fails, with `/model` as the fix.
  - The node (ADE, Cloud) installs into a running session's home; the session attaches on its reload,
    sent from the chat as `/extensions reload`.
  - `/mcp add` and `/mcp remove` still apply at once; they attach no extension installed meanwhile.
  - The removal check is a config read every 2 s per session.
  - `run -p` has no slash commands; a run starts with what is installed.

## Open questions

- None.
