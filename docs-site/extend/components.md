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
in another; and the host's own setup flows still use their form.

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

## In a view: `If`, `Each` and `Markdown`

A [view](views.md) (a TSX module Orrery Desktop draws) has two control components of nsh, its UI library, that it
uses **without an import**: the app's compiler provides them as globals, as nsh's own TSX does. Nothing else is
global: `Show`, `For`, `Switch` and `Match` do not exist (nsh's `Switch` is a toggle, Orrery's is `Toggle`); every
other name comes from `@getorrery/app/ui`.

| Component | Props | Use it for |
|---|---|---|
| `If` | `when`, optional `else`, one child | A part that comes and goes with a condition. |
| `Each` | `of` (an array), optional `key` (`(item) => id` or `"index"`), a child `(item, index) => …` | A list read from a signal. The child gets accessors: `item()`, `index()`. |

```tsx
import { signal, Text, View } from "@getorrery/app/ui";

export default function Todo() {
  const items = signal([{ id: "a", text: "Write the test" }, { id: "b", text: "Ship" }]);
  const done = signal(false);
  return (
    <View style={{ gap: 1 }}>
      <If when={items().length === 0} else={<Text>{`${items().length} to do`}</Text>}>
        <Text>Nothing to do.</Text>
      </If>
      <Each of={items()} key={(t) => t.id}>
        {(t, i) => <Text>{`${i() + 1}. ${t().text}`}</Text>}
      </Each>
      <Text>{done() ? "All done" : "Not yet"}</Text>
    </View>
  );
}
```

**`Each` or `.map`?** `{items().map((t) => <Row t={t} />)}` makes every row again each time the array changes:
state inside a row (a signal, a scroll, a focus, an image being read) starts over. `Each` keeps a row while its
`key` stays in the array and makes only the rows that are new. Use `Each` for any list that changes while it is
shown; `.map` is fine for a short list made once (the labels of a menu). Key by an id that lasts (`key={(t) => t.id}`);
`"index"` reuses rows by position, so a row's state moves to the next item after a removal.

**`If` or `cond ? a : b`?** Both redraw when the signal they read changes. A function child of `If`
(`{() => <Text>{problem()}</Text>}`) runs once when `when` turns true: read changing values inside JSX expressions
there, as above, never in the function body.

### A Markdown file's preview

`Markdown` from `@getorrery/app/ui` draws a whole GitHub Markdown document: headings, tables, task lists, alerts,
code blocks in cards with their language, YAML front matter as a small card; raw HTML shows as text. What it leaves to
the view is where a **relative path** points, since only the view knows the file: give it `loadImage` and, for links,
`links="report"` with `onLinkPress`.

```tsx
import { openUrl, readImage } from "@getorrery/app";
import { Markdown } from "@getorrery/app/ui";

/** Where `src`, written in Markdown file `file`, is: a URL as it is, else a path from the file's folder. */
const resolve = (src: string, file: string) => {
  if (/^(https?:|data:image\/)/i.test(src)) return { url: src };
  if (/^[a-z][a-z0-9+.-]*:/i.test(src) && !/^[a-z]:[\\/]/i.test(src)) return null; // another scheme
  const path = src.replace(/[?#].*$/, "");
  if (/^([a-z]:)?[\\/]/i.test(path)) return { path };
  const parts = file.split(/[\\/]/).slice(0, -1);
  for (const p of path.split(/[\\/]/)) p === ".." ? parts.pop() : p && p !== "." && parts.push(p);
  return { path: parts.join(file.includes("\\") ? "\\" : "/") };
};

export function Preview(p: { file: string; text: string }) {
  const images = new Map<string, Promise<string | undefined>>(); // each image read once
  const load = (src: string) => {
    if (!images.has(src)) {
      const at = resolve(src, p.file);
      images.set(src, !at ? Promise.resolve(undefined) : "url" in at ? Promise.resolve(at.url) : readImage(at.path).then((r) => (r.ok ? r.value : undefined)));
    }
    return images.get(src)!;
  };
  const onLink = (e: { url?: string }) => {
    if (/^(https?|mailto):/i.test(e.url ?? "")) void openUrl(e.url!);
  };
  return <Markdown markdown={p.text} selectable loadImage={load} links="report" onLinkPress={onLink} />;
}
```

