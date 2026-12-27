# Run 4: text sent to a program never presses keys

Item: `Fmy4xmd4rhe`.

## 1. Problem

- **Who:** a person who pastes text copied from somewhere into a session's terminal, or who says yes when a view, an extension or
  New session wants to send text to an agent.
- **What they expect:** the program receives text. Nothing in that text acts as a key, and a question the agent has open is
  answered only by the person.
- **Kind of problem:** passing untrusted text over a channel that also carries commands, to a receiver whose state can change
  between the check and the write.
- **Limits:**
  - text keeps its lines, tabs, accents, emoji and right-to-left characters;
  - keys the person presses, and mouse and focus reports, pass as they are;
  - programs differ: with or without paste mode, and agents that never say they are asking;
  - no delay a person notices, on a paste of 1 MB too;
  - Windows and macOS, this computer and other machines, and an older background service.
- **Done means:** for a paste, a view, an extension and a first prompt, what the program reads holds no control character except line
  breaks and tabs, and sending to an agent that is asking is refused with what to do, with the question still open.

## 2. Patterns found (checked 2026-12-27)

| Pattern | Used by | Fits | Does not fit |
|---|---|---|---|
| Remove control characters but tab and line breaks, with and without paste mode | [Windows Terminal](https://github.com/microsoft/terminal/blob/main/src/types/utils.cpp) | text stays text everywhere; one function | what was removed is not shown |
| Make them visible | [VTE](https://gitlab.gnome.org/GNOME/vte/-/blob/master/src/pastify.cc), [xterm.js](https://github.com/xtermjs/xterm.js/blob/master/src/browser/Clipboard.ts) (beta) | nothing is lost | odd symbols in a prompt an agent reads |
| Ask before several lines without paste mode | Windows Terminal, [kitty](https://github.com/kovidgoyal/kitty/blob/master/kitty/window.py) | catches a pasted script | a dialog on an everyday act; its own item |
| Check and write in one step | Orrery's `terminal.answer` | the state is read as it is written, not as a client last heard it | needs the state to be known |

Chosen: the first and the last. An agent that takes prompts without its terminal would be better than both; no CLI we launch offers it for a
running session in the terminal.

## 3. Impact

- App: `app/ui/terminal.tsx`, `wiring.ts`, `panels.tsx`, `src/host.rs`, `src/watches.rs`; desktop: `screens/new-agent.tsx`,
  `screens/confirm.tsx`. Views: none change; Review, Changes and Backlog already keep their text when a send is refused.
- Service: `orrery-proto/src/terminal.rs`, `orrery-node/src/terminal/{wire,mod,signals}.rs`, `orrery-transport/src/node.rs` (codes), `app/src/watches.rs`: one optional field on `terminal.input`.
- No stored data, no new permission, no new package. Docs: desktop, desktop-extensions, views, wire. Board: the Send question.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| A. Clean in the app, check the state in the app | 2 | 5 | 5 | 2 | 5 | 5 | 24 |
| **B. Clean in the app in one function, check and write in the service** | 5 | 5 | 5 | 5 | 4 | 5 | 29 |
| C. A new `terminal.paste` request: the service cleans, frames and checks | 5 | 3 | 5 | 5 | 2 | 3 | 23 |

C breaks pasting on an older service unless the app keeps a second copy of it all.

## 5. Decision

B. We give up: telling the person what was removed; guarding agents that never say they are asking.

## 6. Design

1. **`asText(text)`** (`app/ui/sgr.ts`, pure): every line break becomes `\r`; U+0000 to U+001F but tab and `\r`, and U+007F to U+009F, are removed.
2. **`forProgram(tab, text, true)`** cleans with it, then frames. It is the only place that writes the paste marks.
   Ctrl+V, right click, dropped files and image paths already go through it. Text that cleans to nothing sends nothing.
3. **What nsh sends itself** (its own paste keys and menu), sorted in the `onData` callback only, never in `typed()`, which also takes the
   window's own keys (Shift+Enter is `ESC CR`): framed data is taken out of its frame and goes through `forProgram`; one character, one CSI or SS3
   sequence, or ESC and one character passes; anything else is text and is cleaned.
4. **`sendText(ext, tab, text, done)`** (`app/ui/panels.tsx`), the only way to send text plus Enter; used by `agent.send`, a surface's `prompt.send` and the first prompt:
   - trailing line breaks are dropped; empty text is refused;
   - several lines to a program without paste mode are refused: each line would be entered by itself. One line goes unframed, its tabs as spaces
     (a shell completes on tab);
   - goes out as one `terminal.input` with `guard`, and waits for the answer, on this computer or another.
5. **`terminal.input` gets `guard`**, optional, checked under the lock `terminal.answer` takes. A guarded send that passes counts as typing.
   - `"asking"`: refused with the code `asking` while a question is known to be open, `may_be_asking` while one may be;
   - `"asked"`: refused only with `asking`. Sent once the person has read the warning of 7.
   - Absent: as today. An older service ignores the field, so the app also checks the state it shows first.
   - `orrery-transport/src/node.rs` gives both codes to the client, and `app/src/watches.rs` does not log them as faults.
6. **What the service knows:**
   - *known to be open*: `asked` holds (a permission prompt from the CLI's hooks);
   - *may be open*: "needs you" holds for any other reason (a bell, a notification: also how some CLIs say they finished), or a question
     was typed at or followed by `working` (its own tool, or another one of the same agent), until the CLI says `done`;
   - focus reports, mouse moves, the wheel and the terminal's own replies are no typing. A mouse button is: a prompt can be clicked.
7. **The Send question:**
   - refused with `asking`: no question; `<agent> is asking you something`, `answer it in its tab, then send again`;
   - refused with `may_be_asking`, before or after Send, with **Always** too: the question is shown (again) with the line `<agent> says it
     needs you. If it is asking something, this and Enter would answer it: look first.`;
   - a plain shell: shown even with **Always**, with `This is a shell: it runs the text as a command.`;
   - with either line there is no **Always**, and Enter and `a` do nothing: Send is pressed on purpose;
   - the whole text shows, cleaned as it will be sent; the dialog scrolls. Past 20,000 characters it says how many more there are;
   - the first prompt always asks: right after a start an agent may ask to trust the folder, and nothing says so. It has a line of its own about that, so no
     **Always** and no key sends. It is asked once
     the program turned paste mode on, or after 10 s, never over another screen; several lines to one that never did are copied and that is said;
   - one at a time: a text sent while a question waits is refused, never put in its place; a press in the first 500 ms counts for nothing;
   - hidden characters (direction overrides, zero-width), text below a screen of empty lines, and a text cut for its length are notes too.
8. **Failures:** the terminal ended, or its service is gone: the refusal says so and the caller keeps its text (views get `refused`; the first
   prompt goes to the clipboard and a line says so). No answer in time: `it was not confirmed as sent`, `look at <agent> before you send it again`.

**What stays:**
- Codex, Copilot, Cursor and pi report no question. After a finish bell each send asks until a key is pressed.
- Claude Code says a prompt is open just after it is drawn, and the write follows the check outside the lock: a few milliseconds remain.
- After a permission in Claude Code, sends ask until its turn ends: nothing tells an answered question from an open one.
- A key pressed right after Send can arrive before the text.
- A paste of exactly one key, by nsh's own paste keys, to a program without paste mode, passes as that key.

## 7. Shared patterns

New: **Text for a program goes through one door** (`forProgram`, `sendText`). Used by every paste, drop and send. Nothing else writes `ESC[200~`.

## 8. Tasks

- T1 service: `guard`, reports are no typing, "may be open". Files: proto, node, transport, their tests. Independent.
- T2 app and desktop: 1 to 4, 7, 8. Files: `clients/app`, `clients/desktop`. Independent: it needs only the field's name.
- T3 docs and board: after T2.

## 9. Targets

Tests, failing before:
- `asText`: the end mark, one that forms again once a mark is removed, U+009B, NUL, ^C, DEL, CR and LF; tab, accents, emoji, right-to-left kept.
- each way in, with the end mark and a line break inside: Ctrl+V, right click, nsh's paste keys, a dropped file's name, `agent.send`, `prompt.send`, the
  first prompt: the program reads exactly one start mark and one end mark.
- a send while a permission prompt is open writes nothing and leaves the question open; with **Always** too; one that opens while the Send question
  shows is refused by the service.
- focus, moves and the wheel leave "needs you" standing; a key and a mouse button clear it; `working` or a key after an open question leaves it unsure until `done`; a bell alone is no question.
- both codes reach a client of the real service (transport test), and are not logged as faults.
- Shift+Enter, Alt+B and F1 still reach the program as they are.
- with a warning shown, Enter and `a` send nothing.
- a first prompt of several lines waits for paste mode, then goes framed; never on: copied and said.
- a finished agent that rang still takes a send, after the question.
- several lines to a program without paste mode are refused.
Speed: cleaning 1 MB takes no longer than the line-break step it replaces. Typing is unchanged.
(First written as "under 20 ms", before today's step was measured: 55 ms in the app's engine. Now 23 ms for plain text, 31 for text full of marks.)
Security: a send never writes to a terminal known to be asking. No text reaches a program uncleaned.

## As built

- The app calls the host's `orrery.terminalSend`, beside `orrery.terminalAnswer`: the host writes the request, on this computer or another.
- `sendText` is in `app/ui/panels.tsx`, with the Send question it opens.
- The review changed: `working` never settles a question; paste mode is a signal the renamed copy of a tab shares; one question at a time;
  the wait comes before the question; a run of blank lines froze the window (seen in the test), a paste is cut by position.
- Old tests changed: sends are read from `terminalSend`, with `\r` for line breaks
  (view_runs.rs, new_agent.rs).

Files: `orrery-proto/src/terminal.rs`; `orrery-transport/src/node.rs`; `orrery-node/src/terminal/{mod,signals,wire}.rs`;
`clients/app/src/{host,watches}.rs`; `clients/app/ui/{panels.tsx,sgr.ts,terminal.tsx,wiring.ts}`; `clients/desktop/ui/screens/{confirm,new-agent}.tsx`;
their tests, `desktop/tests/send_text.rs` (new); docs `use/desktop.md`, `use/desktop-extensions.md`, `extend/views.md`, `automate/wire.md`; the boards
`session-send-ask`, `session-send-ask-needs`, `session-send-ask-shell`.

## 10. Way back

Undo the commit; `guard` is optional both ways, nothing is stored.
- Decision 0197 (proposed) amends 0153, which the design had not named: found by the merger.
