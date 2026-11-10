# Plan 08 — One design system for every Orrery front end

Status: **draft, waiting on the owner's answers (§7)**. Asked 2026-10-13.

## Why

The ADE and Orrery Cloud (web + phone) look related but are not the same: only the buttons and the
grounds match. Dialogs, sheets, inputs, tabs, menus and states differ, because each app carries its
own copy of everything:

| What | ADE | Cloud web | `@getorrery/chat` |
|---|---|---|---|
| Tokens (Graphite / Paper) | `ade/src/styles.css` (3,153 lines, tokens + overrides + app styles) | `cloud/web/src/tokens.css` (362) + `styles.css` (1,025) | `lib/tokens.ts` (its own copy) |
| kouji-ui overrides (dialog, palette, …) | `ade/src/styles.css` (`.kj-overlay-wrapper .kj-dialog`, …) | `cloud/web/src/styles.css` (same selectors, other values) | — |
| Small components (icon, dot, status pill, mark) | `ade/src/app/shared/*` | `cloud/web/src/app/ui/*` | `lib/mark.component.ts` |
| Design artboards | `ADE-08-components` | `Cloud-02-components` | — |

The fix is one library that owns all of it, consumed by both apps and by `@getorrery/chat`.

## Scope (what the owner asked, 2026-10-13)

1. **A shared front-end library** (§2): the design tokens, the kouji-ui overrides and the
   reusable Angular components. Every app (ADE, Cloud web, phone) uses it; no app keeps its own copy.
2. **Same look across the apps** (§3): Cloud dialogs, sheets and every other reusable component
   match the ADE, and the colours are shared.
3. **One design system in the design canvas, which you can play** (§4): one shared component set
   instead of ADE-08 and Cloud-02. **Play** runs the mockups as a clickable demo (Agent mode first).
4. **Names** (§5): **Agent mode** (was "Deck") and **IDE mode** (was "Full IDE").
5. **Agent mode is complete and standalone** (§6): everything works without IDE mode. That
   includes a changes column beside the chat that expands into a full diff, and an expanded
   review dialog (file tree on the left, the whole file with its changes on the right).

Out of scope for now: the file-changes bugs you saw (named for later), and features not listed here.

## §2 · The library: `@getorrery/ui`

Proposed location: `ui/` at the repo root, added to `pnpm-workspace.yaml`. The name is open (Q1).

```
ui/
  tokens/        tokens.css   colour (Graphite, Paper), type, space, radius, motion, z, density
  overrides/     kouji-ui.css dialog, sheet, command palette, menu, tabs, input, select, toast, tooltip, skeleton
  components/    Angular: icon set, dot, status pill, mark, chip, kbd, dialog shell (head·body·foot),
                 bottom sheet (phone), empty / error / loading states, segmented, setting row, file tree,
                 diff view (shared by both apps' changes review)
  index.css      tokens + overrides, one import per app
  public-api.ts
```

Rules:
- **Tokens only in `ui/tokens`.** Apps and `@getorrery/chat` read variables and define none.
  `check:tokens` (ADE) grows into a repo check: no raw colour / px for a role a token covers, and no
  kouji-ui selector overridden outside `ui/overrides`.
- **kouji-ui first** (global rule): a fix that belongs to kouji-ui itself (a missing variant, a wrong
  default) goes upstream as a kouji-ui release, after asking. `ui/overrides` holds only Orrery's look.
- **Theme contract:** `[data-theme="graphite"|"paper"]` on `<html>`. `@getorrery/chat` inherits the
  host's tokens; the dark-code-ground bug under `theme="inherit"` ends here.

## §3 · Migration, in order

1. Extract: the ADE's tokens and overrides become `ui/` unchanged. The ADE is the reference look.
2. **Cloud web + phone** move onto `ui/`: delete `tokens.css` and the overrides in `styles.css`, and
   replace the dialogs (new session, close account, settings) and the phone sheets with the shared
   dialog shell / sheet. Keep only page layout in the app.
3. `@getorrery/chat` drops `lib/tokens.ts` for the shared variables.
4. **ADE Agent mode** imports from `ui/` (no old-IDE pieces, per the standalone rule).
5. **ADE IDE mode** last: it is the bulk of `styles.css`; moved piece by piece without visual change.

Verified by screenshots: the same dialog / sheet / state captured in the ADE and in Cloud, Graphite
and Paper, before and after, compared side by side. Then the e2e specs of the screens touched.

## §4 · Design canvas

- **One shared set** of artboards replaces `ADE-08-components` and `Cloud-02-components`:
  tokens, every component in `ui/`, and its states (loading, empty, error, disabled, focus). The ADE
  and Cloud artboards then reference this set instead of redrawing it.
- **Play = a working demo.** The prototype runs clickable flows with fake data:
  - **Agent mode:** the agent list, switch agent, chat, a consent prompt answered, Needs you, the
    changes column (collapse ↔ expand), the expanded review dialog, and a switch to IDE mode and back.
  - **IDE mode:** its main frames.
  - **Cloud web + phone:** sign-in, machines, a session, a new-session dialog, settings, the consent sheet.
- Edits go into your existing canvas artifact, then sync to `design/` (Q4).

## §5 · Names

"Deck" → **Agent mode**; "Full IDE" → **IDE mode**. This covers UI text, commands ("Switch to IDE
mode"), the keymap, docs, artboard titles (`App-01-Deck` → `App-01-Agent-mode`,
`App-02-Full-IDE` → `App-02-IDE-mode`) and e2e selectors. Whether code identifiers move too
(`Face = "deck" | "ide"` → `"agent" | "ide"`, `deck/` folder) is Q5.

