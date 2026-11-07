# 0124 · Mods: a surface is one JSON file, placed in the host's places or under its parts

**Status.** proposed · 2026-11-07 (from the user's session; accepted when the user validates [plan 50](../plans/50-a2ui-surfaces-and-mods.md))
**Date.** 2026-11-07
**Amends.** decision [0092](0092-components-are-structures-bound-to-data.md) §3 (the declared way);
decision [0088](0088-one-call-places-a-surface.md) §5 (default placements) and its open question
(changing a host element in place); decision [0087](0087-placements-panes-and-the-band.md) §1 (two
attach placements) and §4 (several surfaces in a pane become tabs); decision [0091](0091-ui-ground-rules.md) rule 4 (declared in a JSON file, not
TOML)

## Context

- The user wants what Claude Code's mods give, the Orrery way: an extension adds UI and small
  behaviour to the harness's own screen, with no drawing code, in one standard format. Generated
  apps (a sidebar of apps) are a separate topic, not settled here.
- A Claude Code mod is JavaScript running inside the terminal app. It draws in a pane and in the
  band above the prompt, and can restyle or replace each part Claude Code draws (messages, tool
  rows, the spinner, the question dialog) every time it is drawn.
- Orrery's extensions are processes in any language. Decisions 0087 and 0094 keep the host's parts
  the host's: tool cards and approvals are never replaced (invariant 12).
- Today a declared extension writes its components, placements and actions in `orrery.toml`
  (decision 0092 §3).

## Decision

1. **`orrery.toml` only points.**

   ```toml
   [surface.board]
   path = "./pr_board.json"
   ```

   Everything else about the surface is in that file.
2. **The file is our keys plus one A2UI message.**

   ```json
   {
     "place": "pane.right",
     "title": "PR board",
     "state": { "reviewed": 0 },
     "feeds": {
       "prs": {
         "http": { "url": "https://api.github.com/repos/kouji-dev/orrery/pulls" },
         "every": 120,
         "map": { "number": { "@path": "number" }, "title": { "@path": "title" } }
       }
     },
     "on": [
       { "event": "feed.updated", "cooldown": 600,
         "do": [ { "event": { "name": "notify", "context": { "text": "New pull requests." } } } ] }
     ],
     "a2ui": {
       "version": "1.0",
       "createSurface": {
         "surfaceId": "board",
         "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json",
         "components": [
           { "id": "root", "component": "List", "children": { "componentId": "row", "path": "/feeds/prs/rows" } },
           { "id": "row", "component": "Row", "children": ["title", "review"] },
           { "id": "title", "component": "Text",
             "text": { "@call": "formatString", "args": { "value": "#${number} ${title}" } } },
           { "id": "review", "component": "Button", "child": "review_label",
             "action": { "event": { "name": "prompt.send", "context": {
               "text": { "@call": "formatString", "args": { "value": "Review PR #${number}." } } } } } },
           { "id": "review_label", "component": "Text", "text": "Review" }
         ]
       }
     }
   }
   ```

   The `a2ui` value is a plain A2UI message and validates on its own. A file without `a2ui` only
   reacts (`on`). The file's JSON Schema is published beside the catalog.
3. **Places.**
   - Its own: `inline`, `pane.left`, `pane.right`, `band`, `footer` (decision 0087).
   - Attached under a host part: `after.tool` (with `match`, a tool name or glob) and
     `after.message` (under an answer). An attached surface is a template the client fills from
     that part's data at `/site`, so no extension is asked each time the part is drawn. The host
     part above it is drawn as always; nothing replaces it.
4. **Several mods in one pane become tabs.** In `pane.left` and `pane.right`, each mod is one tab,
   named after the mod; the person switches between them, and the pane reopens on the last tab used.
   Everywhere else (the band, the footer and the attach places) mods stack in install order, each
   labelled with its mod (decision 0088 §3), and the band keeps its row cap (decision 0087 §4).
5. **Data.** A surface reads:

   | Path | What |
   |---|---|
   | `/state` | Its starting values from `state`, kept per workspace by the host |
   | `/feeds/<id>` | `rows`, `count`, `status`, `error`, `at` |
   | `/settings` | The extension's keys in `[extensions.<id>]` (decision 0003) |
   | `/host` | The session, git, cost and mode |
   | `/site` | The host part an attached surface sits under |

   Credentials are never in the data.
6. **Feeds.**
   - `http`: GET; `https` to any host, `http` only to `localhost`; no private or cloud metadata
     address; no credential in the URL's user part. `every` is at least 15 seconds for a remote
     host and 3 for `localhost`. `select` is a JSON Pointer to the list, `map` gives each row's
     fields as A2UI expressions over one item, `limit` caps the rows.
   - `file`: a path or a glob in the workspace, re-read when it changes.
   - A feed runs only while a surface that reads it is shown or a rule listens to it.
   - A credential is `${/creds/<name>}` inside a feed's URL or headers, and a request that carries
     one names its host literally.
7. **Events.** A button, a rule or code sends one of these, and the host runs it:

   | Event | Context | Does |
   |---|---|---|
   | `state.set`, `state.inc`, `state.append` | `path`, and `value` or `by` | Changes `/state` |
   | `prompt.stage` | `text` | Fills the input; the person sends it |
   | `prompt.send` | `text` | Sends it, labelled as the extension's, never the person's |
   | `feed.refresh` | `id` | Fetches the feed now |
   | `surface.open`, `surface.close` | `id` | Shows or hides one of its surfaces |
   | `notify` | `text` | A notification |

   Any other event name goes to the owner as an A2UI `action`. A declared extension with no
   process that uses one is refused at load, with the fix.
8. **Rules.** `on` is a list of `{event, if, do, cooldown}`. `event` is `file.changed`,
   `feed.updated`, `turn.start`, `turn.end` or `tool.after`. `if` is an A2UI expression over
   `/event`, `/state`, `/settings` and `/host`. `do` is a list of A2UI actions from 7. A rule never
   sends a prompt (`prompt.stage` only), and never decides a tool call: allowing and refusing stay
   with `[permissions]` and code interceptors ([decision 0081](0081-interceptors-from-a-process.md)).
9. **Code drives the same surfaces.** An extension with a process sends A2UI messages for the
   surfaces it owns, its declared ones included, and gets their actions
   ([decision 0122](0122-a2ui-is-the-ui-format.md) §6). A surface belongs to its extension; no
   other extension changes it.
10. **No pages.** Nothing renders HTML or runs a page. What data and the catalog cannot do is done
    by a process extension.
11. **Reach is worked out from the files.** For `runtime = "none"`, install shows the hosts, files
    and credentials the JSON uses, and whether it sends prompts. `[requires]` is not written by
    hand.

## Consequences

- Host: the `[surface.*]` loader and the file's schema; the feed runner, the state store and the
  rule engine; the attach places and `/site`; the stack order and labels; the reach card.
  Sizes and rates are `[limits]` keys (decision 0077).
- Clients: the attach places and the labels at 80 and 40 columns and without colour, in ratatui,
  Ink and `@getorrery/chat` together.
- `design/`: boards for `after.tool`, `after.message` and a stacked band, drawn before the build.
- Examples: the ci-watch examples and their fixture move to `[surface.*]`.
- Depends on three fixes from the 2026-11-07 audit (`TODO.md`): install asking for consent (#7),
  escape codes filtered out of drawn text (#5), command rules matching `bash` (#2).
- Drawbacks:
  - JSON is less pleasant than TOML to write by hand; an agent writes it more reliably.
  - Polled feeds cost requests, and a slow host shows an old `at`.
  - `/site` becomes a contract: renaming one of its fields breaks attached surfaces.
  - Attaching under a part does less than Claude Code's restyle or replace. That is the price of
    invariant 12.
  - State is shared by every session in a workspace.

## Open questions

- The exact fields of `/site`, settled with the mockups.
- More attach places (the empty session, the input's hint line), once the first two are in use.
- Per-session state, if a surface needs it.
- Whether a mod may ship deny or ask rules for tool calls (Empryo's guards). Not in this decision.
