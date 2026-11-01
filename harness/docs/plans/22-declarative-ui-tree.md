# 22 · The declarative UI tree — the host declares, every client renders

**Goal.** The harness speaks to clients only through AG-UI, and it declares
the **whole** UI — layout, banner, thread, input, footer and status — as one
document of nodes, kept in sync with every registered client by
`STATE_SNAPSHOT` + `STATE_DELTA` under `/ui`. Clients draw it, and every
interaction comes back as an intent to a node. The ratatui client becomes a
fullscreen renderer with a virtualized thread. Ink and json render the same
document, and conformance enforces all of it. Decision
[0002](../decisions/0002-declarative-ui-tree.md).

**Covers.** `architecture.md` §5.6 (AG-UI state), §6.2–§6.4 and §6.7, as
amended by decision 0002.

**Amended by [0004](../decisions/0004-prompt-dock-and-caret.md).** The layout
gains a Tier 1 `dock` between the thread and the input — `layout(fullscreen) →
banner, thread, dock, input, footer` — where a flow's active question, form or
list waits under its title, instead of in the thread; answered, it closes into
one `✓` line in the thread. `Input` gains `label` and `hint`, and every client
shows a caret. Built in plan 23, step 4; conformance fixture `ui-dock`.

**Amended by [0007](../decisions/0007-design-elements-are-the-contract.md).**
The clients no longer draw nodes with widgets of their own: every region is
one of the design's elements from `orrery-cells` / `@getorrery/cells`, checked
cell by cell against goldens from the design. The layout gains an `overlay`
region (`banner, thread, overlay, dock, input, footer`), and a design element
travels as `Element { el, props }`. See [`plans/26`](26-design-elements.md).

**Crates.** `orrery-proto` (`ui` module), `orrery-agui` (snapshot and pointers),
`orrery-client` (store), `orrery-cli` (the `View`), `clients/ratatui`,
`clients/json`, `clients/sdk-ts`, `clients/ink`, `clients/conformance`.

---

## Impact check (CLAUDE.md "Docs before features")

| Touches | Holds? |
|---|---|
| Invariant 2 — clients send intents, kernel pushes, clients render | **Strengthened**: now true for chrome too |
| Invariant 4 — core names capabilities, not implementations | Holds: the node vocabulary is generic (no vendor, no client names) |
| Invariant 9 — rendering never applies backpressure | Holds: deltas are coalesced as today; a slow client only lags its own view |
| Invariant 10 — extension API stability | Holds: additive; `SurfaceEmit` still emits Tier 2 only |
| §6.2 "compose rather than extend" | **Amended** by 0002 for the core vocabulary; unchanged for extensions |
| §6.4 hybrid inline | **Superseded** by 0002: fullscreen first |
| Consent minted by the policy engine only | Holds: Tier 1, host-only |

**UX check.** The first frame is the banner and the input, never a blank
screen. The agent's state is always visible while something runs. Scroll
position is kept when content arrives, unless following the bottom. Nothing
redraws that did not change, so there is no flicker. The layout works at 80
and at 40 columns, and without colour (words in place of marks).

**DX check.** A node is `{ id, type, props, children }`. The types are in
`@getorrery/protocol`, so a client author has the schema. Each type has a
conformance fixture that is the executable spec. An unknown type is a loud
error in debug and a fallback in release.

## Architecture

### The document (`orrery-proto::ui`)

```rust
// At /ui. Flat: children are ids, so a patch never depends on sibling indices.
pub struct UiDoc { pub root: NodeId, pub nodes: BTreeMap<NodeId, Node> }
pub struct Node { #[serde(flatten)] pub kind: NodeKind, pub children: Vec<NodeId> }

#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeKind {
    // Tier 1 — host only
    Layout  { mode: LayoutMode },                               // Fullscreen
    Banner  { name: String, version: String, logo: Option<String>,
              workspace: String, trusted: bool, model: Option<String> },
    Thread  {},                        // children: host notices; the turns are the store's
    Input   { placeholder: String, mode: InputMode,             // Prompt | Secret | Answer | Disabled
              commands: Vec<CommandSpec> },
    Footer  {},
    Status  { state: AgentState, title: String, detail: Option<String>, since_ms: u64 },
    // Tier 2 — anyone
    Surface { surface: Surface },                // today's library, unchanged
    List    { items: Vec<ListItem>, selected: Option<String>, action: Option<ActionId> },
    Button  { label: String, action: ActionId },
    Command { line: String, output: String, exit: Option<i32>, status: Status },
    Collapsible { title: String, open: bool },
}
pub enum AgentState { Idle, Loading, Thinking, Executing, Waiting, Done, Error }
```

