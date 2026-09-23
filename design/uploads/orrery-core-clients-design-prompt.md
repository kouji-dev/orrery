# Claude Design Prompt — Orrery: one engine, several faces

**Supersedes:** `orrery-design-prompt-core-clients (2).md` · **Companion to:** `orrery-core-clients-spec.md`
**Date:** 2026-09-11 · **Grounded in:** `github.com/kouji-dev/orrery@main` as of this date

---

## 0. Read this first

Orrery is **already built and shipped**. Angular 20 + Tauri, v0.23.1, with a design system whose v2 redesign already landed.

You are designing **deltas**, not a product. Do not redesign the shell, sidebar, tab bar, status bar, diff viewer, or commit graph. Every frame must look like it was cut out of the running application.

The architecture behind these deltas is in the companion spec. You do not need to read it — everything with UI consequence is restated below. What matters is the one-line version:

> Orrery stops being a desktop app with git features and becomes **one engine (`orrery-core`) with several faces**: the full IDE, a stripped agent-supervision client, and a CLI. Clients render and dispatch. No client holds domain logic.

---

## 1. What exists today — do not re-invent

### Shell — `src/app/shell/shell.component.ts`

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

- **There is no right panel.** Deleted in v2. Do not reintroduce it as an inspector, details pane, activity rail, chat sidebar, or anything else.
- Bottom dock (`tool-window/tool-window.store.ts`): `ToolPanelKind = "graph" | "branches" | "history"`. Closed by default; collapses to `app-graph-strip`.
- Tab kinds: `orchestrator` (pinned) · `backlog` · `ticket` · agent tabs → `app-pane-manager`.
- Panes split and tile. `PaneView = "terminal" | "diff" | "file"` (`workspace/pane-model.ts`).
- Modals are service-launched via `KjDialogService`: spawn, add-project, delete-worktree, settings, what's-new.
- Command overlays exist: palette, Search Everywhere, find-in-files, recent files.
- Orchestrator tab has four visualisations: grid · kanban · graph · timeline.
- Peek overlay (`n`) is the existing "Needs you" queue.

### The agent surface today — and why it is the headline rework

**Implemented:** `workspace/terminal.component.ts` hosts a raw xterm PTY with a session header line (`── session: <worktree> · <branch> ──`). The user types into the terminal. **There is no chat in the running app.**

**In the design files:** a `CHATS` fixture exists in `design/app.html` and `design/orrery-v2.html` — messages shaped `{ role, s, time }` with `decision: true` on turns where the agent is blocked awaiting a human answer. **It is never rendered.** It is a leftover from the v1 right panel (*"right panel 280px — chat, review, blame"*), and that panel is gone.

Keep two things from the fixture — the message shape, and the `decision` flag. Design the surface itself fresh.

Everything else is bolted around the terminal:

| Interaction | Where it lives now | Problem |
|---|---|---|
| Agent asks the user a question | `notifications/question-stepper.component.ts`, inside a notification card | Answers are sent as **paced PTY keystrokes**. Source comments grade delivery: single-select "reliable", free text "fragile", multi-select "officially buggy / unreliable". Every step needs a fallback "use Terminal" button. |
| User sends review feedback | `workspace/review/send-review.component.ts` — a modal plus a top-bar popover | Comments are collected in the diff, then leave the conversation entirely to reach the agent |
| User prompts the agent | Typing into the PTY | No history, no structure, no attachments, no editing |
| Fleet-wide "what needs me" | `notifications/peek-overlay.component.ts` | An overlay, not a place you work |

The conversation is scattered across a terminal, a notification card, a modal and a popover — and the most important path, answering the agent, is unreliable *by construction*. **The chat pane is the fix, not a skin.** On a structured transport a question becomes a real form submission and a review becomes a real message.

### Design system

Components come from **kouji-ui** (`@kouji-ui/components`), prefix `kj-`: `kj-button`, `kj-dialog`, `kj-input-group`, `kj-field-label`, `kj-field-help`, `kj-combobox`, `kj-tabs` / `kj-tab-list` / `kj-tab`, `kj-badge`, `kj-avatar`, `kj-checkbox`, `kj-command-palette`, `kj-confirm-popup`. **Use these. Do not draw bespoke controls.**

