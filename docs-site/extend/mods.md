---
title: Mods
section: Extend
order: 18
---

# Mods

A mod adds UI and small behaviour to Orrery's own screen with no drawing code: one JSON file,
pointed at by one line of `orrery.toml`. It shows an A2UI surface in a pane, the band, the footer
or under the host's own parts, fills it from feeds, keeps state, and reacts to the loop with
rules. An extension with no process (`runtime = "none"`) can be nothing but mods; one with a
process can have them too and drive the same surfaces from code.

```toml
[extension]
api     = "orrery-ext/2"
name    = "pr-board"
version = "0.1.0"
runtime = "none"

[surface.board]
path = "./pr_board.json"
```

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

The worked example is `harness/extensions/examples/pr-board`; a file-fed one is
`harness/extensions/examples/ci-watch-toml`. The file's JSON Schema is
`harness/protocol/a2ui-mod.schema.json`.

## Make one with the agent

Type `/mods:create`, or `/mods:create a PR board for this repo`. The agent loads the built-in `create-mod` skill and:

1. asks what the mod shows, where it goes, where its data comes from and what its buttons do;
2. sketches it at 80 columns, where it sits and what each row says, and asks you to confirm;
3. asks where to keep it: this project (`.orrery/extensions/mods/`, one `orrery.toml` holding every mod made there) or you, everywhere (drafted in `.orrery/mod-drafts/<id>/`, then `orrery install --to user`, which asks you);
4. writes the JSON, checks it with `orrery ui preview`, and tells you the paths, what it reaches and how to see it (`/extensions reload`).

A skill of your own named `create-mod` replaces Orrery's.

**Limits:** the agent can only write inside the project, so a user-wide mod keeps its draft there; each user-wide mod is its own extension; a small model may skip a step of the skill, so read the sketch before you say yes.

## The file

| Key | What |
|---|---|
| `place` | Where its surface goes (below). Default `pane.right`. |
| `title` | The label above it, its tab's name in a pane, its label in the band. |
| `match` | `after.tool` only: the tools it goes under, a name or a `*` glob (`bash` also matches `builtin.bash`). |
| `state` | `/state`'s starting values, kept per workspace. |
| `feeds` | `/feeds/<id>`, by id (below). |
| `on` | Rules (below). |
| `a2ui` | One A2UI `createSurface` message ([Show things: surfaces](components.md), [the catalog](catalog.md)). A file without one only reacts. |

## Places

| Place | Where |
|---|---|
| `inline` | In the thread, in order. |
| `pane.left`, `pane.right` | A column beside the thread. Several mods in one pane are tabs named after each one: F6 into the pane, then ← → switch (or F6 again, in the Rust TUI); in the chat, a click or ← → on the tabs. A whole pane hides for the session: `ctrl+p` in the TUI, `Right pane · 2` under the input in the ADE and Cloud web. On a phone (Cloud web), each mod is a chip above the input that opens as a sheet; attached lines draw as on a desktop. |
| `band` | Rows above the input, stacked in install order, each labelled with its mod, at most 3 rows each. |
| `footer` | One status segment. |
| `after.tool` | Under each finished tool row its `match` names, filled from that row's `/site`. The row is drawn as always. |
| `after.message` | Under each finished answer of the agent, filled from its `/site`. |

## Data

| Path | What |
|---|---|
| `/state` | Its starting `state`, then what `state.*` events made of it. Kept per workspace in the host's state folder. |
| `/feeds/<id>` | `rows`, `count`, `status` (`loading`, `ok`, `error`), `error`, `at` (unix ms). |
| `/settings` | The extension's `[extensions.<id>]` keys. |
| `/host` | `session` (`id`, `title`, `turns`, `elapsed`, `startedMs`, `tasks`), `cost` (`usd`, `tokensIn`, `tokensOut`), `git` (`branch`, `dirty`, `ahead`, `behind`; read only when the file names `/host/git`). |
| `/site` | An attached surface's host part. `after.tool`: `tool`, `status` (`ok`, `failed`), `exit` (a command's exit code: `n` when it failed as `exit-<n>`, else an `exit <n>` last line, else `0` once it succeeded), `took`, `output` (first 2000 characters). `after.message`: `text` (first 4000), `words`, `tools`, `turn`. |

Credentials are never in the data.

## Feeds

```json
"feeds": {
  "runs": { "http": { "url": "https://api.github.com/repos/o/r/actions/runs",
                      "headers": { "Authorization": "Bearer ${/creds/github}" } },
            "every": 60, "select": "/workflow_runs", "limit": 10,
            "map": { "name": { "@path": "name" }, "state": { "@path": "status" } } },
  "ci": { "file": ".ci/*.json" }
}
```

