# `@getorrery/client-ink`

The React/Ink TUI, shipped as a package (`orrery.toml`, runtime `node`, entry `dist/index.js`).
`pnpm -C harness/clients/ink run package` assembles `pkg/` and `orrery install ./harness/clients/ink/pkg` installs it;
`orrery --ui ink` then starts it, contained and holding the terminal, with `orrery-client/1` on
the channel named in `ORRERY_ENDPOINT` (`tcp://…`, proved by `ORRERY_TOKEN`). It also runs
standalone against `orrery serve` (`--endpoint http://…`).

It is an AG-UI subscriber like every other renderer, built on
[`@getorrery/client`](../sdk-ts). It gets no privileged path into the kernel: it attaches over
the transport exactly as the in-binary ratatui client does. Its only dependencies on this
repository are `@getorrery/protocol` (generated types) and `@getorrery/client` (the SDK), and
[`test/conformance.test.tsx`](test/conformance.test.tsx) fails the build if that ever stops
being true. That is the point of it: if a third party could not build this client from the
published spec, §5.6's promise would be a claim rather than a fact.

Implementation plan: [`harness/docs/plans/09c-client-ink.md`](../../docs/plans/09c-client-ink.md).

## The `ORRERY_ENDPOINT` contract

Copy this and you have written a third-party Orrery client.

| What | How |
|---|---|
| Where the kernel is | `--endpoint <url>`, else `$ORRERY_ENDPOINT`. Nothing else. |
| Which session | `--session <id>`, else `$ORRERY_SESSION`, else `default`. |
| Endpoint syntax | `http://[token@]host:port`. The token rides the authority, never a query string — a query string ends up in logs, in shell history and in `ps`. |
| Attach | `POST /control` `{"t":"session.attach","id":<uuid>,"session":<id>[,"since":<seq>]}`. |
| Subscribe | `POST /run` with an AG-UI `RunAgentInput`; the response is SSE, one `data:` line per event. |
| Resume | Every frame carries `seq`. A hole means frames were lost: re-attach with `since` = the last `seq` you actually saw. `merged_from` marks a coalesced frame and is **not** a hole. |
| Write path | `intent`, `consent.answer`, `turn.cancel` — all `POST /control`. A client never writes state: AG-UI's shared state is bidirectional, ours is not, and an edit a person makes comes back as an `intent` the kernel validates. |
| Node | 20.19 or newer (`engines`). Older Node gets a sentence, not a stack trace. |

```sh
orrery serve --listen 127.0.0.1:0          # prints an endpoint
pnpm -C harness/clients/ink start --endpoint http://127.0.0.1:PORT
```

## What it draws

One component per core surface in [`src/surfaces`](src/surfaces), each a pure function of a
`Surface`. No component holds the session: an interaction bubbles up to `<App>`, which is
the only thing that does. Settled turns go through Ink's `<Static>` — printed once into
native scrollback, never redrawn — so selection and scrolling stay the terminal's, and only
the live turn, the consent bar, the footer and the composer are redrawn. That is the same
hybrid the ratatui client gets from `insert_before`.

Adding a `SurfaceKind` to the protocol is a **compile error** here: `COMPONENTS` is a mapped
type over the union and the switch's default arm is typed `never`.

## Components (the catalog `orrery/1`)

A `component` node (plan 42, decisions 0092 and 0094) names a structure under `/ui/components`
and its data under `/data/<owner>/<id>`. [`src/catalog.ts`](src/catalog.ts) binds them with
[`@getorrery/bind`](../bind-ts) and draws all 30 rows (button, list, command, collapsible,
row/column, box, divider, tabs, heading, text spans, badge, callout, kv, link, code, markdown,
table, tree, stream, stat, files, form, textarea, question, progress, task, chart, image/raster,
diff, custom) exactly as the ratatui client does: [`test/catalog.test.tsx`](test/catalog.test.tsx) compares
every kind and state with ratatui's snapshots at 80, 40 and 40 without colour. The open tab,
open or closed, a cursor, what is typed and the focused control stay in this client; only a
committed action leaves, as `ui.intent` (a table row sends its `key`, else its index; a focused
`link` sends `open` with its href). In a pane, F6 / Shift+F6 give a component the keys: Tab /
Shift+Tab between its controls, ↑↓ or j k, ←→ or h l, Enter, Space. A `textarea`, a form's text
or number field and a free `question` type: characters are text, Enter sends (the prompt's
chord), Shift+Enter is a newline, and Esc leaves typing before it closes the pane.