App-local shared components: `app-icon`, `app-status-dot`, `app-status-pill`, `app-tool-badge`, `app-sha-chip`, `app-add-del`, `app-state-badge`, `app-author-avatar`, `app-ring`, `app-scope-bar`, `app-select`.

Context menus: **every item leads with an app-icon, then the label.**

### Tokens — `src/styles.css`, use these names verbatim

**Dark `[data-theme="orrery"]` — Graphite. Chroma flat at ~0.005; elevation is lightness + hairline, never shadow:**
`--bg #121315` · `--panel #17181a` · `--panel-2 #1d1e20` (editor) · `--panel-3 #232427` · `--elev #2c2d30` · `--elev-hover #37393d` · `--hair #353739` · `--hair-2 #444548`

**Light `[data-theme="orrery-light"]` — Paper. Pure neutral; elevation inverts, the editor is the single brightest surface:**
`--bg #dedede` · `--panel #e8e8e8` · `--panel-2 #f2f2f2` · `--panel-3 #e4e4e4` · `--elev #f7f7f7`

**Ink:** `--ink` · `--ink-2` · `--ink-3` · `--ink-4` (non-text / disabled only)

**Accent — the ONLY decorative hue.** `--accent #a855f7`. Allowed on: focus ring, text selection, active tab/rail indicator, primary button fill, meters. Consume it through roles, never raw: `--ui-ink` `--ui-fill` `--ui-on-fill` `--ui-ind` `--ui-sel` `--ui-line` `--ui-focus` `--ui-ring` `--ui-meter`.

**Brand triad** `--brand-1 #ff5d9e` / `--brand-2 #a855f7` / `--brand-3 #22d3ee` — logo mark and boot splash only. Never functional chrome.

**Semantic hues, one meaning-class each:**
`--sem-add #57c98a` · `--sem-del #e06c7a` · `--sem-attn #d9a441` · `--sem-change #5e9cf5` · `--sem-live #3fb6c4`

**Vocabularies alias the semantics — never raw hex:**
- Agent status: `--st-running` · `--st-blocked` · `--st-waiting` · `--st-done` · `--st-idle`
- VCS: `--vcs-added` · `--vcs-modified` · `--vcs-renamed` · `--vcs-deleted` (**ink-3, dim + strikethrough — NOT red**) · `--vcs-conflicted`
- Diff sides: `--side-a` / `--side-b` — **neutral tints; column position + A/B badge carry the meaning**
- Identity, not meaning: `--lane-1..7`, `--id-1..7` — muted, flat chroma
- Agent tools, external brands verbatim: `--tool-claude #d98a5b` · `--tool-codex #10a37f` · `--tool-cursor #6e9bff` · `--tool-gemini #8a7cff`

**Type:** `--font-ui` Inter for chrome · `--font-mono` JetBrains Mono for code, paths, refs, shas, figures, filter inputs. Space Grotesk is retired from chrome.

**Density engine:** `--density` + `--fs-scale` via `[data-density="compact|regular|comfy"]`. Heights `--row-h 30px` · `--ctl-h 28px` · `--ctl-h-sm 22px`. Spacing `--sp-1..11`. Radii `--r-sm 5px` · `--r-md 8px` · `--r-lg 12px` · `--r-pill`. **No raw px in new work.**

---

## 2. Three truths that drive every frame

### 2.1 Two channels. The agent's stream is not the source of truth.

| Channel | Nature | Feeds |
|---|---|---|
| `SessionEvent` stream | Transient, ordered, per-session | Terminal view, chat view |
| Repo state queries | Current, queryable, per-worktree | Diffs, graph, staging, blame, conflicts, history |

The stream carries `Pty` · `Message` · `ToolCall` · `ToolResult` · `Status` · `Cost` · `Invalidate(WorktreeId)`.

`Invalidate` carries **no diff content** — it is a cache hint that says "re-query". The filesystem and git are what changed; the agent's account of it is not evidence.

UI consequences you must design for:

- A change from a rebase, from a teammate's push, or from the user's own editor appears **identically** to an agent change. There is no "agent's changed files" list distinct from the worktree's changed files. Nothing renders twice.
- A diff view can be **stale** (invalidate seen, re-query in flight). That state needs a treatment that is not a spinner over the whole pane.
- A dumb PTY-only agent still gets the full diff experience, because nothing was asked of it.

### 2.2 Placement and transport are orthogonal.

