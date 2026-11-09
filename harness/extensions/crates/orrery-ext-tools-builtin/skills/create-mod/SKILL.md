---
name: create-mod
description: Make a mod with the person, a pane, a band row, a status segment or a line under tool rows or answers, from one JSON file. Use when asked to make, add or change a mod or a surface Orrery shows. Started by /mods:create.
# A person starts it (`/mods:create`): it costs the model nothing until then.
disable-model-invocation: true
---

# Make a mod with the person

A mod is one JSON file that an extension's `orrery.toml` points to: `[surface.<id>] path = "./<id>.json"`. It
holds where it goes, its data (feeds, state) and one A2UI v1.0 `createSurface` built from Orrery's catalog. It needs
no process and no code. Several mods share one `orrery.toml`.

Work in four steps. Ask one short question at a time, and offer the likely answer.

## 1 · Ask what it is

- **What it shows and why.** For example: open pull requests, CI runs, a checklist, the exit code of each command.
- **Where it goes.** Offer the places:

  | Place | Where it sits |
  |---|---|
  | `pane.right`, `pane.left` | A column beside the conversation. Several mods in one pane are tabs. |
  | `band` | One row above the input, opening on Enter. |
  | `footer` | A short segment in the status line. |
  | `inline` | In the conversation, once. |
  | `after.tool` | A line under each finished tool row its `match` names (`bash`, `git.*`). |
  | `after.message` | A line under each answer of the agent. |

- **Where its data comes from.**
  - `http`: a GET, `https://` only, at least every 15 s.
  - `file`: a path or a one-folder `*` glob in the project.
  - `state`: values kept for the project.
  - `settings`: the person's `[extensions.<id>]` keys.
  - `/site`: an attached line's host part.
- **What its buttons do.** The host's events are:
  - `state.set`, `state.inc` and `state.append`: change the kept state;
  - `prompt.stage`: fill the input, and the person sends it;
  - `prompt.send`: send to the agent, labelled as the mod's (needs `"run.send" = true` under `[requires]`);
  - `notify`, `feed.refresh`, `surface.open` and `surface.close`.

## 2 · Sketch it, and confirm

Before writing anything, show the person a sketch at 80 columns, in a code block, of where it sits and what each row
says, with sample values. Then a short list of what it fetches or reads, and how often. For example:

```text
 conversation …                                   │ PR board
                                                  │ 3 open · 1 reviewed
                                                  │ #214 A2UI surfaces · ana
                                                  │ [ Review ]  [ Mark reviewed ]
```

Ask: "Does this look right?" Change it until they say yes.

## 3 · Ask where to keep it

Ask every time, with this project as the default:

- **This project.** Write in `<project root>/.orrery/extensions/mods/`. Create the folder and its `orrery.toml` the
  first time:

  ```toml
  [extension]
  api = "orrery-ext/2"
  name = "mods"
  version = "0.1.0"
  runtime = "none"

  [listing]
  title = "Project mods"
  description = "The mods made for this project, kept with its code."
  ```

  Then add `[surface.<id>]` with `path = "./<id>.json"` for each mod. Any other mods already there stay.
- **You, everywhere.** You cannot write outside the project. Write the extension in
  `<project root>/.orrery/mod-drafts/<id>/`, named `<id>`, with the same `orrery.toml` shape. Then run
  `orrery install .orrery/mod-drafts/<id> --to user` through `bash`; the person answers its question. Keep the draft:
  it is where a later change is made.

The id is lowercase words joined by `-`, never a version, never starting `orrery-`.

## 4 · Write it, check it, say where

Write `<id>.json`:

```json
{
  "place": "pane.right",
  "title": "PR board",
  "state": { "reviewed": 0 },
  "feeds": {
    "prs": { "http": { "url": "https://api.github.com/repos/${/settings/repo}/pulls?state=open&per_page=20" },
             "every": 120, "limit": 20,
             "map": { "number": { "@path": "number" }, "title": { "@path": "title" }, "author": { "@path": "user/login" } } }
  },
  "on": [ { "event": "feed.updated", "if": { "@call": "gt", "args": { "value": { "@path": "/event/added" }, "to": 0 } },
            "cooldown": 600, "do": [ { "event": { "name": "notify", "context": { "text": "New pull requests." } } } ] } ],
  "a2ui": { "version": "1.0", "createSurface": { "surfaceId": "board",
    "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json",
    "components": [
      { "id": "root", "component": "Column", "children": ["summary", "list"] },
      { "id": "summary", "component": "Text", "variant": "caption",
        "text": { "@call": "formatString", "args": { "value": "${/feeds/prs/count} open · ${/state/reviewed} reviewed" } } },
      { "id": "list", "component": "List", "children": { "componentId": "row", "path": "/feeds/prs/rows" }, "empty": "Nothing open." },
      { "id": "row", "component": "Text", "text": { "@call": "formatString", "args": { "value": "#${number} ${title} · ${author}" } } }
    ] } }
}
```

What the file may hold:

- **Keys:**
  - `place`, `title`, `match` (only for `after.tool`), `state`, `feeds`, `on` and `a2ui`;
  - `on` rules: `event` (`feed.updated`, `file.changed`, `turn.start`, `turn.end`, `tool.after`), `if`, `cooldown`, `do`;
  - a rule never sends a prompt.
- **Paths a surface reads:**
  - `/feeds/<id>/rows`, `count`, `status` (`loading`, `ok`, `error`), `error` and `at`;
  - `/state/...`, `/settings/...`, `/host/...`;
  - for `after.tool`, `/site/tool`, `status`, `exit`, `took`, `output`;
  - for `after.message`, `/site/text`, `words`, `tools`, `turn`.
- **Expressions:**
  - `{"@path": "/x"}`, relative inside a template (`{"@path": "name"}`);
  - `{"@call": "formatString", "args": {"value": "${/x} and ${name}"}}`;
  - a plain string is always literal.
- **Components:**
  - layout: `Row`, `Column`, `Card`, `Tabs`, `Collapsible`, `Divider`, `Show` (`when`, `child`);
  - text: `Text` (`text`, `variant`: `caption`, `h1` to `h3`), `Heading`, `Link`, `Badge` (`tone`), `Callout`, `KeyValue`, `Code`, `Markdown`;
  - data: `Table`, `List` (`children` as `{componentId, path}`, `empty`), `Tree`, `Stream`, `Chart`, `Stat`, `Task`, `Progress`;
  - actions and inputs: `Button` (`child`, `action: {"event": {"name", "context"}}`, `variant`), `TextField`, `CheckBox`, `ChoicePicker`, `Question`;
  - media and dev: `Image`, `Raster`, `Files`, `Diff`, `Command`;
  - every component has an `id`, and the one with id `root` is drawn.
- **Not in a mod:** a secret `TextField` (a mod has no process to receive it), HTML, code, `http://` (except to
  `localhost`), and a feed more often than every 15 s.

Then check it through `bash`, and fix what it names (a refused file names its JSON path):

```bash
orrery ui preview .orrery/extensions/mods/orrery.toml --name <id> --width 80
```

Pass `--data <sample.json>` with sample `feeds` and `state` to see it filled.

Finish with:

- the path of the JSON file and of the `orrery.toml`, and where the mod shows (not the JSON, unless the person asks);
- what it reaches: the hosts it fetches from, the files it reads, whether it sends prompts;
- how to see it: `/extensions reload`, or a new session. A project's extensions load only once the project is trusted.
