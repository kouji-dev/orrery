# Client conformance fixtures

Renderer tests are **data first, pixels second**. Every client — `orrery-client`, `sdk-ts`,
ratatui, Ink, json — replays these fixtures and asserts the same `SurfaceStore` state.

[`../../docs/plans/08-protocol-transport.md`](../../docs/plans/08-protocol-transport.md)
task 1 writes the fixtures. This file fixes their format so it cannot drift. They are the
contract between five implementations, which is why they came before any of them.

## Format

One JSONL file per scenario, `<scenario>.jsonl`, in this directory. Each line is one of:

| Line | Meaning |
|---|---|
| `{"ev": <frame>}` | An AG-UI event, with its `seq`. Apply it. |
| `{"expect": <state>}` | The **complete** `SurfaceStore` state after every `ev` so far. |
| `# …` | A comment. Ignored. |
| *(blank)* | Ignored. |

A client passes a scenario when, after each `expect` line, its store serialises to exactly
that state. Every line is parsed when the file is loaded, not when it is reached — a typo
is a load error naming the line, never a surprise in the middle of somebody else's test.

### `ev` — the frame

An AG-UI event exactly as [`orrery-agui`](../../core/crates/orrery-agui) encodes it:
internally tagged on `type` with `SCREAMING_SNAKE_CASE` names and camelCase fields, plus
one field of ours flattened alongside:

```json
{"seq":3,"type":"TEXT_MESSAGE_CONTENT","messageId":"msg-1","delta":"The workspace has "}
```

`seq` is assigned once, per session, at the differ's output — never per connection — so it
is on the frame rather than implied by the order a socket happened to deliver things in. A
client detects a lost frame by arithmetic.

**Unknown events must be ignored, not rejected.** A scenario may carry an event `type` or a
`Custom` `name` this client has never heard of; it still consumes its sequence number.

### `expect` — the state

```json
{
  "last_seq": 6,
  "live": null,
  "gaps": [],
  "turns": [
    {
      "id": "turn-1",
      "settled": true,
      "cancelled": false,
      "error": null,
      "surfaces": [{"id": "msg-1", "status": "done", "kind": {"t": "markdown", "value": "…", "complete": true}}],
      "prompts": []
    }
  ]
}
```

- `live` — the turn the live region shows, or `null` when nothing is in flight.
- `gaps` — every `{expected, got}` the store has detected. A renderer's cue to re-attach.
- `turns` — in arrival order. `surfaces` are in insertion order, not sorted: a table that
  arrived before a diff is drawn before it.
- `kind` is [`SurfaceKind`](../../core/crates/orrery-proto/src/surface.rs), verbatim.
- Ids are opaque strings. They are stable and readable rather than generated, so the file
  is diffable; nothing may parse them.

## The set is exact, and `streams/` is not part of it

Every client asserts the **same** count, from one named constant per language —
`orrery_client::conformance::SCENARIO_COUNT` and `@getorrery/client`'s
`conformance.SCENARIO_COUNT`, both currently **47**. It is an equality, not a floor.
Floors were how this drifted: ratatui asked for at least 16 and Ink for at least 10, so
deleting six fixtures would have turned one suite red and left the other quiet. Adding a
scenario means adding a row below and bumping both constants in the same commit; the set is
a contract, not a directory listing.

**`streams/` is deliberately not run by the renderers, and its absence is not a gap.** The
six files under [`streams/`](streams/README.md) are `ModelEvent` scripts crossing the
*provider* boundary, replayed by `orrery-ext-provider-fixture` to drive a whole turn
end-to-end. The files here are AG-UI event scripts crossing the *client* boundary, replayed
against a `SurfaceStore`. Different format, different boundary, different assertions — a
renderer has nothing to do with a `ModelEvent`. `load_all` / `loadAll` therefore read this
directory only and never recurse, which is why the count above is 17 and not 23.

The two sets stay related in the way that matters: every scenario below names the stream it
is derivable from, so the same turn can be driven through the fixture provider or replayed
as events alone.

## The scenarios

