# Claude Design Prompt — Orrery, core + clients

**Companion to:** `orrery-core-clients-spec.md` · **Date:** 2026-09-11
**Grounded in:** `github.com/kouji-dev/orrery@main` as of this date

---

## Read this first

Orrery is **already built**. This is not a greenfield design. You are designing **seven deltas** on top of a shipped Angular 20 + Tauri application with an established design system.

Do not redesign the shell, the sidebar, the tab bar, the status bar, the diff viewer, or the commit graph. They exist, they work, and their v2 redesign already landed. Every frame below must look like it was cut from the same application.

---

## What exists today (do not re-invent)

### Shell structure — `src/app/shell/shell.component.ts`

```
┌─ app-top-bar ─────────────────────────── 44px (--topbar-h) ──┐
├─ .workspace ─────────────────────────────────────────────────┤
│  app-sidebar (252px, --sidebar-w)   │  .center-col           │
│  — or app-compact-rail when         │  ┌───────────────────┐ │
│    ui.sidebarCompact()              │  │ active tab content│ │
│                                     │  ├───────────────────┤ │
│                                     │  │ app-tool-window   │ │
│                                     │  │ — or collapsed    │ │
│                                     │  │   app-graph-strip │ │
├─────────────────────────────────────┴──└───────────────────┘─┤
└─ app-status-bar ──────────────────────── 24px (--statusbar-h) ┘
```

- **There is no right panel.** Deleted in v2. Do not reintroduce it as an inspector, details pane, activity rail, or anything else.
- Bottom dock (`ToolWindowStore`): panels `graph` · `branches` · `history`. Closed by default; collapses to `app-graph-strip`.
- Tab kinds: `orchestrator` (pinned) · `backlog` · `ticket` · agent tabs → `app-pane-manager`.
- Panes split and tile. `PaneView = "terminal" | "diff" | "file"` (`workspace/pane-model.ts`).
- Modals are service-launched via `KjDialogService`: spawn, add-project, delete-worktree, settings, what's-new.
- Command overlays exist: palette, Search Everywhere, find-in-files, recent files.
- Orchestrator tab has four visualisations: grid · kanban · graph · timeline.

### The agent panel today — and why it needs rework

**Implemented:** `workspace/terminal.component.ts` hosts a raw xterm PTY with a session header line (`── session: <worktree> · <branch> ──`). The user types into the terminal. There is no chat in the running app.

**In the design files:** a `CHATS` fixture exists in both `design/app.html` and `design/orrery-v2.html` — messages shaped `{ role, s, time }` with a `decision: true` flag on turns where the agent is blocked awaiting a human answer. **It is never rendered.** There is no chat component in either mockup; the data is a leftover from the v1 right panel, labelled *"right panel 280px — chat, review, blame"*.

That panel was deleted in v2. **Do not revive chat as a side panel.** The fixture is worth two things only: the message shape, and the `decision` flag — which is the right instinct, since a blocking question genuinely needs different rendering from a normal turn. Design the surface itself fresh.

Everything else is bolted around the terminal:

| Interaction | Where it lives now | Problem |
|---|---|---|
| Agent asks the user a question | `notifications/question-stepper.component.ts`, inside a notification card | Answers are sent as **paced PTY keystrokes**. The source comments grade delivery: single-select "reliable", free text "fragile", multi-select "officially buggy / unreliable". Every step needs a fallback "use Terminal" button. |
| User sends review feedback | `workspace/review/send-review.component.ts`, a separate modal + top-bar popover | Review comments are collected in the diff, then leave the conversation entirely to get to the agent |
| User prompts the agent | Typing into the PTY | No history, no structure, no attachments, no editing |

So the conversation is scattered across a terminal, a notification card, a modal and a popover — and the most important path (answering the agent) is explicitly unreliable by design. The one surface that would unify them was sketched as data, parked in a panel that no longer exists, and never drawn.

**The chat pane is the fix, not a skin.** On a structured transport, a question becomes a real form submission and a review becomes a real message. Design it as the surface that absorbs all four rows above.

### Design system

Components come from **kouji-ui** (`@kouji-ui/components`), prefix `kj-`: `kj-button`, `kj-dialog`, `kj-input-group`, `kj-field-label`, `kj-field-help`, `kj-combobox`, `kj-tabs`/`kj-tab-list`/`kj-tab`, `kj-badge`, `kj-avatar`, `kj-checkbox`, `kj-command-palette`, `kj-confirm-popup`. **Use these. Do not draw bespoke controls.**

App-local shared components: `app-icon`, `app-status-dot`, `app-status-pill`, `app-tool-badge`, `app-sha-chip`, `app-add-del`, `app-state-badge`, `app-author-avatar`, `app-ring`, `app-scope-bar`, `app-select`.

### Tokens — `src/styles.css` (use these names verbatim)

**Dark `[data-theme="orrery"]` — Graphite ramp, chroma flat at ~0.005, elevation is lightness + hairline:**
`--bg #121315` · `--panel #17181a` · `--panel-2 #1d1e20` (editor) · `--panel-3 #232427` · `--elev #2c2d30` · `--elev-hover #37393d` · `--hair #353739` · `--hair-2 #444548`

