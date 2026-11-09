---
title: The catalog
section: Extend
order: 17
---

# The catalog

The catalog is every component an extension or the agent can put in an A2UI surface
([Show things: surfaces](components.md), [Mods](mods.md)). It is written in A2UI's catalog
format, its id is `https://getorrery.dev/a2ui/catalog/v1.json`, and the file itself is
`harness/protocol/a2ui-catalog.json` (generated from the types, published with each release). An
extension composes these components and never draws: a component the catalog lacks lives in a
person's own client, with a fallback from this catalog.

It is checked against A2UI itself: each release loads it with A2UI's own TypeScript library
(`@a2ui/web_core`, `Catalog.fromJson`) and runs every surface Orrery ships through that library's
validator. In TypeScript, use A2UI's types from `@a2ui/web_core/v1_0` (`CreateSurfaceMessage`,
`ActionMessage`, …); the Node SDK, `@getorrery/ext`, does.

A surface is a flat list of components. Each one has an `id`, its `component` name, and its props;
the one with id `root` is drawn:

```json
{ "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json", "components": [
  { "id": "root", "component": "Column", "children": ["head", "rerun"] },
  { "id": "head", "component": "Text", "text": { "@call": "formatString", "args": { "value": "${/failed} failed" } } },
  { "id": "rerun", "component": "Button", "child": "rerun_label", "action": { "event": { "name": "rerun" } } },
  { "id": "rerun_label", "component": "Text", "text": "Rerun" } ] }
```

Every component may also carry:

| Prop | Meaning |
|---|---|
| `id` | Unique in the surface; children name it. No `@` in it. |
| `weight` | Inside a `Row` or a `Column`: its share of the space. |
| `accessibility` · `metadata` | A2UI's. Ours rides in `metadata.extensions.dev_getorrery` (`fallback`, and on `createSurface`, `place` and `title`). |

## Values

A value is a literal, or an expression:

| Form | Meaning |
|---|---|
| `"text"`, `3`, `true` | Itself. A plain string is always literal text, `${…}` included. |
| `{"@path": "/runs/0/name"}` | The value at that JSON Pointer in the data model. Inside a template, `name` (no leading `/`) is relative to the item. |
| `{"@call": "formatString", "args": {"value": "${/failed} of ${total}"}}` | Text with values in it. `\${` is a literal `${`. |
| `{"@call": "<function>", "args": {…}}` | One of the functions below. |

Children are a list of ids, `["a", "b"]`, or one component repeated over a list in the data,
`{"componentId": "row", "path": "/feeds/prs/rows"}`. A prop that holds a list (table rows, list
items) takes a value template, `{"path": "/runs", "template": {"key": {"@path": "id"}, "cells": [ … ]}}`.

### Functions

