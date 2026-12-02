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
| `hidden` | No | `true` keeps it out of every list: `/extensions`, `orrery ext browse`, the gallery, the ADE and suggestions. It is installed only by naming it (`orrery install relay`). Default `false`. Unlisted, not secret. |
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
- `[[provides.launchers]]`: `id`, `title`, `command`, `args`, `detect`, `install`, `state`, `resume`, `glyph`, `color`: an agent CLI the ADE's New agent offers ([Launchers](launchers.md)).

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

Or a view: a JSX module the [ADE](../use/ade.md) draws, with its own logic ([Views](views.md)):

```toml
[surface.panel]
entry = "views/panel.tsx"
place = "pane.right"   # pane.left, pane.right (default), below, tab, footer or popup
title = "Changes"
```

- Exactly one of `path` and `entry`: both, or neither, is refused with the fix.
- `entry` is a `.jsx`, `.tsx` or `.wasm` file inside the package; `place` and `title` apply to a view only.
- `rust`, only with a `.wasm` entry: the crate folder `orrery ext dev` builds into `entry` ([Views](views.md)).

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
| `spawn` | Programs it may start, such as `"git"`. `claude-code` asks for `["claude"]` and nothing else: no `net`, no `creds`. A rule narrower than `spawn(*)` sees the program's full path, not the name. Declaring it is also what lets a start the extension marks as its own (`own`) run without the default ask; a start it does not mark is asked like the agent's. |
| `net` | Hosts it may reach. |
| `creds` | Named credentials. |
| `mem.read` · `mem.write` | Memory scopes. |

Install shows these requests and you grant or deny each. A denied request disables only the tools that need it.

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
- On Windows, Orrery's own `process` extensions start with no console, and a program they start through the broker gets no window. An extension that starts a console program itself, outside the broker, would open one.

- **A `[lang.<name>]` key is not empty and has no `-`**: it ends the zip name. Write `[lang.nodejs]`, not `[lang.node-js]`.
- **An unknown field is ignored, so a typo is only a warning.** Read the warnings of `orrery ext test`. An unknown key inside a nested value (not a table of its own) still fails the load.
- **`hidden` is unlisted, not secret**: a release's assets show the extension.
- **A compiled `[lang.*]` is packed per target.** One with no zip for a person's machine cannot be installed there.

## Errors

A manifest that does not load names its file and what to write instead. Check one without a session:

```bash
orrery ext test ./my-extension
```