**Light `[data-theme="orrery-light"]` — "Paper", pure neutral, elevation inverts (editor is the single brightest surface):**
`--bg #dedede` · `--panel #e8e8e8` · `--panel-2 #f2f2f2` · `--panel-3 #e4e4e4` · `--elev #f7f7f7`

**Ink:** `--ink` · `--ink-2` · `--ink-3` · `--ink-4` (non-text / disabled only)

**Accent — the ONLY decorative hue.** `--accent #a855f7`. Allowed on: focus ring, text selection, active tab/rail indicator, primary button fill, meters. Use the roles, not the raw token: `--ui-ink` `--ui-fill` `--ui-on-fill` `--ui-ind` `--ui-sel` `--ui-line` `--ui-focus` `--ui-ring` `--ui-meter`.

**Brand triad** `--brand-1 #ff5d9e` / `--brand-2 #a855f7` / `--brand-3 #22d3ee` — logo mark only, never functional chrome.

**Semantic hues, one meaning-class each:**
`--sem-add #57c98a` · `--sem-del #e06c7a` · `--sem-attn #d9a441` · `--sem-change #5e9cf5` · `--sem-live #3fb6c4`

**Vocabularies alias the semantics — never raw hex:**
- Agent status: `--st-running` · `--st-blocked` · `--st-waiting` · `--st-done` · `--st-idle`
- VCS: `--vcs-added` · `--vcs-modified` · `--vcs-renamed` · `--vcs-deleted` (**ink-3, dim + strikethrough — NOT red**) · `--vcs-conflicted`
- Diff sides: `--side-a` / `--side-b` — **neutral tints; column position + A/B badge carry the meaning**
- Identity, not meaning: `--lane-1..7`, `--id-1..7` — muted, flat chroma
- Agent tools, external brands verbatim: `--tool-claude #d98a5b` · `--tool-codex #10a37f` · `--tool-cursor #6e9bff` · `--tool-gemini #8a7cff`

**Type:** `--font-ui` Inter (chrome) · `--font-mono` JetBrains Mono (code, paths, refs, figures). Space Grotesk is retired from chrome — boot wordmark only.

**Density engine:** `--density` + `--fs-scale`, via `[data-density="compact|regular|comfy"]`. Heights `--row-h 30px` · `--ctl-h 28px` · `--ctl-h-sm 22px`. Spacing `--sp-1..11`. Radii `--r-sm 5px` · `--r-md 8px` · `--r-lg 12px` · `--r-pill`.

---

## Naming collision — resolve before you start

"Compact mode" from the spec collides with **two existing concepts**:

| Existing | Meaning |
|---|---|
| `[data-density="compact"]` | Type / spacing scale — orthogonal to everything |
| `ui.sidebarCompact()` → `app-compact-rail` | Sidebar collapsed to an icon rail |

The new thing is neither. **Review mode** is the working suggestion. Whatever you pick must not be the word "compact", and both existing concepts must keep working inside it.

---

## Frames

1512 × 945, full window, dark Graphite theme unless noted. Content ratio ≥ 55%.

### Frame 1 — The reworked agent panel (chat)

`PaneView` gains a fourth member: `"chat"`. This is the headline frame — a full rework of how the user and the agent talk, not a terminal with speech bubbles.

**It must absorb the four scattered interactions listed above.** Design them as first-class parts of the conversation:

| Today | In the chat pane |
|---|---|
| `CHATS` fixture, rendered nowhere | An actual thread — keep the `{ role, time }` shape and promote `decision: true` to a distinct, unmissable turn type |
| Notification card + question-stepper + paced keystrokes | The agent's question renders **inline in the thread** as a real, answerable control (`kj-radio-group`, `kj-checkbox`, `kj-textarea`). Answered inline, submitted structurally. No "use Terminal" fallback — that escape hatch exists because the current path is unreliable, and it isn't here. |
| Send-review modal + top-bar popover | Queued review comments appear as a **composable message** in the thread — grouped by file, editable, sent as one turn. Keep the `groupByFile` grouping. |
| Typing into a PTY | A real composer: multi-line, file/path mentions, history, editable before send. |
| Nothing | Tool calls with collapsible results, file-change summaries, running cost, agent status. |

Render the thread with `app-tool-badge` for tool identity, `app-status-pill` for state, `--tool-*` marks for agent brand, and the status-bar's existing cost treatment.

The pane is **tileable and splittable exactly like terminal/diff/file** — a pane, not a mode. Show it split beside a diff pane.

**Feel target:** smooth, modern, agent-native. Streaming that doesn't jump, tool calls that collapse quietly rather than shouting, a composer that feels like the primary input of the app. Look at what a good agent client feels like in 2026 — then render it in Orrery's Graphite/Paper language, not a generic chat aesthetic.

### Frame 2 — Terminal ↔ chat toggle

Same agent, same session, both renderings as a paired view.

The toggle is a **view control on the pane header**, not a mode switch on the app. Switching must not read as entering a different application: same tab, same task in flight, same surroundings.

