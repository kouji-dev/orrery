# Performance

What Orrery costs on this computer (plan 56 P3, decision 0160 §10), written in Rust with the `orrery-view` crate and
shipped with Orrery.

- **The line** (`[surface.line]`, place `footer`): one row over the key bar,
  ` ◔ Performance  cpu 4%  memory 1.2 GB  6 processes  a frame 6 ms` and `details ›` at the right end. CPU and
  memory are Orrery's whole: the app, its agents, their children and its extensions' processes. The count is the
  same processes. A frame is the app's last draw. A press on the line, or `enter` while it has the keys, opens the
  popup.
- **The popup** (`[surface.processes]`, place `popup`, title "Processes"): a summary
  (`Orrery uses 4% of the CPU and 1.2 GB of memory · 6 processes`), then every process grouped by parent:
  `orrery --ade` with its views (a frame's time) and its extensions' processes under it, each agent with the
  processes it started, then the agents on other machines (`on <machine>`). Columns: name, kind, PID, CPU
  (`1.3%`), memory (`346 MB`, `1.2 GB`, 1024-based), a frame (`6.0 ms`).

| Key | What it does |
|---|---|
| `↑` `↓` | move the selection (popup) |
| `enter` | open the popup (line); fold or unfold the selected group (popup; on a child, its parent's) |
| `r` | read again now (popup) |
| `esc` | close the popup (the shell's) |

A press on a group's head folds it; on another row, selects it.

- `src/model.rs`: the units, the totals, the rows from a `Processes` (grouping, order, folding) and their tests.
- `src/lib.rs`: the two views (`Line`, `Popup`) and the tests of their trees.
- `views/line`, `views/processes`: one crate per view (a crate exports one view), each a line of
  `orrery_view::export_view!`. Built to `views/line.wasm` and `views/processes.wasm`, never checked in.

```bash
cargo test                                                # the logic and the trees, natively
orrery ext dev harness/extensions/views/performance       # build both views, link; save and they reload
cargo xtask dev-extensions --shipped --no-install         # build and stage it with Orrery's own extensions
```

## Limits

- **In the desktop app** the line is a 24-point strip and the popup a table (`orrery_view::desktop()`). The table
  has no selected row: the arrow keys still move the selection, which only a fold or `enter` shows; a click works.
  Names are indented with spaces, so a group's children line up roughly in a proportional font.
- **Needs `[requires] read = ["processes"]`**: the list names every command an agent runs. Without it the line says
  `Performance: <why>. <fix>` and the popup says the same in two lines.
- **The line reads every 2 seconds** (`orrery_view::every(2)`: a `tick` event), shown or hidden: one read of the
  process list each time, a few tens of milliseconds on the node. **The popup is a snapshot** taken when it opens:
  it reads again on `r`, or on a key once 2 seconds have passed, not by itself. The view runs since the ADE
  started: it reads when the ADE says it opened (a `state` event), unless it read less than 2 seconds ago.
- **CPU is 0 on the first read**: it is measured between two reads.
- **A view has no CPU or memory of its own**, only a frame's time: a view slow outside drawing does not show.
- **Remote agents are not measured**: named with their machine, not counted in the totals or the process count.
- A process that detaches from its agent (a daemon) is not listed under it, or at all.
- Names longer than their column (26 cells, indent included) are cut with `…`; the columns count characters, so
  a wide (CJK) name misaligns.
- **80 columns and up**: the line and the table fit. Narrower, the line cuts its process count and frame time
  first, and the table's rows wrap (a view does not know its width). Under about 52 columns the memory is cut too
  (at 40: ` ◔ Performance  cpu 9% …  [details ›]`). Under 40 columns the popup does not open.
- **Without colour** nothing dims behind the popup and the button reads `[details ›]`.
- **It starts only once installed**, though it is staged with Orrery: it asks to read the process list.
- Which groups are folded lasts as long as the popup: it opens with every group open.
- Building needs the `wasm32-wasip2` target: `rustup target add wasm32-wasip2`.
