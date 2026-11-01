---
title: Show things: placements
section: Extend
order: 15
---

# Show things: placements

A **placement** is where a surface goes on the screen. The person places one with config or `/ui`, an extension with `ui.show`, and the agent with the `ui.show` tool. The client in use draws it with its own elements. An extension never draws: it says what to show and where, and the client does the rest.

| Placement | Where it shows |
|---|---|
| `inline` | The thread, in order. |
| `footer` | One status segment. Only the latest text shows. |
| `band` | Rows above the input, under the dock. |
| `pane.left` · `pane.right` | A column beside the thread, from the top of the screen down to the footer. |
| `hidden` | Not drawn. It stays in the session's record. |

A manifest's default placements may name only `band`, `pane.left`, `pane.right` or `footer`.

## Show and hide

In Node, from `onLoad` (it runs once the extension is up), or from any tool:

```ts
import { defineExtension } from "@getorrery/ext";

export default defineExtension({
  onLoad: async (ctx) => {
    await ctx.ui.show({
      id: "build-times",
      placement: "pane.right",
      title: "Build times",
      surface: {
        kind: {
          t: "chart",
          kind: "columns",
          unit: "s",
          labels: ["mon", "tue", "wed"],
          series: [{ label: "build", values: [212, 198, 240] }],
        },
      },
      fallback: { kind: { t: "text", value: "build times: mon 212 s, tue 198 s, wed 240 s" } },
    });
  },
});
```

```ts
await ctx.ui.hide({ id: "build-times" });
```

The same calls in Rust are `ui_show` and `ui_hide` on the host handle, with the same fields.

On the wire, a process extension sends the requests itself. Each is a JSON-RPC request, framed with a `Content-Length` header as the host frames `ext/load`:

```json
{"jsonrpc":"2.0","id":7,"method":"ui/show","params":{"id":"ci","placement":"pane.right","title":"CI","surface":{"kind":{"t":"text","value":"3 of 5 green"}},"fallback":{"kind":{"t":"text","value":"CI: 3 of 5 green"}}}}
```

The host answers `{"jsonrpc":"2.0","id":7,"result":{}}`. `ui/hide` takes `{"id":"ci"}`.

