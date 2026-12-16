# `changes-rs`

The [`changes`](../changes) extension written in Rust with the `orrery-view` crate (plan 54, step R1.2): the same
panel, the same words, keys and order. In the terminal ADE it is the panel in the right pane (the port of
`views/panel.tsx`); in the desktop client, the Changes dialog (the port of `views/desktop.tsx`).

In the desktop client Changes is a read-only dialog: it shows what changed and nothing of git's machinery. One tree
(or a flat list, the **Tree / Flat** switch) lists every changed file once, each with its change against the last
commit (`+a −b`, status letter and colour); the header says the file count with the total. The picked file's change
shows on the right, **Unified** or **Side by side**, with **Open in a tab**. No staging, discard, commit, branch or
conflict actions: a conflicted file is a row with a `U` and its diff (the file with its markers). The terminal panel
keeps its keys below.

**Limits** (the desktop dialog)

- Read-only: to stage, discard, commit or resolve, use the terminal panel or git.
- A partly staged file is one row; its counts are staged plus unstaged, which can differ from `git diff HEAD` when a
  line was staged and then reverted.
- The diff is against the last commit; in a repository with no commit yet every file reads as new.
- A file over 1 MB or a binary file shows a notice instead of the diff; a diff over 2,000 lines is folded until
  **Show anyway**.
- No right-click menu in the Rust view.

The panel shows the focused agent's folder: staged and unstaged files with their `+8 -3` line counts, as a tree of
folders or a flat list of paths. The header holds the ` Tree  Flat ` switch, how far the branch is from its remote
(`↑2 ↓1`, `no upstream`, `upstream gone`) and `branch · n files` (`detached <sha>` off a branch). It reads again by
itself about a second after something in the folder changes, skipping what git ignores.

```bash
orrery ext dev harness/extensions/examples/changes-rs     # build, link; save a file and the panel reloads
cargo test                                                # the logic and the panel, natively, with a fake host
cargo build --target wasm32-wasip2 --release              # by hand: then copy
                                                          # <target>/wasm32-wasip2/release/changes_rs.wasm to views/panel.wasm
```

## Keys

| Key | List | Diff (`d`) | Branches (`b`) | Stashes (`z`) |
|---|---|---|---|---|
| `↑` `↓` `[` `]` | move through staged, then unstaged | the hunk | the branch | the stash |
| `enter` | open the file, or fold the folder | | switch to it | apply it |
| `s` | stage or unstage the file | | | |
| `S` / `U` | stage all / unstage all | | | |
| `x` / `X` | discard the file / everything (asked) | discard the hunk (asked) | | |
| `h` | | stage or unstage the hunk | | |
| `c` / `a` / `C` | commit / amend / commit and push (a message field) | | | |
| `p` / `P` / `f` | push (asks before `--set-upstream`) / pull `--ff-only` / fetch | | | |
| `t` | tree or flat, saved | | | |
| `n` | | | a new branch (a name field) | |
| `z` | the stash list | | | stash every change (a message field) |
| `D` | | | | drop it (asked) |
| `r` | read again | read again | read again | read again |
| `y` / `n` | yes / no on the confirm line | | | |
| `esc` | closes the confirm line, the field, the problem, then the mode | | | |

A click folds a folder or selects a file; a second click on the same file opens it. A click on a hunk's header
selects it. Opening runs the shell's `open-file`, answered by the Files extension.

Tree or flat is `[extensions.changes-rs] list = "tree" | "flat"` in `config.toml`; `t` writes it.

- `src/lib.rs`: the entry, `Panel` in a terminal, `Desk` in the desktop client.
- `src/panel.rs`: the terminal panel and its tests.
- `src/desktop.rs`: the desktop dialog.
- `src/controller.rs`: what both share (the folder, its watch, one action at a time); `src/changes.rs`,
  `src/conflicts.rs`, `src/pr.rs`: git, the ports of `../changes/views/*.ts`, with their tests.
- `views/panel.wasm`: the built component, the surface's `entry`. Not checked in: `orrery ext dev` builds it (the
  manifest's `rust = "."`) at link time and on every save.

## Limits

- Every host call blocks the view until the node answers, at most 30 s (then it fails with git's or the node's
  words). An action shows its busy line first (`Pushing…`), but keys wait until the call ends; a slow `push` or
  `pull` holds the panel.
- Reading the branch list, the stash list and the folder after `r` shows no busy line: the view waits.
- What differs from the TypeScript panel:
  - Tree or flat is saved to `config.toml` (the TS panel keeps it per view). A refused write is said, and the pick
    holds until Changes closes.
  - A new folder (another agent focused) goes back to the list and the first row; the TS panel keeps its mode.
  - A file handed over in the tab's props (`{ path, at }`, from Files) is selected once listed; the TS panel
    ignores props.
  - Folded folders last as long as the view.
- A folder that is not a git repository is read once and not watched: after a `git init` there, press `r`.
- Destructive actions (discard, stash, switch, pull) are off while a merge, rebase or cherry-pick is half done; the
  reason and the way out show instead.
- A file over 1 MB, a binary file or a new file shows no hunks; a new file is staged whole with `s`.
- Changes the watch reports during a read wait for the next window; a folder that changes constantly is read once a
  second.
- The whole tree is sent after every event: thousands of changed files make a large tree.
- `[requires] spawn = ["git", "gh"]`: git (gh is not used by the desktop dialog any more) must be on the agent machine's
  `PATH`.
