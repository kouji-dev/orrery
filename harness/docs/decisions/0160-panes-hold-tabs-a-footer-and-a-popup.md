# 0160 · A pane holds its views as tabs; a view may be a footer line or a popup; a view may read Orrery's processes

**Status.** accepted · 2026-11-24 (the user, in session, on the boards of `design/ade-terminal` section
"Proposal: pane tabs, footer, panel": tabs in a pane, a second footer line, a centred popup grouped by parent,
no node row)
**Date.** 2026-11-24
**Amends.** decision [0142](0142-an-extension-view-draws-and-runs-its-logic.md) §4 (`[surface.<id>] place` gains `footer` and
`popup`); decision [0146](0146-the-app-shell-tabs-layout-keys-machines.md) (a pane shows one of its views, two
keys switch); decision [0143](0143-the-client-runtime-getorrery-app.md) (`processes()`)

## Context

- Two views in one pane were stacked, each with half the height: the two Changes examples, one above the other.
- An extension could draw beside the agent, under it, or in a tab of its own. It could not add a line to the
  bottom of the screen, nor open something over the workspace.
- Nothing told a person what Orrery costs: the app, its views, each agent and what the agent started.
- A view runs inside the app (JSX in its VM, Rust as WebAssembly): it has no process of its own. What it costs
  is the time the app takes to draw it, which the terminal client measures per view.

## Decision

1. **A pane is a place extensions fill.** `pane.left`, `pane.right` and `below` each show one of their views.
   With one view the pane is drawn as before. With several, the pane's header lists their titles as tabs: the
   shown one bold (in the accent when it has the keys), the others muted; a press on a title shows that view;
   `✕` hides the shown one. Two views with the same title are told apart by their extension's id after the
   title (`Changes  changes-rs`).
2. **Keys.** `ctrl+space ]` shows the next view of a pane and `ctrl+space [` the one before: of the pane whose
   view has the keys, else of the first pane that holds several (right, left, below).
3. **Which view a pane shows is not configuration.** It lasts as long as the app runs and starts on the pane's
   first view in the layout's order (decision 0146's `[layout]` keeps naming the order).
4. **Layout mode shows every view** of a pane, stacked as before, so each can be picked, moved and resized.
5. **A view the pane does not show keeps running** and is not drawn. Its keys are not bound while it is hidden.
6. **`place = "footer"`**: one row over the key bar, as wide as the screen, one per view that asks, in the
   layout's order. The body gives up those rows. A footer view is drawn by its extension in full; Orrery draws
   no header, no frame and no `✕` for it. `ctrl+space g` hides and shows it with the other views.
7. **`place = "popup"`**: a view shown over the workspace when asked for, centred, at most 90 columns by 18 rows
   (smaller on a small screen). Orrery draws its frame: a title row with the surface's `title` and `esc`. What
   is behind is drawn dim. It has the keys while it is open; `esc` or a press outside closes it. It is opened
   with `openTab(surface)`, the call that opens a tab: the surface's place says which. One popup at a time: a
   second replaces the first. It is never open at start.
8. **`processes()`** in `@getorrery/app` and `orrery_view::processes()` answer what Orrery runs on this
   computer, read when asked:

   ```json
   { "app": { "pid": 24608, "cpu": 1.3, "memory": 220200960, "frame": 6.0 },
     "views": [ { "key": "files:tree", "ext": "files", "title": "Files", "frame": 0.5 } ],
     "agents": [ { "terminal": "t-01", "name": "claude · shop", "pid": 17564, "cpu": 2.0, "memory": 362807296,
                   "children": [ { "name": "node", "pid": 18002, "cpu": 0.2, "memory": 63963136 } ] } ],
     "extensions": [ { "name": "lsp", "pid": 18344, "cpu": 0.3, "memory": 92274688 } ],
     "remote": [ { "name": "codex · api", "machine": "devbox" } ] }
   ```

   - `cpu` is a percentage of one core since the last call (0 on the first), `memory` bytes resident, `frame`
     milliseconds the app last took to draw that part.
   - `app` is the app and the node that hosts its terminals, added up: the node is Orrery's own plumbing and
     has no row.
   - `agents` are the node's terminals, each with the processes it started, at any depth, flat.
   - `extensions` are the processes the node started for extensions (`orrery-ext-*`), by extension name.
   - `remote` names the agents that run on another machine. Their numbers are that machine's: not read.
9. **Consent.** A view calls `processes()` only when its extension declares `[requires] read = ["processes"]`:
   the list names every command an agent runs. Without it the call is refused, with the line to add. Install
   shows it as "read the list of Orrery's processes".
10. **The Performance extension** (`harness/extensions/views/performance`, written in Rust, shipped with
    Orrery): a `footer` view with the CPU and memory Orrery uses, the process count and a frame's time, read
    every 2 seconds; a press on it (or `enter` while it has the keys) opens its `popup`, the same list grouped:
    the app with its views and its extensions' processes under it, then each agent with its children under it,
    then remote agents by machine name. `↑` `↓` move, `enter` folds a group, `r` reads again.

## Consequences

- The shell's blocks gain two sides (`footer`, `popup`); the terminal client measures each view's draw time on
  every frame (five clock reads a frame) and keeps the last value for `processes()`.
- The node answers a new request of its client, `node.processes`, from `sysinfo`, which it already uses.
- Limits:
  - **A view has no CPU or memory of its own**: only a frame time. A view that is slow outside drawing (a long
    `exec`) does not show in it.
  - **`cpu` needs two reads**: the first answer says 0 for every row.
  - **Children are told by parentage as the system reports it**: a process that detaches from its agent (a
    daemon) is not listed under it, or at all.
  - **One machine**: an agent over SSH is named, not measured. The node on that machine could answer the same
    request; nothing asks it yet.
  - **A hidden view still costs** what its timers and watches cost; its frame time stays at its last value.
  - **Footer rows come out of the body**: three footer views on a 24-row terminal leave 17 rows for the agent.
    A footer view that draws more than one row is cut to one.
  - **Under 100 columns** a pane's views are already inner tabs (decision 0146 §4): nothing changes there. A
    popup narrower than 40 columns or shorter than 8 rows is not opened: a notice says the terminal is too small.
  - **No colour**: the shown tab is bold, a popup's backdrop is not dimmed (its frame tells it apart).
  - **A window** (`--window`) draws the same places; the backdrop is not dimmed there either.
  - **Tabs in a pane hide views**: a person who relied on two views side by side in one pane now sees one. Two
    panes (left and right) still show two.

## Open questions

- Whether a pane's shown view should be remembered in `config-ade.toml` (§3 says no for now).
- A node on another machine answering `node.processes` for its own agents.
