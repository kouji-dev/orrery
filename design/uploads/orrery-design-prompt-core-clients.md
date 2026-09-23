# Claude Design Prompt — Orrery, core + clients

**Companion to:** `orrery-core-clients-spec.md` · **Date:** 2026-09-11

---

## What you are designing

Orrery is a desktop multi-agent git orchestrator — an agent IDE for professional developers. It runs coding agents against real repositories and gives IntelliJ-grade git tooling over what they change.

The architecture has just been reorganised, and the UI has to follow. Three shifts drive every frame below:

1. **One session, two renderings.** An agent conversation can be viewed as a terminal or as a structured chat. Same session, toggled live, no restart, no loss of history.
2. **Git surfaces are fed by the repository, not by the agent.** Diffs, graph and staging read current repo state. They look and behave identically whether a change came from an agent, from the user, or from a rebase.
3. **Two densities.** Full mode is the IDE. Compact mode is review-only — chat, diffs, approve/reject. Compact is the *same* application rendering fewer surfaces, never a second product.

A fourth shift is structural but mostly invisible: agents may eventually run on a remote host. Today everything is local. The UI must have a place for host identity without building a cockpit for something that has one value.

---

## Hard constraints (non-negotiable)

| Constraint | Detail |
|---|---|
| Frame size | 1512 × 945, full window, every frame |
| Content ratio | ≥ 55% of pixels are content, not chrome |
| Right panel | **Does not exist.** Not reduced — absent. Do not reintroduce it under another name |
| Reclaimed space | The old 312px right panel goes to content, never to new chrome |
| Inbox tab | Removed. Notifications live in the bell dropdown only |
| Commit history | Exists only in the graph. No separate history list |
| Peek overlay | Never replaces the active tab |
| Typeface | Space Grotesk is retired from tool chrome; it appears only on the boot wordmark |
| Ambient effects | `.bg-texture` / `.bg-glow` render only in the Nebula preset |

### Visual language

- **Diff sides carry no hue.** Encode side by position plus an A/B badge. Do not use red/green for added/removed sides.
- **Deleted files:** dim + strikethrough. Not red.
- Colour system is OKLCH. Dark surfaces use the Graphite and Carbon ramps; the light theme is Paper, with inverted elevation.
- Hue carries one semantic meaning at a time. If a hue already means "agent state", it cannot also mean "git status".

---

## Frames

Design each as a full window. Where a frame has two states, show both.

### Frame 1 — Full mode, terminal rendering

An agent tab mid-task, terminal transport.

- Sidebar with projects, worktrees, and the root chip showing the active worktree with a dropdown to switch roots.
- Tab bar including the **Project tab** — the main worktree gets the same pane tree as an agent tab.
- Terminal occupying the main pane.
- Structured events that the terminal cannot natively express — tool calls, token cost, status — appear as **inline chips**, not a side rail.
- The transport toggle is visible but quiet.

### Frame 2 — Full mode, chat rendering

**The same session as Frame 1, same moment**, rendered as structured chat.

This is the most important frame in the set. Make the continuity legible: same tab, same scroll position conceptually, same task in flight. The toggle is a view control, not a mode switch — it must not read like entering a different application.

- Messages, tool calls with results, agent status, running cost.
- The git surface available from this view is *identical* to Frame 1. Nothing about reviewing changes degrades here.

### Frame 3 — Review surface

Diffs and staging, reached from either rendering.

- Side-by-side diff obeying the no-hue rule with A/B badges.
- A changed-file list — **one implementation**, the same component used everywhere in the product.
- Critically: **no visual distinction between agent-authored and human-authored changes** in the diff itself. Provenance, if shown at all, is metadata in the file list, not a treatment on the diff. The repository is the source of truth; the agent is one writer among several.

### Frame 4 — Graph

Commit graph with history (the only place history lives), across worktrees.

### Frame 5 — Compact mode

Review-only. Chat, diffs, approve/reject, status.

- Must be recognisably the same application: same tokens, same components, same diff treatment.
- Achieved by *not rendering* the file tree, editor, terminal and graph — not by a redesigned layout.
- Show what the user can still do: read the conversation, review changes, approve or reject, see status.
- This is the shape that could later run on a narrow or non-desktop client. Do not assume a mouse for the primary actions.

### Frame 6 — Spawn / placement

Starting a new agent.

- Task input, project, agent selection, **host selection**.
- Host today has one real option (this machine). Design the control so adding hosts later is additive, and so a single option does not look broken or like a disabled feature.
- Placement and rendering are independent choices — do not couple the host control to the terminal/chat toggle.

### Frame 7 — Integration surface (PRs)

Forge-agnostic review: pull requests, checks, review threads, comments.

- Full read **and** write: open, comment, review, merge.
- Vocabulary is normalised — the UI never says "MR" even on GitLab.
- Capability degradation must look intentional: when a forge lacks a feature, it is absent, not disabled-and-mysterious.
- Agent-initiated forge actions need a visible confirmation path. What an agent does unattended versus what needs the user's approval is an unsettled product question — surface it in the design rather than assuming.

### Frame 8 — Agent environment

Which MCP servers and skills are active, at global / workspace / project scope.

- Scope resolution must be legible: what is on, at which level, and what overrode what.
- Entries come from a curated first-party catalog — this is a browse-and-toggle surface, not a store. No ratings, no publishers, no install-from-anywhere.
- Ships later than the rest; design it now so configuration does not need retrofitting.

---

## What to avoid

- Reintroducing a right panel as an "inspector", "details pane", or "activity rail".
- Making chat mode feel like a lesser or separate product.
- Treating compact mode as an opportunity to redesign the layout.
- A second changed-file list. There is one.
- Colour-coding diff sides.
- Building host/placement chrome disproportionate to one host.
- New chrome funded by the reclaimed 312px.

---

## Open product questions the design may surface

You do not have to resolve these, but the frames will expose them:

1. Where does the terminal ↔ chat toggle live so it reads as a view control rather than a mode change?
2. How is host identity shown on an agent tab when there is only one host?
3. What confirmation model fits agent-initiated forge writes?
4. Does compact mode keep the tab metaphor, or collapse to a single review stream?
