# Keys (design ADE-10)

One registry (`src/app/commands/command-registry.service.ts`), two presets
(`keymap-presets.ts`): **VS Code** is the spec's table and the default;
**IntelliJ** changes the rows marked below. Settings → Keymap lists every
command live from the registry, with the preset switch, per-command rebinding
and the "fires inside a terminal" (tty) toggle. A user binding wins over either
preset. `src/app/commands/keymap.spec.ts` checks the table, that no binding is
claimed twice in either preset, and the routing rules below.

**Routing.** A key goes to the first command that owns it *right now*:

- **Typing** (an input, a textarea, the editor): only Ctrl/Mod chords fire;
  bare keys (`N`, `j`, `k`) never do — nor from anywhere inside an open pane
  or file (a preview or blame view looks idle but is where one types). A
  chord marked "not in inputs" waits for a non-input focus.
- **A focused terminal**: only Ctrl/Mod+**Shift** chords and Shift Shift fire
  (Shift sends the PTY nothing); every other chord reaches the program inside
  unchanged. The tty toggle in Settings → Keymap overrides this per command.
- **Scoped keys** (the deck's) outrank global ones on the same key while their
  surface shows, and do not exist elsewhere.

## The table, and every clash

| Key (VS Code) | IntelliJ | Command | Clashes with | Resolution |
|---|---|---|---|---|
| Shift Shift | — | Search Everywhere | — | Fires everywhere, a terminal included (no bytes reach a PTY) |
| Ctrl+K | Ctrl+Shift+A | Show All Commands | readline kill-line in a terminal; Monaco's Ctrl+K chord prefix | Spec key kept outside terminals; inside one it stays the shell's. Ctrl+Shift+P is the alt (fires from a terminal too). Monaco's Ctrl+K chords are lost in the editor (they already were: Ctrl+K was Search Everywhere before ADE-10) |
| N | — | Work the queue | Typing the letter n; the old regression (a bare `n` opened the queue from an open file's preview, blame or image) | Bare key: never while typing, never in a terminal, never from inside an open pane or file (`app-pane-node`, `app-file-view`, Monaco); inactive while the queue is open (there N is the queue's "next"). Alt+N is the alt in the Full IDE and works from anywhere |
| Ctrl+E | — | Recent Files | readline end-of-line | Stays the shell's inside a terminal |
| Ctrl+L | Ctrl+G | Go to Line… | readline clear-screen | Stays the shell's inside a terminal |
| Ctrl+P | — | Go to File… | readline previous-history; Monaco quick-open | Shell's inside a terminal; the app's in the editor (Ctrl+Shift+O is the alt) |
| Ctrl+Shift+S | Ctrl+Alt+Shift+N | Go to Symbol… | — | Was Ctrl+T, which ADE-10 gives to Pull |
| Ctrl+1 / Ctrl+2 | — | Open Orchestrator / Backlog | — | Switch to the Full IDE first |
| Ctrl+W | Ctrl+F4 | Close Tab | readline delete-word; the browser's close-tab | Full IDE only; stays the shell's inside a terminal |
| Ctrl+Shift+F | — | Find in Files | — | — |
| Ctrl+Enter | Ctrl+K | Commit Changes | Submitting a chat, a form, the New session dialog | Not in inputs: a text field keeps it |
| Ctrl+Shift+K | — | Push to origin | — | — |
| Ctrl+Shift+R | — | Rebase onto main (AI) | — | — |
| Ctrl+Shift+M | — | Merge main (AI) | — | — |
| Ctrl+Shift+B | — | Branches & Remotes | — | — |
| Ctrl+G | Alt+9 | Show Commit Graph | Monaco's go-to-line; readline abort | The app's in the editor (Go to Line is Ctrl+L); the shell's in a terminal. Ctrl+Shift+G is the alt (fires from a terminal) |
| Ctrl+Shift+N | — | Spawn Agent… | — | — |
| Ctrl+S | — | Save All | XOFF in a terminal | Stays the terminal's (tty toggle to steal it) |
| Ctrl+\\ | — | Split Terminal Right | SIGQUIT in a terminal | Full IDE only; stays the shell's inside a terminal |
| Ctrl+B | Alt+1 | Toggle Compact Sidebar | readline back-char; tmux prefix | Stays the shell's inside a terminal |
| Ctrl+Shift+U | — | Performance & Process Tree | — | Opens the dev console's Resources tab |
| Ctrl+, | — | Settings | — | — |
| Ctrl+Shift+X | — | Extensions | — | — |
| j / k | — | Deck: next / previous agent | Typing; a focused terminal or chat | Deck only, bare keys: not while typing, not in a terminal (the deck mounts a card's terminal without taking focus) |
| Alt+N | — | Deck: next blocked agent | Work the queue's alt (Full IDE) | Deck-scoped: in the deck Alt+N is "next blocked", elsewhere it works the queue |

## Spec rows not bound yet

ADE-10 also lists Back / Forward (Ctrl+Alt+← / →), Toggle Structure View
(Ctrl+Shift+7), Replace in Files (Ctrl+Shift+H), Search Terminal Scrollback
(Ctrl+F: the terminal handles it itself while focused), Pull (Ctrl+T), Fetch,
Resolve Conflicts, Annotate with Git Blame, Stash, Pause / Sleep Agent,
Disable Autosave, Revert Hunk, Token & Cost Dashboard and Requests. The
features behind them are not built (or not as commands); their keys stay free
so they land on the spec's binding when they are.
