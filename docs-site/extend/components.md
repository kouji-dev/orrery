---
title: Show things: surfaces
section: Extend
order: 16
---

# Show things: surfaces

What an extension or the agent shows is an **A2UI surface**: flat components from
[our catalog](catalog.md), each with an id, and a data model they read by JSON Pointer. The
client resolves the two and draws the result; no code of yours runs on the host or in the client.
A2UI v1.0 is an open protocol, so anything that writes A2UI writes for Orrery too.

There are two ways to make one, with the same result on screen:

| Way | You write | Data comes from | A press goes to |
|---|---|---|---|
| **A mod** | One JSON file, `[surface.<id>] path` in `orrery.toml`; no process needed | Feeds (`http`, `file`), `/state`, `/settings`, `/host` | The host's own events (`prompt.send`, `state.inc`…), or your process |
| **Code** | An extension in any language | `ui/a2ui` messages: `createSurface`, then `updateDataModel` | Your process, as a `ui/a2ui` `action` |

Mods are on their own page: [Mods](mods.md). This page is code mode, the agent's `ui.show`, and
`orrery ui preview`.

## Code mode

Send one A2UI message per call over `ui/a2ui` (`ctx.ui_a2ui` in Rust, `ctx.ui.a2ui` in Node):

```json
{ "version": "1.0", "createSurface": {
  "surfaceId": "ci",
  "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json",
  "components": [
    { "id": "root", "component": "Column", "children": ["head", "rerun"] },
    { "id": "head", "component": "Text", "text": { "@call": "formatString", "args": { "value": "${/failed} failed" } } },
    { "id": "rerun", "component": "Button", "child": "rerun_l", "action": { "event": { "name": "rerun" } } },
    { "id": "rerun_l", "component": "Text", "text": "Rerun" } ],
  "dataModel": { "failed": 1 },
  "metadata": { "extensions": { "dev_getorrery": { "place": "pane.right", "title": "CI" } } } } }
```

| Message | Does |
|---|---|
| `createSurface` | Shows it under `surfaceId`, in `place` (default `pane.right`). The same id replaces it. |
| `updateComponents` | Each component replaces the one with its id, or is added. |
| `updateDataModel` | `value` at `path` (`/` or absent: the whole model); no `value` removes it. The host sends the client the smallest patch. |
| `deleteSurface` | Takes it away. |

A press on a component whose action is not one of the host's own events comes back as a
notification, `ui/a2ui` with `{"version": "1.0", "action": {"name": "rerun", "surfaceId": "ci",
"sourceComponentId": "rerun", "timestamp": "2026-11-08T10:15:00.120Z", "context": {…}}}`, A2UI v1.0's action
message. Its context is already resolved, from the data
model with what was typed into inputs laid over it.

Both SDKs build the messages:

```js
import { a2ui } from "@getorrery/ext";
const { c, path, text, event, surface, set } = a2ui;

await ctx.ui.a2ui(surface({ id: "ci", place: "pane.right", title: "CI", data: { failed: 1 }, components: [
  c("root", "Column", { children: ["head", "rerun"] }),
  c("head", "Text", { text: text("${/failed} failed") }),
  c("rerun", "Button", { child: "rerun_l", action: event("rerun") }),
  c("rerun_l", "Text", { text: "Rerun" }),
] }));
ctx.ui.onAction("ci", (a) => { if (a.name === "rerun") ctx.ui.a2ui(set("ci", "/failed", 0)); });
```

```rust
use orrery_ext_sdk::catalog::{Surface, c, path, set, text};

let msg = Surface::new("ci")
    .title("CI")
    .data(serde_json::json!({ "failed": 1 }))
    .component(c("root", "Column").children(["head", "rerun"]))
    .component(c("head", "Text").prop("text", text("${/failed} failed")))
    .component(c("rerun", "Button").child("rerun_l").event("rerun", serde_json::json!({})))
    .component(c("rerun_l", "Text").prop("text", "Rerun"))
    .create();
ctx.ui_a2ui(msg).await?;
orrery_ext_sdk::on_action(std::sync::Arc::new(|a| eprintln!("pressed {}", a.name)));
```

The worked example is `harness/extensions/examples/ci-watch` (Python, raw JSON-RPC).

### Asking for a secret

An extension that needs a key or a token asks with a secret `TextField` and a `Button` whose action is
its own event; the key reaches it in that action's `context`, and nowhere else:

```json
{ "id": "key", "component": "TextField", "label": "API key", "value": { "@path": "/key" },
  "metadata": { "extensions": { "dev_getorrery": { "secret": true } } } },
{ "id": "save", "component": "Button", "child": "save_label",
  "action": { "event": { "name": "save-key", "context": { "key": { "@path": "/key" } } } } }
```

