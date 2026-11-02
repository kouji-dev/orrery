# 0107 · The extensions list: rows, a search box at the top, arrows, acting on a selection

**Status.** accepted · 2026-11-02 (the user, in session). §2 and §3 were revised the same day, before
any of it was committed: the search box is the input's box, under the filters, reached by moving
to it, with no `/` to type.
**Date.** 2026-11-02
**Amends.** decision [0100](0100-finding-installing-and-updating-from-the-harness.md) §1 (the row,
the search) and §2 (the keys). §3 (one consent for a batch) and §4 (progress, a summary) stand and
are built with it.

## Decision

1. **A row is two lines.**
   - Line 1: the marker (**●** installed, **○** not installed, **↑** an update), the name, its
     version in parentheses: `● git (0.2.2)`; an update shows its version at the right
     (`↑ 0.2.3`); a selected row shows **✓** before the marker.
   - Line 2, indented: its kinds, `by <author>`, its description, joined by ` · ` and cut with `…` to
     the width: `tools · by kouji-dev · Git status, diffs, commits and branches as agent tools.`
     Under 60 columns the description is dropped.
   - The marker, the parentheses and ✓ carry the state with no colour; an unloaded row is dimmed.
2. **The search box is the input's box** (the one the prompt is typed in, decision 0091: a catalog
   component, not a new one), drawn **under the filters and above the rows**, always: `Search
   extensions…` (dim) when empty, the query with its caret and `n of N` at the right while it
   filters. Focused, it is drawn as the input is (accent, heavy in mono); unfocused, dim. Typing in
   it filters live.
3. **Focus moves between three places, top to bottom: the filters, the search box, the list.** The
   list has it when the screen opens. There is no key to learn: move to the box and type.

   | Key | List | Search box | Filters |
   |---|---|---|---|
   | ↑ ↓ (j k on the list) | move; ↑ on the first row goes to the search box | ↑ the filters, ↓ the list | ↓ the search box |
   | ← → | the previous / next filter | move in the text | the previous / next filter |
   | Tab | the next filter | the next filter | the next filter |
   | typing | — | filters live | — |
   | Space | select or unselect the row | types a space | — |
   | `i` `u` `x` `l` | install / update / remove / load or unload the selection, else the row | types the letter | — |
   | Enter | the row's details | the list | the list |
   | Esc | clear the selection, then close | empty it, then the list | the list |

4. **Acting on a selection** is 0100 §3–§4: one consent listing each extension's asks (any one can
   be unticked), then a progress line per extension (download, verify, consent, install, then ✓ or
   ✗ with its fix) and a summary; the list stays usable meanwhile.
5. **The view's data.** Each row carries `id`, `name`, `version`, `update`, `kinds`, `author`,
   `description`, `installed`, `loaded`, `builtin`, `failed`; a client composes the two lines from
   them (the old `subtitle` stays for clients that have not moved). Selection and focus are the
   client's. An act is the intent `act` with `{ "do": "install" | "update" | "remove" | "load",
   "ids": [...] }`; a batch in flight is the view's `batch`: `{ "items": [{ "id", "step",
   "state": "running" | "done" | "failed", "fix" }], "summary" }`. ← → send `filter` with the
   filter's name.
6. **Every client draws it the same** (decision 0096, 0101): ratatui, Ink frame for frame, and
   `@getorrery/chat` state for state. The mockups (`H2-Sessions-40-extensions-manage`,
   `App-05-Extensions`, `ADE-18-chat-extensions`, `Phone-05-chat-extensions`) show it.

## Consequences

- A person can browse, search, select and install without leaving the list or learning a command.
- Drawbacks: two lines a row halves how many rows fit; the search box takes a line even when empty.
- Limits:
  - At 40 columns line 2 keeps the kinds and the author only.
  - A built-in cannot be removed (it is turned off instead, as `orrery remove` does) and updates only
    with Orrery.
  - `run -p` and `--json` have no list; `orrery ext …` commands are their route.

## Open questions

- None.
