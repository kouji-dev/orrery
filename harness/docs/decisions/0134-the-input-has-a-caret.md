# 0134 · The input has a caret, and the key sheet lists only keys that work

**Status.** accepted · 2026-11-13 (the user, in session: asked for every item of the 2026-11-12 audit to be fixed and
its decision written; these are items 73 and 79)
**Date.** 2026-11-13
**Amends.** the catalog rule "the caret is always at the end" (decision [0094](0094-the-catalog-orrery-1.md), as
written in `clients/ink/src/catalog.ts`); the key sheet of element L2·5.

## Context

Measured on harness 0.4.0 ([the audit](../audits/2026-11-12/ui-ux.md), items 73 and 79): `hello wrold`, Left ×3, `X`
sent `hello wroldX`; Ctrl+A typed an "a". The key sheet and the footer listed `@ files`, `esc esc rewind` and
`shift+tab mode`; none did anything.

## Decision

1. **The prompt input has a caret that can sit anywhere in the text**, in every client that draws the input.
2. **The keys, the same in ratatui and Ink:**

   | Key | Does |
   |---|---|
   | ← / → | one character |
   | ctrl+← / ctrl+→, alt+b / alt+f | one word |
   | home / end, ctrl+a / ctrl+e | start / end of the line |
   | backspace / delete | removes before / after the caret |
   | ctrl+w, alt+backspace | deletes the word before |
   | ctrl+u | clears the input |
   | ↑ / ↓ | between lines when there are several, else history |
   | shift+enter, alt+enter | a newline at the caret |
   | paste | inserts at the caret |

3. **A Ctrl or Alt chord that nothing handles types nothing.** Ctrl+Alt still types: it is AltGr.
4. **`ctrl+k` stays the palette.**
5. **The key sheet and the footer list only keys that do something.** `@ files`, `esc esc rewind` and `shift+tab
   mode` leave both until each is built; their boards say "Not built".
6. `@getorrery/chat` uses a native text area, which already has a caret; nothing changes there.

## Consequences

- Every frame that shows the idle footer hint changes (`? keys|/ commands`), and the key sheet's frame.
- Limits, each marked in the code: a caret above the six lines the input shows sits on the first line shown; on one
  long line cut at its start, the caret stops at the text's left edge; with a paste chip in the input, ratatui keeps
  the caret after the text.
- Ink tells Delete from Backspace by the raw bytes, which assumes Ink 5's parser.

## Open questions

- A caret field on the input's view in `cells`, so a client is told where it is rather than placing it itself.
- The mention picker, rewind and permission modes: each is its own decision when it is built.
