# Plan 56 · Pane tabs, a footer line, a popup, and the Performance extension

**Status.** Built and proved 2026-11-24 in the terminal client (`conpty/ade.py --only places`, 22 checks). The window (`--window`) too, on an invisible desktop (`conpty/ade_window.py --popup`, 9 checks).
**Goal.** Two views in one pane are two tabs; an extension can add a line over the key bar and open a popup
over the workspace; a Rust extension shipped with Orrery shows what Orrery costs and, pressed, every process of
it grouped by parent.
**Covers.** Decision [0160](../decisions/0160-panes-hold-tabs-a-footer-and-a-popup.md), on 0091, 0142, 0143,
0146, 0157, 0158.
**Boards.** `design/ade-terminal`, section "Pane tabs, footer, popup".

The contracts are the decision's: the places (§6, §7), the keys (§2), `processes()` and its JSON (§8), the
consent (§9). A stream codes against them, not against another stream's code.

## Steps

### P1 · Core: places, consent, the node's answer, the SDKs (owner: `orrery-ext-api`, `orrery-policy`, `orrery-node`, `orrery-view`, `app-sdk-ts`)

- [x] `ViewPlace` gains `Footer` (`"footer"`) and `Popup` (`"popup"`), in `ALL` and `as_str`; the manifest tests.
- [x] `orrery_policy::view::check_processes(manifest)`: allowed when `[requires] read` holds `"processes"`; else
      `Refused` with the line to add. `"processes"` is no path: it never matches a file read.
- [x] The node answers `node.processes { app: <pid> | null }` (a request of its client, as `terminal.list`): the
      decision's `app` (the given pid plus the node), `agents` (each terminal's process with its descendants) and
      `extensions`; one `sysinfo::System` kept between calls so `cpu` is since the last call.
- [x] `orrery_view::processes() -> Outcome<Processes>` (typed) over `run("processes", &[])`; the same in the
      native test double.
- [x] `@getorrery/app`: the `Processes` types and `processes()` in `app-sdk-ts` (index, testing double).

### P2 · The shell: pane tabs, the footer rows, the popup (owner: `harness/clients/app`)

- [x] `geometry.ts`: one block per pane (its shown view) outside layout mode; `footer` blocks, one row each over
      the key bar, the body shorter by as many; a `popup` block, centred, when one is open.
- [x] `chrome.tsx`: a pane's header as tabs when it holds several; the popup's frame; no frame for a footer.
- [x] Keys `ctrl+space ]` and `[`; the keys list and the key bar; `openTab` of a `popup` surface opens it;
      `esc` and a press outside close it; the keys go to it while open.
- [x] `tui.rs`: each part's draw time kept on every frame (`Shared`); the backdrop dim in true colour while a
      popup is open; a press outside the popup closes it.
- [x] `host.rs`: `run("processes")` for a view: the consent check (P1), `node.processes` with the app's pid, the
      views' titles and frame times and the remote agents added; `ui/sdk/app.ts` `processes()`.
- [x] Tests: headless (tabs, footer rows, popup frame, keys), `wave3` where the stacking was asserted.

### P3 · The Performance extension (owner: `harness/extensions/views/performance`)

- [x] `orrery.toml`: `[surface.line] place = "footer"`, `[surface.processes] place = "popup"`, both `rust`,
      `[requires] read = ["processes"]`.
- [x] The line (decision §10) and the popup, with `@getorrery/app/ui` components by name; tests of the grouping,
      the folding, the units (`1.2 GB`, `346 MB`, `4%`), the empty and the refused states.
- [x] Staged with Orrery (`cargo xtask dev-extensions`), linked by `pnpm ade:try`.

### P4 · Proof and paper (owner: the main agent)

- [x] `conpty/ade.py`: two views in the right pane are tabs and `]` switches; the Performance line shows and its
      popup opens, lists the agent, and closes on `esc`.
- [x] Docs: `extend/views.md` (places, `processes()`), `extend/manifest` or the reference page that lists
      `place` and `[requires]`, `use/ade.md` (keys, the popup), `use/ade-extensions.md` (Performance).
