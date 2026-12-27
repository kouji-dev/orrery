# run9: A permission question always shows the whole command and the folder it runs in

One item: `Fmy5oi31zmt`.

## 1. Problem

- **Who:** a person asked to allow a command an agent wants to run.
- **What happens today:**
  - Outside the full screen, and with `ui.screenReader`, the request is cut to one row: about 41 characters of the command at 80 columns,
    almost none at 40. `…` is the only sign. `e`, explain, does nothing. At 40 columns the keys are cut before deny.
  - In the full screen the request wraps, but one taller than the window pushes its own end and its keys off the bottom.
  - In both, `y` and `a` allow what was never on screen.
  - The dim line under the request shows the session's folder with no label, also when the command runs somewhere else.
- **Limits:** a short command is answered with one key, as today. Deny and Esc work at once, always. No change on the wire or in the
  policy. 80 and 40 columns, no colour, screen reader.
- **Done means:** no key allows a request whose last row was never on screen; the keys are all readable at 40 columns; the
  folder line says what it is.

## 2. Patterns found (2026-12-27, issue pages read as search excerpts only)

| Candidate | Fits | Does not |
|---|---|---|
| Cut the text with a mark (`…`), as our inline row does. Reported as a fault elsewhere: [Claude Code for iOS](https://claudeissues.com/issue/48411-bug-claude-code-ios-app-bash-approval-dialog-truncates-command-with-no-way-to-vi), [its VS Code plugin](https://claudeissues.com/issue/22545-bug-command-to-allow-is-truncated-vs-code-plugin) | Small | The person allows what they cannot see |
| Let the question grow with no limit, as our full screen does. Reported too: [the Allow button off the screen](https://claudeissues.com/issue/48462-bug-permission-approval-dialog-truncated-allow-button-not-reachable-on-screen-wi) | Shows all of a middling command | Keys and end fall off |
| A pager: the text scrolls in its own rows, the keys stay, and yes waits for the end, as a licence screen does | All is seen, at any height | More keys for a very long command |
| What we have: the full screen's bar wraps, and the inline region already draws cells rows (`session_rows`) | One bar for both | |

**Choice:** one bar in both modes, wrapped, with the pager when it does not fit.

## 3. Impact

- `ratatui/src/widgets/question.rs` (`consent_bar`, `CONSENT_HEIGHT` go), `src/app.rs` (`draw`, `press`), `src/app/screen.rs` (`consent_rows`,
  the rows given to it), `cells/src/el/chrome.rs` and `cells-ts/src/el/chrome.ts` (the element), its fixture and golden file, the board
  `design/harness/shared/tui-sheet.js`, snapshots. Docs: `use/permissions.md`, `use/tui.md`.
- The web card and the desktop app wrap the whole request and answer by a click: no change.
- A client that declares no layout gets the inline bar, so it is covered.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Total |
|---|---|---|---|---|---|---|---|
| A. Wrap the inline row, print a long request to the scrollback | 3 | 3 | 5 | 3 | 3 | 5 | 22 |
| B. The full screen's bar in both modes, with a pager and yes at the end | 5 | 5 | 4 | 5 | 4 | 4 | 27 |
| C. Refuse to ask for a command longer than the screen | 2 | 2 | 5 | 5 | 5 | 5 | 24 |

## 5. Decision

B. We give up the inline bar's own look, and one key for a command taller than the window. A never lets us know the person saw it.

## 6. Design

- **The element** gets `rows` (how many rows the request may take; unset: all) and `from` (the first one shown). When the wrapped request is
  longer than `rows`, it shows that part, then a dim row: `rows 1-8 of 41 · ↓ for the rest, then allow`. `y` and `a` are dim until the end.
- **The app** gives the request what the window has left once the keys, the input, the footer and one row of the thread are placed; the dock and
  toasts give way first. It keeps, for the question on screen, the first row and whether the last row was drawn (`seen_end`), set only by
  a frame that drew both the last row and the keys. A new question, or a new width before the end was seen, starts again.
- **Keys**, when the bar has them and the request does not fit: `↓` `↑` `PgDn` `PgUp` move through it. Until `seen_end`, `y`, `a` and Enter on
  an allow answer nothing and move one page down. `n`, `d`, Esc and Ctrl+C work at once.
- **Folder line:** `workspace ~/shop`, so it is never read as the folder of the command, which the request itself names when it is outside.
- **At the deadline** the bar says `no answer in 60 s: denied`, as the inline bar did.
- **Failure:** a window too low for one row of the request and the keys allows nothing; Esc still denies.

## 7. Shared patterns

`patterns.md`, "A question that appears by itself…": gains "a yes counts only for what was shown to its end".

## 8. Tasks

1. Board and fixture. 2. The element in both languages. 3. The app and its keys, the old bar out. 4. Docs. In order, one person.

## 9. Targets

- At 80 and 40 columns, inline, full screen and screen reader: every character of a 300-character command is on screen, and every key.
- A command of 200 rows in 24: `y` answers nothing before the end, `n` denies at once; after the end `y` allows once.
- A command with line breaks, wide characters, no spaces, trailing spaces; a resize halfway; a second question after the first.
- A short command: one key, the full screen's rows as today but for the word `workspace`.
- A frame with a 100 KB command: under 5 ms over one without, in a debug build.

## 10. Way back

Revert the commit. Nothing is stored.

## 11. After the attack on the design (this section wins over 3, 5 and 6)

Wrong in section 3: the web card also answers by `Y` and `A`, the desktop card by `y` and `a`. And the small ("flat") web card shows only
the first line of a command, then allows all of it.

- **The app cuts the request into rows, the element draws them.** `request_rows(text, width)` in `cells` and `cells-ts`: a line break starts
  a row, no space is dropped, a wide character counts two. Characters that would not show (controls, direction overrides, zero-width) are
  written out as `\u{202e}`. The app keeps the rows for the question and the width, so a frame does not cut them again.
- **The element** draws `command` through `request_rows`, and takes `more: { first, last, total, wait }`: the row `rows 1-8 of 41 · ↓ for the
  rest`, and `y` and `a` dim while `wait`. Under 64 columns the choices go two on a row, so that a low window has room.
- **What was seen:** the app counts the rows drawn without a gap from the first one, from the real bounds of the frame, with the keys
  in the same frame. All of them seen: allow works. A new question or another width starts again; a lower window does not.
- **Keys** (the bar has them): `↓` and `↑` move by what is shown, less one row. `PgUp` and `PgDn` stay the thread's. An early `y`, `a` or Enter on
  an allow does nothing, so holding `y` never reaches the end and allows. These keys keep the bar's hold (`given`).
- **`e`** adds its text only when the request fits whole; it repeats the same words.
- **The input's hint and the footer** say `↓ the rest of the request · n deny` while the end was not seen.
- **Screen reader:** the whole request is printed once to the scrollback when it is asked.
- **The flat web card** shows the whole request, and both web cards keep line breaks and spaces.

Left for their own item: the web and desktop cards' keys when a card is taller than its window.
Limit: a window too low for one row of the request beside the keys (about 15 rows at 40 columns, inline) allows nothing. Deny works.

Added targets: `y` held down on a long request; two early `y`; a toast or the dock growing halfway; a lower window; 40 columns by 24
rows inline; a direction override in the command; `e` on a long request; a command of several lines on the flat card.

## 12. As built (2026-12-27), where it differs

- "Asked by the policy engine, not an extension" is gone from the inline bar: it now looks like the full screen's (`Allow Bash?`).
- Under 64 columns two choices share a row only when both fit, else one a row.
- A window with no room for one row of the request says `make the window larger to allow · n deny` in the input.
- When the rows left get fewer at the end of a request, the page stays at the end.
- After its deadline the input no longer offers `y` (it did before this run).
- Older tests that answered a question they never drew now draw it first. No test was removed.

## 13. Review (B7, B8)

Fixed:
- Two `↓` between two frames skipped a page, after which `y` stayed dead: a page never starts past a row not drawn yet.
- An emoji's variation selector and joiner are written out: terminals disagree on their width, which could push the end of a row off the
  screen while it counted as shown. So are the blank characters that are not a plain space.
- The whole request is in the bar's body. Before, the word before a first `: ` could move to the title, which is cut.
- The tool's name, the workspace and the explanation go through the same writing out.
- After the deadline the full screen no longer offers `y` either.

Left:
- A line break looks like a wrap, and the web cards draw hidden characters as they are: in the bucket.
- A request of 100,000 lines takes thousands of key presses, more than its 60 seconds allow, and a screen reader's copy of it is
  printed in one go. A real command line is far shorter (32 KB on Windows).