- **Pointers.** `/ui/root`, `/ui/nodes/<id>`, `/ui/nodes/<id>/<field>`. Adding
  a node is two ops (add the node, add its id to the parent's `children`);
  removing one is the reverse. A client never needs positions.
- **Actions.** `Intent { node: NodeId, action: ActionId, value: Value }` on the
  existing intent frame. Today's `{surface, value}` stays valid, since a
  surface is a node.
- **Thread items are the turns** (decision 0002 §3). The `thread` node's own
  children are host notices only. A client renders `store.turns()` inside it,
  in order, with the per-turn `message` metadata the host keeps in
  `/ui/turns/<runId>` (role, echo, state, outcome).

### Host (`orrery-cli`)

- **`View`** owns the `UiDoc` and turns every mutation into the minimal JSON
  Patch.
  - It is published through the `Hub` like any event, so replay and seq
    stay free.
  - On attach and re-attach it sends a `STATE_SNAPSHOT` of `/ui`.
- It builds `layout(fullscreen) → banner, thread, input, footer(status)` at
  session start, **before** onboarding.
- `Status` moves from `clients/ratatui/src/app.rs::status()` to the host. The
  `Publisher` already sees every transition (turn start, tool start, consent,
  question, settle).
- The banner node replaces the `orrery.banner` custom. The `orrery.session`
  custom becomes a patch to `banner.model` and `input.commands`.
- The trust prompt and flow questions go into the thread as a host notice
  holding a Tier 2 `question`, as today, but reaching every client, not only
  the linked one.

### Clients

- **`orrery-client` store.** It keeps `ui: UiDoc` beside the turns. `/ui`
  patches apply session-wide, whether or not a run is live. New changes:
  `StoreChange::UiChanged { node }`. `sdk-ts` mirrors this.
- **ratatui**
  - Terminal: alternate screen plus mouse capture.
  - Layout manager `Fullscreen`: banner (fixed height), thread (the rest),
    input (at the foot of the thread), footer (1 row).
  - **Virtualized thread:**
    - measure items lazily and cache heights by `(item, width, rev)`;
    - render the window of about 50 items around the viewport, plus overscan,
      and keep top padding for the items above it;
    - stick to the bottom while following, and hold position when scrolled
      up (show "↓ N new");
    - keys PgUp, PgDn, Home, End, and the wheel.
  - Drawing only changed cells (ratatui's diff) means no flicker.
  - Removed: the `Viewport::Inline`, `insert_before` scrollback, client
    status, and the intro-banner hold.
- **json:** passes `/ui` through as frames, with a `--ui-tree` dump for
  debugging.
- **Ink:** a fullscreen layout, the same Tier 1 nodes, and a command path
  through `Outgoing::Command`.

## Tasks

The first step of every task writes a failing test.

1. **Proto.** `orrery-proto/src/ui.rs`, the types above, and `NodeKind::validate`
   (Tier 1 only from the host, ids unique). `cargo xtask typegen` then
   regenerates `protocol/`.
2. **AG-UI.** `map.rs`: `UI_ROOT`, node pointers. `encode.rs`: a `UiPatch` →
   `STATE_DELTA`, and `UiDoc` → `STATE_SNAPSHOT`.
3. **Store.** `store.rs`: a `ui` field, `/ui` snapshot and delta handling, and
   `UiChanged`. `sdk-ts/src/store.ts` gets the same.
4. **Conformance.** Fixtures:
   - `ui-snapshot.jsonl`
   - `ui-delta.jsonl`
   - `ui-reattach.jsonl`
   - `ui-status-states.jsonl` (all seven states)
   - `ui-tier2-kinds.jsonl` (list, button, command, collapsible)
   - `ui-intent.jsonl`

   Then bump `SCENARIO_COUNT` in Rust and TS.
5. **Host `View`.**
   - `orrery-cli/src/view.rs`.
   - Wire the `Publisher`, flows and banner into it.
   - Send the snapshot on attach.
   - Remove `orrery.banner` and `orrery.session`.
6. **ratatui fullscreen.**
   - `terminal.rs`: alt screen and mouse.
   - `layout.rs`: the Fullscreen manager.
   - `thread.rs`: the virtualized list.
   - `widgets/` for the Tier 1 and new Tier 2 nodes.
   - Delete the inline, scrollback and client-status code.
7. **json and Ink.** Parity with the fixtures; Ink gets its command path.
8. **Docs.**
   - `running-locally.md` §6.
   - Plan 09b notes.
   - `vision.md` §2 UI row.

## Done when

- Bare `orrery` opens fullscreen: banner, empty thread and input, then the
  trust prompt and onboarding in the thread.
- A 500-turn session scrolls without stutter or flicker, and following the
  bottom works while streaming.
- Re-attach rebuilds the same screen from the snapshot.
- Every fixture passes in the Rust store, ratatui, json, sdk-ts and Ink.
- `no_vendor_names`, `deps-check` and clippy stay green.

## Open questions

See decision 0002: inline as a second mode, the transcript on exit, theming
Tier 1 nodes, and consent in production.