- **`http`:** a GET. `https://` to any public host, `http://` only to `localhost`. No private,
  loopback (but `localhost`), link-local or cloud metadata address, checked on every fetch; no
  credential in the URL's user part; the host written out literally. `every` at least
  `limits.feedEverySecs` (15) for a remote host, 3 for `localhost`; default 60.
- **`file`:** a path or a one-folder `*` glob in the workspace, read as the extension under your
  policy, looked at every second. A glob gives one row per file. A `.json` file is its JSON; a
  `.md` file is a note: `{file, name, text, sections}`, each `#` heading's `-` or `*` bullets as
  `{text}` rows under `sections/<heading in lower case>` (`sections/done/0/text`).
- **`newest: true`** lists the rows last first: a glob's files by name, so dated notes
  (`2026-11-08.md`) come newest first and `rows/0` is today's.
- **`select`** is a JSON Pointer to the list in what came back, **`map`** gives each row's fields
  as expressions over one item, **`limit`** caps the rows (and `limits.feedRows` caps every feed).
- **A credential** is `${/creds/<name>}` in the URL or a header: the host places the stored grant,
  or `<NAME>_API_KEY` from its environment.
- **A setting** is `${/settings/<key>}` in the URL's path or query: the extension's
  `[extensions.<id>]` key, percent-encoded except `/` (so `repo = "owner/name"` stays a path). A
  missing one is the feed's `error`, naming the key and where to add it. Never in the host.
- A feed runs only while its surface is shown or a rule listens; a failure keeps the last rows and
  says why in `error`.

## Events

A button, a rule or code sends one of these, and the host runs it:

| Event | Context | Does |
|---|---|---|
| `state.set` | `path`, `value` | Sets `/state<path>`. |
| `state.inc` | `path`, `by` (1) | Adds to it. |
| `state.append` | `path`, `value` | Appends to a list. |
| `prompt.stage` | `text` | Puts it in the person's input; they send it. |
| `prompt.send` | `text`, `inc` | Sends it to the agent, labelled as the extension's, never the person's. `inc`, a state path, counts the press there (`"inc": "/reviewed"`). Buttons only, and the extension needs `run.send` in `[requires]`: a mod file without it is refused at load, and a process's `ui.show` or `ui/a2ui` holding one is refused naming the fix. |
| `feed.refresh` | `id` | Fetches the feeds now. |
| `surface.open`, `surface.close` | `id` | Shows or hides one of its surfaces. |
| `notify` | `text` | A notification. |

Any other name goes to the extension's process as a `ui/a2ui` `action`. A mod of an extension
with no process that uses one is refused at load, with the fix.

## Rules

```json
"on": [ { "event": "turn.end", "if": { "@call": "gt", "args": { "value": { "@path": "/host/cost/usd" }, "to": 1 } },
          "cooldown": 900, "do": [ { "event": { "name": "notify", "context": { "text": "Over a dollar." } } } ] } ]
```

`event` is `file.changed` (a file a file feed reads; `/event/path`), `feed.updated` (`/event/feed`,
`count`, `added`), `turn.start`, `turn.end` or `tool.after` (`/event/tool`, `ok`). `if` is an
expression over `/event`, `/state`, `/settings` and `/host`. `do` is a list of the host's events
above. `cooldown` is seconds before it fires again. A rule never sends a prompt (`prompt.stage`
only) and never decides a tool call: allowing and refusing stay with `[permissions]` and
interceptors.

## Beside an agent in the ADE

The [ADE](../use/ade.md) (`orrery --ade`) draws a mod's surface in a block beside the agent, with
the same catalog as an Orrery tab, and runs its feeds and rules itself:

- **Where:** `pane.left` and `pane.right` are side blocks; `band`, `footer` and `inline` go
  `below`. `[layout]` in `config-ade.toml` moves or hides it by `<extension>:<surface>`
  (`pr-board:board`), as it does a view. `after.tool` and `after.message` are not drawn there.
- **Feeds go through the node** of the machine the focused agent runs on, so a mod works on
  another machine too. A `file` feed is read with the extension's `[requires] read` (write
  `read = ["$WORKSPACE/.ci/**"]`) and read again when the node says the file changed. An `http`
  feed is fetched by the node, which checks its host against `[requires] net`
  (`net = ["api.github.com"]`) and the address rules above. A refusal is the feed's `error`, and
  the block draws it under the surface with the fix.
- **State** is kept in the same file a session keeps it in, so the ADE and `orrery` in the same
  folder share it.
- **Rules** run with the same limits: the host's events only, never `prompt.send`, never a
  verdict on a tool call. `feed.updated` and `file.changed` fire from the feeds; `turn.start` and
  `turn.end` when the focused agent CLI starts working and is done.