`ExecutionHost` (Local | Ssh | Container | Cloud) decides **where the process runs**. `SessionTransport` (Pty | Acp | Api) decides **how it talks**. Two axes, four combinations, all valid. `latency_class` (Local | Lan | Wan) is not decoration — it decides whether a file tree renders eagerly, how much is prefetched, and whether `watch()` exists at all.

**Today there is exactly one host: this machine.** Remote is a later, paid tier. The design must make the one-host state look *intentional*, and survive three hosts without a re-layout.

### 2.3 The second face is a different composition of the same parts, not a hidden IDE.

The spec's rule is "derived by not rendering, never a parallel implementation": one state tree, one set of components, one token system. That rule stands and is non-negotiable.

But *withholding surfaces* is the mechanism, not the goal. The goal is the shape Orrery would have if it had been designed for someone **supervising agents** rather than editing code. Read §4 before drawing it.

---

## 3. Naming — resolve before you start

"Compact mode" collides with two shipped concepts:

| Existing | Meaning |
|---|---|
| `[data-density="compact"]` | Type / spacing scale — orthogonal to everything |
| `ui.sidebarCompact()` → `app-compact-rail` | Sidebar collapsed to an icon rail |

The new thing is neither, and **both must keep working inside it** (the second face at `[data-density="compact"]` is a real, common configuration).

Pick one name and use it everywhere — in the frames, the toggle affordance, the command palette entry, the labels. Candidates, best first: **Deck** · Review mode · Console · Watch. This prompt says "Deck" throughout; overrule it if you have better, but commit and be consistent.

---

## 4. What Deck should feel like — the 2026 agent-client reference

This is the part the previous prompt under-specified, and the reason for this revision.

Deck's reference points are **Codex's cloud client, the Claude Code client, and Grok's bot surface** — not an IDE with panels turned off, and not a generic chat app.

### Borrow this

| Trait | Specifics |
|---|---|
| **One centered column** | The thread is the page. ~680–760px content column; everything either side is margin, not panels. |
| **Quiet tool calls** | One line, past tense, dimmed: `Read src/app/shell/shell.component.ts` · `Edited 3 files` · `Ran pnpm test — 42 passed, 1 failed`. Expand in place on click. Collapsed by default. Never a bordered card with a header. |
| **Collapsed reasoning** | Thinking folds to a single `--ink-3` line with a duration. Expandable, never auto-expanded. |
| **The composer is the anchor** | Sticky at the bottom of the column, the widest and most present control on screen. Grows with content. Agent / model / autonomy chips sit on its bottom edge, inline — not in a separate toolbar. |
| **One thin status line** | Agent state, elapsed, running cost, host. A line, not a bar. It replaces four scattered indicators. |
| **Diffs are summoned** | A message that says "edited 4 files" opens those changes without the thread losing its scroll position. The changes surface is invoked, not permanently docked. |
| **A task list, not a tab bar** | Sessions are rows: first line of the prompt as the title, `repo · branch` beneath in `--font-mono`, `app-status-dot`, relative time, unread / needs-you marker. Selecting a row swaps the thread. The layout does not change. |
| **Streaming that never jumps** | Reserve the line before it fills. Pin-to-bottom that releases when the user scrolls up, with a "jump to latest" pill. No autoscroll fight. |
| **Empty state is the composer** | Centered composer, nothing else. No hero, no suggestion cards. |

### Reject this

- Speech bubbles, per-turn avatars, rounded pill messages, gradient headers.
- Web-app whitespace. The column is centered but the rows are **Orrery-dense** — `--row-h`, `--sp-*`, the density engine still governs.
- Drop shadows and glass. Elevation is lightness + hairline. Always.
- "New chat" hero screens with prompt suggestions.
- Any surface that would be indistinguishable from a competitor's client with the colours swapped. It must read as Orrery in Graphite/Paper the moment it is on screen.

### The distinctly-Orrery part

Codex and Claude Code's clients have no real git surface. Orrery's does — and Deck keeps it, because it is fed by repo queries, not by the stream (§2.1). Deck is a **supervision client with a real diff viewer inside it**, which is the thing none of the reference products are. The frames must make that visible: the same `code-diff` / `unified-code` treatment, the same `--side-a` / `--side-b` neutrality, the same A/B badges, inside the agent-client shape.

---

## 5. Frames