`readImage` needs `read` in `[requires]` for the image's folder, and `openUrl` needs `ui = ["links"]`
([What a view can call](views.md#what-a-view-can-call)). The Files extension's preview adds what is its own on top
of this (an outline, comments on a block, a link to a file opening in its tab, autoscroll): none of that is needed
to show a document.

### Comments in your view

The app keeps the comments of a session; a view draws where they are ([Comments](views.md#comments)). `ThreadMark` and
`ThreadNote` take an entry of `threads.of()` as `of`:

| Part | Draws | Props |
|---|---|---|
| `ThreadMark` | The circle: the number of comments, in the colour of who began the thread, `✓` once resolved. Its tooltip says it in words | `of`, `size` (24; 17 in a list's row), `on` (ringed, its card open), `text` (stands in it in place of the count: the number of a spot on a picture), `onPress(e)` |
| `ThreadNote` | The words: who, when, the text, what is not sent yet, *says it is done* for an agent that did (`words[].done`), then **Reply** and **Resolve…**. Between lines it folds to its circle; with `onClose` it is a card 360 points wide to float beside a line | `of`, `at` (what `threads.find` answered: it says when the place moved or changed), `onOpen(at)`, `onClose` |
| `ThreadsLost` | Over the file: "2 comments cannot be found here now", how many open threads stand on no line of it. Nothing when each has its line | `of` (the file's threads), `found` (the ids `threads.find` placed), `onPress(e)`: pass it to `threads.open` with no thread, the session's list |

```tsx
import { threads } from "@getorrery/app";
import { DiffView, Text, ThreadNote, ThreadsLost, View } from "@getorrery/app/ui";

/** A file's change, a thread under its line, a + on any line. */
export function Diff(p: { file: string; old: string; now: string }) {
  const mine = () => threads.of().filter((m) => "file" in m.place && m.place.file === p.file && m.place.side !== "old");
  const spots = () =>
    mine().flatMap((m) => {
      const at = threads.find(m.place, p.now);
      return at ? [{ m, at }] : [];
    });
  const spot = (id: string) => spots().find((x) => x.m.thread === id);
  return (
    <View style={{ flexDirection: "column" }}>
      <ThreadsLost of={mine()} found={spots().map((s) => s.m.thread)} onPress={(e) => void threads.open(undefined, e)} />
      <DiffView
        oldValue={p.old}
        newValue={p.now}
        // Lines from 0 here, from 1 in a place.
        annotations={spots().map((s) => ({ id: s.m.thread, side: "new", line: s.at.lines[1] - 1 }))}
        // Called once for a thread: look it up inside the props, or an answer, Send and Resolve never show.
        renderAnnotation={(a: { id: string }) => {
          const s = spot(a.id);
          return s ? <ThreadNote of={(spot(a.id) ?? s).m} at={spot(a.id)?.at} onOpen={(at) => void threads.open(a.id, at)} /> : <View />;
        }}
        renderAddAnnotation={(r: { side: "new" | "old"; start: number; end: number }) => (
          <Text onPress={(e: any) => void threads.write(threads.place(p.file, r.side === "old" ? p.old : p.now, [r.start + 1, r.end + 1], r.side), e)}>+</Text>
        )}
      />
    </View>
  );
}
```

When the texts can change while they are read (an agent saves the file), draw `DiffStay` in place of `DiffView`. It takes
the same props and `ref`, and new texts leave the change being read at its height; `DiffView` keeps the distance from the
top, so a line added above moves it. It also fills its box when the
texts are short, so the bar for long lines is at the bottom; `DiffView` ends under its last line. An app from before it has none, so ask the kit by name:

```tsx
import * as kit from "@getorrery/app/ui";
import { DiffView } from "@getorrery/app/ui";

const Diff = (kit as { DiffStay?: typeof kit.DiffStay }).DiffStay ?? DiffView;
```

Beside them, `threadPlace(place, at?)` is a place in words (`src/cart.ts · line 40`), `whoTone(tone)` the colour of a
writer and `clockText(at, now)` the time of a comment (`14:32`, with the date when it is not today).

Limits:

- **`ThreadNote` takes no words.** **Reply** and **Resolve…** call `onOpen`: pass it to `threads.open`, and the person
  writes in the app's card.
- **Between lines it shows the five newest comments** and says how many came before; the card has them all. The text is
  Markdown: no picture, no HTML. An agent's is plain text.
- **A thread of an unchanged stretch shows only while its line does:** a diff folds those.
- **A floating `ThreadNote` stays where you put it:** place it inside your view, and take it away on `onClose`.
- **For the desktop.** A terminal draws the count in brackets and the place.
- **`ThreadsLost` counts open threads on lines only:** a resolved one, or one on the whole file, is not lost.
- **An older app's kit has none of them:** `import * as kit from "@getorrery/app/ui"` and use them only where `threads` is.
- **`DiffStay` keeps a place in one file's texts.** Make one per file, outside any expression that reads the texts, or a new
  one starts at its top. The change read is found again by its line in the old text: lines added inside it, above your
  line, still move it. New texts also drop the lines marked and unfolded, as in `DiffView`.
- **In a diff taller than its box the sideways bar is at the end of the diff,** in both: scroll down to reach it, or use shift and
  the wheel.
- **Syntax colours hold your view when lines are long:** a screen of JSON lines of 5,000 characters did for more than 8 seconds,
  a megabyte on one line for good. Give a text with a line over 2,000 characters `language=""`, no colours. With `patch` too: with no `language`, the file's name in it decides.
- **A patch that cannot be read is drawn empty,** with no error: a hunk cut short, or a `\r` alone turned into a line end.
- **A diff has no time limit and runs on your view's thread.** 1 MB of short repeated lines took a minute (measured in a debug build): with large
  texts give `patch`, git's own diff, instead of `oldValue` and `newValue`.
- **With `patch`, the line of an annotation, a press or the `+` is counted through the patch's hunks,** from 0, though the
  number drawn is the file's: turn it into the file's with each `@@` before you give it to `threads.place`.

### Limits of `If`, `Each` and `Markdown`

- **`If` and `Each` are typed by Orrery's stand-in declarations,** `types/nsh.d.ts` in the Orrery checkout; the
  npm package (`pnpm add -D @getorrery/app`) does not carry that file yet
  ([Types for the editor](first-extension.md#types-for-a-views-editor)). Without it an editor marks the two names
  unknown, and the view still loads.
- **`Each` reads `of` as a whole:** a change to one item's field is not seen unless a new array is set
  (`items.set([...items()])`) or the field is a signal of its own.
- **Keyed by `"index"`,** a removal shifts every later row's state by one.
- **`Markdown` parses the whole text on every change:** about 1 s per 256 KB in a debug build. Cut a big file
  (Files draws its first 256 KB and says so).
- **An HTML `<img>` shows as its tag's text,** not as an image (raw HTML is text); a relative image outside every
  folder in `read` is refused and shows its alt text.
- **On a terminal** `Markdown` draws nsh's own form, without the desktop's code cards, and `loadImage` is not used.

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
