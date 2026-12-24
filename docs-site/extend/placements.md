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

## A2UI surfaces (code mode)

Instead of a fixed `surface`, an extension shows an **A2UI surface**: components from
[our catalog](catalog.md) and a data model they read by JSON Pointer
([Show things: surfaces](components.md)). It creates one with a `ui/a2ui` `createSurface`,
then sends only data with `updateDataModel`. The client binds the two and draws them. No code of
the extension runs on the host or in the client.

```json
{"jsonrpc":"2.0","id":8,"method":"ui/a2ui","params":{"version":"1.0","updateDataModel":{"surfaceId":"ci","path":"/failed","value":3}}}
```

The host sends each press that is not one of its own events as a notification:
`{"jsonrpc":"2.0","method":"ui/a2ui","params":{"version":"1.0","action":{"name":"rerun","surfaceId":"ci","sourceComponentId":"jobs","context":{"value":"e2e"}}}}`.
`context` is the action's context, resolved in the client when it was pressed; a chosen row or
item adds its key as `value`. `ui.show` also takes a whole surface (`a2ui`, a `createSurface`
body) or a declared one (`declared`, `<ext>.<id>`, with `data`).

Only committed presses reach the owner. Scroll, focus, the open tab and what is typed stay in the
client until a press reads them.

**Links open through the host.** `open` on a `Link` (`ui.intent {node, action: "open", value: <href>}`)
never reaches the owner, whoever showed the surface. The host opens it only when the `href` is one
the surface's bound tree shows (or an `openUrl` in it names), and only an `http://` or `https://`
URL or a path inside the workspace. It passes the target to the system's opener (`explorer` on
Windows, `open` on macOS, `xdg-open` elsewhere) as one argument, never through a shell, and says
what it opened in a notice.

### Limits of surfaces and data

- **A refused message keeps the last good surface.** The refusal names the JSON path, such as
  ``the surface is refused at /components/2/component: `Modal` is not in our catalog``. Nothing is
  half-applied.
- **Size:** one surface's data model is at most `limits.dataBytes` (256 KiB by default), and its
  components at most `limits.componentBytes` (64 KiB). An update that goes over is refused
  ([Config keys](../reference/config-keys.md)).
- **Rate:** updates over `limits.dataUpdatesPerSec` (10 a second by default) are coalesced: the
  last value wins at the next allowed moment. Nothing is dropped, but a fast value is drawn late.
- **No code on the host.** An expression only reads, compares and formats with the catalog's
  functions. Anything harder is computed by the extension into the data.
- The data model is one JSON object, never an array or a scalar.
- `ui/a2ui` changes only a surface the extension itself created.
- Every accepted update is session content and is written to the log. A pane that updates often grows the log.
- `onAction` handlers run in the extension's process, on the connection. A slow handler delays the
  next message: start long work without waiting for it.
- A press whose owner is gone (unloaded or crashed) is refused in the client, with the fix. Use
  `resident = true` for a surface people act on.
- **A link is refused with the fix** when it names anything else: `file:`, `javascript:`, an
  absolute path, `..`, a path that does not exist, or a symlink out of the workspace. An `open`
  whose `href` the surface does not show is refused.
- **A link opens only on the host's own screen**, the person at bare `orrery`. `orrery run -p` and
  a client attached to `orrery serve` never open anything on the serving machine: they get a
  notice naming the target instead, and the link's text form (`label (href)`) shows it too.

## The agent's route

The agent has two core tools, `ui.show` and `ui.hide`, with the same fields. Each surface is checked against its element's schema before it is shown, and a surface that fails names the path that failed.

- The tools are searchable, not declared: the model finds them with `tools.search` when it needs them, so their schema does not sit in every request ([Which tools the model sees](tool-offer.md)).

### Surfaces from the agent

The agent's `ui.show` takes a fixed `surface`, a whole A2UI surface (`a2ui`), or a surface an
extension declared (`declared`, `<ext>.<id>`) with `data`. What the search answers for `ui.show`
lists the catalog's components and props and how to compose, so the model can write a surface
without that list sitting in every prompt.

```json
{"id": "todo", "placement": "pane.right", "title": "Todo",
 "a2ui": {"surfaceId": "todo", "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json",
          "components": [{"id": "root", "component": "Text",
                          "text": {"@call": "formatString", "args": {"value": "${/left} left"}}}],
          "dataModel": {"left": 3}}}
```

- A surface the agent shows is registered as `agent#<id>`.
- Every refusal comes back as the tool's error, with the JSON path and the fix: a component not in
  the catalog, a missing child, a bad expression, a data model over `limits.dataBytes`, a declared
  surface that does not exist (naming the ones that do).

**Limits**

- The agent has no `updateDataModel`: it changes a surface by calling `ui.show` again with the same
  id. Each call is a tool call in its history, so a surface the agent updates often costs tokens
  every time.
- **A press on the agent's surface is a note, not a message.** It is added to the conversation as
  a host message the model reads on its next turn: `[ext:ui] <id>: <action> <context>`, such as
  `[ext:ui] todo: select "row-3"`. It is never written as the person's typed message, it is hidden
  from the thread, and it starts no turn. The host's own events (`state.*`, `notify`,
  `prompt.stage`) still run.
- The catalog list makes `ui.show` match many searches (`list`, `table`, `diff`), so it can take
  one of the ten places a broad `tools.search` returns.
- The agent's placements stay in its history. Each one costs input tokens on later turns.
- By default the agent may use every placement (`ui(*)`).

## Config and `/ui`

![Move a surface with slash ui](../media/ui-placements.mp4)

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
- Orrery Desktop does not draw placements beside a session.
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
- `ui/*` calls made while `ext/load` is being answered are held and drawn once the session's screen is up, in order (at most 256 wait). Their sender is answered `{}` at once, so a refusal found then (a denied rule, a bad fallback) comes back as a warning notice from that extension: a toast on a screen, a line on stderr with `orrery run -p`. Show from `ext/load` for a first draw, and expect the answer to mean "taken", not "drawn".
- **`ui/*` calls from one extension take effect in the order sent**, even when it sends the next without waiting for the answer: `ui.show` or a `createSurface` then an `updateDataModel` under the same id never races. The same holds for `state/set`, `state/get`, `tools/hide`, `tools/show`, `ext/register` and `ext/unregister`, which share that one queue. Its other calls (model calls, `session/append`, agents, timers) may run concurrently and finish in any order: await one before a call that depends on it. Calls from two extensions are never ordered against each other.
- An extension with `[[provides.placements]]` starts with the session, like one that subscribes to events, so its declared surfaces are filled without waiting for a first call.
- A crash is noticed at the next heartbeat (up to 15 seconds), so `stopped` can appear late; a supervisor restart that follows at once may mean `stopped` is drawn only for a moment. `/ext restart <id>` starts it again by hand.
