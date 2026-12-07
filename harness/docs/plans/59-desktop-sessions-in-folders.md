# 59 · The desktop: sessions in folders (decision 0164)

**Status.** Started 2026-12-05. Board: `design/desktop/desktop.dc.html`. Steps A to E built the same day, on
Windows, uncommitted, waiting for the person's review. Tests run 2026-12-05, all passing: `orrery-desktop` 143,
the terminal ADE's 19 headless frames, the catalog 15, the host's `sessions` 5, the config's `ade` 22, the
shell's `node --test` files, Files 74 and Changes 56. Seen in the real window: the import (22 folders, 66
sessions), the rail, the New session dialog over the dimmed window, Settings as a dialog with Terminals, IDE mode
with no left column. Not exercised in the real window: starting a session, the drags, the panel and the Changes
dialog (headless tests only).
The title bar (2026-12-05): the top bar is the window's (nsh's `frame: "none"`, the bar `windowDrag`, its own
minimize, maximize and close as `windowControl` in `desktop/ui/winbuttons.tsx`; every close asks while sessions run);
`tests/winbuttons.rs` 4 passing; macOS written, never run.
Not built: a new agent session's CLI session id is not saved (only imported ones resume); Welcome still speaks of
agents; Browse (no folder picker in nsh); model and effort are not kept with a session; one view shows in one pane
at a time; ports and any program's notifications in the rail.

## The contract every step builds against

Config (`config-ade.toml`, user layer; `orrery-config` `ade.rs`):

```toml
[terminal]
shell = "pwsh"                 # a [[shells]] name; unset: the system's shell

[[shells]]
name = "pwsh"                  # unique
command = "pwsh.exe"
args = ["-NoLogo"]             # optional

[[folders]]
name = "payments"              # unique; the file's order is the rail's

[[sessions]]
name = "stripe-retry"          # unique; the file's order is the rail's (within its folder)
folder = "payments"            # optional: a [[folders]] name
dir = "C:/code/payments"       # optional: unset is the home folder
branch = "agent/stripe-retry"  # optional, shown; the worktree helper sets it
run = "claude"                 # optional: a launcher's id; unset is a shell
shell = "pwsh"                 # optional: a [[shells]] name; unset is [terminal] shell
session = "…"                  # optional: the CLI's session id, resumed through the launcher
machine = "…"                  # optional: unset is this computer
```

Host commands (`orrery.<name>`, `harness/clients/app/src/sessions.rs`), each answering the whole list again
(`{ folders: [{name}], sessions: [{name, folder?, dir?, branch?, run?, shell?, session?, machine?}],
shells: [{name, command, args}], shell: string|null, home: string, found: [{name, command, args}] }`;
`found` = shells seen on this computer and not configured yet) or failing with the fix:

| Call | Data |
|---|---|
| `sessions` | none |
| `sessionSave` | `{ was?: name, session: {...} }` (`was` set: an edit or a rename) |
| `sessionRemove` | `{ name }` |
| `sessionMove` | `{ name, folder: name\|null, before: name\|null }` (`before`: the session it lands above; null: last) |
| `folderSave` | `{ was?: name, name }` |
| `folderRemove` | `{ name }` (its sessions stay, in no folder) |
| `folderMove` | `{ name, before: name\|null }` |
| `shellSave` | `{ was?: name, shell: {name, command, args} }` |
| `shellRemove` | `{ name }` |
| `shellDefault` | `{ name: name\|null }` |

Shell store: `harness/clients/desktop/ui/sessions.ts` (signals `folders`, `sessions`, `shells`, `defaultShell`,
`home`, `foundShells`; one function per call above; `load()`).
A session and its terminal are matched by name (the terminal's name is the session's), as saved agents were.

## Steps

- [x] **A · config and host:** the keys with their checks and tests; `sessions.rs` with the calls, the one-time
  import from `[[projects]]` and `[[agents]]`, shell detection; the view's `shows` in the manifest and in what the
  shell is told of each view; `reference/config-keys.md`.
- [x] **B · the rail:** folders and sessions, filter, fold, inline rename, drag (into a folder, out, reorder,
  folders too), the menus, new folder, delete with Undo, the caret's menu, the status bar's counts.
- [x] **C · New session and Edit session:** the dialog (folder, directory, branch and worktree, Run with shells
  and agents, model and effort), starting a session's terminal, the empty state, the closing dialog's words.
- [x] **D · views on the session:** the pane header's buttons by `shows`, one panel at a time on the right inside
  the pane (both modes, each pane of a split), no left views column, Changes as the popup dialog, Files opening
  it on a file, what a view is told (directory, branch, run).
- [x] **E · Settings:** a dialog with a backdrop as the board draws it (it filled the window); Terminals: the
  shells (add, edit, remove, default, the ones found).
- [ ] **F · compact (decision 0165):** the sizes (`shell.ts`, the kit's dialogs, menus, toasts), the one-line
  rail rows with the header's `+`, caret and type-to-filter, the icons-only rail with the folder popover
  (`[layout] rail`), the pane header, the terminal's line height, one bottom strip, New session at 560.
- [ ] Docs (`use/desktop.md`, `extend/views.md`, `reference/config-keys.md`), the board's "not built" marks, the
  suites, the real window.
- [x] **Terminal lag (2026-12-05, debug build, pwsh in a session, measured in the dev window):** the host sends a
  terminal's output to the shell at most once a frame, the first chunk at once (`Outbox`, host.rs); the shell
  writes it as it comes (no 16 ms timer); keys go to the node without waiting for each reply (`Node::post`).
  One key, key to echo written: median 24 ms, worst 41 → median 5 ms, worst 8 (painted 7, worst 12). A key
  typed during `1..20000`: reached the shell after 4.1 s median, 5.1 s worst → 2.5 ms, 14 ms; its echo 7.6 ms,
  worst 23. 36 keys typed at once: last echo 545 ms → 38 ms. Still open: the Changes view's VM can sit at 80 %
  of a core while idle; `windowColours` costs 0.5 ms a coalesced chunk (63 ms for a 264 KB one).

## Risks

- The import runs once: a project made later in the terminal ADE does not appear as a folder.
- Drags in the rail are pointer-based (HTML5 drag never fires here); a drag over a view's window is not seen.
- A view opened beside a pane is a child window: it hides while a dialog is open, as today.