**1512 × 945**, full window, dark Graphite unless noted. Content ratio ≥ 55%. Grouped into acts; Act I and Act II are the headline work.

---

### ACT I — The conversation becomes real

#### Frame 1 · The chat pane

`PaneView` gains a fourth member: `"chat"`. A pane — tileable and splittable exactly like terminal / diff / file. **Show it split beside a diff pane.**

It must absorb all four scattered interactions:

| Today | In the chat pane |
|---|---|
| `CHATS` fixture, rendered nowhere | A real thread. Keep `{ role, time }`; promote `decision: true` to a distinct, unmissable turn type. |
| Notification card + question-stepper + paced keystrokes | The agent's question renders **inline in the thread** as a real, answerable control (`kj-radio-group`, `kj-checkbox`, `kj-textarea`), submitted structurally. **No "use Terminal" fallback** — that hatch exists because the current path is unreliable, and it isn't here. |
| Send-review modal + top-bar popover | Queued review comments appear as a **composable message** in the thread — grouped by file (keep `groupByFile`), editable, sent as one turn. |
| Typing into a PTY | A real composer: multi-line, file/path mentions, history, editable before send. |
| Nothing | Tool calls with collapsible results, file-change summaries, running cost, agent status. |

Render with `app-tool-badge` for tool identity, `app-status-pill` for state, `--tool-*` for agent brand, the status bar's existing cost treatment for cost.

**The composer is a component, not a textarea.** Specify and show:

- **Stop.** An agent mid-stream must be interruptible from the composer. Where does stop live, and what does the thread look like after an interrupt — truncated turn, or a marked one?
- **Mentions.** `@` for files and paths, resolved against the worktree. Show the picker.
- **Slash commands.** The command palette already exists; decide whether the composer shares its vocabulary or has its own, and say which.
- **Attachments.** Images, a file, a diff range. Or explicitly none in v1 — but say so.
- **Agent / model switch mid-thread.** The chips on the composer edge are controls, not labels. Show what happens to the thread when the agent changes under it.

**Turns have actions.** Copy, retry, edit-and-resend. Decide whether retry forks the thread or replaces the turn — and if it forks, that is a navigation problem you must draw, not a hidden one.

Apply §4's feel target here too — this is the same thread component Deck uses, rendered in a pane instead of a column.

#### Frame 2 · Terminal ↔ chat, one session

Same agent, same session, both renderings, as a paired view.

- The toggle is a **view control on the pane header**, not a mode switch on the app. Switching must not read as entering a different application: same tab, same task in flight, same surroundings.
- Show structured events — tool calls, cost, status — as **inline chips inside the terminal pane** when the terminal rendering is active.
- The terminal stays the escape hatch for raw TUI interaction and PTY-only agents. It is no longer where the user is expected to live.
- **Show the degraded case:** a PTY-only agent where chat is genuinely unavailable. The toggle must explain rather than sit greyed out.

> The v1 mockups had a `Diff | Terminal` segmented control above the content area. That pattern is dead — panes tile, and each pane owns its view.

#### Frame 3 · Provenance and staleness in the diff

The existing diff surface (`workspace/git/diff-file-list.component.ts` + `code-diff` / `unified-code`), with one conceptual change: changes come from **repo state**, not the agent stream.

Show a worktree with **mixed provenance** — some agent-authored, some user-authored, some pulled.

- The **diff body is identical regardless of author.** No treatment, no tint, no badge inside the diff.
- Provenance, if shown at all, is metadata on the **file-list row only** — quiet, `--id-*` identity colours, never a semantic hue.
- `--side-a` / `--side-b` stay neutral with A/B badges. Deleted files dim + strikethrough, never red.
- **New:** show the `Invalidate` state — the agent has changed something the open diff has not re-queried yet. Design the staleness affordance. It must not blank the pane or block reading what is already on screen.

---

### ACT II — Deck

Three frames plus a narrow variant. This is the agent-native face, built to §4.

#### Frame 4 · Deck — the fleet

The spec names "per-agent placement **plus fleet-level review**" as the actual unlock, and nothing in the app serves it today except a peek overlay.

Deck opens on the fleet: every live agent across every project, as a list you work from.