Also show structured events — tool calls, cost, status — rendered as **inline chips inside the terminal pane** when the terminal rendering is active.

The terminal stays the escape hatch for raw TUI interaction and for agents that only speak PTY. It is no longer the place the user is expected to live.

> The v1 mockups had a `Diff | Terminal` segmented control at the top of the content area. That pattern is dead: panes tile now, and each pane owns its own view.

### Frame 3 — Provenance in the diff

The existing diff surface (`workspace/git/diff-file-list.component.ts` + `code-diff` / `unified-code`) with one conceptual change: changes are fed by **repo state**, not by the agent stream.

Show a worktree with **mixed provenance** — some agent-authored, some user-authored, some pulled.

- The **diff body is identical regardless of author.** No treatment, no tint, no badge inside the diff.
- Provenance, if shown at all, is metadata on the **file-list row only** — quiet, `--id-*` identity colours, never a semantic hue.
- `--side-a` / `--side-b` stay neutral with A/B badges. Deleted files dim + strikethrough.

### Frame 4 — Host on spawn and on tabs

`modals/spawn-modal.component.ts` gains a **Host** field; agent tabs and rows gain host identity.

Current fields: Project · Source branch · Ticket · Name · Agent · Model · Reasoning effort · Initial prompt. Add Host without making the modal taller than the viewport — it is already dense.

Hard constraint: **today there is exactly one host** (this machine). A single-option control must look intentional, not broken or disabled. Show both the one-host state and a speculative three-host state.

On `app-agent-row` and the tab: where does host go when it is almost always local? Possibly nowhere until it isn't — show your answer.

### Frame 5 — Review mode

Not "the IDE with things hidden". This is the **agent-native product** — the shape Orrery would have if it had been designed for someone supervising agents rather than editing code.

Two things, woven together as one flow: **the conversation** and **the changes**.

The user's loop here is: read what the agent did → look at what it changed → respond, approve or redirect. That loop should feel continuous, not like switching between two tools.

Design decisions to make and show:

- **How chat and diff share the frame.** Stacked, side-by-side, or diff-summoned-from-message? A message that says "edited 4 files" should be able to open those changes without losing the thread's position.
- **Review comments flow back into the conversation.** In full mode they go through the send-review queue. Here, commenting on a line and replying to the agent should be closer to the same gesture.
- **Approve / reject / redirect** are primary actions, not buried in a git action bar.
- **What's absent:** file tree, editor pane, terminal pane, bottom dock. The grid is the same grid — surfaces are withheld, not rearranged.

Still constrained: same tokens, same `kj-*` components, same diff treatment (`--side-a`/`--side-b` neutral, A/B badges, deleted dim + strikethrough). It must be visibly the same application as Frame 1, not a sibling product.

Show the affordance for entering and leaving. Assume this shape may later run on a narrow viewport — do not make the primary actions mouse-only.

### Frame 6 — Integration panel (PRs)

A fourth bottom-dock panel beside `graph` · `branches` · `history`. The store comment already anticipates it ("search/cost/github register here when their features land").

Scope is **full read and write**: list, open, comment, review, merge. Checks and review threads visible.

- Vocabulary is normalised in core — the UI never says "MR", even on GitLab.
- Where a forge lacks a capability, it is **absent**, not disabled-and-mysterious.
- Agent-initiated forge writes need a visible confirmation path. The dual-path pattern already exists in `workspace/git-action-bar.component.ts` (native vs AI action, cost shown before execution) — **extend that pattern, don't invent one**.

### Frame 7 — Agent environment

A settings-modal section: which MCP servers and skills are active at **global / workspace / project** scope.

- Scope resolution must be legible: what is on, at which level, what overrode what.
- Entries come from a **curated first-party catalog** — browse and toggle. No ratings, no publishers, no install-from-URL, no store affordances.
- Ships last (phase 9). Design now so configuration needs no retrofitting.

---

## Do not

- Reintroduce the right panel under any name.
- Add a content-area-level `Diff | Terminal` segmented control.
- Use red/green for diff sides, or red for deleted files.
- Use `--accent` outside its allowed list, or a semantic hue for identity.
- Draw bespoke buttons, inputs, dialogs or tabs instead of `kj-*` components.
- Let Review mode become a second layout, or a generic chat app with Orrery colours.
- Keep the notification-card question-stepper as the primary way to answer an agent.
- Design a chat pane that is a terminal with rounded corners.
- Resurrect chat as a right-hand side panel, which is where the v1 fixture lived.
- Spend reclaimed space on new chrome.

---

## Open questions your frames will expose

1. Where does the pane-level view toggle live so it reads as a view control?
2. How is host shown when there is one host — and does that answer survive three?
3. What confirmation model fits agent-initiated PR writes, given the existing dual-path cost-estimate pattern?
4. Does Review mode keep tabs, or collapse to a single review stream?
5. What is Review mode actually called?
6. How do chat and diff share the frame in Review mode without the thread losing its place?
7. What happens to notification cards once questions are answerable inline — do they become pure alerting?
