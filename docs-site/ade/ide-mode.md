---
title: IDE mode
section: ADE
order: 2
---

# IDE mode

> **This ADE is frozen at its last release.** Its successor is `orrery --ade`: see [Moving to orrery --ade](move-to-orrery.md).

**IDE mode runs any CLI agent in a terminal, on a worktree**: Claude Code, Codex, pi, or `orrery` itself. Each one is a session in the sidebar, with its own branch, its terminal and an editor beside it.

You do not need the Orrery harness to use IDE mode.

## The sidebar

- **Find** filters sessions.
- The menu adds a repository, groups sessions by repository, and shows archived ones.
- Sessions sit in **Running** and **Not running** groups, which fold.
- Archive a session to hide it; restore it from the archived view.
- The whole sidebar collapses.

## Files and changes

- The editor opens any file in the worktree.
- A changed file shows its diff against the index, the same as its `+`/`-` counts. The **Diff** tab folds unchanged lines; the **File** tab shows the whole file with the changes coloured.
- The Git panel lists the worktree's changes and updates as the agent writes, without flicker.
- In the files tree, a folder holding a changed file, at any depth, takes the change's colour, so you can follow the path down from the root. Folders whose changes differ take the modified colour. A folder is never struck through, even when all it lost was a deleted file. This works on a session's worktree and on a repository's main checkout.
- Right-click a changed file: **Open Diff** does what a click does; **Open File** opens the file itself in its own editor tab. A deleted file has no file left to open.
- Folders you fold in the changes list stay folded when you switch tabs and come back. A folder that no longer holds a change is forgotten.

## Status bar

- **Tweaks** sets the theme, layout and motion (also the **Tweaks** command).
- **Dev** opens the dev console.

## The tray

Hide the window to the tray and agents keep running. On Windows and macOS, clicking the tray icon opens a menu: what needs you, the agents with a run button each, New agent, New repository, Mute and Update Orrery. Linux has Show and Quit.

## Language servers and grammars

**Extensions** installs language servers on demand, straight from where their authors publish them, each download checked against a pinned SHA-256:

| Pack | Downloaded from |
|---|---|
| rust-analyzer | github.com/rust-lang/rust-analyzer releases |
| TypeScript, Pyright | registry.npmjs.org |
| Eclipse JDT LS (Java) | download.eclipse.org |
| Node.js runtime (for TypeScript and Pyright) | nodejs.org |
| Java runtime (for JDT LS) | github.com/adoptium (Temurin) |
| gopls (Go) | built by your own Go: `go install golang.org/x/tools/gopls` |
| Syntax grammars | github.com/kouji-dev/orrery-releases |

- Behind a proxy or firewall, allow those hosts.
- gopls needs Go 1.23 or newer on your PATH; without it the install says so. Get Go from https://go.dev/dl, then install again.

## Switching modes

With a session selected in Agent mode, switching to IDE mode opens that session's workspace (its files, not a terminal on it). A session on another machine cannot open in IDE mode, and the ADE says why.

## Keys

| Key | Does |
|---|---|
| `Ctrl+K` | Show all commands. |
| Shift Shift | Search everywhere. |
| `Ctrl+P` | Go to file. |
| `Ctrl+Shift+F` | Find in files. |
| `Ctrl+Enter` | Commit changes. |
| `Ctrl+Shift+K` | Push. |
| `Ctrl+Shift+N` | Spawn an agent. |
| `Ctrl+,` | Settings. |
| `Ctrl+F` | Find in the editor, diff or terminal that has focus, and only there. |

Inside a focused terminal, plain `Ctrl` chords go to the program running there; `Ctrl+Shift` chords still reach the app. Settings → Keymap lists every binding and lets you rebind them.

## Limits

- A repository's main checkout is watched for changes once its files tree is first shown, then until the ADE closes: one more file watcher per repository you open that way.
- The macOS tray menu needs a private macOS API for its transparent window, so the ADE cannot ship in the Mac App Store. It is not yet tested over a full-screen app.
- `Ctrl+F` with focus on nothing that searches (the sidebar, a button) does nothing: the webview's own find bar is turned off.
