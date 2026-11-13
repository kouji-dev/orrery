# 0137 · In the terminal clients: `/resume`, kept history, coloured code, and motion a person can turn off

**Status.** accepted · 2026-11-13 (the user, in session: asked for every item of the 2026-11-12 audit to be fixed and
its decision written; these are items 80, 82, 85 and 105)
**Date.** 2026-11-13
**Amends.** decision [0006](0006-session-event-thread.md) (how a session is resumed: also from inside a client);
decision [0094](0094-the-catalog-orrery-1.md) (four style classes for code); nothing else.

## Context

Measured on harness 0.4.0 ([the audit](../audits/2026-11-12/ui-ux.md)): `/res` answered "no command"; the input's
history died with the process; a fenced code block was one colour; nothing turned animation off; only a client could
be scaffolded, not an extension.

## Decision

1. **`/resume` switches the running client to another session of this workspace.** With no argument it lists them,
   newest first, in the catalog's existing resume picker; `/resume <id or prefix>` switches directly. It refuses
   during a turn and under `run -p`, each with what to do instead. The model has the session's turns from the next
   message; they are not redrawn, and a cut-off run or sub-agents are not restored: `orrery --resume <id>` does that.
2. **The input's history is kept.** One file per workspace under the home's `history/` folder, 500 lines, one JSON
   string a line. A line that starts with a space, and anything typed into a secret field, is never kept. A file that
   cannot be read or written is ignored.
3. **Fenced code is coloured**, by a small tokenizer that is the same in `cells` and `cells-ts` and tested against
   one shared file of cases: keyword, string, comment, number, for a fixed list of languages. An unknown tag draws
   as before. The four classes (`ck`, `cs`, `cn`, `cc`) have a colour in every theme, and in the mono theme a
   keyword is bold and a comment faint: colour is never the only signal.
4. **Motion can be turned off.** `ui.motion = "reduced"` (or `ORRERY_REDUCED_MOTION=1`): no animated mark, no
   spinner frames, no banner intro; states still change at once. `ui.screenReader = true` (or
   `ORRERY_SCREEN_READER=1`): that, the mono theme, drawing inline, and each state change as one new line of text.
   The key in config wins over the variable.
5. **`orrery ext new <name> [--lang node|rust|python]`** writes a folder with a manifest, one tool, a test and a
   README, which `orrery ext test` passes as written.

## Consequences

- ratatui and Ink behave the same for all four (decision 0096); `@getorrery/chat` and the ADE follow the system's
  own motion setting, not the key.
- A history file holds what a person typed, in clear, on their disk.
- Drawbacks: a tokenizer is not a parser, and can colour an unusual string form wrong; a session switched to
  another workspace keeps the first one's history file; `/resume` shows no cost and has no filter yet.

## Open questions

- Redrawing a resumed session's earlier turns.
- Highlighting in the catalog's own `code` element, which draws its block separately.
- A plain variant of the input box for a screen reader.