- [x] Boards: the section's badge from "not built" to "built", redrawn as the app draws them. No separate no-colour and narrow boards: the section's text says what changes there (checked at 80 columns without colour).
- [x] Clip coverage (platform plan 20): a row under "Demoable, no clip yet".

## Found while proving it

- **A Rust view that read the time did not load**: std's `Instant` imports `wasi:clocks/wall-clock`, which the
  ADE did not link. It links it now, and a load failure names the missing import.
- **A footer view that is not running had nowhere to say so** (no frame): its row says why and the fix, and a
  press reloads it.
- **The popup's view runs since the start**, so "read when it opens" read at start. Opening a popup now always
  sets the view's props (empty when none): a Rust view hears `state` and reads.
- **The popup's empty rows showed the panes' edges**: the frame fills its cells with blanks.
- **The release of the press that opened the popup was dropped** (outside the popup), and the footer row stayed
  drawn as pressed: a release still reaches a footer row.
- **At 80 columns** the line was one cell too long and its label wrapped out of the row; the table's rows
  wrapped. The line's parts are one line each (the count and the frame time are what is cut), separators are two
  spaces, and the name column is 26 cells: both fit at 80.
- **A Rust view has no timer**: `orrery_view::every(seconds)` asks for a `tick` event, over `bind_key` (no new
  call across the boundary).

- **Under about 50 columns the line could not be read** (at 40: ` ◔  …1%  mem…11…  [detail…`): each of its
  texts was cut on its own. It is one paragraph of one line now, cut once at its end (the frame time, the count, then
  the memory): at 40 it reads ` ◔ Performance  cpu 9% …  [details ›]`. Two paragraphs were tried first: the
  terminal lays a paragraph out two cells wider than its text and the window does not, so the gap between them
  was right in one and wrong in the other.

- **The window** (`--window`) did not know popups: `esc` and a press outside did not close one, and the panes'
  view windows covered the frame the shell draws. The window's loop closes it as the terminal's does, raises the
  popup's view and cuts the frame's rectangle out of the views under it.
- **Views in the window drew in the system's font, with dark text** (a table's columns did not line up, values
  could not be read): only the shell had the window's text style. Every view gets it now (`rooted` in
  `sdk/ui.tsx` for a JSX view, the tree's root for a Rust view), from the `window` and `font` params the window
  gives each view's channel.

## Open

- **In the window** (`orrery --ade --window`) nothing dims behind a popup and frame times are 0. Its check
  reads the popup by UI Automation and saves a picture; nothing compares the picture, so a wrong font or colour
  there is seen only by looking at it.
- **A view's own CPU and memory** (asked for 2026-11-29: the popup's rows for views show a frame's time only).
  A view has no process, so they are measured inside the app. Native Shell measures both per `AppView` (its
  engine thread's busy time, its JS heap after an idle collection: `perf_monitor().snapshot()`), but its terminal
  backend gives them only with `set_fps_monitor(true)`, which also draws its own line over the view's top row,
  and has no hidden mode (0.6.1 and 0.7.2; the window backends have `FpsMode::Hidden`). Waits on that mode in
  Native Shell; then `views[]` of `processes()` gains `cpu` and `memory`, by a decision amending 0160 §8, and a
  Rust view's come from its own thread and store. Not done meanwhile: moving every view down a row to hide that
  line (it touches every view's layout and mouse position).
- **Under 80 columns** the popup's table rows wrap (a view does not know its width).
- **Performance is staged with Orrery but starts only once installed** (`orrery install performance`): it asks
  for `[requires]`, and a shipped extension that asks is not started without consent.
- Whether ConPTY's process id is the agent's shell or a wrapper was not looked at on other Windows versions: here
  the agent's child (`ping`) shows under it.

## Risks

- **A popup over views drawn by other apps**: the terminal client composes every app into one frame; the popup's
  block is drawn last, over them. A view that asks for a frame behind it redraws the whole screen (as today).
- **Layout mode and tabs**: a view hidden behind a tab must stay reachable to move it (§4).
- **`sysinfo` on Windows** reads every process to find children: tens of milliseconds a call. The extension asks
  every 2 seconds, never per frame.
- **The consent word `processes` under `read`** is a keyword beside `workspace`: a path named `processes` in a
  manifest would be read as the keyword. Paths there are absolute or start with `$WORKSPACE`, so none is.