- Rows, Codex-style: prompt first line as title · `project · branch` in `--font-mono` · `app-status-dot` for `--st-*` · agent `--tool-*` mark · host, if not local · elapsed · cost · changed-file count via `app-add-del`.
- **Sorted by who needs you.** `--st-blocked` first. This list *is* the "Needs you" queue — say what happens to the peek overlay (`n`) once it exists.
- Grouping that earns its place: by project, by status, or none. Pick one default and show it.
- Selecting a row moves into Frame 5 without a layout change.
- Show it with ~8 agents across 3 projects and mixed states, including at least one `--st-blocked` and one finished-awaiting-approval.
- Spawning from here is a primary action.

#### Frame 4b · Deck — what happens to the sidebar

**This must be answered explicitly, not left to the fleet frame.**

Today the sidebar is 252px (`--sidebar-w`): projects → `app-project-group` → `app-agent-row`, a files tree below it, a spawn button at the bottom, and an `app-compact-rail` icon variant behind `ui.sidebarCompact()`.

In Deck, agents are the content, not a navigation aid. That creates a direct conflict with the existing sidebar, and you must resolve it rather than draw around it. Pick **one** and show it:

| Option | Consequence |
|---|---|
| **Sidebar becomes the fleet** | `app-agent-row` promoted to the primary list; project grouping survives; files section withheld. The 252px column stays but changes job. |
| **Sidebar is withheld; fleet is the centre** | Frame 4 *is* the whole window; selecting an agent replaces it with Frame 5, with a back affordance. No persistent list. |
| **Both — fleet centre, rail left** | `app-compact-rail` survives as project switching only; the fleet list is the content. |

Whichever you pick, answer these in the frame:

- Does `ui.sidebarCompact()` still do anything in Deck, and what?
- `app-agent-row` today carries name, status, tool, branch, changes. The Deck fleet row (Frame 4) carries more. **Are these the same component with different density, or two rows?** The answer must be "same component" — show how.
- Where does project switching live when there is no projects tree?
- Where does spawn live when there is no sidebar footer?
- Does the files tree ever come back, or is Deck permanently file-tree-less?

Show the sidebar answer in **both** `[data-density="regular"]` and `[data-density="compact"]` — they must both work, and neither may be the mechanism by which Deck exists.

#### Frame 5 · Deck — the thread

The centered column of §4. One agent, selected from Frame 4.

Must show, in one frame:

- Streaming assistant output mid-flight.
- At least three collapsed tool calls and one expanded.
- A `decision: true` turn: the agent blocked, the question inline and answerable.
- A file-change summary message ("edited 4 files") that is the entry point to Frame 6.
- The sticky composer with its inline chips.
- The thin status line.

The fleet list stays reachable — decide whether it persists as a narrow rail, collapses to a back affordance, or lives behind a key. Show your answer.

#### Frame 6 · Deck — the changes, and the verdict

The user's loop is: read what the agent did → look at what it changed → respond, approve, or redirect. **That loop must feel continuous, not like switching tools.**

- **How thread and diff share the frame** is the central decision: stacked, side-by-side, or diff summoned over the thread. Commit to one and show it. Returning to the thread must restore its exact position.
- **Commenting on a line and replying to the agent should be close to the same gesture.** In full mode they route through the send-review queue; here the distance between them collapses.
- **Approve / reject / redirect are primary actions**, not buried in a git action bar.
- The diff itself is the **same component and the same treatment** as Frame 3. No Deck-specific diff.
- **Absent:** file tree, editor pane, terminal pane, bottom dock. The grid is the same grid — surfaces are withheld, not rearranged.
- Show the affordance for entering and leaving Deck, from both directions.

#### Frame 6c · Deck — the changed-file list at depth

The previous point asks *how* thread and diff share the frame. This one constrains *what the changes surface actually is*, because a centered column is a hostile place for 60 changed files and the answer cannot be "scroll".

`workspace/git/diff-file-list.component.ts` exists and must be reused. Decide and show:

- **The list's shape in a column.** Full file list, or the summary-message's four files with "show all 61"? If the list has a home of its own, where — and does that break the single-column rule?
- **Verdict granularity.** Is approve per-session, per-file, or per-hunk? Approving 61 files with one button is a different product from approving them one at a time. Pick one, and show the partial state — some files reviewed, some not — because that state exists the moment granularity is finer than the session.
- **Reviewed-ness is not a git state.** If files can be marked read, that is a fourth vocabulary alongside `--vcs-*`. Do not invent a semantic hue for it; use `--ink-*` weight or the row's own treatment.
- **Comment → reply is one gesture.** Show it mid-flight: a line selected in the diff, the comment being written, and where it lands in the thread. Keep `groupByFile`. The existing Monaco comment affordance (`workspace/review/review-comments.monaco.ts`) is the starting point, not a new control.
- **Getting back.** From a file, back to the thread, at the position you left. Show the affordance.
- **Conflicts and binary files** still exist here. `--vcs-conflicted` needs somewhere to go in a surface with no bottom dock.