- **`id`** names the placement. The same id replaces what was there, in place. A new `placement` moves it.
- **An owner changes only what it placed.** One extension cannot replace or hide another's surface, and the person changes anything through config or `/ui`.
- **`surface`** is `{"kind": …}`, where `kind` is one of the [surface kinds](#surface-kinds).
- **`title`** is the label drawn above it.
- Every placed surface is labelled with its owner: `ext:<id>`, `agent` or `config`.

## Fallback

A client that cannot draw a surface natively uses, in order:

1. the **fallback** its sender gave, if any;
2. otherwise the **text form**, which is the same in every client.

`fallback` is optional. When you give one, it is a surface too, and it may use core kinds only (`text`, `markdown`, `table`, `tree`, `diff`, `progress`, `stream`, `task`, `question`, `form`, `stack`, `chart`, `raster`, `image`). A fallback that uses another kind is refused, and the refusal names the kind. In a tool, build it with `ctx.ui.text`, `ctx.ui.markdown` or `ctx.ui.table`. In `onLoad`, which has no such helpers, write the object as above.

The text form is not stored. It is worked out from the surface:

| Kind | Text form |
|---|---|
| `chart` | Its values. |
| `raster`, `image` | Its `alt`. |
| Core kinds | The same text `orrery run --json` gives them. |
| Any other kind | Its props, one `key value` line each. |

`orrery run -p` prints nothing for a placement. `orrery run -p --json` emits `CUSTOM orrery.placed {id, placement, owner, surface, text}` when one is shown and `CUSTOM orrery.unplaced {id, owner}` when it goes.

## The agent's route

The agent has two core tools, `ui.show` and `ui.hide`, with the same fields. Each surface is checked against its element's schema before it is shown, and a surface that fails names the path that failed.

- The tools are searchable, not declared: the model finds them with `tools.search` when it needs them, so their schema does not sit in every request ([Which tools the model sees](tool-offer.md)).
- The agent's placements stay in its history. Each one costs input tokens on later turns.
- By default the agent may use every placement (`ui(*)`).

## Config and `/ui`

A placement can be written in config, so it is there from the next session on:

```toml
[ui.placements."build-times"]
placement = "pane.left"
```

`orrery config set 'ui.placements."build-times".placement' pane.left` writes the same key. In the TUI, `/ui` lists what is placed now, with its id, placement, owner and state. `/ui move <id> <placement>`, `/ui hide <id>` and `/ui save <id>` write the key for you ([CLI reference](../reference/cli.md#slash-commands)). Config keys are listed in [Config keys](../reference/config-keys.md#ui).

A config key moves a surface that exists. It does not create one: the owner still provides the content.

## Permissions

`ui(<placement>)` rules decide where an agent or an extension may place a surface:

```toml
[permissions."ext:build-times"]
deny = ["ui(pane.right)"]
```

A `deny` names the rule in its refusal, and the fix is in the same message. With no rule, a placement is allowed. See [Permissions and consent](../use/permissions.md).

## Default placements and resident

An extension can declare the surfaces it will fill, so they are drawn at once, in their loading state, before the extension is up:

```toml
[extension]
api      = "orrery-ext/1"
name     = "build-times"
version  = "0.1.0"
runtime  = "node"
resident = true

[[provides.placements]]
id        = "build-times"
placement = "pane.right"
title     = "Build times"
```

- The extension fills each one after `ext/load`, with the same `id`.
- `resident = true` keeps its process for the whole session ([Manifest reference](manifest.md#extension)).

## Surface kinds

A surface is `{"kind": {"t": "<kind>", …}}`. The older core kinds are `text`, `table`, `tree`, `diff`, `progress`, `stream`, `task`, `question`, `form`, `stack` and `markdown`; `ctx.ui.text`, `.table` and `.markdown` build three of them. Three kinds were added for placements:

| Kind | Fields |
|---|---|
| `chart` | `kind`, `title?`, `unit?`, `series: [{label, values}]`, `labels?`. `kind` is one of the chart kinds below. |
| `raster` | `w`, `h`, `cells`, `labels?`, `legend?`, `alt`. `cells` holds `w × h` colours, row by row, each packed `0xRRGGBB`. `labels` is `{rows, cols}`; `legend` is `[{colour, label}]`. |
| `image` | `mime`, `data`, `alt`, `title?`, `w?`, `h?`. `data` is base64, inline. Never a path. |

Chart kinds: `bars`, `columns`, `stacked`, `line`, `area`, `scatter`, `sparkline`, `donut` and `gauge`.

- `scatter` reads `values` as x, y pairs.
- `gauge` takes `values: [value, max]`. `max` defaults to 100.
- `stacked` draws absolute values only.

## Limits

**What is drawn**

- One client draws the screen. A placement is drawn by the client in use, with that client's own elements. An extension is never a second client.
- A third-party client that has not added panes and the band shows no panes and no band. Its manifest stays valid, so nothing refuses it, and its author learns it from the conformance fixtures.
- The ADE does not draw placements yet.
- A pane can look like something it is not. The owner label always shows, and `input`, `consent` and `trust` cannot be imitated in place.
- A raster is capped at 64 × 32 cells, and it is coarse in a terminal.
- An image shows only where the terminal has a graphics protocol: PNG on Kitty, any format on iTerm2. Elsewhere, such as over SSH or in tmux without passthrough, it shows its `alt`. An image is at most 5 MB once decoded.
- Narrow screens: a pane is 25% of the width. It folds into one band row when that would be under 18 columns, or when the thread would be under 40. The band shows at most 3 rows, then `+N more`.
- Colour is never the only signal. Bars, glyphs, patterns and labels carry the meaning.

**What it costs**

- A resident extension keeps one process for the whole session. An idle process costs about 1.4 MB in Rust, 7.4 MB in Python, 11.9 MB in Go and 15.5 MB in Node.
- A non-resident extension parks after a quiet spell, and its placements stop changing without a sign. A crash shows `stopped` (dimmed, with the fix the screen names: `/ext restart <id>`).
- A placement the agent makes costs input tokens on every later turn, because it stays in history. Keep surfaces small.
- A placement an extension makes is not in the model's context. The model reads a tool's `value`, not a surface.

**What it refuses**

- `ask` rules on `ui(<placement>)` are refused when the call is made: a placement cannot wait for an answer. Use `allow` or `deny`.
- `input`, `consent` and `trust` are the host's alone. Showing under one of those ids is refused.
- A surface that fails its element's schema is refused, naming the path.
- A fallback that uses a non-core kind is refused, naming the kind.
- A manifest may not declare `inline` or `hidden` as a default placement.
- A placement that a rule denies is refused, naming the rule.

**Lifetime**

- A runtime placement is session content. It is recorded in the session, drawn again on resume, and goes with the session. `/ui save` keeps where a surface is, not what it shows.
- Unloading or uninstalling an extension removes the surfaces it placed.
- A placed surface is not sealed when its turn ends. Its owner may replace it, by id, for as long as the session lives.
- Dismissing a surface (Esc, `x` or Delete while it has focus, in the TUI; `F6` moves focus in) hides it for this client, for this session only. Another attached client still draws it, and the host has no record of the dismissal yet.

**Before you rely on it**

- Config moves a placement only for an id something has placed. An id nothing has placed does nothing, and says nothing.
- The `renderers` key in a manifest does nothing. An extension never draws: give an element a fallback instead ([Manifest reference](manifest.md#provides)).
- `ui/*` calls made while `ext/load` is being answered are held and drawn once the session's screen is up, in order (at most 256 wait). Their sender is answered `{}` at once, so a refusal found then (a denied rule, a bad fallback) reaches only the log. Show from `ext/load` for a first draw, and expect the answer to mean "taken", not "drawn".
- An extension with `[[provides.placements]]` starts with the session, like one that subscribes to events, so its declared surfaces are filled without waiting for a first call.
- A crash is noticed at the next heartbeat (up to 15 seconds), so `stopped` can appear late; a supervisor restart that follows at once may mean `stopped` is drawn only for a moment. `/ext restart <id>` starts it again by hand.