| Function | Args | Gives |
|---|---|---|
| `formatString` | `value` | text with `${path}` placed |
| `formatNumber` | `value`, `decimals` | `1,234.5` |
| `formatBytes` · `formatDuration` · `formatPercent` · `formatRelative` · `formatDate` | `value` | `1.2 KB`, `1m 05s`, `42%`, `3m ago`, `2026-10-31 14:05` (UTC). `formatRelative` and `formatDate` take unix ms or an RFC 3339 date (`2026-11-08T18:52:56Z`, as most APIs answer). |
| `pluralize` | `count`, `zero`, `one`, `other` (`#` is the count) | `3 runs` |
| `eq` · `ne` · `gt` · `ge` · `lt` · `le` | `value`, `to` | a bool |
| `in` | `value`, `of` | a bool |
| `empty` · `not` · `required` | `value` | a bool |
| `and` · `or` | `values` | a bool |
| `if` | `cond`, `then`, `else` | one of the two |
| `regex` · `length` · `numeric` · `email` | `value`, and `pattern`, `min`, `max` | a bool |
| `openUrl` | `url` | used as an action: the host opens it, showing the real target. `url` may be bound (`{"@path": "url"}` in a list's row): the host opens only an address the surface's data holds at that path, never another |

## Actions

A `Button`'s `action`, a `List`'s `action` and a `Table`'s `rowAction` are A2UI actions:
`{"event": {"name": "rerun", "context": {"job": {"@path": "name"}}}}`. The context is read when it
is pressed, from the data model with what was typed laid over it; a chosen row or item adds its
key as `value`. The host runs its own events (`prompt.send`, `prompt.stage`, `state.set`,
`state.inc`, `state.append`, `feed.refresh`, `surface.open`, `surface.close`, `notify`; see
[Mods](mods.md#events)); any other name goes to the extension that owns the surface as a `ui/a2ui`
`action`. `{"functionCall": {"@call": "openUrl", "args": {"url": "…"}}}` opens a link.

## Layout

### `Row`, `Column`

Children left to right, or top to bottom. Props: `children`, `gap` (cells between), `wrap` (a
`Row` wraps when narrow: what keeps 40 columns readable), `maxRows`. Text form: each child's, one
per line.

### `Card`

A titled border. Props: `title`, `child` or `children`. Text form: the title, then the children's.

### `Tabs`

Props: `tabs` (`[{title, child | children, key}]`; `key` defaults to the child's id), `selected`.
The selected tab is each client's own, never sent. Keys: ← → switch tabs.

### `Collapsible`

Props: `title`, `open`, `child` or `children`. Keys: Enter or Space toggles, locally.

### `Divider`

Prop: `label`. Text form: `---`, or `--- <label> ---`.

### `Show`

Props: `when` (a condition) and `child` (an id). Draws its child only while `when` holds; a hidden
child takes no space, no keys, is left out of the text form, and its inputs keep their values.

## Text

| Component | Props | Text form |
|---|---|---|
| `Text` | `text`, `style` (`plain`, `muted`, `emphasis`, `code`, `error`, `success`, `warning`), `spans` (`[{text, style}]`), `variant` (`h1`–`h3` draw a heading, `caption` is muted) | the text |
| `Heading` | `text`, `level` (1–3) | the text |
| `Link` | `label`, `href` (or A2UI's `text` and `url`) | `label (href)`; Enter opens it through the host |
| `Badge` | `text`, `tone` (`neutral`, `info`, `success`, `warning`, `error`) | `[text]` |
| `Callout` | `tone` (never `neutral`), `title`, `text` | `<tone>: <text>` |
| `KeyValue` | `items` (`[{label, value}]`, strings), `empty`, `loading` | `label: value` per line |
| `Code` | `code`, `language`, `lineNumbers`, `start`, `highlight` | the code |
| `Markdown` | `text`, `complete` | the source |

## Data

| Component | Props | Keys |
|---|---|---|
| `Table` | `columns` (`["Title"]` or `[{title, align, priority}]`), `rows` (`[[cell]]` or `[{key, cells}]`, a cell a string or `{text, style}`), `rowAction`, `empty`, `loading` | ↑ ↓, Enter sends `rowAction` with the row's `key` (else its index) |
| `List` | `children` (components, drawn as a column), or `items` (`[{value, label, detail, disabled}]`) with `style` (`bullet`, `number`, `select`), `action`, `selected`; `empty`, `loading` | ↑ ↓, Enter sends `action` with the item's `value` |
| `Tree` | `nodes` (`[{label, id, expanded, children}]`), `action`, `empty`, `loading` | ↑ ↓ move, → opens, ← closes, Enter sends `action` |
| `Stream` | `channel` (which stream; A2UI keeps `id` for the component), `lines` (`[{text, level, ts}]`), `empty`, `loading` | none |
| `Chart` | `kind` (`bars`, `columns`, `stacked`, `line`, `area`, `scatter`, `sparkline`, `donut`, `gauge`), `title`, `unit`, `series`, `labels` | none |
| `Stat` | `label`, `value` (text: format a number), `change` (`+12%`, drawn with ▲ or ▼), `tone` | none |
| `Task` | `items` (`[{id, label, status}]`), `style` (`list`, `pipeline`) | none |

## Inputs

An input takes keys only while focused and gives them back on Esc. It writes what is typed or
chosen into the surface's data model, in the client, at its `value`'s `@path`; nothing leaves the
client until a button is pressed, and that button's action reads it.

| Component | Props | Text form | Keys |
|---|---|---|---|
| `Button` | `child` (an id, its text the label) or `label`, `action`, `variant` (`default`, `primary`, `borderless`, `danger`), `disabled` | `[label]` | Enter or Space presses |
| `TextField` | `label`, `value` (`{"@path": …}`), `placeholder`, `variant` (`shortText`, `longText`, `number`, `obscured`), `rows`, `validationRegexp`, `error`; a secret with `metadata.extensions.dev_getorrery.secret: true` | `label: value` (`•••` when obscured or secret) | Enter or a character types; Esc leaves typing; in a `longText`, Enter is a new line |
| `CheckBox` | `label`, `value`, `style` (`check`, `toggle`) | `[x] label` | Enter or Space toggles |
| `ChoicePicker` | `label`, `options` (`[{label, value}]`), `value` (a list), `variant` (`mutuallyExclusive`, `multipleSelection`), `style` (`select`, `radio`) | `label: chosen` | ← → cycle one; in a multiple one ← → move and Space toggles |
| `Question` | `prompt`, `choices`, `multi`, `free`, `default`, `deadline_ms` | `prompt [a, b]` | ↑ ↓, Enter answers (`answer`) |
| `Progress` | `label`, `done`, `total` (none is a spinner) | `label done/total` | none |

## Media, agent and dev

| Component | Props | Text form |
|---|---|---|
| `Image` | `mime`, `data` (base64), `alt` (required), `title`, `w`, `h` | the `alt` |
| `Raster` | `w`, `h`, `cells` (`0xRRGGBB`, row by row), `labels`, `legend`, `alt` (required) | the `alt` |
| `Files` | `files` (`[{path, status, add, del}]`), `action` (its value the path), `empty`, `loading` | `M path +3 -1` per line |
| `Diff` | `path`, `hunks` | `path (N hunks)` |
| `Command` | `line`, `output`, `exit`, `status` | `$ line`, the output, `exit N` |

## A component of your own

A name outside this catalog is drawn by a client that knows it ([Your own client](your-own-client.md)),
else by its fallback: `"metadata": {"extensions": {"dev_getorrery": {"fallback": "<id>"}}}`, the
id of a component from this catalog. One without a fallback is refused.

## Limits

- **Every refusal names the JSON path,** such as `/components/3/component: "Modal" is not in our
  catalog …`. Refused: a missing `root`, two components with one id, a child id that is not there,
  a child that names one of its parents, a malformed `@path` or `@call`, a function that is not
  ours, an unterminated `${`, an unknown component without a fallback, a heading level outside
  1–3, a neutral callout, two tabs with one key, an image or raster over its caps or without `alt`.
- **Text props take text.** A number into `Stat.value` or a `KeyValue` value is refused at its
  bound path: use `formatNumber` or `formatString`.
- **A plain string never runs.** `"${/x}"` is literal text; only `formatString` places values.
- **A2UI v1.0 only.** Another `version` is refused. A2UI's library is pre-1.0 (0.15): a new
  minor of `@getorrery/ext` may move with it. The basic catalog's id is not taken yet:
  an agent that knows only it draws nothing here.
- **Kept out on purpose:** `Modal`, `Video`, `AudioPlayer`, input capture, file pickers. `Icon`,
  `Slider` and `DateTimeInput` wait for their own decision.
- **A table row without a `key` sends its index:** chosen after the data reorders, it names the
  row now at that index. Give rows a `key`.
- A single `ChoicePicker` cycles in place with ← →: there is no open drop-down. `align: center`
  draws left in the TUI. A `Question`'s `deadline_ms` is not counted down by the client.
- **`obscured` is not a secret.** It hides what is typed on screen only: a press sends it in its context, as any
  value, and the host may run its own events with it. For a key or a token, mark the field secret (see
  [Asking for a secret](components.md#asking-for-a-secret)).
- **The host's setup flows** (a provider's key in `/providers`) still ask through their own form, not a surface.
- A `TextField`'s `validationRegexp` is shown under it as it is typed; it does not stop a press.
  The owner checks what it receives.
- Scroll, focus, the selected tab, open or closed, the cursor and what is typed stay in each client
  and are never shared between attached clients.