- **A press** runs the host's events. `prompt.stage` fills an Orrery tab's input, or is said on
  the status row; `prompt.send` asks you before it types into the agent, as a view's
  `agent.send` does.
- **The keys stay yours:** a press on a mod, used or not, never takes the keys from the agent.

## Reach

What a mod can reach is worked out from its file and shown at install and by `orrery ui preview`:

```text
fetches from  api.github.com
reads         .ci/status.json
sends keys    github
prompts       sends prompts to the agent, labelled as its own
```

## Limits

- **An ACP agent's own steps reach rules by kind, not by tool.** What
  [another agent](../use/other-agents.md) does with its own tools fires `tool.after` as
  `<agent>.<kind>`, `<agent>` being its provider id (`claude-code.execute`; `gemini-acp.edit` for the Gemini CLI, which installs under that name; `other` when it names no kind), marked
  `external`. Its input is not in the event, and Orrery's policy never saw the call.
- **Not drawn in an editor.** Over `orrery acp` only a mod placed `inline` arrives, as its text form
  ([Limits](../use/editors.md#limits)).
- **`orrery run -p` ends with its turn,** often before a feed's first fetch: its `--json` carries the
  surface, `/state` and `/settings`, and the feed as `loading`. A session (`orrery`, `serve`) fetches.
- **A refused file names the JSON path and the fix,** is shown as a notice, and draws its reason
  where the surface would have been. The rest of the extension still loads. A `path` that leaves
  the extension's folder (`..`, an absolute path) is refused.
- **The file is read once,** at session start: edit it, then start a new session.
- **Files are polled,** once a second per file feed; a change shows up to about 1.2 s late.
- **`file.changed`** fires for the files the mod's own file feeds read, not any file in the
  workspace. A `*` glob matches within one folder; `**` is not taken.
- **A feed host is checked when it is resolved,** then dialled by name: a host that changes its
  answer in between (DNS rebinding) is not caught.
- **Feeds cost requests** on a timer, and a slow host shows an old `at`. They stop while nothing
  reads them; `limits.feedBytes` caps one answer (a bigger one is an error, the last rows kept).
- **Text from a feed is untrusted:** a `prompt.send` built from it is labelled as the extension's,
  and a person presses the button.
- **State is shared** by every session in the workspace, and the last write wins.
- **`/host` has no permission mode yet,** and `turns` and `cost` count from when this process
  opened the session.
- **`/site` is a contract:** renaming one of its fields breaks attached surfaces.
- **Attaching under a part does less than replacing it,** by design: a tool row, a consent prompt
  and the input are the host's (invariant 12). `input`, `consent` and `trust` take nothing.
- **An attached surface is drawn when its row settles,** and a settled turn's rows are cached:
  data that arrives later shows when the screen is drawn whole again.
- **A pane shows the tab last picked,** out of focus and after `ctrl+p` too. It is not
  remembered across sessions.
- **Staged text arrives once per stage;** a client that attaches later puts the last one in its
  input.
- **At most `limits.rulesPerExtension` rules** (32) across one extension's mods.
- **In the ADE beside an agent:**
  - `[requires] net` is needed there for an `http` feed, though a session fetches without it:
    the node checks every fetch as it checks a view's calls. Declare the hosts the file names.
  - A feed that sends a credential (`${/creds/…}`) is refused there for now: it runs in an
    Orrery tab.
  - `/settings` is your `~/.orrery/config.toml` `[extensions.<id>]` only, not the workspace's.
  - `/host` holds the focused tab (`session.id`, `session.title`), `machine` and `cwd`: no cost,
    git or turns. `tool.after` never fires, as an agent CLI does not report its tool calls; an
    agent's state, replayed when the ADE attaches, can fire `turn.end` again (use `cooldown`).
  - Feeds follow the focused tab: a new folder or machine reads them again. With no tab, this
    computer and the ADE's folder. A hidden block still fetches; `surface.close` pauses it.
  - A file whose feed is missing is looked at every 2 s until it appears.
  - A press on an action of the extension's own process is refused with the fix: it reaches
    the process in an Orrery tab only. Links (`openUrl`) do not open yet.
  - State for another machine's folder is kept on this computer.
  - The mod file is read when the ADE starts and again when its views change (an install): an
    edit shows then, and only a changed mod starts again.
- **`@getorrery/chat`** (Cloud web, the ADE) draws every place, as the TUI does. A pane of tabs
  switches by a click or ← → on its tabs, and remembers the pick for that chat only. An attached
  line is one line, its mod's badge first, cut rather than wrapped; under a folded tool card the
  lines of its rows show under the card's head. Its `/site/took` is timed by the chat: a call
  already finished when the chat attached says `0ms`.