Each is derivable from one of [plan 03's six provider streams](streams/README.md), so the
same turn can be driven end-to-end through `orrery-ext-provider-fixture` or replayed as
events alone.

| Scenario | Derived from | What it pins |
|---|---|---|
| `text-only` | `text-turn` | The baseline: a turn that is one assistant message. |
| `tool-call` | `tool-call` | Arguments split mid-token become one code child; the result a second. |
| `tool-args-interleaved` | `tool-call` | Two calls open at once: each input rebuilds from its own `toolCallId`. |
| `streaming-markdown` | `text-turn` | A half-open code fence stays `complete: false`. Also the unknown-event rule. |
| `consent-prompt` | `tool-call-consent` | Consent rides `Custom`, and the answer comes back the same way. |
| `question-surface` | `text-turn` | A `replace` at `/surfaces/<id>` creates as well as swaps. |
| `table-then-resort` | `tool-call` | The cost guard: a re-sort is one op on `/kind/rows`. |
| `seq-gap` | `text-turn` | A lost frame is detected by arithmetic and the event is still applied. |
| `reattach-since` | `text-turn` | Replay picks up mid-turn, into the `(detached)` placeholder turn. |
| `cancel-midturn` | `never-ends` | A stopped turn closes its message as `cancelled`, never as `done`. |
| `custom-with-fallback` | `tool-call` | Payload and fallback are kept side by side; the store picks neither. |
| `tree-surface` | `tool-call` | Opening one node is one op at that node's `expanded`. |
| `diff-surface` | `tool-call` | A second hunk is one op on `/kind/hunks`; the first is not re-sent. |
| `progress-surface` | `never-ends` | A tick is one op on `/kind/done`, never a new surface. |
| `stream-surface` | `tool-call` | A channel is named, opens `running` and is closed by the turn. |
| `task-surface` | `tool-call` | Ticking an item is one op; adding one is an op on the array. |
| `form-surface` | `tool-call` | All five field kinds, and the sequential-prompt degradation rule. |
| `ui-dock` | — (decision 0004) | The layout's `dock`; the input's `label` and `hint` come and go with a flow's question. |
| `ui-element` | — (decision 0007) | A design element on the wire: a picker in the `overlay` region and out again; the footer's, the status's and a turn's facts; an element left in the thread. |
| `reasoning-folded` | — (decision 0005) | Reasoning is the turn's, held apart from its surfaces; the time a tool took between two blocks is not counted as thinking. |
| `ui-agent-block` | `tool-call` (decision 0025) | A surface id is one block: a later publish of the id replaces it in place — within its turn, from a later turn, and folded into a call whose result carries the id. |
| `ui-tasks` | — (decision 0027) | The background tasks: the footer's `tasks` count (absent at 0) and the `/tasks` list in the dock — rows with kind, label, state, age and port, a stop changing one row's state and the count. Replaces `ui-agents` and `ui-agents-closing` (the subagents panel, L2·14, removed). |
| `ui-task-indicator` | — (decision 0031) | The task indicator by kind: the footer's `agents` (attached included) and `tasks` (processes), each absent at 0, drawn `2 agents · 1 background task` / `2a · 1bg`; the list's rows carry `agent` and `attached`, so Enter on a row sends `ui.intent {node: "tasks", action: "view.switch", value: {agent, task}}`. Focus (thread → input → indicator) is the client's. |
| `ui-agent-view` | — (decision 0031 §4–§5) | A view per agent: `view.switch` puts the host's `agentview` element in the `overlay`, and a client draws it over the whole thread area, main's thread covered, its header (`dir-finder-1 · running · 12s · 1 turn`) pinned. The props are the agent's thread from its start — brief, folded tool lines, what it said, a message typed into the view `sent` until its thread shows it as `user` — redrawn live by replacing the node. The input's `label` names the agent typing goes to; the footer's `views` / `view` are the switcher. |
| `ui-view-switcher-states` | — (decision 0033 §1–§2) | The switcher holds main, the agents that run and the view on screen; the footer's `view_states` names each entry's state — `running` plain, `done` green (`name ✓` in mono), `failed` red (`name ✗`: a budget stop, a kill), `stopped` dim (`name ■`) — and the open view is inverse (`›name`); under 64 columns names keep 8 characters. An agent finishing while open stays; one ending unseen leaves at once; leaving a finished agent's view drops it. The view's header takes the same state and colour. |
| `ui-consent` | `consent-prompt` (decision 0041, plan 37) | Two asks open at once — the second from a sub-agent, queued behind the first — then the first answered `allow-always` by the user and the second denied by its fallback at the deadline. The store keeps each prompt with its `deadline_ms` and how it was settled (`by: user` / `fallback`); a client draws the bar (`y` `a` `n` `d`, the countdown), `+N queued`, and on a `fallback` resolution the toast `denied — no answer in N s`. |
| `consent-cancelled` | `consent-prompt` (decision 0005 §3, 0041) | The run stopped while its prompt is open: the prompt settles `deny` `by: cancelled` (before `orrery.turn.cancelled`), so every client drops the bar at once rather than at the deadline; the running call closes `cancelled` with the turn. Chat draws `denied — the run was stopped`; no expiry toast. |
| `ui-anim` | — (decision 0043, plan 38) | An animation definition: one `CUSTOM` event `orrery.ui.anim` at `seq` 0, before the session's own frames. The store keeps it by `id` (a second one replaces it) and `seq` 0 is outside the order: the session's first frame being 7 is no gap. The definition here is a toy (`dot`); the real one is the host's `orrery`. |
| `question-foreign-requester` | `text-turn` (decision 0058 §5) | A flow's question carries `requester` (`conn`, `client`): the store keeps it beside `kind`. A client whose own connection (HelloAck `conn`, HTTP `x-orrery-conn`, `0` in-process) is another draws it read-only with the line `ink is choosing…` (≤ 40 columns) and sends no intent; the kernel refuses one `not_requester`. An overlay element's `props.requester` is read the same way. |
| `ui-changes` | — (platform plan 07) | Live file changes: `CUSTOM` `orrery.session.changes` (`changed`, `files`, `totals`). The store keeps the latest body in `changes`; `files` replaces wholesale and `clean` entries are dropped. Absent until the first event (drawn `no changes yet`), then present with no files once all is clean again (the same words). Pushed is not in the body: a client reads `pushed · PR #12` off the finished `git.push` / `git.pr` tool calls (`orrery_cells::session::git_outcome`, `@getorrery/cells` `session.gitOutcome`). Setup progress (`orrery.session.setup`) is not kept by the store; a client folds it (`session::SetupView`). |
| `ui-notify` | — (decision 0083 §2) | An extension's `ui.notify` as the host's Tier 1 toast: node `notices`, a child of the root while any is left, `{"type":"element","el":"toast","props":{"toasts":[{"id","level":"info"\|"warn"\|"error","text","source":"<ext id>"}]}}`, newest first, at most 5. Dismissed by `ui.intent {node:"notices", action:"dismiss", value:"<id>"}`; expiry is the client's. With no screen it is stderr plus `CUSTOM orrery.notice {ext, level, text}`, which the store reports and does not keep. |
| `ui-ext-status` | — (decision 0083 §3) | `ui.status`: the footer's `ext_status: [{ext, key, text}]` in first-set order, latest text only, a cleared segment gone and an empty list absent. Drawn after the host's slots, dim, `<ext> · <text>`, two spaces between; whole segments dropped from the right first when narrow. |
| `ui-ask-kinds` | `text-turn` (decision 0083 §1) | `person.ask` kinds on the question surface in the dock: `choose` (`multi` for `many`), `confirm` (prompt `question
detail`, Yes/No), `text` (`free`, the input's own `placeholder` and `multiline: true`), `form` (a titled stack holding the form surface). Each closes to one muted line. |
| `ui-ext-segment` | `text-turn` (decision 0076) | An extension's model call as AG-UI's own attribution: `SUBAGENT_STARTED {subagentRunId, name:"<ext>.model", description, parentToolCallId}`, its message's `subagentRunId`, `SUBAGENT_FINISHED`. The store keeps the message among the turn's surfaces; the client draws it nested, `<ext> · model`, never as main's or the person's. |
| `ui-placements` | — (decisions 0087, 0088) | Placed surfaces in the UI document, outside any turn: `pane.left` / `pane.right` (the layout's `left` / `right`), a band of 4 (the dock's `band`, arrival order), `footer` (an `ext_status` segment), `hidden` (no op); a move (out of one pane, to the end of the other), a replace by id (one op on the node), an unplace. Each is followed by `CUSTOM orrery.placed` (with `text`, its text form) or `orrery.unplaced`, which the store ignores. |
| `ui-placed-states` | — (decision 0089) | A placed surface's `state` in `placed`: `loading` (the host's muted `<title> · loading`, before the extension is up), then live (absent), replaced in place, then `stopped` (one op on `/ui/placed/<node>`; the content stays). |
| `fallback-order` | — (decision 0086) | What draws for an unknown custom kind, first that exists: the node's own `fallback`, the placement's `fallback`, the payload as sorted `key value` lines. |
| `chart-surface` | `tool-call` (decision 0090) | `chart`, all nine kinds; `gauge` is `series[0].values = [value, max]`, max 100 by default. Text form: the values. |
| `raster-surface` | `tool-call` (decision 0090) | `raster` with row and column names and a legend; one changed cell is one op on `/kind/cells/<i>`. Text form: `alt`. |
| `image-surface` | `tool-call` (decision 0090) | `image`, inline base64. Text form: `alt`. |
| `custom-without-fallback` | `tool-call` (decision 0086) | A custom surface with no `fallback`: a client without its renderer draws the payload as sorted `key value` lines. |

### One scenario per core surface

Every core surface has a scenario, and every renderer implements every core surface — one
that cannot is not a renderer. [Plan 09](../../docs/plans/09-surfaces.md) task 7 added the
six that were missing; plans 09b and 09c run this whole directory, so a surface with no row
here is a surface two TUIs can quietly disagree about.

| Surface | Scenario |
|---|---|
| `text` | `text-only` |
| `markdown` | `streaming-markdown` — the `complete` flag, explicitly |
| `table` | `table-then-resort` — the cost guard, explicitly |
| `tree` | `tree-surface` |
| `diff` | `diff-surface` |
| `progress` | `progress-surface` |
| `stream` | `stream-surface` |
| `task` | `task-surface` |
| `question` | `question-surface` |
| `form` | `form-surface` |
| `stack` | `tool-call` — a call and its result are children of one stack |
| `custom` | `custom-with-fallback`, `custom-without-fallback`, `fallback-order` |
| `chart` | `chart-surface` |
| `raster` | `raster-surface` |
| `image` | `image-surface` |

`table-then-resort` and `streaming-markdown` are called out because they are the two cases
renderers get wrong: the first tempts a full rebuild on every sort, and the second tempts a
markdown parser at a half-open fence.

**One known gap.** `stream-surface` cannot assert a stream's *body*:
[`SurfaceKind::Stream`](../../core/crates/orrery-proto/src/surface.rs) names a channel and
carries no text, so the store has nowhere to put the bytes. The scenario pins everything
else about a stream. Closing it means a protocol change, not a fixture.

Adding one: give it a name that says what it pins, add a row here, and make sure it is
derivable from a stream — a scenario nothing can drive end-to-end is a scenario that will
quietly stop describing the harness.

Write the `ev` lines and put `{"expect":"bless"}` where each checkpoint goes, then
`ORRERY_BLESS=1 cargo test -p orrery-client --test conformance bless_expectations` writes the
states the Rust store reaches there. Only files holding a placeholder are touched; to
re-bless a checkpoint, put the placeholder back. Read what it wrote before committing it:
blessing records what the store does, not what it should do.

Drawing snapshots (ratatui `TestBackend` + `insta`, Ink `lastFrame()`) live with each client
and are a second layer on top of this one.

## `ported/` is generated, and is not part of the set either

[`ported/`](ported) holds one file per **ported example extension** — phase 4's acceptance
criterion (plan 09, §8): three real extensions with an `orrery.toml`, loaded through
`orrery-host`, emitting real surfaces and drawing none of them.

The difference from everything above: **nobody wrote these files.** They are produced by
`cargo test -p orrery-ported`, which loads each extension, dispatches its tool, diffs what
it described and encodes the result — and which fails if the checked-in file has drifted
from what the extension now produces. `ORRERY_BLESS=1` rewrites them.

They live in a subdirectory for the same reason `streams/` does: `load_all` / `loadAll`
read this directory only, the count above is a contract, and a generated file has no place
in it. The Ink suite reads them by path
([`clients/ink/test/ported.test.tsx`](../ink/test/ported.test.tsx)), which is how a client
that cannot link Rust snapshots the same frames the Rust clients snapshot.

| File | The extension | What it exercises |
|---|---|---|
| `ported-workspace-census.jsonl` | `extensions/examples/workspace-census` | `stack` (section), `markdown`, `table`, styled `text`. |
| `ported-patch-review.jsonl` | `extensions/examples/patch-review` | `diff` and `question`, with a `default` an unattended run resolves. |
| `ported-release-train.jsonl` | `extensions/examples/release-train` | `task`, `progress`, and one `custom` surface — emitted twice, so the second is a re-emission. |

## The design goldens

[`design/`](design) is the other half of the contract (decision 0007): every
element of the TUI design (`design/source/`, frozen from the old `design/harness/`; the canvas's `H1-*`/`HS-*` artboards are the live design) in every state, at 80 and 40 columns, colour and
mono, and its nine screens, as the design's own renderer draws them.

| Path | What |
| --- | --- |
| `design/generate.mjs` | Runs the design's JS headless and writes `golden/`. |
| `anim/generate.mjs` | Derives the `orrery` animation definition the host embeds and sends from the Monogram: `ui/angular/src/lib/logo/logo-art.ts` and `ui/styles/tokens.css` (decisions 0043, 0113): the vector's whole 200 box, `pixel` (grid 20, 16 x 16) and `pixelFine` (grid 40, 32 x 32; `static`, `loading`, `error`). `--check` fails when it is out of date. |
| `design/golden/<element>.json` | Each state's rows: text, and the classes on each cell. |
| `design/props/<element>.json` | The view model that draws each state (`base` + per-state overrides). |
| `design/props/screens.json` | The nine screens as regions of elements. |
| `design/deviations.json` | Where the design's sample is wrong and a client is right, and why. |

`orrery-cells` (`cargo test -p orrery-cells --test design`) and
`@getorrery/cells` (`vitest run` in `clients/cells-ts`) draw every one and
compare cell by cell; mono compares what is painted, not class names. A
difference not listed in `deviations.json` fails, and so does a listed one
that no longer differs.