#### Frame 6b · Deck at 480 × 945

The spec asks whether Deck is also the web/mobile answer. It needs no PTY and no local filesystem, which makes it the only viable non-desktop shape.

One frame at narrow width showing the thread and the verdict actions surviving. **Primary actions must not be mouse-only** — show the keyboard path.

---

### ACT III — Placement, forge, environment

#### Frame 7 · Host, on spawn and on tabs

`modals/spawn-modal.component.ts` gains a **Host** field. Current fields: Project · Source branch · Ticket · Name · Agent · Model · Reasoning effort · Initial prompt. It is already dense — **do not make it taller than the viewport.**

- Show **both** the one-host state and a speculative three-host state. A single-option control must look intentional, not broken or disabled.
- On `app-agent-row`, the tab, and the Deck row: where does host go when it is almost always local? Possibly nowhere until it isn't — show your answer.
- Show `latency_class` where it changes behaviour: a Wan host whose file tree does not render eagerly, whose `watch()` is polled. The user should understand *why* it feels different rather than assume it is broken.
- Show one **unreachable host** and what happens to its agents.

**Hosts have to be added somewhere.** The CLI sketch has `orrery host add vps-1 --ssh user@host` and `orrery host list`; the GUI has no equivalent and none is designed. Add it:

- A hosts section — settings modal alongside the environment section (Frame 10) is the obvious home, but argue it. Not a new modal, not a new dock panel.
- What a host row shows: name, reachability, `latency_class`, agents currently on it, capabilities (`pty?` `watch?` `forward?`).
- The add flow: SSH target, key, a reachability check that either passes or says exactly what failed. Fail loud, at add time — not at spawn time on a `--st-blocked` agent.
- **Remote is a paid tier.** Show the one place that surfaces, without turning the host picker into an upsell. A locked second host in the spawn control is the wrong answer; find a better one.
- Show hosts in the **one-host reality too**: what the section looks like when "this machine" is the only row and remote is not purchased.

#### Frame 8 · Integration panel — PRs

A fourth bottom-dock panel beside `graph` · `branches` · `history`. The store comment already anticipates it.

**Nothing forge-related exists in the app today** — no auth, no account, no PR surface. Only `add-project-modal` and `shared/links.ts` mention GitHub, and only as clone URLs. This frame is greenfield inside an existing shell, so it needs the connect path as much as the panel.

- Scope is **full read and write**: list, open, comment, review, merge. Checks and review threads visible.
- Vocabulary is normalised in core — the UI **never says "MR"**, even on GitLab.
- Where a forge lacks a capability (`IntegrationCaps`), it is **absent**, not disabled-and-mysterious. Show the same panel against a forge missing merge queue.
- Agent-initiated forge writes need a visible confirmation path — see Frame 9.

**Connecting an account.** Where does a GitHub account, a GitLab account, or a self-hosted GitLab instance get added? Settings, alongside hosts and environment. Show:

- The connected state and the disconnected state — the panel must say *why* it is empty, and the fix must be one click from there.
- `identify(&remote) -> Option<RepoRef>`: the panel resolves from the remote. Show a project whose remote matches **no** adapter — a bare git remote, a private host — and what the panel does then. Absent, not broken.
- Two accounts, two forges, in one window: a GitHub project and a GitLab project side by side, using the same panel, with normalised vocabulary. This is the frame that proves the trait is real.

**The comment collision — resolve it.** Orrery already has line comments: `workspace/review/review-comments.monaco.ts` puts them in the Monaco gutter, and `send-review.component.ts` ships them **to the agent**. A forge review thread is also a line comment, in the same gutter, but it goes **to a human on the PR**. Two systems, one gutter, opposite destinations.

