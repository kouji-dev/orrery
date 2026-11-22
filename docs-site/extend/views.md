---
title: Views in the ADE
section: Extend
order: 18.5
---

# Views in the ADE

A view is part of an extension that draws in the [ADE](../use/ade.md) and runs its own logic: a changes panel
that runs git and stages a file, a CI board that runs `gh`. It is a JSX module (`.jsx` or `.tsx`), drawn with the
components of [Native Shell](https://nsh.dev/docs/) (nsh), and it reaches the machine only through
`@getorrery/app`, where every call is checked against what the extension asked for.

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

The module's default export is the component the ADE draws:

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

`read = ["workspace"]` means any folder an agent works in; `"$WORKSPACE/src/**"` narrows it to a glob inside one
([`[requires]`](manifest.md#requires)).

`[surface.<id>]` takes `path` (a [mod](mods.md) file) or `entry` (a view), never both: a manifest with both, or
neither, is refused with the fix. Two worked examples are in the repository:
`harness/extensions/examples/changes` (a side view, git, a key that stages) and
`harness/extensions/examples/ci-board` (a tab, `gh`, what it shows when `gh` is missing).

### The surface keys

| Key | Meaning |
|---|---|
| `entry` | The module, a `.jsx` or `.tsx` path inside the extension's folder. |
| `place` | Where it goes until the person moves it: `pane.left`, `pane.right` (default), `below`, or `tab`, a tab of its own (a board, a dashboard). The person's `[layout]` in `config-ade.toml` wins ([The ADE](../use/ade.md#config-adetoml)). |
| `title` | The block's header, or the tab's name. |

An extension with a view is in the **Workspace** group of every list ("Works with every agent"). It needs no
process: `runtime = "none"` is enough, and an extension with a process can have views too.

## Link it, see it reload

```bash
orrery ext dev ./changes        # validate, ask the consent, link the folder
orrery --ade                    # the view is in its place, marked dev
orrery ext dev --off changes    # remove the link; the folder stays
```

`orrery ext dev` links the folder into the extensions of the home in use (the dev home under
`pnpm orrery:dev`) instead of copying it, after the same checks and consent as `orrery install`. Save a file in
the folder and the ADE reloads the view in place within half a second: same tab, same block. A save that fails to load keeps the last
good view running and shows the error in its block. Changing `[requires]` is not asked again yet (not built): run `orrery ext dev` again after changing it. A linked
extension shows `dev` in `orrery ext list`, `orrery ext browse` and the Extensions screen.

## What a view can call

A view imports `@getorrery/app` (types and a test double on npm; the calls themselves are the ADE's):

```bash
pnpm add -D @getorrery/app
```

| Group | Call | Does | Needs |
|---|---|---|---|
| State | `agents()` | Every agent tab: `{ id, name, command, args, cwd, machine, state, exit? }`. | |
| State | `tabs()` | Every tab: `{ id, title, kind: "agent" \| "view", agent?, view? }`. | |
| State | `focused()` | The focused tab's agent, or `undefined`. | |
| State | `machines()` | `{ name, local, connected, ssh? }` for this computer and each `[machines.<name>]`. | |
| State | `theme()` | `{ name, dark, colour }`. `colour` is false without colour: draw states with words and shapes too. | |
| State | `settings()` | This extension's `[extensions.<id>]` from `config.toml`. | |
| Commands | `run(name, args)` | Run an ADE command by name, as `ctrl+space :` does; also `agent.send <agent> <text>` (types into an agent's terminal, **after the person says yes** in a panel the ADE draws) and `agent.new <folder>` (opens New agent there). | |
| Commands | `command(name, handler)` | Add a command to the command list; returns a function that removes it. | |
| Commands | `openTab(surface, props)` | Open one of this extension's surfaces as a tab. | |
| Machine | `exec(cmd, args, { cwd })` | Run a program to its end: `{ code, stdout, stderr, truncated }`. | `spawn` |
| Machine | `readTextFile(path)` | A file's text. | `read` |
| Machine | `writeTextFile(path, text)` | Write a file. | `write` |
| Machine | `listDir(path)` | `[{ name, kind: "file" \| "dir" \| "link", size? }]`. | `read` |
| Machine | `watch(path, onChange)` | Calls `onChange(path)` when something under `path` changes; answers a function that stops it. | `read` |
| Extension | `call(method, params)` | Call a method the extension's own process serves, declared in `[provides] calls = ["method", …]`; the node starts the process when it is not running. A method not listed is refused with the fix. | |
| Extension | `shared(key)` · `setShared(key, value)` | A value every view of this extension sees. | |
| Extension | `notify(text)` | A short notice in the key bar. | |

The state calls are reactive: read them inside a component or an `effect` and it redraws when they change.

**Machine calls run on the node of the machine the focused agent runs on**, so a view works the same on another
machine. Each carries the extension's id and the surface's, filled in by the ADE: a view cannot claim another's.

**Every call that reaches a node answers a value, never throws for a denial:**

```ts
type Result<T> =
  | { ok: true; value: T }
  | { ok: false; refused: { why: string; fix: string } }   // [requires] or the person's grant: nothing ran
  | { ok: false; error: string; code?: string };           // it ran and failed, or the machine is not connected
```

A refusal names the fix, as in "`changes` may not run `gh`: its [requires] spawn lists git only" and "add "gh" to
[requires] spawn in its orrery.toml, then accept the consent again". Show both.

### Components and keys

`@getorrery/app/ui` re-exports nsh's components from the one nsh version the ADE pins (0.6.1): `View`, `Text`,
`Scroll`, `List`, `Image`, `Canvas`, `Overlay`, `ErrorBoundary`; `Button`, `Input`, `Checkbox`, `Select`, `Tabs`,
`Tree`, `Table`, `DataTable`, `DiffView`, `Editor`, `Dialog`, `Tooltip`, `Progress`, `Toast` and the rest of
`nsh/base`; and `signal`, `computed`, `effect`, `batch`, `untracked`, `cleanup` and `keymap`. `If` and `Each`
need no import. `Each` hands its child accessors: `{(item, i) => <Text>{item().name}</Text>}`. A view redraws
where a JSX expression reads a signal (`{state() ? a : b}`, `{body()}`); a function child of `If` runs once,
so read changing state in an expression instead. Their props are in the [nsh elements](https://nsh.dev/elements/). Import them from
`@getorrery/app/ui`, never from `nsh`: the ADE owns which nsh runs.

Keys are `keymap.bind`, removed in `cleanup`:

```tsx
cleanup(keymap.bind("s", () => void stageSelected(), { when: "notEditing" }));
```

A view's keys work while its block has the focus; the leader and every key of an agent's terminal stay the
ADE's.

## Test it

`@getorrery/app/testing` is a double of the ADE: it records every call, answers from a table, and simulates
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

The table's key is the call spelled out: `exec <cmd> <args>`, `read <path>`, `write <path>`, `list <path>`,
`watch <path>`, `call <method>`, `run <name>`, `openTab <surface>`. A machine call with no entry answers an
error naming the missing key; `write`, `watch`, `run` and `openTab` answer ok when absent. `refuse(why, fix)` and
`fail(error, code?)` make the other two answers.

## What a view never does

- Draw a permission prompt, a trust prompt, a secret field, an agent's terminal, or another extension's block.
  Those are the ADE's.
- Reach a file, the network or a process by itself: it runs in its own sandbox (QuickJS) with none of them.
- Place itself over the person's layout: `place` is where it starts; the person's `[layout]` wins.
- Open a terminal: starting an agent is the person's act, in New agent.

## Limits

- **JSX only.** A view is `.jsx` or `.tsx`. Any language stays open for an extension's process and its JSON
  surfaces.
- **One sandbox per view** costs memory: up to 256 MB each, a call 2 s, loading the module 10 s. A view over its
  budget, or one that throws, shows the error in its block; the tabs keep working.
- **Every machine call is a round trip** to the node: slower than reading a file in-process. Read once, then
  `watch`.
- **`exec` is not a terminal.** It answers when the program ends, with stdout and stderr capped at 4 MiB
  (`truncated: true` past it). No input, no streaming.
- **`watch` says that something changed under a path, not what.** Read again. Many changes may arrive at once:
  run one read at a time and one more after it.
- **A machine that drops** answers every call `not connected` until it is back.
- **Imports are relative files inside the extension's folder, and `@getorrery/app`.** The ADE compiles each file
  on its own, so an npm package cannot be imported into a view: copy what you need into the folder.
- **A view cannot import another extension's files**; it reaches another extension through `call` (not built yet).
- **Views draw in the terminal only for now.** `orrery --ade --window` shows the ADE's own screens; a view's block
  stays empty there until the window draws views.
- **A link points at a folder on this machine.** Another machine runs its own installed copy. Reload watches the
  folder the manifest is in: a file imported from outside it does not trigger one.
- **nsh is young and its API moves every minor.** The ADE pins one version, and `@getorrery/app/ui` moves with
  it; a bump may rename a prop a view uses.
- **On a terminal**, `Image`, `Canvas`, video and web views draw as empty boxes.
