# 0101 · The ADE and the chat manage extensions as the harness does

**Status.** accepted · 2026-11-01 (the user, in session)
**Date.** 2026-11-01
**Amends.** decision [0098](0098-install-by-runtime-and-managing-extensions.md) §4 (what each part
of the ADE's Add-ons page is, and who installs it) and decision
[0096](0096-ink-moves-with-ratatui.md) (`@getorrery/chat` joins ratatui and Ink for what touches
extensions and tools). Builds on [0100](0100-finding-installing-and-updating-from-the-harness.md)
(the list, selection, batches, updates) and [0091](0091-ui-ground-rules.md) (one experience).

## Context

- Decision 0098 renamed the ADE's page **Add-ons**, with IDE add-ons and Extensions. It did not say
  how far the two are apart, or that managing extensions from the ADE must be the same as in the
  TUI or through `serve` + `attach`.
- `@getorrery/chat` (Angular), which Cloud web and the ADE's agent view use, draws the harness's
  sessions. Decisions 0096–0100 change what the harness shows about extensions and tools; nothing
  said the chat follows in the same change, so it could fall behind ratatui and Ink.

## Decision

1. **Add-ons has two parts that never mix.**
   - **IDE add-ons** are the ADE's own: language servers (LSP), syntax grammars, code servers.
     The ADE installs and updates them itself, as today.
   - **Extensions** are the harness's only. They are never listed under IDE add-ons, and an IDE
     add-on is never listed as an extension.

2. **The ADE manages extensions through the harness, never on its own.** Every act (list,
   search, install, update, remove, load/unload, the required roles, the update check) is a
   client request to the harness the ADE is attached to (decision 0098 §3, plan 43 W3.5). The ADE
   has no installer, no list fetch and no consent of its own for extensions. A person sees what
   the TUI's `/extensions` shows (decision 0100): the same rows, markers, subtitles, filters,
   selection, one consent per batch, progress per extension, summary, update notice and
   refusals with their fix, drawn as the ADE draws. The same holds for a harness the ADE reaches
   on another machine (Cloud).

3. **`@getorrery/chat` moves with ratatui and Ink on extensions and tools.** Whatever the harness
   shows about extensions and tools — the `/extensions` list and its acts, the batch consent,
   progress, the update notice, the `ext.suggest` card, the required-roles question, and tool
   calls and their results as the catalog draws them — lands in `clients/chat-angular` in the
   same change as ratatui and Ink. The chat matches each state, key and order of the conformance
   fixtures; it draws them as a web page does, not frame for frame. Cloud web and the ADE get it
   by depending on the new `@getorrery/chat`.

4. **Design first, for each.** The ADE's Add-ons (both parts), the ADE's agent view and Cloud
   web's chat each get their mockups before code (`App-05-Extensions`, `ADE-18-chat-extensions`,
   `Phone-05-chat-extensions`), and a change to one is carried to the others.

## Consequences

- The ADE's Add-ons page is rebuilt around two parts; its Extensions part is a client of the
  harness's wire requests, in a paired pull request in `kouji-dev/orrery-ade`.
- `clients/chat-angular` gains the extension and tool states of decisions 0099–0100, checked
  against the same fixtures as ratatui and Ink; a change that leaves it behind is not done.
- Plan 43 gains W3.8 (the chat follows) and an agent for it in each wave that changes what the
  harness shows about extensions or tools.
- Drawbacks:
  - Every extension or tool UI change now touches three clients (ratatui, Ink, the chat), so it
    costs more.
  - With no harness attached (the ADE opened without a session), Extensions cannot be managed;
    the part says so and how to start one, while IDE add-ons still work.
  - The ADE lags until its `@getorrery/chat` dependency is bumped; until the packages are on npm
    it carries a stamped copy (`scripts/sync-orrery.mjs`).
- Limits:
  - IDE add-ons are not harness extensions: they are not in `extensions.json`, `orrery ext` does
    not see them, and they do not follow decision 0100's update check.
  - The chat is matched state by state, not frame by frame: spacing and layout follow the web.
