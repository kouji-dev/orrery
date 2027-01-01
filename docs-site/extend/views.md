---
title: Views in Orrery Desktop
section: Extend
order: 18.5
---

# Views in Orrery Desktop

A view is part of an extension that draws in [Orrery Desktop](../use/desktop.md) and runs its own logic: a changes panel
that runs git and stages a file, a CI board that runs `gh`. It is a JSX module (`.jsx` or `.tsx`) or a
WebAssembly component written in Rust ([In Rust](#in-rust)), drawn with the components of
[Native Shell](https://nsh.dev/docs/) (nsh), and it reaches the machine only through `@getorrery/app`, where
every call is checked against what the extension asked for.

A [mod](mods.md) is the other way to show UI: one JSON file, no code, in any language. A view is for what a mod
cannot do: run a program and parse its output, keep its own state, draw a list the catalog has no component for.

## Write one

Two files are enough. The manifest points a surface at the module with `entry`:

```toml
[extension]
api     = "orrery-ext/2"
name    = "changes"
version = "0.1.0"
runtime = "none"

[listing]
title       = "Changes"
description = "The changed files of the agent's folder beside its tab, staged and unstaged, and stage one with a key."

[requires]
spawn = ["git"]
read  = ["workspace"]

[surface.panel]
entry = "views/panel.tsx"
place = "pane.right"
title = "Changes"
```

The module's default export is the component the app draws:

```tsx
import { exec, focused } from "@getorrery/app";
import { effect, signal, Text, View } from "@getorrery/app/ui";

export default function Panel() {
  const lines = signal<string[]>([]);
  const problem = signal("");

  effect(() => {
    const cwd = focused()?.cwd;
    if (!cwd) return;
    void exec("git", ["status", "--short"], { cwd }).then((r) => {
      if (!r.ok) problem.set("refused" in r ? `${r.refused.why} ${r.refused.fix}` : r.error);
      else lines.set(r.value.stdout.split("\n").filter(Boolean));
    });
  });

  return (
    <View>
      <If when={problem()}>{() => <Text>{problem()}</Text>}</If>
      <Each of={lines()} key="index">{(line) => <Text>{line()}</Text>}</Each>
    </View>
  );
}
```

`read = ["workspace"]` means any folder an agent works in, and the folder of any session the app holds, running or
stopped (a view follows the session shown; nothing is started for it); `"$WORKSPACE/src/**"` narrows it to a glob inside one
([`[requires]`](manifest.md#requires)).

`[surface.<id>]` takes `path` (a [mod](mods.md) file) or `entry` (a view), never both: a manifest with both, or
neither, is refused with the fix. Two worked examples are in the repository:
`harness/extensions/views/changes` (a side view, git, a key that stages) and
`harness/extensions/examples/ci-board` (a tab, `gh`, what it shows when `gh` is missing).

### The surface keys

| Key | Meaning |
|---|---|
| `entry` | The module, a `.jsx` or `.tsx` path inside the extension's folder; or a `.wasm` component ([In Rust](#in-rust)). |
| `rust` | Only with a `.wasm` entry: the folder of the crate that builds it, inside the extension's folder (`views/panel`, or `.` for the root). `orrery ext dev` builds it. A `rust` beside a JSX entry, or a folder outside the package, is refused with the fix. |
| `place` | Where it goes until the person moves it: `pane.left`, `pane.right` (default), `below`, or `tab`, a tab of its own (a board, a dashboard); or `sidebar.top` or `sidebar.bottom`, a section of the sidebar. The person's `[layout]` in `config-ade.toml` wins ([Configuration keys](../reference/config-keys.md#config-adetoml)). Two more, which the person cannot move: `footer` and `popup` ([Places](#places)). |
| `height` | A view in the sidebar: how tall its section is. `"30%"` is a share of the sidebar's height (1% to 100%); `"240px"` is pixels (1px to 10000px). Default `"25%"`. Anything else is refused at load with both forms. The person can set another in `[layout.height]`. Ignored at any other `place`. |
| `title` | The block's header, the tab's name, or the popup's title. |
| `icon` | A kit icon name (`check-circle`) drawn before the title on its tab in the strip and its row in the pane switcher (the pane menu's Open view), as a `[pane.<id>]`'s `icon` is. Unset, Files, Changes and Review keep their own and any other view a panel. An empty `icon` is refused; an unknown name draws nothing. |
| `shows` | Which sessions its button sits on, in the pane's header. `always` (default), `repository` (the session's directory is in a git repository), or `agent` (an agent runs in the session). Another word is refused with the three. |

An extension with a view is in the **Workspace** group of every list ("Works with every agent"). It needs no
process: `runtime = "none"` is enough, and an extension with a process can have views too.

### Places

| `place` | What the person sees | Who draws the frame |
|---|---|---|
| `pane.left` · `pane.right` · `below` | A block beside the agent. A pane shows one view at a time: with several, its header lists their titles as tabs. | The app: header, edge, `✕`. |
| `tab` | A tab of its own in the title bar. | The app: the tab. |
| `footer` | The bottom strip's room right of its status items, 21 points high; end your words at the right. | Nobody: the view draws the whole row. |
| `popup` | A dialog over the window, centred, 720 by 480 points (less in a smaller window). Never open at start. | The app: a title row with `title` and `esc`; the window behind is dimmed. |
| `sidebar.top` · `sidebar.bottom` | A section of the sidebar, over or under the folders: its title as a header that folds it, the view under. | The app: the header and its fold. |

- **Tabs in a pane.** The shown view's title is bold, the others muted. A press on a title shows that view, and so
  do `ctrl+space ]` (next) and `ctrl+space [` (previous). Two views with the same title show their extension's id
  after it (`Changes my-changes`). A view the pane does not show keeps running; it is not drawn and its keys are
  not bound.
- **Footers** share the strip, left to right, in the layout's order.
- **A popup** opens with `openTab("<surface>")` (`open_tab` in Rust), from another view of the same extension:
  the surface's place says it is a popup, not a tab. It has the keys while it is open. `esc` or a press outside
  closes it. One at a time: a second replaces the first. Its view runs since the app started, not since it
  opened: each opening sets its props (empty when none are given), which a Rust view hears as `state`. Read
  what the popup shows then, not in `init`.

```toml
[surface.line]                 # the footer row; a press on it calls openTab("details")
entry = "views/line.tsx"
place = "footer"
title = "Build"

[surface.details]
entry = "views/details.tsx"
place = "popup"
title = "Build details"
```

A worked example in Rust is `harness/extensions/views/performance` (a footer line and its popup).

#### The sidebar

```toml
[surface.backlog]
entry  = "views/backlog.tsx"
place  = "sidebar.top"
title  = "Backlog"
height = "30%"
```

- **One section per view.** Several views at one end stack in the layout's order; there is no limit on how many. The person moves, hides or reorders them in `[layout]` (`sidebar-top`, `sidebar-bottom`), folds one by its header (`folded`) and sets another height in `[layout.height]` ([Config keys](../reference/config-keys.md#config-adetoml)).
- **The height is the view's to fill.** The section never grows past it, and the sidebar as a whole does not scroll. Scrolling inside is the view's own: draw a scroll container (`Scroll`) around what can be long. A view that does not scroll loses what is past its height.
- **The folders and sessions stay in the middle** and take what the sections leave. They always keep their header and three rows (116 points, or 164 once a folder has [a description](../use/desktop.md#a-line-for-a-folder-and-for-a-session)). When the sections ask for more than the rest, each is cut by the same share, and the view scrolls what no longer fits.
- **A folded section is its header only**, whatever its height.
- **A view is as narrow as the sidebar.** It does not know its width, as everywhere.
- **The person's `[layout]` wins.** `height` applies wherever the view sits in the sidebar, the manifest's place or the person's layout.
- **A view not ready yet** shows an empty section until it draws.

## Link it, see it reload

```bash
orrery ext dev ./changes        # validate, ask the consent, link the folder
orrery ext dev --off changes    # remove the link; the folder stays
```

Then open [Orrery Desktop](../use/desktop.md): the view is in its place, and its extension is marked `dev` in
Extensions. When the app is already open, `orrery ext dev` has it load the extension at once.

`orrery ext dev` links the folder into the extensions of the home in use (the dev home under
`pnpm orrery:dev`) instead of copying it, after the same checks and consent as `orrery install`. Save a file in
the folder and the app reloads the view in place within half a second: same tab, same block. To load it again by
hand, right-click its tab and choose **Reload**. A save that fails to load keeps the last good view running and shows
the error in its block. A linked extension shows `dev` in `orrery ext list`, `orrery ext browse` and the Extensions screen.

## What a view can call

A view imports `@getorrery/app` (its types and its test double; the calls themselves are the app's). `pnpm add -D @getorrery/app` gives your editor its types ([Types for a view's editor](first-extension.md#types-for-a-views-editor)); the app hands the module to your view at run time either way. The npm version follows harness releases, so a call newer than the published version is not in the types yet.

| Group | Call | Does | Needs |
|---|---|---|---|
| State | `agents()` | Every agent tab: `{ id, name, command, args, cwd, machine, state, exit? }`. | |
| State | `tabs()` | Every tab: `{ id, title, kind: "agent" \| "view", agent?, view? }`. | |
| State | `focused()` | The agent your view is on, or `undefined`: a pane's, a tab's and a dialog's own, the focused tab's for a panel ([Which session a view is on](#which-session-a-view-is-on)). On the desktop it also has the session's `run` (a launcher's id, or `null` for a shell) and `branch` (or `null`). | |
| State | `followed()` | The agent a view of "the session's folder" follows: the focused one, else the one focused last, else the first. | |
| State | `sessionLabel(agent?)` | `name · folder` of that agent (or the one given), "" with none: put it in the view's header (`<Muted numberOfLines={1}>`), so with two repositories open the person sees which one the view reads and acts on. | |
| State | `machines()` | `{ name, local, connected, ssh? }` for this computer (`local`) and each `[machines.<name>]` of `config-ade.toml`; it follows connections as they come and go. | |
| State | `projects()` | `{ name, path }` for each `[[projects]]` of `config-ade.toml`; read again after an import. | |
| State | `savedAgents()` | `{ name, project?, launcher, folder, branch?, session, missing }` for each `[[agents]]`: `session` says it has one to resume (the id stays the app's), `missing` that its folder is not there now. Open one with `run("new-agent", ["saved:<name>"])`. | |
| State | `theme()` | `{ name, dark, colour }`. `colour` is false without colour: draw states with words and shapes too. | |
| State | `settings()` | This extension's `[extensions.<id>]` from `config.toml`. | |
| Commands | `run(name, args)` | Run an app command by name, as `ctrl+space :` does; also `agent.send <agent> <text>` (types into an agent's terminal, **after the person says yes** in a panel the app draws; control characters are taken out and closing line breaks dropped; `refused`, with nothing typed, when they decline, while the agent asks for a permission, while another text waits for the person, for empty text, and for several lines to a program without bracketed paste: keep your text), `agent.new <folder> [prompt]` (opens New agent there, with the prompt filled in when given: the dialog stays open and Start stays the person's; one argument is the whole folder, spaces kept, so a view from before the prompt keeps working; from a second argument on, the rest is the prompt, joined with spaces; a blank folder or prompt is none), `shell.can <what>` (answers `true` or `false` with no side effect: whether this app takes what is named; `shell.can agent.new.prompt` is how a view checks before sending a prompt, and an app older than it refuses the name, which a view reads as `false`: send the folder alone, and the text another way, like `clipboard`), `open-file <path> [folder]` (the Files extension opens it in its File tab; refused, with the fix, when Files is not installed or is closed) `new-agent saved:<name>` (opens New agent filled in with a saved agent; Start stays the person's), `agent.open saved:<name>` (opens a saved agent's tab at once and goes on with its session; add `new` for a new session in its folder; answers `{ resumed }`) and `saved.remove agent <name>` or `saved.remove project <name>` (takes it out of `config-ade.toml`; its folder and its session stay), and `saved.add project <folder>` (saves that folder as a project in your `config-ade.toml`, named after it; answers `{ name }`; a folder that does not exist on this computer is refused, and one saved already answers the name it has), `fs.mkdir <path>`, `fs.rename <from> <to>`, `fs.trash <path>` and `fs.remove <path>` (make a folder, rename or move, move a file or a folder to this computer's Recycle Bin or Trash, delete a file or a folder with all it holds for good, on the focused agent's machine (`fs.trash` this computer's only: refused for an agent on another machine, with `fs.remove` as the fix; an Orrery older than it answers "not a command"), inside its folder; need `write = ["workspace"]`; the folder itself, `.git`, a path outside it or through a link out of it, and a rename onto a name already there are refused), `clipboard <text>` (copies up to 1 MB of text on this computer) and `reveal <path>` (opens this computer's file manager at a path inside the focused agent's folder; refused for an agent on another machine) and `open <path>` (the same path rule; opens the file with the app this computer gives its kind). Also a command another extension's view added with `command(...)`, with its arguments ([Another extension's command](#another-extensions-command)). | `write` for `fs.*`; `ui = ["run:<name>"]` for another extension's command |
| Commands | `command(name, handler)` | Add a command to the command list; returns a function that removes it. | |
| Commands | `openUrl(url)` | Open an `http`, `https` or `mailto` link in the person's browser or mail app ([Links](#links)). | `ui = ["links"]` |
| Commands | `openTab(surface, props)` | Open one of this extension's surfaces as a tab, or show it when it is open (one tab per surface). A string `title` in `props` names the tab (Files names its tab after the file); without it the tab has the surface's title. The view reads the props with `props()`. | |
| Machine | `exec(cmd, args, { cwd })` | Run a program to its end: `{ code, stdout, stderr, truncated }`. | `spawn` |
| Machine | `readTextFile(path)` | A file's text, up to 4 MiB. | `read` |
| Machine | `readTextPart(path, from)` | The part of a text file of any size that starts at byte `from`, 4 MiB at most: `{ text, from, to, size, modified, lossy? }`. It ends after its last line end (at a whole character when it holds none), so read each part from the last one's `to`, until `to` is `size`, and they join to the file; past the end the text is empty. `modified` (ms) or `size` other than the last part's: the file changed meanwhile, read it again. Keep what you hold small: a view has 256 MB. `code: "unsupported"`: the machine's Orrery is older and reads no part. An app older than it has no `readTextPart`, and a view that imports it by name does not start there: read it off `import * as app from "@getorrery/app"`. | `read` |
| Machine | `readImage(path)` | An image file as a `data:` URL for `Image` (png, jpg, jpeg, gif, webp, svg; up to 5 MB): wire call `view.image`, answering `{ mime, base64 }`. | `read` |
| Machine | `writeTextFile(path, text)` | Write a file. | `write` |
| Machine | `listDir(path)` | `[{ name, kind: "file" \| "dir" \| "link", size? }]`. | `read` |
| Machine | `watch(path, onChange)` | Calls `onChange(path)` when something under `path` changes; answers a function that stops it. | `read` |
| Machine | `live(folder, read, apply, opts?)` | A view kept up to date with its folder ([Live views](#live-views)): call `sync(folder(), desk.self.shown())` from an effect; `now()` reads at once; `stop()` when it goes. `GIT_REFS` as `opts` watches the repository's branches. | `read` for the watch; `spawn = ["git"]` for `GIT_REFS` |
| Machine | `processes()` | What Orrery runs on this computer, read when asked: `{ app, views, agents, extensions, remote }` ([Orrery's processes](#orrerys-processes)). | `read = ["processes"]` |
| Extension | `call(method, params)` | Call a method the extension's own process serves, declared in `[provides] calls = ["method", …]`; the node starts the process when it is not running. A method not listed is refused with the fix. | |
| Extension | `shared(key)` · `setShared(key, value)` | A value every view of this extension sees, while the app runs. A key ending in `@<pane id>` (`drafts@p1`) is one pane's: it goes when that pane closes. The key `unsaved`, an array of file names, says what a view that is not a pane has not saved: the app names them before it quits or updates (`docs: a.ts`, with your extension's id), until you set `[]`. A pane marks its items instead (`dirty`). | |
| Extension | `stored(key)` · `setStored(key, value)` | A value every view of this extension sees, kept across restarts ([Kept values](#kept-values)). | |
| Extension | `notify(text, { action? })` | A short notice in the footer; with `action: { label, run }`, its one button ([A notice with an action](#a-notice-with-an-action)). | |
| Extension | `desk.self.status(state)` | The state of this view's button in the strip and the pane switcher: a count, loading, failed or none ([The button's state](#the-buttons-state)). | |
| Extension | `closeSelf()` | Close this view's popup, as Esc does ([Close a popup](#close-a-popup)). | |
| Comments | `threads.of(session?)` · `threads.write(place, at?, session?)` · `threads.open(thread?, at?, session?)` | The session's comments: list them, open the app's box for the person to write one, open one ([Comments](#comments)). | the words of a comment on a file: `read = ["workspace"]` |
| Comments | `threads.find(place, text)` · `threads.place(file, text, lines, side?)` | Where a comment stands in a text now, or `null`; the place of some lines, with what finds them again. | |
| Extension | `worktreePath(top, branch)` | The folder New session makes a worktree of `branch` in, for the repository at `top` ([The worktree folder](#the-worktree-folder)). | |

The state calls are reactive: read them inside a component or an `effect` and it redraws when they change.

**Machine calls run on the node of the machine of `focused()`**, so a view works the same on another
machine. Each carries the extension's id and the surface's, filled in by the app: a view cannot claim another's.

#### Which session a view is on

`focused()`, every machine call, `fs.*`, `reveal` and `open` are of one session, which the app knows for each view:

| Your view is | Its session |
|---|---|
| A pane (`openPane`, `openItem`), and a viewer in Files | The one it was opened on, also while hidden or moved to another tab |
| A tab | The one it was opened on; opened again from another session, that one. Not while your extension shares `unsaved` names: the tab stays, and the footer says to save first |
| A dialog | The one in front when it opened, until it closes |
| A panel, the footer | The one in front, else the last one that was |
| A folder of its own, and its dialog | None: `focused()` is `undefined`, and calls run on this computer |

So a check and the write after it go to one machine, whatever the person brings in front between the two. When the session
is deleted or moved to another machine, or its machine's name now stands for another address, `focused()` is `undefined` and every call is `refused`: put the pane beside a session
on the same machine and it takes that one. `openItem` with `once` finds only a pane on the same machine.

**Every call that reaches a node answers a value, never throws for a denial:**

```ts
type Result<T> =
  | { ok: true; value: T }
  | { ok: false; refused: { why: string; fix: string } }   // [requires] or the person's grant: nothing ran
  | { ok: false; error: string; code?: string };           // it ran and failed, or the machine is not connected
```

A refusal names the fix, as in "`changes` may not run `gh`: its [requires] spawn lists git only" and "add "gh" to
[requires] spawn in its orrery.toml". Show both.

**A path that is not there answers `code: "missing"`** for `readTextFile`, `readImage`, `list` and `watch` (the
file, or a folder above it), and for `writeTextFile` into a folder that is not there. Branch on the code, not the words: it is an answer (show your empty state), not a
fault, so the app logs it at debug only and never sends it with the error reports.

### What you install is what a view gets

A view's calls are checked against its `[requires]` as its installed `orrery.toml` says them now. Installing the
extension, or updating it, is the approval: you install a view knowing what it does, so nothing asks again.
A refusal's fix names the line to add to `[requires]` in its `orrery.toml`.

- **What it asks for is shown before you install it:** `orrery install` lists it, and so do the list entry and the
  app's Add-ons. `orrery install` and `orrery ext dev` also record it as `[extensions.<id>] granted`; that record
  limits the extension's own process, not its views.
- **No view writes Orrery's own folders** (`~/.orrery` or `ORRERY_HOME`, any `.orrery/extensions`), so a view cannot
  rewrite an installed `orrery.toml` to give itself more.

Limits:

- **An update can grow a view's permissions with no prompt.** Read what a new version asks for in its list entry or
  Add-ons before you update.
- **A linked folder is the author's own:** a view allowed to write it can grow its own `[requires]`, and the window
  app does not ask again for it. Only installed copies are out of a view's reach.
- **`spawn` reaches past the folder guard.** A view allowed to run `orrery`, a shell or any program that writes files
  can change what that program can. Grant programs as you would a command you type.
- **The manifest is read again when it changes** (by its time and size): a rewrite within the same tick at the same
  size is seen at the next change.

### Orrery's processes

`processes()` answers one reading. `cpu` is a percentage of one core since the last call, `memory` bytes
resident, `frame` the milliseconds the app last took to draw that part:

```json
{ "app": { "pid": 24608, "cpu": 1.3, "memory": 220200960, "frame": 6.0 },
  "views": [ { "key": "files:tree", "ext": "files", "title": "Files", "frame": 0.5 } ],
  "agents": [ { "terminal": "t-01", "name": "claude · shop", "pid": 17564, "cpu": 2.0, "memory": 362807296,
                "children": [ { "name": "node", "pid": 18002, "cpu": 0.2, "memory": 63963136 } ] } ],
  "extensions": [ { "name": "lsp", "pid": 18344, "cpu": 0.3, "memory": 92274688 } ],
  "remote": [ { "name": "codex · api", "machine": "devbox" } ] }
```

- `app` is the app and the node that hosts its terminals, added up.
- `agents` are the agents' terminals on this computer, each with the processes it started, at any depth, flat.
- `extensions` are the processes started for extensions. `views` have no process: only a frame's time.
- `remote` names the agents on other machines. They are not measured.

It needs `read = ["processes"]` in `[requires]`: the list names every command an agent runs. Install shows it as
"read the list of Orrery's processes". Without it the call is refused with the line to add.

Limits: `cpu` is 0 on the first call (it is measured between two); a process that detaches from its agent is not
listed; `frame` is 0 in a window (`--window`); each call is a round trip that reads the system's process table
(tens of milliseconds), so read on a timer of seconds, not on every draw.

### Links

`openUrl(url)` opens a web page or a new mail with the person's own browser or mail app:

```toml
[requires]
ui = ["links"]
```

```tsx
import { openUrl } from "@getorrery/app";

const r = await openUrl("https://getorrery.dev/docs");
if (!r.ok) notify("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);
```

Install and consent show the entry as "open web and mail links in your browser or mail app". Without it the call
is refused with the line to add.

Limits:

- **Only `http`, `https` and `mailto`.** `file:`, another app's scheme (`vscode:`, `ms-settings:`), an address
  with no scheme or with a line break is refused, saying so: those would reach past `read` and `spawn`.
- **Ok means the system took the address,** not that a page loaded or a mail was sent.
- **It opens on this computer,** even when the focused agent runs on another machine.
- **Added by an update, the entry is approved by installing it** (no prompt).
- **JSX views only for now.** A Rust view has no `open_url` yet.

### Kept values

`stored(key)` reads, and `setStored(key, value)` keeps, a JSON value for this extension that comes back after the app
restarts: Review keeps its unsent comments this way. `stored` is reactive and every view of the extension sees a new
value; `setStored` answers a `Result`, and `null` removes the key.

```tsx
import { notify, setStored, stored } from "@getorrery/app";

const draft = () => stored<string>("draft") ?? "";
const r = await setStored("draft", "half a thought");
if (!r.ok) notify("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);
```

It needs no `[requires]`: an extension only ever reads and writes its own values. The app keeps them as runtime
state, `state/views/<id>.json` under the Orrery home, never in `config.toml`.

Limits:

- **64 KB per extension, all keys together** (the file's JSON). A write past it is refused, nothing changed, with the
  fix "store less". Keep a queue or a draft, not a cache of what can be read again.
- **Each `setStored` writes the file.** Typing writes on every key: wait for a pause first (Review waits 400 ms), and
  a quit inside that wait loses the last change.
- **Never another extension's values.** Not for settings either: what a person chooses goes in `[settings]`
  ([Settings](#settings)), where `config.toml` reproduces it.
- **Two windows, or two running apps, keep each other's keys:** each save reads the file again and changes only its
  own key. Two saves of one key: the last wins. An edit made by hand shows after a save or a restart.
- **A damaged file is set aside** as `<id>.json.damaged` (only the newest one is kept), the extension starts empty, and
  the person is told. A file that cannot be read is never written over: `setStored` is refused until it can.
- **At most 64 calls of one extension wait for the disk;** the next one is refused. Wait for a `setStored` before the
  next one.
- **On this computer,** whatever machine the focused agent runs on; removing the extension leaves its file.
- **Needs an Orrery home** (`ORRERY_HOME`, else `~/.orrery`): without one `stored` reads nothing and `setStored` is
  refused with the fix.
- **New in this release:** a view that imports `stored`, `setStored`, `closeSelf` or `worktreePath` does not load in
  an older app.

### Close a popup

`closeSelf()` closes this view's popup, as Esc does, and gives the keys back to what had them: call it once the
popup's work is done (Browser's "Open a web page" closes once the page opened).

Limits:

- **Only the popup open now,** and only by its own view (`place = "popup"`): any other caller is refused, "this view
  is not the popup open now". A popup under a screen or dialog the app drew over it counts as closed.
- **Panes close with `desk.closePane`,** tabs by the person.

### The worktree folder

`worktreePath(top, branch)` answers the folder New session would make a worktree of `branch` in, for the repository
whose top folder is `top`: `[new-session] worktrees` of `config-ade.toml` (`{repo}` is the repository's folder, a
leading `~` the home folder) with the branch's name added, else `<repo>-worktrees/<branch>` beside the repository.
Worktrees makes its new worktrees there, so the two agree.

Limits:

- **A path only:** nothing is made or checked; make it with `exec("git", ["worktree", "add", …])` (`spawn = ["git"]`).
- **The branch's name is made safe for a folder:** each run of characters other than letters, digits, `.`, `_` and
  `-` becomes one `-`.
- **This computer's setting,** even for an agent on another machine.
- **Both parts are needed:** an empty `top` or `branch` is refused.

### A notice with an action

`notify(text, { action: { label, run } })` puts the notice in the footer with one button, on the line the app's own
Undo uses: pressed, `run` is called in your view, and a string it returns (or resolves to) is said in its place. Plain
`notify(text)` is unchanged.

```ts
import { notify } from "@getorrery/app";

notify(`Deleted note "${title}"`, { action: { label: "Undo", run: () => (restore(note), "Note restored") } });
```

Limits:

- **One action, text only** (no icon); a newer notice with an action replaces the one shown.
- **Gone after 8 s** or its ✕, as the app's Undo. Pressed, it runs once.
- **The label is 1 to 24 characters.** A longer one, or none, is dropped and logged: the text still shows, with no button.
- **The code never leaves your view:** the app holds the label and an id of its own; a press goes back to the view
  that sent it, and to no other. A view that closed or reloaded meanwhile runs nothing.
- **The line starts with your extension's id** (`notes: Deleted note …`), so it never passes for the app's own.
- **A JSON surface or a Rust view** has no `action`: its notice is text.

### The button's state

`desk.self.status(state)` sets what your view's button shows after its title: the pane header's view button, the strip's
tab of a `tab` view or of your pane alone, and the right of its row in the pane switcher. Every view has it, a pane's
and a `[surface.*]`'s alike; it only ever sets its own.

| `state` | Shows |
|---|---|
| `{ count: n }` | The number, muted. `0` shows nothing; over 99 reads `99+`. |
| `{ loading: true }` | A ring in the count's place, after 300 ms. The last count is kept and comes back with the next count. |
| `{ failed: "why" }` | The count in the error colour (no count: `✗` alone), `why` as its tooltip. |
| `null` | Nothing. |

```ts
import { desk } from "@getorrery/app";

void desk.self.status({ loading: true });
const r = await readNotes();
void desk.self.status(r.ok ? { count: r.value.length } : { failed: r.why });
```

Limits:

- **One at a time:** a count, loading or failed.
- **Hidden while the view is shown,** except loading.
- **Loading left on 30 s** shows as failed, "no answer": a view that crashed mid-read never spins forever. With
  reduced motion the ring does not turn.
- **Checked by type, fail closed:** `count` is a whole number, 0 or more; `failed` is 1 to 200 characters; one field
  only; `loading` is only `true`. Anything else is refused with the fix and the state does not change.
- **Forgotten with the view:** its pane closing, its extension removed or stopped.
- **No colour:** the count is a number and a failure without one is `✗`.
- **New in this release:** a view that calls it is refused by an older app.

### Live views

A view of the session's folder (a list of branches, worktrees, tickets) stays current without a refresh key, and does
no work while it is not drawn:

```tsx
import { desk, followed, live, sessionLabel, GIT_REFS } from "@getorrery/app";
import { cleanup, computed, effect, Muted } from "@getorrery/app/ui";

const cwd = computed(() => followed()?.cwd);
const feed = live(cwd, loadWorktrees, (list) => worktrees.set(list), GIT_REFS);
effect(() => feed.sync(cwd(), desk.self.shown()));
cleanup(feed.stop);
// r: feed.now(); in the header: <Muted numberOfLines={1}>{sessionLabel()}</Muted>
```

Shown with a folder, `live` reads once and watches it; a burst of changes reads once, a second after the last
(`SETTLE_MS`). Hidden, it unwatches and reads nothing; shown again, it reads once. A folder change reads the new one
150 ms after the last switch, and an answer for a folder already left is dropped. `opts.watchOf(dir)` names what to
watch (default the folder), `opts.wakes(path)` which changed paths read again. `GIT_REFS` watches the repository's git
folder and reads again when a branch, HEAD, a tag or a worktree changes, never for an edited file.

Limits:

- **A watch needs `read` on its path.** Refused, the view gets no live updates and says nothing: `now()` still reads.
  A worktree's git folder sits in its main checkout: with no session there, `GIT_REFS` is refused that way.
- **What has no event is not watched.** A pull request's checks on GitHub change with no file changing: read them
  again on a timer of your own, and only while something is pending and the view is shown.
- **A view's own write wakes it too:** one more read, a second later.
- **Paths are compared with forward slashes and, for the watched folder itself, without case.** A node that lost
  changes (a build outran the watch) names the watched folder: that always reads again.
- **`followed()` remembers the last focused agent per view,** not across a restart of the view.

### Comments

The person comments on what they read, wherever they read it: a line in Files, a change in Review, a ticket. The app
keeps the comments of a session as threads, and draws the box to write in, the list, **Resolve** and **Send**. Your
view says where a comment is and draws its circle there.

A **place** is what the comment is about:

- **lines of a file:** `{ file, lines, side?, quote?, before?, after?, label? }`. `file` is from the repository's top (no
  repository: from the session's folder). `threads.place(file, text, [12, 14])` makes one from the file's text.
  `side: "old"` is a deleted line of a diff, numbered in the text before the change;
- **a spot of a picture:** `{ file, picture: { id, x, y } }`, or `label` in place of `file` for a picture that is in no folder of the
  session. `x` and `y` are percents from the top left, 0 to 100. The app adds `n`, the number of the spot on that picture;
- **a thing of your own:** `{ at, label, quote? }`. `at` is its id in your extension, `label` its name for the person;
- **`{}`:** the session's whole work.

A ticket the person can comment on:

```tsx
import { notify, threads } from "@getorrery/app";
import { IconButton, Text, ThreadMark, View } from "@getorrery/app/ui";

export function Ticket(p: { id: string; title: string; body: string }) {
  const mine = () => threads.of().filter((m) => "at" in m.place && m.place.at === p.id && m.state === "open");
  const comment = async (e: any) => {
    const r = await threads.write({ at: p.id, label: `Ticket ${p.id} · ${p.title}`, quote: p.body }, e);
    if (!r.ok) notify("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);
  };
  return (
    <View style={{ flexDirection: "row" }}>
      <Text>{p.title}</Text>
      {mine().map((m) => <ThreadMark of={m} onPress={(e) => void threads.open(m.thread, e)} />)}
      <IconButton icon="chat" title="Comment" onPress={(e) => void comment(e)} />
    </View>
  );
}
```

- **`of`** is reactive. Each entry has `thread` (its id), `place`, `state` (`open` or `resolved`), `comments` and
  `toSend` (counts), `by` (who began it) and `words` when your view may see them.
- **`write`** opens the box at the press you hand it (the event of an `onPress`, or `{ x, y }` in your view's points)
  and answers `{ thread }`, or `null` when the person closed it with nothing written.
- **`open`** shows a thread's card; with no thread, the session's list.
- **`find`** looks for a file's place in the text as it is now: `{ lines, as }`, where `as` is `same`, `moved` or
  `changed` (its text went, the lines around it did not). `null`: nowhere, or in two places it cannot tell apart.
- **`picture`** gives a png or a jpg to comment on: `{ id, src, width, height, file, kept, session }`. Draw `src`, and give `id` back in
  the place. `file` is the name its places have, from the top of the session's repository. In `write` you can give that or the
  absolute path. A photo that its EXIF data turns comes upright, and the percents are of that. Draw the spots of the threads
  whose `place.picture.id` is this `id`: the others are on an earlier picture of the same file. `kept` says it is the app's own copy,
  which has no `file`, never changes and which `watch` refuses. It needs `[requires] read`:

  ```ts
  const r = await threads.picture(path);
  if (r.ok) await threads.write({ file: path, picture: { id: r.value.id, x: 41.2, y: 18.5 } }, e);
  ```

- **`session`** is a `DeskSession.sessionId` or an `Agent.id`; left out, the session `followed()` names.
- **In a diff,** give `DiffView` an `annotations` entry per thread and draw `ThreadNote` in `renderAnnotation`;
  **beside a line,** float a `ThreadNote` with `onClose` ([Comments in your view](components.md#comments-in-your-view)).
- **To show your own thing from the app's list,** add the command `<your extension's id>.show-comment` in a view that always
  runs. The app shows the session first, then calls it with the session's name and the place as JSON, `{ at, label, quote }`,
  and never a word of the comment. An agent can begin a thread with any `at` (`orrery.thread.add` with `in`), so check it:

  ```ts
  command("board.show-comment", ([session, place]) => {
    const { at } = JSON.parse(place);
    void showTicket(session, String(at));
  });
  ```

- **To open the pictures the person comments on,** add the command `open-picture` in a view that always runs, as Files does.
  The app calls it with the picture's path, the session's folder, and `"comment"` when the next press is to comment. After a
  paste and from the list, it runs the first one it finds; with none, it offers nothing.
- **In a test,** the double's `state.threads` (by `sessionId`, with that session in `state.desk`) is what `of` lists.
  `write` adds one, or answers the table's `threads.write` (`null`: the person closed the box). `picture` answers the
  table's `threads.picture <path>`.

Limits:

- **Only the person writes, resolves and sends,** in the app's card. No call does it for them, and none reads a draft.
- **`write` and `open` need the keys:** call them from a press or a key in your view. From a timer or a view the
  person is not in, they are refused.
- **Words are kept back:** a view whose extension cannot read the workspace gets the places and the counts of file
  comments, not their words nor the quote. It gets the words of its own `at` places. `ThreadNote` then says how many
  there are and to open the thread.
- **No session, no comment:** `of` is empty, `write` and `open` are refused with the fix. The threads belong to a session
  on this computer, not to the repository: a colleague does not see them, and deleting the session deletes them.
- **A place is found by its text,** never by its number alone. A renamed file loses its circles until it has its old name.
  A text over 2 MB is not searched: a comment there shows only while its lines have not moved.
- **A picture is a png or a jpg,** up to 5 MB and 40 million pixels, in the folder of a session of this computer. Any other is
  refused with the fix, and so is the 21st picture of a session. A `write` on a file that changed since `picture` gave it is
  refused: ask for it again. An app from before this has `threads` without `picture`: look before you call.
- **Without `<id>.show-comment`** a thread pressed in the app's list opens its card, and the card has no **Open**.
- **`view` in an `at` place is written by the app** and dropped from what you send.
- **Not in a Rust view** yet, and not in the terminal.
- **An older app has no `threads`,** and a view that names it in `import { threads }` does not load there. To support
  both, `import * as app from "@getorrery/app"` and look at `app.threads` before you call.

`review.comment`, Review's command that queued a comment before, still works: the app moves what it queues into
threads. It is deprecated, with no end date set yet: write with `threads`.

### Another extension's command

`run(name, args)` reaches a command another extension's view added with `command(name, handler)`; the handler
gets `args`. The caller's manifest names each such command, here `board.open` of a `board` extension:

```toml
[requires]
ui = ["links", "run:board.open"]
```

```tsx
await run("board.open", ["T-12"]);
```

Install and consent show it as "run board.open, a command of another extension", and `run:files.write` as "write files in the
folders of your sessions". Without it the call is
refused with the line to add.

Limits:

- **Ok means delivered, for a command with no description,** never the handler's result: its answer does not come
  back. A [described command](#described-commands) returns its result.
- **Free without an entry:** the app's own commands, a command of the caller's own extension, and `open-file`.
- **The other view must be loaded.** A command nobody declared yet answers "not a command, or its extension is not
  installed or its view not loaded"; a closed view's command is refused with the key that shows views again.
- **The app's own command names win.** A view that declares `new-agent` never gets it from `run`.
- **One entry per command name, no patterns.** `"run:board.*"` matches nothing.
- **The app's session actions** are named the same way: see [The app's session actions](#the-apps-session-actions).

### Described commands

A command can say what it is: a title, a description, the fields it takes and what it returns. Then the app checks each call's input before your handler runs, hands your handler the caller, and gives the handler's result back to whoever ran it. A menu item, the palette or an agent can use a command only if it is described.

In the manifest, so it is known before the view loads (an `[action.<id>]` with no `on`, `icon`, `when` or `run`; [Manifest](manifest.md#a-described-action)):

```toml
[action.comment]
title       = "Comment on a line"
description = "Adds a review comment on one line of a file."
exposed     = true

[action.comment.input]
path = "string"
line = { type = "number", optional = true }
```

In code, in TypeScript:

```tsx
import { command, run } from "@getorrery/app";

cleanup(
  command(
    { id: "review.comment", title: "Comment on a line", description: "Adds a review comment on one line of a file.",
      input: { path: "string", line: { type: "number", optional: true } },
      returns: { id: "string" }, exposed: true },
    async (input, caller) => ({ id: await addComment(input.path, input.line, caller.kind) }),
  ),
);

const r = await run("review.comment", { path: "src/a.ts", line: 12 }); // { ok: true, value: { id: "…" } }
```

In Rust, `command_with(&Action { … })`; the call arrives as the event `command:<id>`, and you answer it with `answer(&event, Ok(value))` or `Err(message)`. `run_action(id, &input)` runs one and returns its result.

How it works:

- **The id is `<extension>.<id>`:** `[action.comment]` of extension `review` is `review.comment`, and that is the name `run` and the code's `id` use.
- **Both forms are one structure,** and either is enough. When both describe one id they must agree on `title`, `description`, `input`, `returns` and `exposed`, or `command` is refused naming the two lines.
- **The input is checked** before the handler runs: every field not marked `optional` is there, each has its type, and a field the descriptor does not name is refused (a typo does not pass). A refusal names the field and what it wants.
- **The result is checked** against `returns` when given, before the caller gets it.
- **The handler's `caller`** says who ran it: `kind` is `extension`, `menu`, `palette`, `key` or `agent`; `ext` names the calling extension; `session` and `node` are there when the call has them (an agent's does).
- **Another extension** still names it under `[requires] ui = ["run:review.comment"]`; nothing about consent changed.
- **`exposed`** lets `orrery command` reach it. The default is `false` ([What agents can do in the app](../automate/agents-in-the-app.md)).
- **A command with no description works as before:** an untyped argument list, no result, not listed anywhere.

Limits:

- **A call times out after 30 seconds.** A handler that does not answer in time fails the call, saying which view to look at.
- **A Rust view that runs its own described command with `run_action` waits for itself:** it fails after 30 seconds. Call the code directly.
- **The input is checked one level deep:** an `object` or `array` field is checked for its type, not its contents.
- **A command declared only in code is unknown while its view is closed:** it is not listed and cannot back a menu item then. Declare it in the manifest to have it always. A call to a manifest-declared command loads the view first, which takes its memory and a moment on the first call.
- **A refused descriptor** (a wrong field type, or code and manifest that disagree) is shown in the view's block with the fix, and the view keeps running without that command.
- **A described command is a public contract.** Changing its input breaks the callers that depend on it, and there is no version rule: they fail with the field named until they are changed.

### The app's session actions

A view runs `orrery.session.list`, `open`, `focus`, `rename`, `create` and `remove` with `run`, each one declared:

```toml
[requires]
ui = ["run:orrery.session.list", "run:orrery.session.rename", "run:orrery.session.create"]
```

```js
const { sessions } = await run("orrery.session.list", {});
await run("orrery.session.rename", { id: sessions[0].id, name: "stripe-retry" });
await run("orrery.session.create", { agent: "codex", prompt: "Fix the double refund." });
```

Inputs and results are in [What agents can do in the app](../automate/agents-in-the-app.md#sessions). The footer names the extension's title when a view renames, creates or removes. `create` and `remove` have [their own limits and questions](../automate/agents-in-the-app.md#limits-of-create-and-remove).

- **Without the `ui` line the run is refused**, with the line to add.
- **The id is `desk.sessions()`'s `sessionId`**, not its `id` (the name).
- **A view has no `current`:** it is no session.

### Menus

The desktop's menus have names (`app.session`, `app.folder`, `app.tab`, `app.pane-tab`, `app.overflow`, `app.caret`; [Manifest](manifest.md#menu)). Another extension adds an item to one with `[[menu]]` in its manifest, and the app draws it: you write no code for that.

A view's own menu can take items too, if the view publishes it. `publishMenu(name, subject)` names the menu `<extension>.<name>` and says what its subject holds; draw what `items(subject)` returns at the bottom of your menu, under one rule, icon then text, and call `run(item, subject)` when one is chosen:

```tsx
import { publishMenu } from "@getorrery/app";

const fileMenu = publishMenu("file", { path: "string" }); // others write [[menu]] on = "files.file"
// in the menu: fileMenu.items({ path }) → items; on choose: await fileMenu.run(item, { path })
```

Limits:

- **A menu that is not published cannot be added to.**
- **Items are read when you publish the menu:** publish again after an install to see new ones. An item whose action does not fit the subject is left out and logged.
- **`run` gives the action only the fields of the subject it takes,** and the caller is a `menu`.
- **An item of a stopped extension** comes back with `stopped: true`: draw it greyed, saying so; `run` is refused with the way to start it.
- **`when` is the item's fixed condition,** not live state.

### Components and keys

`@getorrery/app/ui` has Orrery's own components ([Components](#components)) and re-exports nsh's from the one
nsh version the app pins (0.6.1): `View`, `Text`, `Scroll`, `List`, `Image`, `Canvas`, `Overlay`,
`ErrorBoundary`; `Input`, `Checkbox`, `Select`, `Table`, `DataTable`, `DiffView`, `Editor`, `Dialog`, `Tooltip`,
`Progress`, `Toast` and the rest of `nsh/base` (its `Button`, `Tabs`, `Tab`, `Toggle` and `Tree` are Orrery's); and `signal`, `computed`, `effect`, `batch`, `untracked`, `cleanup` and `keymap`. `If` and `Each`
need no import. `Each` hands its child accessors: `{(item, i) => <Text>{item().name}</Text>}`. A view redraws
where a JSX expression reads a signal (`{state() ? a : b}`, `{body()}`); a function child of `If` runs once,
so read changing state in an expression instead. Their props are in the [nsh elements](https://nsh.dev/elements/). Import them from
`@getorrery/app/ui`, never from `nsh`: the app owns which nsh runs.

Keys are `keymap.bind`, removed in `cleanup`:

```tsx
cleanup(keymap.bind("s", () => void stageSelected(), { when: "notEditing" }));
```

A view's keys work while its block has the focus; the leader and every key of an agent's terminal stay the
app's.

## Components

The app's own look, in the graphite palette the shell draws with: a view beside the agent looks like the app.
Import them from `@getorrery/app/ui`; without colour (`NO_COLOR`) every tint goes, a button reads `[Label]` and a
selection is bold, so each one still reads.

| Component | Props |
|---|---|
| `Button` | `text` (or a text child), `kind`: `primary`, `secondary` (default), `danger`, `ghost`; `disabled`, `onPress` |
| `IconButton`, `Close` | `icon`, `tone`, `onPress`, `busy` (its work runs: a still ring in place of the icon, a press does nothing); `Close` is the ✕ (`dim`, `onPress`) |
| `Kbd` | `k` (or a text child): a key chip |
| `Badge` | `text`, `tint`: `ok`, `at`, `er`, `lv`, `ac`, `d`; `panel` (over a panel); or `fg`, `bg` |
| `Chip` | `text`, `on`, `onPress` |
| `Tabs`, `Tab` | `Tabs` holds `Tab`s: `title`, `on`, `glyph`, `glyphTone`, `count` (a muted badge after the title: 0 or none hides it, over 99 reads `99+`; a number only, no colour), `onPress`, `onClose` (draws ✕) |
| `Toggle` | `options` (`["Tree", "Flat"]`), `value`, `onChange(value)`: segmented; the chosen one in the accent, bold |
| `Row` | `text` (or a child), `note` (dim, after the text, cut first in a narrow panel), `indent` (cells before the glyph: a tree's depth), `glyph`, `glyphTone`, `bold` (a folder's name), `trailing` (short, at the row's end: an element, or spans `[["+8", "ok"], [" -3", "er"]]` drawn flush right, which a Rust view can send), `selected`, `quiet` (selected shows the tint only: the glyph keeps its colour, the text its weight), `dim`, `panel`, `onPress`; tints on hover |
| `Section` | `title`, `right` (flush right), then its rows as children |
| `StatusMark` | `mark`: `M`, `A`, `D`, `R`, `?`, `U` (git) or `●` (a folder holding a change) |
| `Notice` | `kind`: `ok` ✓, `at` ◆, `er` ✗, `info` ●; `text`, `panel` |
| `Field` | `label`, then every prop of nsh's `Input` |
| `Divider`, `Rule` | `width` in cells (80 when not given), `tone` |
| `Muted`, `Dim` | text in `--ink-3` and `--ink-4` |
| `Seg` | `options` (`{ value, icon?, label }`), `value`, `onChange(value)`, `text` (labels after the icons): a segmented switch of icons; a terminal draws a `Toggle` |
| `Spacer` | `size` in points (whole cells in a terminal), or all the room that is left |
| `sortRows(rows, sort)` | a copy of `rows` ordered by `{ key, desc? }`: numbers as numbers, the rest as text; what `TableView` sorts with |
| `Markdown` | a GitHub Markdown document, drawn for reading: code cards, tables; raw HTML shows as text; links open outside the app. `loadImage(src)` loads an image (`mdImages(file)` from `@getorrery/app` is one: a relative `src` against `file`, a web URL as it is, a file through `readImage`, under your `[requires] read`); `links="report"` with `onLinkPress(e)` hands links to your view instead. Recipe: [A Markdown file's preview](components.md#a-markdown-files-preview) |
| `Logo` | Orrery's mark, `size` points square (24), `wordmark` beside it; a terminal draws `◉` |
| `Tree` | nsh's Tree props, plus `mark(entry)`: one ▸/▾ per folder and the entry's `StatusMark`. A `renderItem` of your own draws the row instead |

`palette` holds the tokens (`ink`, `d`, `ac`, `ok`, `at`, `er`, `sel`, …), `tone("ok")` gives one, or nothing
without colour, and `colour()` says whether colour is on.

```tsx
import { notify } from "@getorrery/app";
import { Button, Row, Section, StatusMark, Toggle, signal } from "@getorrery/app/ui";

export default function Changes() {
  const mode = signal("Tree");
  return (
    <Section title="Changes" right={<Toggle options={["Tree", "Flat"]} value={mode()} onChange={(v) => mode.set(v)} />}>
      <Row glyph="▸" text="src/main.rs" trailing={<StatusMark mark="M" />} selected />
      <Row glyph=" " text="README.md" trailing={<StatusMark mark="?" />} />
      <Button text="Commit" kind="primary" onPress={() => void notify("Committed")} />
    </Section>
  );
}
```

A Rust view names the same components with `el`; props are JSON, events are reported as usual:

```rust
use orrery_view::{el, json, Node};

fn render(&self) -> Node {
    el("Section").prop("title", "Changes")
        .child(el("Toggle").prop("options", json!(["Tree", "Flat"])).prop("value", "Tree").on("change", "mode"))
        .child(el("Row").prop("glyph", "▸").prop("text", "src/main.rs").prop("selected", true))
        .child(el("StatusMark").prop("mark", "M"))
        .child(el("Button").prop("kind", "primary").text("Commit").on("press", "commit"))
}
```

### Limits

- **Only these names, built on nsh.** A component nsh cannot draw cannot be invented in a view; it is added to
  `@getorrery/app/ui` first.
- **nsh's own `Button`, `Tabs`, `Tab` and `Toggle` are not reachable** from `@getorrery/app/ui`: Orrery's replace
  them, with the props above.
- **A Rust view passes JSON only:** no `Tree` `mark` or `renderItem` function and no `Row` `trailing` element.
  Put the mark beside the row as its own `StatusMark`.
- **A Rust view draws in colour until the app's state reaches it,** a moment after it opens without colour.
- **One row each, in cells.** `Divider` draws `width` cells; it does not stretch to its block.

### On the desktop

Orrery Desktop draws the components in their desktop form: proportional type, padding, rounded corners, a highlight
under the pointer. A view made of these components needs nothing more.

Each component also has a terminal form, for a host that draws in character cells. `desktop` is `true` in Orrery
Desktop and `false` in such a host. Read it to draw something of your own for each over the same logic; `ds` has the desktop's fonts (`ds.ui`, `ds.mono`) and surfaces (`ds.bg`, `ds.panel`, `ds.well`,
`ds.hair`, `ds.hair2`).

```tsx
import { desktop, ds, Row, Text, View } from "@getorrery/app/ui";

export default function Panel() {
  return desktop ? (
    <View style={{ padding: 12, gap: 8, backgroundColor: ds.panel }}>
      <Text style={{ fontSize: 16, fontWeight: "600" }}>Changes</Text>
      <Row text="src/app.ts" glyph="M" glyphTone="at" />
    </View>
  ) : (
    <Row text="src/app.ts" glyph="M" glyphTone="at" />
  );
}
```

A Rust view asks the same with `orrery_view::desktop()` (or `state().theme.desktop()`): `theme().name` is `desktop`
there, `terminal` in a host that draws in cells. Read it once, in `init`. On the desktop, send a
`TableView` rather than columns padded with spaces, which do not line up in proportional type.

```rust
fn init(&mut self, _props: Value) { self.desktop = orrery_view::desktop(); }
```

#### The desktop's components

These draw a desktop form and a terminal form, like the ones above. Import them from `@getorrery/app/ui`; a Rust
view names them with `el`.

| Component | Props |
|---|---|
| `Icon` | `name` (one of `ICONS`: `file`, `folder`, `git`, `branch`, `commit`, `refresh`, `plus`, `trash`, …; or any one character), `size`, `tone` or `color`. A terminal draws one character |
| `FileIcon` | A file's icon by its `name` (`a.test.ts`, `Cargo.toml`), in its own colours, `size` 16 by default. `TreeRow` draws it for a file. The desktop only: a terminal draws the plain file character. By name only, no globs; an unknown name is the plain file |
| `IconButton` | `icon`, `title` (its tooltip), `active`, `size`, `tone`, `onPress` |
| `Modal` | `title`, `width`, `footer` (a row of `Button`s), `onClose` (`esc` and a press outside call it), its content as children |
| `MenuList`, `MenuRow`, `MenuRule`, `MenuLabel` | `MenuList` is a menu's box (`width`, `style`; 180 to 320 points on the desktop): it only draws, so place it. `MenuRow`: `text`, `icon` (every item leads with one), `keys` (dim at the right), `checked`, `danger`, `disabled`, `onPress`; 24 high, text 13. `MenuRule` is its divider, `MenuLabel` a group's title |
| `openMenu`, `MenuHost` | Desktop: `openMenu(entries, pick, at, onClose?)` opens the board's menu under `at` (`{ x, y, w?, h? }`, window points), with the keys and the placing done; `entries` are `{ id, label, icon, keys?, danger?, disabled?, checked?, sub? }`, `"sep"` or `{ section }`; `pick` gets the id. `MenuHost` must be mounted once in the window; `closeMenu`, `menuOpen` |
| `Pick` | A dropdown: `options` (strings, or `{ value, label, icon }`), `value`, `onChange`, `placeholder`, `width`, `disabled`, `label` (what a screen reader says). On the desktop it opens a menu under it, the chosen option checked, a filter field past ten options. A terminal draws ` value ▾ ` and a press moves to the next option |
| `OnOff` | A switch: `on`, `label`, `onChange`, `disabled`. A terminal draws `[on]` or `[off]` |
| `Check` | A checkbox: `checked`, `mixed`, `label`, `onChange`, `disabled` |
| `TableView` | `columns` (`{ key, title, width, align, mono }`), `rows`, `sortable` (a press on a header sorts), `onPress(row, i)`, `empty`. For thousands of rows, `scroll` in place of `rows`: `{ count, rows(from, to), show?, first?, onFirst? }`. The table then fills its box, keeps its titles in view, scrolls both ways and asks `rows` only for those in view and 50 around them; `show` is a row to bring into view and pick, from 0, `first` one to put at the top with nothing picked, and `onFirst(row)` says which is at the top, so a file can open again where it was left; and a column's `fixed` keeps it at the left. Its cells are text on one line; the arrows, Page Up and Down, Home and End move the picked cell and `ctrl+c` copies it, its line breaks as spaces, so draw one a view. `scroll` is for the desktop only, and `sortable` and `onPress` do nothing with it |
| `Empty` | An empty state: `text`, `icon`, `body` (dim), `action` (one `Button`) |
| `Loading` | `text` (what is being read), `rows` (bars as tall as the rows that replace them) |
| `SearchField` | nsh's `Input` after a search icon; every `Input` prop |
| `Splitter` | A drag handle between two panes: `vertical`, `onDrag(dx, dy)`, `onEnd(dx, dy)` |
| `AgentIcon` | A launcher's chip: `glyph`, `color`, `size` |
| `ThreadMark`, `ThreadNote`, `ThreadsLost` | A comment's circle, its words between the lines of a diff or beside a line, and the line that counts those with no place left ([Comments in your view](components.md#comments-in-your-view)) |
| `DiffStay` | `DiffView` for texts that change while they are read: the change at the top stays at its height ([its limits](components.md#comments-in-your-view)) |
| `Kept` | A pane that holds a `List` and shows only while `on`: hidden, never taken out, or the list can come back with blank rows. Make it once, outside any expression. An older app has none: `kit.Kept`, from `import * as kit` |
| `Stack`, `Columns` | Children in a column or a row, `gap` points apart (12 and 8 by default); `Columns` takes `align` |
| `Tip` | `text` shown while the pointer rests on its children; a terminal shows the children only |

**One line of text is a style key.** nsh reads `numberOfLines` from the style, never as a prop: `<Text
numberOfLines={1}>` wraps. Spread `clamp(n)` into the style; it keeps a terminal's frame as it is:

```tsx
import { clamp, Text } from "@getorrery/app/ui";

<Text style={{ ...clamp(1), flexShrink: 1, minWidth: 0 }}>{path}</Text>
```

A shrinking one-line text in a row also needs `flexShrink: 1, minWidth: 0`.

Limits:

- **A view gets the kit built into the app it runs in.** A component newer than the installed Orrery is not
  there: the view fails to load, with the error. Use only what the Orrery you target has.
- **`ds` and `palette` change with the theme**: read them as you draw, never into a constant.
- **A view is a window of its own** on the desktop: a `MenuList`, a `Pick`'s list or a `Modal` it draws stays inside
  its block, cut at its edges. `openMenu` in a view needs its own `MenuHost` and stays inside the view too; only the
  shell's menus show over the views.
- **`openMenu` is the desktop's:** a terminal has no `MenuHost`; draw a `MenuList` there.
- **The host sets `desktop`,** when the view starts. A view cannot change it, and it does not change while the
  view runs.
- **Cell arithmetic still draws, on 8-point steps.** `CW`, `CH`, a string padded with spaces or a rule of repeated
  characters lines up on a grid there, in proportional type. Use `Row`'s `indent`, `note` and `trailing`, and a
  `View` with `gap` and `padding`, to draw well in both.
- **Sizes differ.** A `Row` is one cell high in a terminal and 28 points on the desktop; never position by counting
  rows.
- **`Divider`'s `width` is optional on the desktop:** without it the rule is as wide as its box.
- **The system's fonts draw** (Segoe UI, Cascadia Mono on Windows) until Orrery ships its own.
- **Windows and macOS only.** There is no Orrery Desktop for Linux.

## Test it

`@getorrery/app/testing` is a double of the app: it records every call, answers from a table, and simulates
refusals, errors and watches. Test the logic, kept in a plain `.ts` module beside the view:

```ts
import { createDouble, execOk, refuse } from "@getorrery/app/testing";
import { loadChanges } from "../views/changes";

const app = createDouble({
  answers: {
    "exec git status --porcelain=v1 -z": execOk(" M a.ts\0"),
    "exec git diff --numstat -z": execOk("1\t0\ta.ts\0"),
    "exec git diff --cached --numstat -z": refuse("`changes` may not run `git`", 'add "git" to [requires] spawn'),
  },
}).install();

const r = await loadChanges("/p");   // { ok: false, why: "`changes` may not run `git`", fix: … }
app.calls;                          // every call, in order
app.change("/p/a.ts");              // fire the watches under /p
app.uninstall();
```

A described command your view added answers a `run` of it from the double, as the app would, so a test of a view that calls another's command needs no table entry. To test your own handler, call `app.runAction("review.comment", { path: "src/a.ts" }, { kind: "agent" })`: it checks the input against the descriptor (a refusal names the field), gives the handler the input and the caller, and resolves to `{ ok: true, value }` or the refusal. `publishMenu` lists what the table's `menu <name>` key holds.

The table's key is the call spelled out: `exec <cmd> <args>`, `read <path>`, `write <path>`, `list <path>`,
`watch <path>`, `call <method>`, `run <name>`, `openTab <surface>`, `openUrl <url>`. A machine call with no entry
answers an error naming the missing key; `write`, `watch`, `run`, `openTab` and `openUrl` answer ok when absent. `setStored <key>` and
`closeSelf` answer ok when absent; `worktreePath <top> <branch>` answers an error. `createDouble({ stored: { key: value } })`
stands in for what a previous run kept. `app.statuses` lists every `desk.self.status`; `app.pressAction()` presses the last notice's action, as the footer would, and answers what `run` returned. `refuse(why, fix)` and
`fail(error, code?)` make the other two answers.

## Panes

A pane is a place in a tab of the [desktop app](../use/desktop.md), beside a session's terminal, that an extension
fills. A view of `place = "pane.right"` sits inside the pane of a session and follows it; a pane is a pane of the
tab itself: the app groups it with the others, drags it, moves it to a tab of its own and saves it in `[[tabs]]`.
The Files extension is one: a file opens in its pane, right of the session.

```toml
[pane.board]
entry = "panes/board.tsx"
title = "Notes"
icon  = "file"
items = true
once  = "tab"
```

The keys, and what a mistake says, are under [`[pane.<id>]`](manifest.md#paneid). The pane's kind is the
extension's id and the pane's: `notes:board`. Every call below names it.

- **One running copy per open pane.** Each open pane runs its own copy of the view, with its own signals. Two
  panes of one kind in two tabs are two copies; they share nothing but `shared()` and the model below.
- **Items are the pane's sub-tabs.** With `items = true` the app draws the strip under the pane's header: for each
  item its icon, its title, a dot while it is unsaved (`dirty`) and a **✕**. The icon is the file icon of the item's
  title (`a.ts` gets a TypeScript icon) unless the item names a kit icon in `icon`. The view draws only the item
  shown: `desk.pane()` says which.
- **The app keeps the frame.** The header (the kind's icon, the title, a badge, the buttons, the close), the strip,
  focus, the keys and every prompt are the app's. `ctrl+w` closes the shown item, and the pane when it was the last.
  A pane whose extension is not installed, or whose view fails, keeps its place and says why, with the fix.
- **A web page in a pane** needs `[requires] web` with the schemes it shows; a `<WebView>` in the pane shows only
  those ([manifest `web`](manifest.md#requires)). The Browser extension is the example.

### The model

The model is read from `desk` in `@getorrery/app`. Every call is reactive: an effect or a `<Each>` that reads one
runs again when the tabs change. It gives titles, kinds, ids and items, never another pane's content.

| Call | Gives |
|---|---|
| `desk.folders()` | Every folder: `id`, `name`, `dir`, `machine`, `tabs` (their ids). |
| `desk.tabs(folder?)` | Every tab, or a folder's: `id`, `folder?`, `title`, `layout` (`one`, `row` or `column`), `panes` (ids), `active`. |
| `desk.panes(tab?)` | Every pane, or a tab's: `id`, `tab`, `kind` (`terminal`, or `<ext>:<pane>`), `title`, `icon?`, `badge?`, `session?`, `items`, `item?` (the shown one), `focused`. An item is `id`, `title`, `icon?`, `dirty?`. |
| `desk.sessions(folder?)` | Every session, or a folder's: `id`, `name`, `dir`, `machine`, `folder?`, `running`, `agent?` (the launcher's id), `sessionId`. `sessionId` stays through a rename and is what [the session actions](#the-apps-session-actions) take; `id` is the name, and will become the same id in a later release, as a pane's `session` will. |
| `desk.folder(id?)` · `desk.tab(id?)` | The one with that id, or the one in front. |
| `desk.pane(id)` | The pane with that id. With no id: [this view's own pane](#a-panes-own-calls). |
| `desk.findPanes({ kind, tab, folder, session })` | The panes matching every field given. |
| `desk.tabOf(pane)` | The tab a pane is in. |
| `desk.folderOf(id)` | The folder of a tab, a pane or a session id; none when it has none. |
| `desk.sessionOf(pane)` | The session a terminal pane shows. |

### The calls

Each call answers a `Result` ([What a view can call](#what-a-view-can-call)): `{ ok: true, value }`, or a refusal with
the fix. `openPane` and `openItem` answer `{ pane }`, the pane's id; the rest answer nothing.

| Call | Does |
|---|---|
| `desk.openPane(kind, opts?)` | Opens a pane of `kind`, or the one `once` finds. |
| `desk.openItem(kind, item, opts?)` | Finds the pane of `kind` (`once`) or opens it, then shows `item` in it. An item with that `id` already there is shown and its title, icon and `props` updated. The item is `{ id, title?, icon?, dirty?, props? }`; `title` defaults to the last part of `id`. |
| `desk.closePane(pane)` | Closes the pane and its items. |
| `desk.focusPane(pane)` | Brings the pane, and its tab, to the front. |
| `desk.movePane(pane, { tab? })` | Moves the pane to the end of another tab; with no `tab`, to a tab of its own. A tab of a view takes no pane; a full tab refuses. |
| `desk.closeItem(pane, item)` | Closes one item; the last one takes the pane with it. |
| `desk.showItem(pane, item)` | Shows one item. |

| Option | Of | Means |
|---|---|---|
| `where` | both opens | `"beside"` (default): right of `of`, else right of the focused pane. `"tab"`: a tab of its own. |
| `of` | both opens | The pane to sit beside, by id. |
| `once` | both opens | `"tab"`: at most one of the kind in the tab in front; `"folder"`: in the folder in front. The one there is brought to the front instead of a new one. Default: the `once` of the manifest, else none. |
| `props` | `openPane` | What the new pane's `props()` reads. Not saved. |
| `state` | `openPane` | The saved state it starts with ([`desk.self.save`](#a-panes-own-calls)). |
| `side` | `openPane` | Ignored for now: a pane opens right of `of`. |

A new pane opens right of the pane it sits beside. A tab that holds three panes already, or is a column, gives the
new pane a tab of its own instead. `closePane` and `closeItem` ask the person first when an item is unsaved; if they
keep it, the call fails with "the person kept it open".

### A pane's own calls

The view of a pane reads and changes its own pane through `desk.pane()` and `desk.self`. Outside a pane both are
refused with the fix: declare the view under `[pane.<id>]`.

| Call | Does |
|---|---|
| `desk.pane()` | This pane: what `desk.panes()` gives, and `state` (what it last saved), `shown` (false while it is not drawn), and each item's `props`. In a viewer it is [the Files pane](#show-a-kind-of-file). |
| `desk.self.setTitle(title)` · `setIcon(icon)` · `setBadge(text)` | The header's title, its kit icon, its badge (`undefined` clears it). |
| `desk.self.updateItem(id, { title?, icon?, dirty? })` | Changes one item. `dirty: true` puts the dot on it and makes closing it ask. |
| `desk.self.save(text)` · `saved()` | One string the app keeps in `[[tabs]]` with the pane and hands back when it comes back (`saved()`, reactive). |
| `desk.self.shown()` | False while the view is not drawn: another tab is in front, its place is off screen, or the window is minimized or hidden. Works in every view, a pane or not. Stop the work, start it again when it is true. `follower(read)` from `@getorrery/app` does that for a view that reads again when the folder changes: one read 150 ms after the last change, and a late answer for a folder already left is dropped. `live(...)` adds a watch of the folder to that ([Live views](#live-views)). |

### A folder of your own

A pane named by [`[app.folder]`](manifest.md#appfolder) fills a folder of the sidebar, full size. The app makes the first one.
With `many = true` your view makes more:

```tsx
import { desk, notify } from "@getorrery/app";
import { Button } from "@getorrery/app/ui";

const KIND = "issues:board";          // <extension>:<pane>, the pane [app.folder] names

async function board(repo: string) {
  if (!desk.openFolder) return void notify("Update Orrery Desktop to give a board its folder");
  const r = await desk.openFolder(KIND, { title: repo, state: repo });
  if (!r.ok) notify("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);
}

export default function Board() {
  const alone = () => !!desk.folderOf(desk.pane()?.id ?? "")?.view;   // it fills a folder
  return alone() ? null : <Button text="Give it a folder" onPress={() => void board("acme/shop")} />;
}
```

| Call | Does |
|---|---|
| `desk.openFolder(kind, { title?, state? })` | Makes a folder that `kind` fills, behind what is in front, and answers `{ folder, pane }`: its name and its pane's id. `title` is its name, cut at 64 characters, with a number when it is taken; left out, the pane's title. `state` is what `desk.self.saved()` reads there. Without `many` it answers the folder there is. |
| `desk.folders()` · `desk.folder(id?)` | `view` is the kind that fills the folder; none for a folder of sessions. |

What is different in a folder:

- **There is no session.** `desk.pane()` has no neighbour, and `exec`, files and `watch` run on this computer, with no folder
  given: name one in `cwd` or the path. Your `[requires]` counts as everywhere.
- **The app draws no header.** Your title, your icon and your `[action.<id>]` buttons are not on the screen: put what the person needs in the page. The strip of items
  is still drawn.
- **`setBadge` is the number of its row** in the sidebar: use it for a count of what is new, and clear it at none.
- **The page is the person's to close, move and bring forward.** `closePane` and `movePane` on it are refused, and so are `focusPane` and
  `showItem` while another folder is in front.
- **It runs from the first time it is shown** until its folder is closed, also behind another one: stop your work when
  `desk.self.shown()` is false.

The footer says who made a folder, with **Open** and **Undo**. The Browser extension is a whole one to read.

### Header buttons

An `[action.<id>]` in the manifest puts a button in a pane's header: the terminal's (`on = "pane:terminal"`) or one
of your panes (`on = "pane:board"`). A press runs `run`, a command. `when` says on which sessions it shows:

| `when` | The button shows |
|---|---|
| `always` (default) | Always. On your own pane there is no session, so only `always` holds there. |
| `session.running` | While the session's agent runs. |
| `session.agent` | On a session made with an agent. |
| `folder.repository` | When the session's directory is in a git repository. |

The keys are in [`[action.<id>]`](manifest.md#actionid). A `when` the app does not know hides the button.

### A whole pane

A manifest, a pane and a view that opens notes in it. `views/list.tsx` is a side view; pressing a note opens it in the
tab's pane (the one `once = "tab"` finds), or opens the pane right of the session.

```toml
api     = "orrery-ext/2"
runtime = "none"

[extension]
id      = "notes"
version = "0.1.0"

[listing]
title       = "Notes"
description = "Notes opened in a pane of their own, one sub-tab per note."

[pane.board]
entry = "panes/board.tsx"
title = "Notes"
items = true
once  = "tab"

[surface.list]
entry = "views/list.tsx"
place = "pane.right"
title = "Notes"
```

```tsx
// panes/board.tsx: draws the item shown.
import { desk } from "@getorrery/app";
import { Button, Text, View } from "@getorrery/app/ui";

export default function Board() {
  const me = () => desk.pane();
  const shown = () => me()?.items.find((i) => i.id === me()?.item);
  return (
    <View>
      <Text>{shown()?.title ?? "No note"}</Text>
      <Button text="Mark unsaved" onPress={() => void desk.self.updateItem(me()!.item!, { dirty: true })} />
    </View>
  );
}
```

```ts
// views/notes.ts: opens a note, shared by the list.
import { desk } from "@getorrery/app";

export async function openNote(id: string) {
  const r = await desk.openItem("notes:board", { id, title: id }, { once: "tab" });
  return r.ok ? r.value.pane : undefined;
}
```

Test the logic with the double ([Test it](#test-it)): the model is what you set, and every call is recorded.

```ts
import { createDouble } from "@getorrery/app/testing";
import { openNote } from "../views/notes";

const app = createDouble().install();
await openNote("todo.md");
app.calls;                 // [{ fn: "tabsAsk", args: ["openItem", { kind: "notes:board", item: { id: "todo.md", title: "todo.md" }, once: "tab" }] }]
app.setSelf({ id: "p1", tab: "t1", kind: "notes:board", title: "Notes", items: [], focused: true, shown: true });
app.uninstall();
```

`openPane <kind>` and `openItem <kind>` answer `{ pane: "pane-<kind>" }` and the other calls answer ok, unless the table
names them (`"closeItem p1 todo.md": refuse(...)`); `setState({ desk })` sets the model and `setSelf(pane)` stands in for
`desk.pane()`, or for a view that is not a pane (`undefined`).

### Open a file in the tab's Files pane, or create it

The common case: another view (Changes, Review) shows a file in the Files extension's pane. It calls `openItem` with
the Files kind and `once: "tab"`, so a tab has one Files pane and each file is an item of it. The Files extension
itself opens a file this way, and serves `run("open-file", [path, root, line])` to every other extension.

```ts
const r = await desk.openItem("files:editor", { id: path, title: baseName(path), props: { path, root } }, { once: "tab" });
if (!r.ok) notify("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);
```

An extension opens only its own kinds, so another extension's views do this through the Files command, not by naming
`files:editor` themselves ([Another extension's command](#another-extensions-command)).

### Show a kind of file

A viewer is a pane that shows a kind of file in the place of its text: a CSV as a table, a log as rows. The file stays
an item of the Files pane, and every way to open one leads there (the tree, Search, an agent). The app draws the strip and
the [switch](../use/desktop.md#table-and-text) with your pane's title beside **Text**; your view draws the rest.

Two files are enough. The manifest says which files with [`[opens]`](manifest.md#opens):

```toml
api     = "orrery-ext/2"
runtime = "none"

[extension]
id      = "json-lines"
version = "0.1.0"

[listing]
title       = "JSON Lines"
description = "A JSON Lines file as numbered rows in the Files pane."

[requires]
read = ["workspace"]

[pane.rows]
entry = "views/rows.tsx"
title = "Rows"
icon  = "layers"

[opens]
rows = ["jsonl", "ndjson"]
```

The view reads the file it is given:

```tsx
// views/rows.tsx: the file shown, one line a row, read again when it changes.
import { desk, props, readTextFile, watch, type ViewedFile } from "@getorrery/app";
import { cleanup, computed, effect, Empty, Loading, signal, TableView, View } from "@getorrery/app/ui";

export default function Rows() {
  const file = () => props().file as ViewedFile | undefined;
  const path = computed(() => file()?.path);
  const read = signal<{ path: string; lines: string[]; problem: string } | undefined>(undefined);
  // The copy goes on when another file is shown: what was read of the last one is not this one's.
  const got = () => (read()?.path === path() ? read() : undefined);

  effect(() => {
    const p = path();
    if (!p || !desk.self.shown()) return;
    let gone = false;
    let unwatch: (() => void) | undefined;
    const load = async () => {
      const r = await readTextFile(p);
      if (gone) return;
      const problem = r.ok ? "" : "refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error;
      const text = r.ok ? r.value.trimEnd() : "";
      read.set({ path: p, lines: text ? text.split("\n") : [], problem });
    };
    void load();
    void watch(p, () => void load()).then((r) => {
      if (!r.ok) return;
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => ((gone = true), unwatch?.()));
  });

  const rows = (from: number, to: number) => (got()?.lines ?? []).slice(from, to).map((text, i) => ({ line: from + i + 1, text }));
  const show = () => (file()?.line === undefined ? undefined : file()!.line! - 1);
  return (
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
      {!got() ? (
        <Loading rows={6} />
      ) : got()!.problem ? (
        <Empty text={got()!.problem} tone="error" />
      ) : (
        <TableView
          columns={[{ key: "line", title: "Line", width: 8, align: "right", fixed: true }, { key: "text", title: "Record", width: 80 }]}
          scroll={{ count: got()!.lines.length, rows, show: show() }}
          empty="The file is empty."
        />
      )}
    </View>
  );
}
```

Link it with `orrery ext dev ./json-lines` and open a `.jsonl` file from Files. While it is linked, a view that fails
keeps its place and says why, with **Reload**.

| You read | It is |
|---|---|
| `props().file` | The file (`ViewedFile`): `path`, `root` (the folder its name is shown inside), `line` (to bring into view, from 1) and `at` (when it was asked: the same line asked again has a new one). Reactive: the same copy is given the next file. |
| `desk.self.shown()` | False while Text, another viewer or another tab is drawn. Stop reading and watching. |
| `desk.pane()` | The Files pane, with its items' ids and titles and not their `props`. |

The app picks who draws, in this order:

1. Text, for a file with unsaved changes, or one opened on its changes, blame or history.
2. What the person pressed for that file.
3. Their choice for its ending (`[layout.open]`).
4. The one viewer that opens the ending. With two, Text.

A viewer that a repository brings is drawn only by a press, for that file. Worked example:
`harness/extensions/views/tables`.

**Limits:**

- **Read only.** The pane is Files', so `setTitle`, `setIcon`, `setBadge`, `updateItem`, `closeItem` and `save` are refused. A viewer
  that writes the file has no unsaved dot and no question before the file closes.
- **Your rights are your own.** Being the viewer gives none: without `read` the file is refused.
- **Text and pictures only:** `readTextFile` up to 4 MiB, `readTextPart` for a larger text, `readImage` up to 5 MiB. Another file needs an extension with a
  process.
- **An error thrown while the view runs is not noticed,** and what it drew stays until the person presses Text. Show your own
  failure. A view that cannot start is replaced by Text, with the reason in the footer.
- **One copy for each Files pane** with such a file, whatever their number, 256 MB at most. It ends with the last one.
- **Your `[action]` buttons** on the pane are not drawn while it shows a file in the Files pane.
- **Files must be on.** Without it no file opens.
- **An app older than 0.30.22** ignores `[opens]`: the extension loads and opens nothing.

### Limits

- **An extension opens only its own kinds.** `openPane` and `openItem` with another extension's kind, and every call
  on a pane of another extension, are refused with the kinds yours declares. Reach another extension's pane through its
  command (`run`, declared under `[requires] ui`).
- **JSX only.** A pane's `entry` is a `.jsx` or `.tsx` file; a `.wasm` entry is refused. Rust views get the model
  and the calls later.
- **Three panes a tab, side by side or stacked.** Past that, or in a column group, a new pane takes a tab of its own.
- **`side` is ignored for now:** a pane opens right of `of`.
- **Memory per open pane.** Each open pane is a copy of the view: up to 256 MB each, like any view. A pane that is
  not drawn (`desk.self.shown()` false) keeps running: stop its work yourself.
- **Draw only the rows on the screen.** Each copy of a view pays for all it draws: 10 panes of 500 issues each took 326 MB, and the
  same panes drawing 10 rows in place of 500 took 39 MB. Sharing the reading between them saved little (302 MB). Page a long
  list, or draw the part that shows.
- **A folder of your own:** 12 for one extension, only of the pane your `[app.folder]` names, and none while a repository's file
  sets the folders. A view never learns that a folder is pinned, and cannot pin, rename, close or delete one.
- **`desk.openFolder` is missing before Orrery Desktop 0.30.22:** look for it before you call, as above.
- **No close veto.** A view never refuses a close. Mark an item `dirty` and the app asks the person, in its own
  dialog; `closeItem` and `closePane` then fail when they keep it.
- **A restored pane waits for its extension to load** and shows its kind as its title until the view sets one
  (`setTitle`). A terminal does not wait. A pane whose extension is gone says so, with **Open Extensions**.
- **What it saves is small:** the kind, its state string, the item ids and the one shown ([config keys](../reference/config-keys.md)).
  An item's `props` and a pane's `props` are not saved: read what you need again from the item's `id`.
- **The model gives names, never content:** titles, ids, kinds and items of other panes, not what they draw.
- **An app from before panes** ignores `[pane.<id>]` and `desk` is missing there: a call throws. Guard it, and say
  "update the app" as Files does.
- **`setSelf` and `desk` are the double's.** It never opens a real tab: it tests your logic, not how the pane looks.

## In Rust

A view can be a Rust crate compiled to a WebAssembly component (`wasm32-wasip2`) with the `orrery-view` crate.
It has the same places, manifest, consent and calls as a JSX view, and draws the same components. Choose by the
work: Rust for heavy logic (a big diff, a folder index, a search), JSX for the rest.

Start from a scaffold:

```bash
rustup target add wasm32-wasip2           # once
orrery ext new count --view rust          # orrery.toml + views/panel/ (a crate) + README
orrery ext dev ./count                    # builds views/panel.wasm, then links the folder
```

(`orrery ext new count --view tsx` writes the same extension with a JSX view.)

The manifest names the built file and the crate that builds it:

```toml
[surface.panel]
entry = "views/panel.wasm"
rust  = "views/panel"
place = "pane.right"
title = "Count"
```

The crate is a `cdylib` that depends on `orrery-view`. A view is a type with `View`: `render` answers a tree of
components, `handle` hears what the person did, `init` gets the tab's props once:

```rust
use orrery_view::{Event, Node, Value, View, button, json, text, view};

#[derive(Default)]
struct Panel { presses: u32 }

impl View for Panel {
    fn init(&mut self, _props: Value) {
        orrery_view::bind_key("p");                    // reported as `key:p`
    }
    fn render(&self) -> Node {
        view().style(json!({ "gap": 1 }))
            .child(text(format!("Pressed {} times", self.presses)))
            .child(button("Press").on("press", "press"))  // (event, handler id)
    }
    fn handle(&mut self, e: Event) {
        if e.handler == "press" || e.handler == "key:p" { self.presses += 1; }
    }
}

orrery_view::export_view!(Panel);
```

The calls are the table above in snake case (`exec`, `read_text_file`, `watch`, `call`, `shared`, `notify`, …).
Each answers an `Outcome`: `Ok(value)`, `Refused { why, fix }` or `Error(text)`, the same three as a JSX view's
`Result`. A watch, a command and a bound key come back through `handle` as `watch:<id>`, `command:<name>` and
`key:<chord>`, and `state` when the app's state changed. Natively the crate builds too, with every call
answering an error, so `cargo test` tests the view's logic without the app.

A Rust view has no timer of its own. `orrery_view::every(seconds)`, called in `init`, asks for a `tick` event
every that many seconds (1 at least) while the view is shown, until `cancel("tick")`. A hidden view gets none, and
one as soon as it is shown again:

```rust
fn init(&mut self, _props: Value) { orrery_view::every(2); }
fn handle(&mut self, e: Event) { if e.handler == "tick" { self.read(); } }
```

### What a JSX view draws, from Rust

**A child as a prop.** A prop that holds elements (`Modal`'s `footer`, `Empty`'s `action`, `Row`'s `trailing`)
takes a child marked with `slot`; several with one slot arrive together, in order:

```rust
el("Modal").prop("title", "Discard changes?")
    .child(text("This cannot be undone."))
    .child(button("Discard").prop("kind", "danger").on("press", "discard").slot("footer"))
```

**Colour and font tokens.** `token(name)` is the kit's token of that name, the ones a JSX view gets from `tone()`
and `ds` (`ok`, `er`, `at`, `d`, `dd`, `ac`, `bar`, `panel`, `hair`, `mono`, `ui`, …). The app resolves it as it
draws, so it follows light and dark, and a colour token is no colour with `NO_COLOR`:

```rust
text("+12").style(json!({ "color": token("ok"), "fontFamily": token("mono") }))
```

**Save a setting.** `set_setting(key, value)` is `saveSetting`: the same checks against `[settings]`, the same
`Refused { why, fix }`:

```rust
if let Outcome::Refused { why, fix } = orrery_view::set_setting("list", "flat") {
    orrery_view::notify(&format!("{why}. {fix}"));
}
```

**A one-shot timer.** `after(ms, id)` sends the event `id` once; `cancel(id)` stops it first. `after(0, …)` from a
`handle` lets its render (a busy state) draw before the slow work runs:

```rust
"refresh" => { self.busy = true; orrery_view::after(0, "load"); }
"load" => { self.files = read_status(); self.busy = false; }
```

**Keys while a field has them.** `bind_key` keys wait while a `Field` or an editor has the keys, as a JSX view's
do; `bind_key_always` keys do not:

```rust
fn init(&mut self, _props: Value) { orrery_view::bind_key_always("ctrl+enter"); } // `key:ctrl+enter`
```

**Events carry their data.** `change` brings the value typed (a `Check`'s `true`/`false`), a `press` on `View` or
`Text` brings `{ position, pagePosition, modifiers, clickCount }`, and `state().focused` is an `Agent` with the
desktop session's `run` and `branch`.

Limits:

- **A slot's name is the prop's name** on the kit's component; a name the component has no prop for draws nothing,
  with no warning. A slotted child is never also a child.
- **Only style values are tokens** (`style`, `hoverStyle`, … ending in `Style`), and only a whole value (`"$ok"`,
  not `"1px solid $hair"`). An unknown name draws as if unset and is logged once, with every valid name.
- **Light and dark are the desktop's**; a terminal keeps graphite. `ds` tokens (`panel`, `hair`, …) are the desktop
  form's: in a terminal they are graphite's hex, not the terminal's own colours.
- **`set_setting` takes choices only**, as `saveSetting`: a string from the key's list. `state().settings` shows the
  new value after the view loads again.
- **Timers stop when the view unloads**; a Reload of the same block keeps the old instance's pending timers and
  `every` ticks, which then reach the new one. `after` with an id already waiting replaces it.
- **A timer or a key is not a thread**: its `handle` blocks the view like any other, and a host call in it waits
  at most 30 s.
- **A press's data is the component's**: the kit's `Button` reports none (`Null`); nsh's `View` and `Text` report
  the position.
- **`state()` never fails**: a `null` in the app's state reads as a missing field (a session that is not running
  has no terminal). A state the crate cannot read at all is empty, said once in the footer and in the log: update
  the extension's `orrery-view`.
- **`render` runs after every event**, a timer's tick included: keep it cheap. A tree equal to the last one is
  not sent, and of a changed tree only the nodes that changed are updated (a prop of equal value keeps its
  object). The whole tree still crosses to the app as JSON each time it changes.
- **A long list goes in `el("List")`**: its children are its rows, and only the rows in view are drawn, however
  many there are (`style`, `contentStyle`, `estimatedItemSize`, 22 when unset). Give each row a `key`. Limits: a
  row that scrolls out loses its focus and what was typed in it; a child with a `slot` is not drawn; the list
  itself hears no event; rows of different heights are measured as they show, so the scroll bar can shift.
- **What `init` asks for is kept**: a key, an `every`, an `after` asked for before the view can hear events (or
  before the app listens) reaches the app once it can, and each fires once.
- **A node is matched by its place in the tree.** A node that moves to another parent with the same shape is
  updated in place, not made again: give rows a `key` where their state (focus, scroll) must follow them.

### The dev loop

- `orrery ext dev <path>` runs `cargo build --target wasm32-wasip2 --release` in each `rust` crate, copies the
  `.wasm` to `entry`, then links the folder as for JSX. The crate builds into its own `target/`, whatever
  `CARGO_TARGET_DIR` says.
- While Orrery Desktop is open, a save in the crate's `src/` or `Cargo.toml` builds it again, and the view reloads in
  place. A failed build shows cargo's first lines in the block.
- `orrery ext dev --rebuild <id>` builds a linked extension's Rust views again by hand, without linking.
- A failed build prints cargo's error and keeps the last good `.wasm`: the view keeps running. A link stops only
  when a view has no `.wasm` at all yet.
- No target installed: it says `rustup target add wasm32-wasip2`.
- A build made any other way (a test, `cargo build` by hand) is not what the app runs: only the `.wasm` at `entry`
  is. Copy it there or run `orrery ext dev --rebuild <id>`, or the window keeps the older view.

### How it differs from JSX

| | JSX | Rust |
|---|---|---|
| Runs in | QuickJS | wasmtime, with the limits of a WebAssembly extension |
| Redraws | the node a signal feeds | `render` after each `handle`; the app updates the nodes that changed |
| A call | answers a promise | blocks the view until the node answers (at most 30 s) |
| Built | by the app, file by file | by `orrery ext dev` with cargo |
| Ships | the `.tsx` files | only the built `.wasm`; the crate stays in the repository |

## What a view never does

- Draw a permission prompt, a trust prompt, a secret field, an agent's terminal, or another extension's block.
  Those are the app's.
- Reach a file, the network or a process by itself: it runs in its own sandbox (QuickJS) with none of them.
- Place itself over the person's layout: `place` is where it starts; the person's `[layout]` wins.
- Open a terminal: starting an agent is the person's act, in New agent.
- Ask the person's agent a question, or read what was said in a session: the lines the app
  [has their agent write](../use/desktop.md#lines-your-agent-writes) are the app's alone. An agent your view starts with `exec` is yours: it needs its `spawn` line, and Settings › Cost does not count it.

## Settings

A view keeps its own choices in `config.toml`, under `[extensions.<id>]`, so the file alone reproduces them. It
declares each key it may write, with the values it may take, in `orrery.toml`:

```toml
[settings]
list = ["tree", "flat"]
```

`settings()` reads them (`settings().list`); `saveSetting("list", "flat")` from `@getorrery/app/ui` writes
`[extensions.changes] list = "flat"` into your `config.toml`, keeping its comments and other keys. Writing the key by
hand does the same.

- **Only what is declared is written.** A key not under `[settings]`, or a value not in its list, is refused with
  the fix; nothing is written.
- **A key's values are a list of one or more non-empty strings.** Any other shape refuses the manifest at load, with
  the fix: `list = "tree"`, `list = []`, `list = [1]`.
- **Choices only.** A number, a free text or a path cannot be declared; read those from `settings()` and let the
  person write them by hand.
- **An older Orrery ignores `[settings]`** with a warning at install, and refuses `saveSetting`.

## Limits

- **A view that uses the kit's newer pieces needs the app they came with.** `ViewBar`, `fs`, `radius`, `Modal`'s
  `size`, `Empty`'s `tone`, `focusRing`, `cutMiddle` and `tip` are not in older apps, so a view that uses them does
  not load there. Views ship with the app, so the two stay in step.
- **A path is checked where it really is.** `read`, `write`, `list`, `watch` and the file changes resolve every
  link and `..` first: a link inside the agent's folder that points out of it is refused, with the real path in
  the refusal, and so is a link to something that is not there. The check and the open are two steps: a link
  swapped in between is not caught.
- **No view writes Orrery's own folders:** `~/.orrery` (or `ORRERY_HOME`) and any `.orrery/extensions`, whatever
  `write` grants. Settings and extensions change through `orrery` itself.
- **Installing is the approval.** A view gets what its installed `orrery.toml` asks for, an update's new
  `[requires]` included, with no prompt ([What you install is what a view gets](#what-you-install-is-what-a-view-gets)).
- **`spawn = ["git"]` is not every git.** Options that make git run another program or work elsewhere are refused
  for any view: `-c` (except `core.quotePath`, `merge.conflictStyle`, `core.editor=true`), `--config-env`,
  `--exec-path`, `-C`, `--git-dir`, `--work-tree`, `--upload-pack`, `--receive-pack`, `--exec`, and `clone` with
  `-c`, `-u` or `--template`. An `exec` with a `cwd` outside the agent's folders is refused.
- **`run("open", [path])` opens documents, not programs.** A program, script or shortcut (`.exe`, `.bat`, `.lnk`,
  `.app`, a file with the executable bit…) is refused with "Reveal it instead". The kind is judged by name and
  mode, not by content.
- **Watches:** 32 for one extension on one connection (one watch on a folder covers what is under it). Changes
  inside `node_modules`, `target` and `.git/objects` are not reported. Changes come at most five times a second
  per watch; after a burst of more than 1,000 paths only the watched folder is named, so read it again.
  A pane that closes gives its watches back.
- **`code: "missing"` comes from a node of this version on.** An older node sends no code for a missing path, only
  the system's words: keep a check on the words as a fallback while such nodes are about, and use it only when
  `code` is absent. A program `exec` cannot find is not coded: it is still an error in words.
- **A hidden view does no work only if it asks.** A JSX view reads `desk.self.shown()`; a Rust view's `every`
  ticks stop while it is hidden and one comes when it is shown again (`orrery_view::shown()` says which). Effects
  and timers a view starts itself keep running. `props()` carries a `__shown` key the host sets: do not write it.
  On an app older than 0.30.20, `shown()` is always true in a view that is not a pane: the app does not say.
- **`fetch` never reaches the node itself:** its own address on `localhost` is refused.
- **An extension inside a folder (`<folder>/.orrery/extensions`) loads only when the folder is trusted**
  (`orrery trust grant <folder>`), in the app and in the background service.
- **An extension installed with the `orrery` command while the app runs** is seen by the app's own checks once
  Extensions is opened (or after an install or removal in the app).
- **JSX or Rust.** A view is `.jsx`, `.tsx`, or a `.wasm` built for the `orrery:view` world; other languages that
  build such a component are not scaffolded or tested. Any language stays open for an extension's process and its
  JSON surfaces.
- **A Rust view sends its whole tree after each change** (never an equal one twice). The app updates only the
  nodes that changed, but building and sending a very large tree costs more than a JSX view's update: page a
  long list.
- **A Rust view blocks on each call** until the node answers (at most 30 s). Do little per event to stay
  responsive.
- **A footer view that is not running** (stopped, refused, waiting for a consent) has no frame: its row says
  why and the fix, and a press on it reloads the view.
- **A linked extension's own process restarts on the next `call`** after its program, its manifest or its files
  change (looked at once per call; `target/`, `node_modules/` and `.git/` are not looked at). A call already running
  finishes on the old process. An installed extension restarts only after its process has stopped.
- **`readImage` reads png, jpg, jpeg, gif, webp and svg up to 5 MB**, the type checked by the name and the first
  bytes together; anything else fails with why (a larger file says its size). The whole image travels in base64
  (a third larger) on each call: keep the answer rather than reading it again. A remote machine's image comes over
  the relay or SSH like a text read.
- **`settings()` reads your own `config.toml` only**, not a workspace's, when the view starts or reloads: reload
  the view after editing it.
- **`shared(key)` holds values while the app runs**; they are gone after a restart. A view started later reads
  what was shared before it. Of `unsaved`, at most 20 names count, each as one plain line; anything but an array of
  texts counts as nothing unsaved; closing the view itself asks nothing.
- **A view does not know its width.** A footer's text that wraps leaves the row, and separate texts are each
  cut in a narrow window (` mem… 11…`). Write a footer's words as one paragraph: a `Text` with `numberOfLines: 1`
  and its parts as `Text` children, which is cut once, at its end, so put first what must stay.
- **A Rust view may read the clocks** (std's `Instant` and `SystemTime`); it has no files, sockets, environment
  or arguments.
- **`every` is stopped only all at once** (`cancel("tick")`), and a hidden view still gets its ticks: keep a
  tick's work small. Two calls with different seconds give two ticks, both named `tick`.
- **A footer is 21 points high, a popup 720 by 480** under its title row; a view cannot ask for another size. A footer
  view draws no second row; a popup's content scrolls inside. Neither can be moved or resized,
  and a JSON surface (a mod) cannot be a footer.
- **A popup closes** when a screen (New session, Extensions…) opens. Mouse presses outside it close it and go nowhere
  else.
- **`fs.*` and `reveal` act on the folder of the view's session** ([which](#which-session-a-view-is-on)), read when the call
  arrives. A panel's is the one in front: focus moving to another agent between two calls changes where the second goes (a
  path outside the new folder is refused).
- **A pane's session is not saved.** A restored one takes the first session of its tab; alone in its tab, the folder's
  first, and none when the folder has sessions on two machines: close it, then open it from a session. A restored tab takes
  the session in front before it is first shown, else its folder's first in the same way.
- **A view chooses a session only as it opens a pane:** `openPane` with `of` takes the session of any pane. Its calls then
  run on that session's machine, inside that session's folder.
- **A machine moved from SSH to the relay, or back, counts as another one:** the panes open on it are refused, as when
  their session is gone. An SSH address that leads to another computer now is not noticed.
- **`fs.*` checks a path, then changes it:** a link made in between is not caught. `fs.remove` cannot be undone (no
  Recycle Bin or Trash), and a folder with a file held open is left half-deleted, with the error. `fs.trash` is the
  one to offer first: it fails, deleting nothing, for an agent on another machine, on a drive with no trash (a
  network share), for a file too large for the Recycle Bin, and on a Linux with no trash folder it can write; ask
  before falling back to `fs.remove`. A folder with a file held open may be partly moved to the trash.
- **A read refused for want of a session's folder is tried again by itself**: when a session starts, stops or moves,
  and when the app has told the node the folders of its saved sessions (at start, and when the list changes). So a
  pane restored at start (Files) reads a stopped session's folder as soon as the node knows it, as Changes does. The
  view loads again for it: what it held in memory is gone. A node older than this never learns stopped folders, and
  the pane waits for a session there to run.
- **`reveal`, `open` and `clipboard` are this computer's.** `reveal` and `open` are refused for an agent on another machine
  (`open` runs whatever app the system gives the file's kind: a script may run);
  `clipboard` reaches the system's clipboard.
- **Which view a pane shows is not kept**: it starts on the pane's first view each time the app opens.
- **A Rust view draws only the components `@getorrery/app/ui` names** ([Components](#components) and nsh's); it
  cannot bring a native widget. An unknown name shows its text and a note.
- **A Rust view needs the `wasm32-wasip2` target** (`rustup target add wasm32-wasip2`) and cargo on the machine
  that builds it.
- **A Rust view gets one memory of 64 MB and 30 seconds a call.** Past either it is stopped, and says so in its place. A
  component made of several modules with a memory each, a table over 65,536 entries, or one that needs the WebAssembly
  GC, exceptions, typed function references or async does not load. A crate built with `orrery-view` needs none of them.
- **`orrery-view` is pulled from crates.io** by the version of this `orrery`; until it is published there, point
  the scaffold's `Cargo.toml` at a checkout (its comment says how).
- **One sandbox per view** costs memory: up to 256 MB each, a call 2 s, loading the module 10 s. A view over its
  budget, or one that throws, shows the error in its block; the tabs keep working.
- **Every machine call is a round trip** to the node: slower than reading a file in-process. Read once, then
  `watch`.
- **`exec` is not a terminal.** It answers when the program ends, with stdout and stderr capped at 4 MiB
  (`truncated: true` past it). No input, no streaming.
- **`watch` says that something changed under a path, not what.** Read again. Many changes may arrive at once:
  run one read at a time and one more after it.
- **A machine that drops** answers every call `not connected` until it is back.
- **Imports are relative files inside the extension's folder, and `@getorrery/app`.** The app compiles each file
  on its own, so an npm package cannot be imported into a view: copy what you need into the folder.
- **A view cannot import another extension's files**; it reaches another extension through `call` (not built yet).
- **Each view is a child window** over its block, in the app's font and colours.
- **A link points at a folder on this machine.** Another machine runs its own installed copy. Reload watches the
  folder the manifest is in: a file imported from outside it does not trigger one.
- **nsh is young and its API moves every minor.** The app pins one version, and `@getorrery/app/ui` moves with
  it; a bump may rename a prop a view uses.
- **`shows = "agent"` means a session made with an agent in Run**, not a CLI typed into a shell: that session is a
  shell to Orrery, and an `agent` view's button is not on it.
- **`shows = "repository"` is read from the session's directory as configured**, not where its shell has `cd`'d
  since.