Limits:

- An `image` is a picture where the terminal shows its type, as ratatui: Kitty a PNG, iTerm2
  any image, in the full screen only and while its whole box is on screen. Sixel, no colour
  and every other terminal draw its title and alt ([`src/picture.ts`](src/picture.ts)).
- A form's `pattern` is checked by `@getorrery/bind`'s `matchPattern` (Rust `regex`, as ratatui and
  the web shell): no lookaround or backreferences. One that does not compile shows its fix
  under the field and the form is not sent.
- A `stream`'s times are the local zone (`TZ`).
- The input has a caret: `←` `→` move it, `ctrl+←` `ctrl+→` move by word, `home` `end` or `ctrl+a` `ctrl+e` go to the ends, `delete` removes the character after it, and `ctrl+w` deletes the word before it.
- `/data` is folded by this client ([`src/data.ts`](src/data.ts)), not by `@getorrery/client`:
  `add`, `replace` and `remove` only.
- Keys reach a component only in a pane (the first component of the focused pane); one in the
  thread or the band draws but takes no keys.

## Your own client (the library)

The package is a library too (decision 0093): the shipped client is `createClient().run()`
([`src/bin.tsx`](src/bin.tsx)), and yours is the same plus your components, each keyed by an
element id (`<ext>.<name>`):

```tsx
import { createClient, type ComponentProps } from "@getorrery/client-ink";
import { Text } from "ink";

function Gantt({ props, width }: ComponentProps) {
  return <Text>{String(props["title"] ?? "gantt")} at {width} columns</Text>;
}

createClient({ components: { "acme.gantt": Gantt } }).run();
```

A component is an Ink/React component handed `{ props, width, kind }`. It draws every `custom`
node or surface of its kind; any other kind keeps the fallback order (the sender's fallback,
then the text form). `orrery client new --from ink <name>` scaffolds one; the guide is
`docs-site/extend/your-own-client.md`.

**Semver.** The exports of `src/index.tsx` (`createClient`, `ComponentProps`, `Client`,
`ClientOptions`) follow semver from 0.1.0: a minor release keeps a client built on them
building. Everything else here is internal.

**Limits.**

- A key that is not `<ext>.<name>`, or one already registered to another component, is
  refused (`Misconfigured`, with the fix).
- The registry is per process; components are compiled in, nothing is loaded at run time.
- In the full screen and inside a catalog component a component is drawn as plain text (its
  colours and styles dropped): it is rendered once per kind, width and props by a throwaway
  Ink instance, and the first draw shows the fallback until the screen's next tick.
- It draws only in this client: the ADE, Cloud web and the ratatui TUI draw the fallback.
- Not on npm yet: a client outside this repository links a checkout (see the scaffold's README).

`registerRenderer(kind, Component)` is the same registry without the checks (last wins).
Loading a third party's bundle at run time needs the signed registry and a `render` grant:
see [`src/registry.ts`](src/registry.ts).

## Tests

Data first, pixels second: the [`../conformance`](../conformance) fixtures — the same files
the Rust SDK replays — assert `SurfaceStore` state at every checkpoint, then
`ink-testing-library`'s `lastFrame()` snapshots the drawing, wide and narrow.

```sh
pnpm -C harness/clients/ink test
```

Nothing in the suite calls a model or opens a non-local socket. The smoke test stands a
loopback listener up in-process and replays a recorded fixture down it.
