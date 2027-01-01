# 0223 · The sidebar has groups

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0208 ("the sidebar's rows do not move"), 0215 (how a place's row looks), 0213 (where the first question is
offered, and what it asks), 0210 §3 (the word "line" in the menus)

## Context
A pinned folder, an extension's folder and all the others were one list in the file's order, so in a long one the pinned
folder was found by its small pin alone. The top bar had another order. A description by the person's agent could only be
turned on from a page of Settings nobody had a reason to open.

## Decision
1. **Three groups, in this order:** Pinned (folders of sessions with `pinned = true`), Apps (folders an extension
   fills, pinned or not) and Others. Each folder is in one.
2. **A group with no row has no name.** With nothing pinned and no place there is no name at all: the list as before.
3. **One order everywhere the app draws folders:** pinned folders, pinned places, other places, others; inside each, the
   file's order. What an extension's view reads (`desk.folders`) keeps the file's: another one would tell it what is pinned.
4. **Where a folder is dropped says whether it is pinned.** Into Pinned pins it, out to Others unpins it, in one save. A
   place moves among the places pinned as it is, and nowhere else.
5. **Groups do not fold.** The filter and Go to find a folder faster.
6. **Describe it with your agent** is in the menu of a folder and of a session, when an agent here can be asked. Before
   the person's yes the press opens the one question of 0213; no box, dot or footer line ever proposes it.
7. **The question also asks when:** each time an agent finishes, when a session starts, or only when asked. From a menu
   it starts on *Only when I ask*. The yes then describes what was pressed, with no second press.
8. **A session's line is called its description** in every menu and page. The keys keep their names: `[layout.lines]`,
   `[new-session.ask] lines`, `[[folders]] ask`.

## Consequences
- Nothing new in the file, and nothing in it moves by itself.
- What is pinned is read in two places of the sidebar, Pinned and the pinned rows of Apps. The top bar has them side by side.
- A group with no row takes no drop: its first pin comes from the menu. A drag does not scroll the list.
- No key puts a folder above another one; `pin-folder` pins it.
- A screen reader hears a group's name with its number as text, not as a heading: Native Shell shows no proof that the
  role arrives.
- Only Claude Code can be asked today, so on a computer without it the menu has no such item.

## Open questions
Anthropic's terms for a question sent through a plan's sign-in (0213) are still not clear, and the menu now offers it to
everybody who has Claude Code. Points 6 and 7 are not released before the person answers it.
