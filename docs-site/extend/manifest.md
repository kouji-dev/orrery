---
title: Manifest reference
section: Extend
order: 4
---

# Manifest reference

Every extension has an `orrery.toml` at its root. It is the contract: what the extension provides, what it asks for, and how it runs. Nothing outside it is available at runtime.

```toml
[extension]
api     = "orrery-ext/2"
name    = "buildgraph"
version = "1.2.0"
runtime = "node"

[provides]
tools = ["impacted", "deps"]

[requires]
read  = ["$WORKSPACE/**"]
spawn = ["java"]
net   = false

[listing]
homepage = "https://example.com/buildgraph"
image    = "docs/card.png"
```

## `[extension]`

| Key | Required | Meaning |
|---|---|---|
| `api` | Yes | The extension API major, `"orrery-ext/2"` (`"orrery-ext/1"` still loads when it uses nothing `/2` removed, below). A newer major is refused with "needs Orrery newer than X" and how to update; an older one with the fix. It is never a parse error. See [Newer manifests](#newer-manifests-and-unknown-fields). |
| `name` | Yes | The extension id: the namespace of every tool it provides. |
| `version` | Yes | Its own semver version. |
| `runtime` | Yes | `native`, `wasm` (not runnable yet: skipped with "no host"), `node`, `python`, `process` or `none`. `none` starts no process: see [Declared extensions](#declared-extensions-runtime-none). Another name is looked up among the runtimes an extension registered. |
| `hidden` | No | `true` keeps it out of every list: `/extensions`, `orrery ext browse`, the gallery, Orrery Desktop and suggestions. It is installed only by naming it (`orrery install relay`). Default `false`. Unlisted, not secret. |
| `resident` | No | `true` keeps its process running for the whole session, so it is never parked. Default `false`. `[extensions.<id>] resident` in config overrides it. Costs one process while the session lasts ([Show things: placements](placements.md#limits)). |

An older spelling, with `api` and `runtime` at the top level and `id` instead of `name` under `[extension]`, is also accepted.

## `[lang.<name>]`

One table per language the extension ships in. The key is the language in the zip name (`<id>-<version>[-<target>]-<lang>.zip`, [Publish](publish.md#the-zip)): `rust`, `go`, `node`, `python`, `wasm` or `none`.

```toml
[extension]
api     = "orrery-ext/2"
name    = "jira"
version = "0.4.0"

[lang.rust]
runtime = "process"
command = "./orrery-jira"

[lang.node]
runtime = "node"
entry   = "dist/index.js"
```

| Key | Meaning |
|---|---|
| `runtime` | Required. How this language runs: `process`, `node`, `python`, `wasm`, `none`. |
| `command` · `args` · `protocol` · `env` · `channel` · `repeatable` · `cache_offers` | As [`[process]`](#process). `runtime = "process"` needs a `command`. |
| `path` · `entry` · `build` | Its folder in the repository, its entry file, its build command. |

Additive: a manifest with one top-level `runtime` (and `[process]`) keeps working and is read as one language. With no top-level `runtime`, the default language runs: compiled, then `node`, then `python`. `orrery ext pack --lang <name>` packs another.

## `[provides]`

Lists of names. Each tool becomes `<name>.<tool>`.

| Key | Contributes |
|---|---|
| `tools` | Callable tools. |
| `providers` | Model providers. |
| `agents` | Role agents. |
| `workflows` | Multi-step orchestrations. |
| `interceptors` | Hooks around a call. |
| `lifecycle` | Session start and stop handlers. |
| `graders` | Eval verdicts. |
| `commands` | CLI subcommands. |
| `views` | Loop event to surface bindings. |
| `renderers` | Deprecated, and unused: an extension never draws. Still accepted, so no manifest stops loading, and `orrery install` warns that it is ignored. Use `[[provides.elements]]` with a `fallback`, or place a surface with `ui.show` ([Show things: placements](placements.md)). |
| `skills` | Skills it ships, by name: each is `<package>/skills/<name>/SKILL.md`, in the index after your own ([Skills](skills.md)). |
| `mcp` | MCP servers exposed as tools. |
| `calls` | Methods its own process serves to its views: a view's `call(method)` is refused unless the method is listed here ([Views](views.md)). |

Singletons, one string each. Exactly one extension may hold each; a second claim is a load error:

| Key | Replaces |
|---|---|
| `memory` | The memory backend. |
| `session` | The session store. |
| `permissions` | The permission decision point. |
| `router` | Model routing. |

Tables, for UI packages (see [Clients](clients.md)):

- `[[provides.clients]]`: `id`, `label`, `role` (`human`, `machine` or `named`), `entry`, `draws`, `fixtures`.
- `[[provides.elements]]`: `id`, `props` (a JSON schema path), `fallback`, `fixture`.
- `[[provides.placements]]`: `id`, `placement` (`band`, `pane.left`, `pane.right` or `footer`), `title`. The host draws each one in its loading state before the extension is up, and the extension fills it with `ui.show` or `ui/a2ui` under the same id ([Show things: placements](placements.md#default-placements-and-resident)).
- `[[provides.launchers]]`: `id`, `title`, `command`, `args`, `detect`, `install`, `state`, `resume`, `glyph`, `color`, `ask`: an agent CLI New session in Orrery Desktop offers ([Launchers](launchers.md)). `[provides.launchers.ask]` says how it answers a question of the app ([Ask](launchers.md#ask)), and `[provides.accounts.<its id>]` which variable moves it to another account's folder, and which one holds that account's key when the sign-in does not move ([Account](launchers.md#account)).

And one top-level table of tables, `[surface.<id>]`: a mod or a view ([below](#surfaceid)).

## `[surface.<id>]`

A mod: one JSON file in the package holding our keys and one A2UI message
([Mods](mods.md)). `orrery.toml` only points at it:

```toml
[surface.board]
path = "./pr_board.json"
```

- The id is lowercase words joined by `-`, like `[surface.pr-board]`.
- `path` is a `.json` file inside the package: no `..`, no absolute path.
- The file is read and checked when the session starts; a refused one names the JSON path and the
  fix, is shown as a notice, and draws its reason in its place. `orrery ui preview ./orrery.toml
  --name <id>` checks it the same way and prints its reach card.

Or a view: a JSX module [Orrery Desktop](../use/desktop.md) draws, with its own logic ([Views](views.md)):

```toml
[surface.panel]
entry = "views/panel.tsx"
place = "pane.right"   # pane.left, pane.right (default), below, tab, footer, popup, sidebar.top or sidebar.bottom
title = "Changes"
icon  = "git-commit"
```

- Exactly one of `path` and `entry`: both, or neither, is refused with the fix.
- `entry` is a `.jsx`, `.tsx` or `.wasm` file inside the package; `place`, `title` and `icon` apply to a view only.
- `icon`: the icon the app draws beside the view's title (its tab, its row in the pane switcher), as a pane's `icon`. An empty one is refused; a name the app does not know draws no icon.
- `rust`, only with a `.wasm` entry: the crate folder `orrery ext dev` builds into `entry` ([Views](views.md)).
- `height`, for a view in the desktop's sidebar: `"30%"` (a share of the sidebar, 1% to 100%) or `"240px"` (1px to 10000px). Default `"25%"`. A wrong value is refused at load, with both forms. At any other `place` it does nothing. See [Places](views.md#places).

## `[pane.<id>]`

A pane an extension adds to the [desktop app](../use/desktop.md): a JSX view that fills a pane of a tab, beside the
terminal, with sub-tabs when it asks ([Views: Panes](views.md#panes)).

```toml
[pane.editor]
entry = "views/file.tsx"
title = "Files"
icon  = "file"
items = true
once  = "tab"
```

| Key | Required | Values | Default |
|---|---|---|---|
| id (`[pane.<id>]`) | Yes | Lowercase words joined by `-`, not the id of a `[surface.<id>]` of this manifest. The pane's kind is `<extension id>:<id>`: `files:editor`. | |
| `entry` | Yes | A `.jsx` or `.tsx` file inside the package. | |
| `title` | Yes | The label the pane's tab and header show; not empty. | |
| `icon` | No | A kit icon name. | none |
| `items` | No | `true`: the pane holds sub-tabs and the app draws their strip. | `false` |
| `once` | No | `"tab"` (at most one of the kind in a tab) or `"folder"` (in a folder). Other words are refused with the two. | no limit |

A mistake is refused at load with the fix:

| You wrote | It says |
|---|---|
| `api = "orrery-ext/1"` | A pane needs `api = "orrery-ext/2"`: write it in `[extension]`. |
| An id with capitals or `_` | A pane id is lowercase words joined by `-`, like `[pane.files]`. |
| An id that a `[surface.<id>]` has | Rename one of them. |
| A key not in the table above | Names the key and the five a pane takes. |
| No `entry` | Needs `entry = "panes/<id>.tsx"`. |
| `entry = "x.wasm"` | A pane is a JSX view for now: use a `.tsx` entry. |
| An `entry` outside the package or not `.jsx` or `.tsx` | The entry is a `.jsx` or `.tsx` file inside the package. |
| An empty `title` | Needs a non-empty `title`. |
| `once = "page"` | Names the two values, or remove the key for no limit. |

## `[opens]`

The files your panes can show. A pane named here is a **viewer**: when a person opens such a file, the
[desktop app](../use/desktop.md#table-and-text) draws your pane in the place of the file's text
([Views: Show a kind of file](views.md#show-a-kind-of-file)).

```toml
api     = "orrery-ext/2"
runtime = "none"

[extension]
id      = "tables"
version = "0.1.0"

[listing]
title       = "Tables"
description = "CSV and TSV files as rows and columns in the Files pane, with their line numbers."

[requires]
read = ["workspace"]

[pane.table]
entry = "views/table.tsx"
title = "Table"          # the word on the switch, beside Text
icon  = "grid"           # the switch in a narrow pane

[opens]
table = ["csv", "tsv"]
```

- Each key is a `[pane.<id>]` of this manifest; its value is 1 to 32 endings.
- An ending is 1 to 32 small letters, digits, `-`, `_` or `+`, with no dot. A file's name is matched by its last ending,
  in any case: `Sales.CSV` is `csv`, `plan.drawio.svg` is `svg`, `.env` is `env`, and `Makefile` has none.
- `read = ["workspace"]` is yours to ask for: opening a kind of file gives no right to read it.

A mistake is refused at load with the fix:

| You wrote | It says |
|---|---|
| `grid = ["csv"]` with no `[pane.grid]` | This manifest declares no `[pane.grid]`: use one of the panes it has. |
| `table = [".CSV"]`, `["*.csv"]` or `["drawio.svg"]` | Write an ending in small letters without dots, like `"csv"`. |
| An empty list, or more than 32 endings | How many it lists: name 1 to 32. |

## `[app.folder]`

A folder of the [desktop app](../use/desktop.md#a-folder-an-extension-fills) that one of your panes fills, with no session and
no tabs around it. The app makes one, pinned, when the person installs the extension or turns it on.

```toml
[pane.page]
entry = "views/page.tsx"
title = "Web page"
icon  = "globe"

[app.folder]
pane = "page"
many = true
```

| Key | Required | Values | Default |
|---|---|---|---|
| `pane` | Yes | The id of a `[pane.<id>]` of this manifest. The same pane may still open beside a session. | |
| `many` | No | `true`: your view may make more folders with [`desk.openFolder`](views.md#a-folder-of-your-own), 12 in all. | `false`: one |

The folder is called what `[listing] title` says, and has the pane's `icon`. The number at the end of its row is the pane's
badge (`desk.self.setBadge`). It needs no line in `[requires]`.

| You wrote | It says |
|---|---|
| `[app.folder]` with no `pane` | It names no `pane`: use one of yours. |
| `pane = "home"` with no `[pane.home]` | It is no pane of this manifest: use one of the panes it has. |

## `[action.<id>]`

One table, two uses, told apart by their keys.

- **A button** in the header of a pane (the terminal's, or one of this extension's panes) has `on`, `icon`, `title` and `run`. It runs a command when pressed.
- **A described action** has `title`, `description` and, if wanted, `input`, `returns` and `exposed`, and none of the button's keys. It describes a view's command so that a menu, the palette or an agent can use it. Its name is `<extension>.<id>`: `[action.comment]` of extension `review` is `review.comment` ([Described commands](views.md#described-commands)).

A table that mixes the two (a `description` with an `on`, `icon`, `when` or `run`) is refused: a button runs a command, so describe that command in an `[action.<id>]` of its own.

### A button

```toml
[action.save]
on    = "pane:terminal"
icon  = "save"
title = "Save"
when  = "folder.repository"
run   = "files.save"
```

| Key | Required | Values | Default |
|---|---|---|---|
| id (`[action.<id>]`) | Yes | Lowercase words joined by `-`. | |
| `on` | Yes | `"pane:terminal"`, or `"pane:<id>"` of a pane this manifest declares. | |
| `icon` | Yes | A kit icon name; not empty. | |
| `title` | Yes | The button's label and tooltip; not empty. | |
| `when` | No | `always`, `session.running` (the session's agent runs), `session.agent` (the session was made with an agent), `folder.repository` (the session's directory is in a git repository). | `always` |
| `run` | Yes | The command it runs, as a view's `run` names one: `"files.save"`; not empty. | |

A mistake is refused at load with the fix: a bad id, a key an action does not take (it names the five), a missing
`on`, `icon`, `title` or `run`, an `on` that is not `pane:terminal` or a pane of this manifest (it lists the
panes it declares), and a `when` outside the four (it lists them).

### A described action

```toml
[action.comment]
title       = "Comment on a line"
description = "Adds a review comment on one line of a file."
exposed     = true

[action.comment.input]
path = "string"
line = { type = "number", description = "1-based" }
note = { type = "string", optional = true }

[action.comment.returns]
id = "string"
```

| Key | Required | Values | Default |
|---|---|---|---|
| id (`[action.<id>]`) | Yes | Lowercase words joined by `-`. | |
| `title` | Yes | What a menu, the palette and `orrery command list` show; not empty. | |
| `description` | Yes | One sentence on what it does, for a person and an agent; not empty. | |
| `input` | No | A table of fields. Each is a type (`"string"`) or `{ type = "string", description = "…", optional = true }`. Types: `string`, `number`, `boolean`, `object`, `array`. | none: it takes no input |
| `returns` | No | The same table form, for the result. Checked when given. | not checked |
| `exposed` | No | `true` lets `orrery command` list, show and run it ([What agents can do in the app](../automate/agents-in-the-app.md)). | `false` |

A mistake is refused at load, naming the key and the fix: a missing `title` or `description`, an unknown key, a type outside the five, an `exposed` that is not `true` or `false`.

The same descriptor can be given in code, `command(action, handler)` ([Views](views.md#described-commands)). When both describe one id they must agree, or the view's `command` is refused with the two lines named.

## `[[menu]]`

An item the extension adds to a menu of the desktop app. It runs one of this manifest's described actions.

```toml
[[menu]]
on     = ["app.session", "app.folder"]
title  = "Comment"
icon   = "comment"
action = "comment"
when   = "rs"
```

| Key | Required | Values |
|---|---|---|
| `on` | Yes | One menu name, or a list: an app menu (below), `app.*` (every app menu; the action must fit them all), or `<extension>.<name>`, a menu another extension's view published ([Menus](views.md#menus)). `"*"` is refused. |
| `title` | Yes | The item's text; not empty. |
| `icon` | Yes | The icon before the text; not empty. |
| `action` | Yes | The `<id>` of one of this manifest's described `[action.<id>]` (without the extension's name). |
| `when` | No | A fixed condition on the thing the menu is for: the item shows when one of its text fields equals it, or is a path ending in `.<when>` (`when = "rs"` for Rust files). Not empty. |

The app's menus, and what each gives the action:

| Name | Menu of | Fields it gives (`?` may be missing) |
|---|---|---|
| `app.session` | A session | `session`, `state`, `folder?`, `dir?`, `agent?`, `machine?` |
| `app.folder` | A folder | `folder` |
| `app.tab` | A tab of the strip | `tab`, `name`, `kind`, `session?` |
| `app.pane-tab` | A view's tab in a pane | `view`, `ext`, `title` |
| `app.overflow` | The tab overflow | `items` (an array), `shown?` |
| `app.caret` | The caret beside New session | none |

All fields are strings except `items`. The app fills the action's input from the fields of the same name, and passes only the ones the action takes. A field the action needs must be one the menu always gives, of the same type; an optional field may be missing.

A mistake in the manifest is refused at load with the fix: an unknown key, a bad `on` (it lists the six), an `action` that is not one of this manifest's (it lists them), an empty `title`, `icon` or `when`. An item whose action does not fit a menu's fields is left out of that menu, logged, and named with the fix (take the menu out of `on`, or make the field `optional`); `app.*` with an action that does not fit every app menu is refused naming the first menu it misses, and the item is added to none: in practice `app.*` is for an action that needs no input.

Limits:

- Items are added in their own group at the bottom of the menu, under a rule, icon then text, in the order the extensions are listed. They never hide, replace or move the app's own items.
- There is no limit on how many. A long menu scrolls when it is taller than the window.
- `when` is fixed. An item cannot grey out from live state.
- An item whose extension is turned off shows greyed with "stopped", and says how to start it when chosen.
- Items are read from the installed manifests when a menu opens, never from a running extension.

## What `orrery-ext/2` removed

`orrery-ext/2` replaced the `orrery/1` components with A2UI.
A manifest that uses any of these is refused at load, naming the key, what replaces it and this page:

| Removed | Use instead |
|---|---|
| `[[provides.components]]` | `[surface.<id>] path` and a mod file ([Mods](mods.md)) |
| `[provides.actions.<name>]` | An A2UI event in the surface: `prompt.send`, `prompt.stage`, `state.*` ([Events](mods.md#events)) |
| `component` on `[[provides.placements]]` | `place` in the mod file |
| `data` on `[[provides.placements]]` | A feed (`file`, `http`) or `/host` in the mod file |

On the wire, `ui.show` with `component` or `structure`, `ui/data` and `ui/event` are refused the
same way; they are `ui/a2ui` now ([Show things: surfaces](components.md)).

## `[requires]`

What the extension asks for, by aspect. Each key takes `true` (the whole aspect), `false` (nothing) or a list of names or patterns:

| Key | Asks for |
|---|---|
| `read` · `write` | Paths, such as `"$WORKSPACE/**"`. In `read`, the word `"processes"` is not a path: it lets a view call `processes()`, the list of what Orrery runs ([Views](views.md#orrerys-processes)). |
| `spawn` | Programs it may start, such as `"git"`. `claude-code` asks for `["claude"]` and nothing else: no `net`, no `creds`. A rule narrower than `spawn(*)` sees the program's full path, not the name. Declaring it is also what lets a start the extension marks as its own (`own`) run without the default ask, until the person's rules name commands (then it is asked, and refused where only named commands may run); a start it does not mark is asked like the agent's. |
| `net` | Hosts it may reach. |
| `creds` | Named credentials. |
| `mem.read` · `mem.write` | Memory scopes. |
| `web` | A web view in the extension's panes: a list of the schemes it may show, `"http"`, `"https"` and `"file"` (files of this computer). `true` is refused, and so is any other scheme, with the list to write. The view's `<WebView>` may show only these schemes. Asked at install, like the rest ([Views: Panes](views.md#panes)). |
| `ui` | What a view may do in the app beyond drawing: `"links"` lets it open web and mail links (`openUrl`); `"run:<name>"` lets it run another extension's command (`run("<name>", args)`). A list of them, or `true` for every one. Anything else is refused with the entry to add ([Views](views.md#links)). |

Install shows these requests and you grant or deny each. A denied request disables only the tools that need it.

**Paths in `read` and `write`** stay inside a root the host fills: `workspace`, `$WORKSPACE/notes/**`, `$HOME/.orrery/agents/**`, `$STATE/**`, or a pattern relative to the workspace (`notes/**`, `**`). `orrery install`, `orrery ext dev`, `ext pack`, `ext test` and `ext check` refuse an entry that:

- starts with `~` (nothing expands it): write `$HOME/…`;
- has a `..` part (`notes/../../etc`);
- is absolute: starts with `/` or `\`, names a drive (`C:`) or a share (`\\server`), or has a `:` anywhere;
- is empty.

Each refusal reads `<file>: grant `<entry>` in [requires] read: <why>; write a path inside the workspace such as `$WORKSPACE/notes/**``.

**`web` limits**

- `http` or `https` alone allows both: to allow only one kind of page, the view must not rely on the other.
- `file` lets a view show files of this computer; a file's page reaches only its own folder.
- A web view is one more running view while its pane is open.

## `[pack]`

What `orrery ext pack` leaves out of the zip, beyond what it always leaves out ([Publish](publish.md#what-a-pack-leaves-out)):

```toml
[pack]
exclude = ["*.log", "docs/drafts", "coverage"]
```

- A pattern without `/` (`coverage`, `*.log`) matches a file or folder of that name at any depth; one with `/` (`docs/drafts`) matches from the folder's root. A matched folder is left out whole. `*`, `?`, `[ab]` and `**` work as in a glob.
- A pattern with `..`, `~`, a drive or a leading `/` is refused at load, with the fix.
- A pattern that leaves out a file the manifest names (a view, a pane, a mod's JSON, the program) is refused by `ext pack` and `ext check`, naming the pattern and the file.

## `[grants]`

What a client package is handed beyond `[requires]`:

```toml
[grants]
client = ["draw", "consent", "tty"]   # also: handoff
```

| Grant | Lets it |
|---|---|
| `draw` | Receive frames and send intents. |
| `consent` | Answer a consent prompt. |
| `tty` | Be handed the terminal. |
| `handoff` | Move a session to another machine. |

## `[process]`

Required for `runtime = "process"`:

```toml
[process]
command  = "bin/my-ext"     # relative to the extension's folder, or on PATH
args     = ["--stdio"]
protocol = "orrery-ext/1"
env      = { RUST_LOG = "warn" }
```

## Declared extensions: `runtime = "none"`

An extension with `runtime = "none"` has no process and no code. The host shows its mods, fills their feeds, keeps their state and runs their rules and host events. The whole guide is [Mods](mods.md).

It may provide only what the host draws or runs itself: `[surface.<id>]` (a mod or a view), `[[provides.placements]]`, `[[provides.keys]]`, `[[provides.elements]]`, `[[provides.launchers]]` and `skills`. A mod of it whose button sends an event of its own (not one of the host's) is refused at load. Anything else (tools, providers, a client) is refused at load, naming what needs code. A `[process]` table is refused too.

## Newer manifests and unknown fields

- A field an older Orrery does not know is **warned about and ignored**, not an error: `orrery install` and `orrery ext test` print one warning per field. Within one `api` major, fields are only added.
- Orrery 0.6.1 and older ignore one unknown field in a table and refuse the manifest when a table has two. To load there, add at most one newer field to each table.
- A manifest whose `api` major is newer than the running Orrery is refused, naming the Orrery it needs and how to update (run its installer again).

## `[listing]`

Optional. Orrery's own extensions take their list name and description from here; for yours, copy the same text into your `extensions.json` entry (see [Publish an extension](publish.md)).

| Key | Meaning |
|---|---|
| `title` | The name the list shows, when your id title-cased would read wrong: `OpenAI-compatible`, `vLLM`. 2 to 32 characters, no full stop. |
| `description` | One sentence the list shows: what a person gets, 20 to 140 characters, capital first, full stop last. |
| `image` | A card image: an `https://` URL or a path inside the package. |
| `homepage` | The project's page, `https://` only. |

```toml
[listing]
title = "Git"
description = "Git status, diffs, commits and branches as agent tools, without a git install."
```

The text rules are under [Publish an extension](publish.md#names-and-descriptions).

## Limits

- `[surface.<id>]` is checked at load (the id, the path); the file itself when the session starts, not by `orrery ext test`: use `orrery ui preview`. A refused file is drawn as its refusal, in its place.
- A mod file is read once, at session start. A change to it shows in the next session.
- An `orrery-ext/1` key that `/2` removed is refused before unknown keys are dropped, so it never loads silently with nothing shown.
- A pane, a button or a menu item is Orrery Desktop's. An app from before panes ignores both tables and shows nothing.
- `[opens]` is ignored by Orrery 0.30.21 and older, with a warning: the extension loads and opens no file. A manifest cannot say which app it needs.
- `[app.folder]` is ignored by Orrery 0.30.21 and older, with a warning: the pane still opens beside a session.
- An extension that comes with a repository gets no folder: only one the person installed does.
- An unknown key in `[app]` or `[app.folder]` is a warning, not an error.
- A folder made keeps its name when `[listing] title` changes: the person may have renamed it.
- A pane's `entry` is JSX only for now; Rust and `.wasm` panes are refused. Each open pane runs its own copy of the view: memory grows with the panes open.
- A button's `run` is not checked at load: a name no command answers fails when the button is pressed, with the reason.
- On Windows, Orrery's own `process` extensions start with no console, and a program they start through the broker gets no window. An extension that starts a console program itself, outside the broker, would open one.

- **A `[lang.<name>]` key is not empty and has no `-`**: it ends the zip name. Write `[lang.nodejs]`, not `[lang.node-js]`.
- **An unknown field is ignored, so a typo is only a warning.** Read the warnings of `orrery ext test`. An unknown key inside a nested value (not a table of its own) still fails the load.
- **`hidden` is unlisted, not secret**: a release's assets show the extension.
- **A compiled `[lang.*]` is packed per target.** One with no zip for a person's machine cannot be installed there.
- **A grant path is checked as written, not resolved.** `$WORKSPACE/link/**` through a link that points outside is not seen here; the policy checks the real path at run time.
- **An extension installed before the grant check keeps loading** with a refused path (the policy refuses that path when it is used); it cannot be installed again until the entry is fixed.
- **A surface `icon` is not checked against the app's icon names**: a wrong name draws no icon, without a warning.
- **`[pack] exclude` matches names, not contents**: a file it leaves out that the program reads at run time (not named in the manifest) is not caught.

## Errors

A manifest that does not load names its file and what to write instead. Check one without a session:

```bash
orrery ext test ./my-extension
```
