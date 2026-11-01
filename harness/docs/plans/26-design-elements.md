# 26 · The design's elements, in every client

**Goal.** Every UI component of `design/harness/Orrery Harness.html` — 63
elements in every state, at 80 and 40 columns, colour and mono, and its nine
screens — is drawn by every terminal client exactly as the design draws it,
checked cell by cell against goldens generated from the design itself, and
declared by the host over AG-UI as nodes. Decision
[0007](../decisions/0007-design-elements-are-the-contract.md).

**Covers.** Decisions 0002 (the declarative tree), 0004 (dock, caret), 0005
(the fold), 0007. Amends `plans/22` (the ratatui fullscreen draw is now the
elements'), `plans/09b`, `plans/09c`.

**Crates and packages.** `clients/cells` (`orrery-cells`),
`clients/cells-ts` (`@getorrery/cells`), `clients/conformance/design`,
`clients/ratatui`, `clients/ink`, `core/crates/orrery-proto` (`ui`),
`core/crates/orrery-cli` (`view`, `flows`, `ask`, `control`).

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 2 — clients send intents, render what the host declares | Holds: pickers answer with `choose` intents; view state (cursor, fold, scroll, theme, search) never goes to the host |
| Invariant 9 — rendering never applies backpressure | Holds: a settled turn's rows are cached per width, fold, selection and theme; only the window is painted |
| Invariant 10 — extension API stable | Holds: every new prop is optional; `Element` and `Overlay` are new variants of a `#[non_exhaustive]` enum |
| Invariant 12 — chrome is the host's | Holds: `Overlay` and the Tier 1 elements (`TIER1_ELEMENTS`) are refused from an extension by `check_contributed` |
| Decision 0003 — config is the setup | The theme is view state today (`ORRERY_THEME`, `/theme`); persisting it as `ui.theme` is the open question in 0007 |
| The policy engine | Untouched. The permission-mode badge is declared by the host and stays `default`: the engine has no accept/plan/bypass, and shift+tab says so instead of pretending |

**UX check.** The first frame is the banner and the welcome, never a blank
screen. The agent's state is the pixel mark (2 cells) or its word in mono.
Scroll position holds while content arrives below, with `↓ N new` and a track
in the reserved last column. Every state at 40 columns is in the goldens.
Mono paints no hue: `[words]` for marks, weight and reverse for focus. The
caret is the terminal's own blinking block, so IME input lands where typing
goes.

**DX check.** An element is `{ type: "element", el, props }`; its props are
its view model, and `clients/conformance/design/props/<el>.json` holds one
per state — the executable schema. A wrong prop fails loudly (`BadProps` names
the element and the field). A client in another language is checked by
running the same goldens.

## How it is built

1. **Goldens from the design.** `generate.mjs` runs the design's JS in a VM
   and writes each element-state's rows (text + classes per cell) and each
   screen. 412 states, 1415 element renders, 36 screen renders.
2. **The cell layer.** `orrery-cells` is the design ported function by
   function: primitives (`fit`, `lr`, `boxed`, `rule`, `keys`, `para`,
   `flow`, `table`), then every element over a view model, then the
   fullscreen composer. `tests/design.rs` compares everything; mono
   compares what is painted. `@getorrery/cells` is the same in TypeScript
   and runs the same test.
3. **Shared definitions** — the table in decision 0007: one input box,
   one set of transcript blocks, one overlay box, one panel head, one
   footer, one table, one bar.
4. **Mapping.** `orrery_cells::from` turns the store's turns, surfaces and
   UI nodes into element rows: a tool call's head and `⎿` preview, prose
   under `●`, the outcome line from the host's turn facts.
5. **Painting.** `ratatui::paint` maps classes to styles per theme
   (graphite, paper, ansi-16, mono) in the stylesheet's cascade order and
   draws the pixel mark (the 13 px frames pooled to 4 × 4 braille dots in
   two cells; the 15 × 8 half-block logo in the banner).
6. **Keys** (`ratatui::app::keys`) are the design's per element.

## Status — what each element is wired to

"Declarable" means: in the vocabulary, drawn by every client, fixtured and
keyed; a host or an extension puts it up with an `Element` node. What it
still needs is the feature behind it.

| Element | Status |
| --- | --- |
| banner, thread, message/turn, status pin, reasoning fold, dock, consent bar, input, slash completion, queued messages, footer | Wired. Banner facts (harness, branch, provider) and footer facts (mode, tokens, cost, model) come from the host; turn facts (time, tools, tokens, cost) close each prompt's turn |
| text, markdown, table, tree, diff, progress, stream, task, question, form, stack, list, button, command, collapsible, custom | Wired: every surface kind and Tier 2 node maps to its element |
| help (`?`), palette (ctrl+k), history search (ctrl+r), theme picker (`/theme`), cost (`/cost`), toasts, exit summary, turn-complete notification (title, BEL, OSC 9), message actions (shift+↑: c copy via OSC 52, r retry, e edit) | Wired, client-side |
| trust prompt | Wired: the pre-session question is the `trust` element |
| first run | Wired: the host's `welcome` element, suggestions from the branch, README and tests; digits insert one |
| model picker | Wired: `/model` is the `models` element in the overlay, answered with `choose` |
| MCP servers, skills | Wired as listings (`/mcp`, `/skills`); adding and removing stay dock questions |
| tool call card | Wired, with durations on the client's clock |
| context meter | Declarable in the footer (`context`); the host does not yet know the window's size |
| permission mode | Badge declared by the host; no modes in the policy engine yet |
| @-mention, attachments, vim indicator, rewind, plan card, pinned todos, edit approval, subagents, background processes, steering, context breakdown, compaction marker, session resume, session tree, OAuth device code, retry banner, update notice, git slot, status line | Declarable; each waits on its feature (a file index, checkpoints, plan mode, a todo tool, background shells, steering in the kernel, resume, device-code sign-in, provider retries, update checks, `ui.statusline`) |

## Tests

- `cargo test -p orrery-cells --test design` — every element and screen
  against the goldens.
- `pnpm -C harness/clients/cells-ts exec vitest run` — the same in TS.
- `cargo test -p orrery-client-ratatui --test design_keys` — the keys and
  effects above; `--test fullscreen` — layout, virtualization, the dock, the
  caret; `--test conformance` — every scenario rendered, `ui-element`
  included.
- `cargo test -p orrery-client --test conformance` and the sdk-ts twin —
  the `ui-element` wire fixture (25 scenarios).
- The real binary in a ConPTY (`pywinpty` + `pyte`): first run, a turn,
  trust, `/model`, `/mcp`, help, palette, theme, exit, at 80 × 32 and
  40 × 40.

## Open questions

- Persisting the theme as `ui.theme` (decision 0003 says it should be a key).
- Scripts: where no screen is declared (`--json` down a pipe) a picker is
  still put up as the question it was before 0007 and answered with a
  surface intent; with a screen it is the element, answered with
  `ui_intent … choose`. Whether scripts should move to the element too.