- Show both on the same file at once. They must be distinguishable at a glance and never merge into one list.
- The distinction is destination, not severity — so it is identity, not semantics. `--id-*`, or structure. Not `--sem-attn`.
- Say what happens when the agent replies to something that started as a forge thread. Does it cross over, and if so how is that visible on the PR?

**Checks.** `Vec<CheckRun>` per request. Decide whether checks live only in this panel, or also surface on the Deck row and the status bar — and if they surface in more than one place, say why that is not the changed-file-list-rendered-twice problem again.

#### Frame 9 · Agent autonomy and confirmation

Not in the previous prompt, and the spec flags it as unsettled before phase 5: *if agents can open PRs and comment, what can an agent do unattended versus what requires confirmation?*

- **Extend the existing dual-path pattern** in `workspace/git-action-bar.component.ts` (native vs AI action, cost shown before execution). Do not invent a second pattern.
- Show the in-flow confirmation: an agent about to write to the forge, in the thread, as a turn — consistent with how a `decision` turn already works.
- Show where the standing policy is configured (which writes are pre-authorised, at which scope).

#### Frame 10 · Agent environment

A settings-modal section: which MCP servers and skills are active at **global / workspace / project** scope.

- Scope resolution must be legible: what is on, at which level, **what overrode what**. `app-scope-bar` already exists for scope vocabulary.
- Provisioning mode is visible per entry — `Bundled` · `HostLocal` · `Forwarded`. **Forwarded costs WAN latency on every tool call; mark it** so the cost is visible rather than mysterious.
- Entries come from a **curated first-party catalog** — browse and toggle. No ratings, no publishers, no install-from-URL, no store affordances.
- Ships last (phase 9). Design now so configuration needs no retrofitting.

#### Frame 11 · Cold start

Sessions persist across desktop restarts — the daemon outlives the window. Nothing in either document says what that looks like.

Show the app opening onto agents that kept working while it was closed: what is reattaching, what finished, what is blocked, what the user missed. Both faces, or whichever you argue is the right landing surface.

---

## 6. Do not

- Reintroduce the right panel under any name, in either face.
- Resurrect chat as a right-hand side panel — where the v1 fixture lived.
- Add a content-area-level `Diff | Terminal` segmented control.
- Design a chat pane that is a terminal with rounded corners.
- Let Deck become a second layout, a parallel implementation, or a generic chat app in Orrery colours.
- Render the changed-file list twice, or derive diffs from the agent's stream.
- Keep the notification-card question-stepper as the primary way to answer an agent.
- Use red/green for diff sides, or red for deleted files.
- Use `--accent` outside its allowed list, or a semantic hue for identity.
- Draw bespoke buttons, inputs, dialogs or tabs instead of `kj-*` components.
- Use raw px, drop shadows, or gradients in chrome.
- Spend reclaimed space on new chrome.

---

## 7. Open questions the frames must answer

1. Where does the pane-level view toggle live so it reads as a view control, not a mode switch?
2. How is host shown when there is one host — and does that answer survive three?
3. What confirmation model fits agent-initiated forge writes, given the existing dual-path cost-estimate pattern?
4. Does Deck keep tabs, or collapse to a single stream with a fleet list?
5. What is the second face actually called?
6. How do thread and diff share the frame in Deck without the thread losing its place?
7. What happens to notification cards — and to the peek overlay (`n`) — once questions are answerable inline and the fleet list exists?
8. What does a stale diff look like between `Invalidate` and the re-query landing?
9. Is Deck the web/mobile client, and does that change how hard the client boundary must be?
10. Which face does a cold start land on?
11. What is the sidebar in Deck — the fleet, a rail, or nothing — and does `ui.sidebarCompact()` still mean anything there?
12. Is `app-agent-row` and the Deck fleet row one component or two?
13. Is approve per-session, per-file, or per-hunk — and what does half-reviewed look like?
14. How do agent-bound review comments and forge review threads share the Monaco gutter without becoming one list?
15. Where are hosts added, and where does the paid boundary become visible without becoming an upsell?
16. Does retry fork the thread, and if so how is a forked thread navigated?

---

## 8. Deliverable

Frames as listed, in order, at 1512 × 945 (Frame 6b at 480 × 945), dark Graphite, with Frame 5 and Frame 6 also rendered in Paper light to prove the inverted-elevation ramp holds. Frame 4b additionally at `[data-density="compact"]`.

For each frame, one short note naming the decision it commits to and what it rejected.
