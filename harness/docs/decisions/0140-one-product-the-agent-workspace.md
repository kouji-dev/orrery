# 0140 · One product: Orrery is the agent workspace you assemble

**Status.** accepted · 2026-11-22 (the user, in session: "one product", "take decisions based on what we discussed"); "two ways in" amended by [0195](0195-the-desktop-app-replaces-orrery-ade.md)
**Date.** 2026-11-22
**Amends.** decision [0001](0001-harness-creator-target.md) (the target: the harness creator becomes Orrery's own
agent inside the product); [`vision.md`](../vision.md) §1; platform decision
[0040](../../../docs/decisions/0040-the-ade-is-the-orrery-app.md) (the ADE stops being a separate product)

## Context

- Orrery shipped two things a person installs: the `orrery` harness (a terminal agent you can customise down to
  the loop) and the ADE (`kouji-dev/orrery-ade`, a Tauri and Angular desktop app that runs agent CLIs in terminals
  and adds an editor, git and review).
- The ADE's layout is hardcoded, its add-ons are not the harness's extensions, it reaches another machine only
  through Cloud and the relay, and the relay's node hosts only Orrery sessions.
- Herdr (herdr.dev) showed what people want from an agent workspace: any CLI in a terminal tab, on any machine,
  a screen made of replaceable parts. It has no review surface and no permission model.
- The architecture and the screens were drawn first: `harness/docs/research/one-product-architecture.html` and
  `design/ade-terminal/ade-terminal.dc.html`.

## Decision

1. **One install, two ways in.** `orrery` runs the harness (Orrery's own agent), as today. `orrery --ade` runs the
   ADE: an app that runs agents in tabs, on this computer or another one, in a terminal or a window, with the
   harness one of its agents. There is no separate ADE product or repository.
2. **An agent is any CLI.** Claude Code, Codex, pi or a command the person types runs in a terminal tab. Orrery's
   own agent (the harness of decision 0001) is one agent kind among them, and keeps every level of customisation
   decision 0001 gives it.
3. **Built in, and nothing else:** the shell (tabs, layout, commands, keys, themes), agent tabs, the permission and
   secret prompts, the extensions screen, and machines. Files, changes, review, the editor, git, pull requests,
   search, worktrees and CI are extensions.
4. **A first run is bare.** It asks which agent and which folder. The starter set (Changes, Files) is offered on
   that screen, never installed without the person choosing it.
5. **The ADE's features are rebuilt in this repository** as extensions ([plan 53](../plans/53-one-product-on-native-shell.md)).
   Nothing here depends on `kouji-dev/orrery-ade`.

## Consequences

- `vision.md` §1 is amended: the harness creator is the agent level of the product, not the whole product.
- The default assembly of the agent harness (decision 0001) is unchanged; `orrery run -p`, `serve` and `attach`
  keep working.
- The ADE repository freezes (platform decision 0040).
- The docs site says what is built: `orrery --ade` once plan 53's wave 1 ships.

**Limits.**
- An empty first screen shows less than an IDE or Herdr does. The offer of the starter set is the answer; nothing
  installs itself.
- Rebuilding the ADE's features takes several releases; until then the ADE stays installable at its last version.

## Open questions

- None. The bare `orrery` stays the harness (the user, 2026-11-22).