- Every client draws it masked (a password field in the chat), and what is typed stays in that client
  until the press: never in the shared data model, never stored.
- A press on a surface holding a secret goes to its owner only: the host's own events (`prompt.*`,
  `notify`, `state.*`, `feed.refresh`, `surface.*`) are refused from it, naming why.
- Only a process extension may ask: a mod (a JSON file, no process) holding a secret field is refused
  at load, and so is the agent's `ui.show` (its presses reach the model).
- Keep what you receive in your credential store; never put it back in a surface's data.

![Preview a surface without a session](../media/ui-preview.mp4)

**Limits:** the key crosses the attach connection inside the press, as a typed message does, so it is as
protected as that connection; a secret typed in one attached client is not
in another; and the host's own setup flows still use their form (decision 0127's open question).

### The agent's `ui.show`

The model shows a surface with the core tool `ui.show` (searchable, never declared): a whole
surface, `{"id": "todo", "placement": "pane.right", "a2ui": { createSurface's body }}`, or a
surface an extension declared, `{"id": "board", "placement": "pane.right", "declared":
"pr-board.board", "data": {…}}`. A press on the agent's surface is a note for its next turn,
never an event and never the person's words.

## Preview a surface

`orrery ui preview` draws a surface without a session, as the TUI draws it, and prints it. A mod
file is checked the way the host loads it, and its reach card goes to stderr.

```sh
orrery ui preview ./pr_board.json --data preview.json          # a mod file
orrery ui preview ./surface.json --data model.json             # a createSurface, or {catalogId, components}
orrery ui preview ./orrery.toml --name board --width 40        # a [surface.<id>] of a manifest
orrery ui preview pr-board.board --mono                        # an installed extension's
orrery ui preview ./pr_board.json --data preview.json --fixture catalog-board.jsonl
```

- **A mistake exits 2 with the fix,** naming the JSON path: an unknown component, a missing
  child, a bad expression, a refused feed, a rule that sends a prompt.
- **A path that resolves to nothing** is a warning on stderr and the command exits 0: it draws
  empty, as in a session.
- **`--data`** is laid over the starting data model (a mod's `state`, empty `feeds`, `settings`,
  `host`): give `feeds.<id>.rows` or `site` to see a fed or attached surface.
- **`--fixture <file>`** also writes a conformance scenario; **`--now <ms>`** fixes "now" for
  `formatRelative` and `formatDate`.

### Limits of preview

- **Feeds are not fetched** and files are not read: the rows are what `--data` gives.
- **The size limits are not checked** (`limits.componentBytes`, `limits.dataBytes`).
- **Colour is the 16-colour palette,** not the TUI's themes; `--mono` draws each glyph with its word.
- **Nothing is focused or interactive.** The dangling-path warning reads absolute paths only.
- `--width` is 20 to 500 columns.

## Limits

- **One owner per surface.** An extension changes only the surfaces it created; another's id is
  refused (`no surface of yours is shown under …`).
- **A refused message keeps the last good surface drawn** and names the JSON path: a component
  not in the catalog, a child that is not there, a data model the surface cannot bind (a number
  into a text prop: format it).
- **A2UI messages only arrive from code over `ui/a2ui`.** An `action` sent by an extension is
  refused: actions come from the client.
- **Size:** at most 10 000 bound nodes, 64 levels deep, components under `limits.componentBytes`,
  a data model under `limits.dataBytes`; updates over `limits.dataUpdatesPerSec` coalesce, the
  last one wins ([Config keys](../reference/config-keys.md)).
- **Every accepted update is written to the session log,** with the surface's components, so a
  big surface updated often grows it. A resumed session draws the last one.
- **No colour, 40 columns, `--json`:** the surface's text form is what `orrery run -p --json`,
  `session/read` and a client that does not bind show. A narrow screen reflows `Row`s with `wrap`
  and drops low-`priority` table columns.
- **In AG-UI state the surface is two halves,** its components under `/ui/components/<owner>#<id>`
  and its data model under `/data/<owner>/<id>`, rather than one object at
  `/ui/surfaces/<owner>.<id>`.
- **`orrery-ext/1` keys are refused** with their replacement: `ui.show` with `component` or
  `structure`, `ui/data`, `ui/event`, `[[provides.components]]`, `[provides.actions]`
  ([Manifest](manifest.md)).
- **`ui.show` with a fixed `surface` still works** for now: the surface library predates A2UI and
  is moved over separately.