## §6 · Agent mode, complete and standalone

The rule: a person can do all agent work in Agent mode. IDE mode is a choice, never required.

**Changes, three widths of one view:**

| State | Layout |
|---|---|
| Collapsed | The chat takes the width. A changes counter sits in the header. |
| Column | Chat on the left as a narrower vertical column; on the right, the **file tree of changed files** (status, +/−). |
| Column, expanded | The right column widens (drag or toggle) and shows the **diff of the selected file** under or beside the tree; the chat narrows. |
| **Expand** (dialog) | A large dialog in the IDE-review style: **file tree on the left, the whole file on the right with its changes**, previous / next change and previous / next file by keys, scrollable through the entire file. Esc closes it and returns to the same place. |

The diff view and file tree are `ui/` components, so IDE mode and Cloud use the same ones.

**Audit before mockups:** list every IDE-mode path a person takes during agent work today (open
changes, review, comment to the agent, commit, push / PR, open a terminal, open a file) and decide
for each one: in Agent mode, or deliberately IDE-only (Q3). Mockups first, in the canvas, then the build.

## §7 · Questions for the owner

1. **Library name and place:** `@getorrery/ui` in `ui/`? (Alternative: `harness/clients/ui`, next to `chat-angular`.)
2. **kouji-ui upstream:** may the agents propose kouji-ui patches/minors (dialog shell, sheet, file
   tree, diff view if generic), each one shown to you before release, per your rule?
3. **Agent mode scope:** besides changes review, which of these must work without IDE mode:
   comment on a line to the agent, commit, push / open a PR, a terminal, open/browse any file?
4. **Canvas:** edit your existing design canvas artifact in place (it is the one you edit too), or a copy?
5. **Rename depth:** user-visible names only, or code identifiers and folders too?

**Answered by default (2026-10-14, the owner asked for no further questions):**
1. `@getorrery/styles` in `ui/styles` plus `@getorrery/ui` in `ui/angular` (decision 0010).
2. No kouji-ui patch was made. Open: kouji-ui has no slot for a close × in the Cloud palette.
3. In Agent mode: line comments to the agent, Commit, Push, Open file (read-only). No PR, because
   the ADE has no PR path. No terminal.
4. In place, in the existing canvas.
5. User-visible names only; code identifiers (`deck/`, `Face = "deck"`) stay.

## Status (2026-10-14)

Done; gap list: `08-gap-list.md`.
- `ui/styles`, `ui/angular`, the terminal palettes (Ink, ratatui), the landing pages.
- Cloud web + phone, `@getorrery/chat`.
- ADE IDE mode, top bar, dialogs, Settings, Needs you.
- ADE Agent mode: changes column and Expand review, review card, Commit / Push / Open file.
- Tray, New ticket, Overview / Backlog.
- Canvas v79 synced to `design/`.

Decisions taken without the owner:
- Ctrl K = Search Everywhere; the command palette moves to Ctrl Shift P.
- Where an app and `design/design-system` disagreed, `design/design-system` won. Buttons are 28px / 14px / 400; the
  primary button is 600.
- The Monaco `vs` / `vs-dark` syntax colours.
- The ADE keeps its 6 Settings sections; T06 was rebuilt from them.
- In IDE mode, Ctrl+Enter / Ctrl+Shift+K open the Commit / Push dialogs.

Formerly open, now built:
- [x] Extension download Cancel (a98cd3d) and "orchestrator: healthy" (fefeb8a: agent runtime + job object).
- [x] Status bar right in T00 order (d6c6df9, 5ce36b5).
- [x] Attach a file — built (harness decision 0050): composer button, chips, AG-UI content parts the kernel resolves; `orrery run --attach`.
- [x] Cloud "Install from a source" — built (plan 03): primary, runs `orrery install <source>` on the selected node through its command channel; progress, error and success on the page; off with the reason when the machine is offline.
- [x] Reasoning effort in Cloud Agent defaults — built (harness decision 0049): `providers.<id>.reasoning`.

Since: Cloud Agent defaults (`providers.default`, `providers.<id>.model`); platform landing template
(Landing-05, canvas v81); landing, Ink and ratatui read `ui/styles` directly, no committed copies
(`gen-palette.mjs` removed); `cargo clippy -p orrery-ade -D warnings` clean; tray verified in the
debug ADE; Cloud `real-stack.spec.ts` 3/3.

Gap list: 0 open. Not in scope of this plan: attaching a file from the TUI (`run --attach` and `turn.submit` cover the CLI).

## §8 · Execution: agent tree (max 3 parents × max 2 children)

Phases run in order; each parent owns disjoint files.

| Parent (level 1) | Children (level 2, ≤ 2) | Owns | Starts |
|---|---|---|---|
| **A · Library** | A1 tokens + overrides extraction; A2 shared Angular components | `ui/`, `pnpm-workspace.yaml`, the token check | after answers |
| **B · Canvas** | B1 shared component set + renames; B2 playable prototype (Agent mode, IDE mode, Cloud) | the canvas artifact, `design/` | with A |
| **C · Apps** | C1 Cloud web + phone onto `ui/` (dialogs, sheets); C2 ADE Agent mode onto `ui/` + renames, then the changes column / expanded dialog | `cloud/web/`, `harness/clients/chat-angular`, `ade/` | after A1, and after B's Agent-mode mockups for the changes work |

Gates: A1 merged → C starts. B's Agent-mode mockups accepted by you → C2 builds the changes column
and the dialog. Each step ends with screenshots in both themes, the touched e2e specs, and a commit.
