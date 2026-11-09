# 0130 · `/mods:create`, one word like every skill command

**Status.** accepted · 2026-11-09 (the user, in session: "should be named /mods:create … attached names with no spaces")
**Date.** 2026-11-09
**Amends.** decision [0128](0128-built-in-skills-and-mods-create.md) §4.

## Context

Decision 0128 started the built-in `create-mod` skill with `/mods create [words]`: a command `/mods` and a first word
`create`. A skill command is one word with no spaces (`/skill:<name>`), so the line read as a different kind of thing.

## Decision

1. The command is **`/mods:create [words]`**, one name joined by `:`. It loads `create-mod` as `/skill:create-mod
   [words]` does, in the TUI, `serve` + `attach`, `@getorrery/chat` and `orrery run -p`.
2. There is no `/mods` command any more, and `/mods create` is not kept as another name. Nothing released used it.

## Consequences

- The command list shows one entry, `/mods:create [what it shows]`.
- `/mods create …` typed now is not a command: it is sent to the model as typed text.
- A future `mods:*` command (list, remove) takes the same form. None is planned.
