# run7: A key typed for your message never answers a permission question

One item: `Fmy5m3vc2co`.

## 1. Problem

- **Who:** a person who types the next message while the agent works.
- **What happens today:** a question appears in mid-word and takes the keyboard at once. In the terminal `y` allows,
  `a` allows every such command for the session, `d` denies them all, Enter allows once, and other letters are lost.
  In the web chat the card pulls the focus out of the message box, then takes `y`, `a` and `n`.
- **Limits:** a person who is only watching answers with one key, as today. Esc and Ctrl+C stop at once, always. The
  question still ends after its time. No request to the model, no new setting. 40 columns, no colour, screen reader.
- **Done means:** type `and then`, raise a question after the `a`: nothing is answered, and the message holds every letter.
  The first letter of a message begun after the question is on screen is not covered (section 5).

## 2. Patterns found (2026-12-27)

| Candidate | What it does | Fits | Does not |
|---|---|---|---|
| A short wait after a prompt appears: [Chromium's input protector](https://chromium.googlesource.com/chromium/src/+/main/ui/views/input_event_activation_protector.cc) (shipped) | Input is ignored for the length of a double click after the window appears | Covers a key already on its way | A person types for longer than that; the ignored key is lost |
| Never take the keys without a deliberate press: proposed in [claude-code 87053](https://github.com/anthropics/claude-code/issues/87053) (closed, not built) | The question shows; a key gives it the keyboard | No accident possible | One more key for each question, also for someone who only watches |
| Hold the question back while someone types (tried in Claude Code, then removed, as the same issue tells) | The question appears later | No accident | The person does not know the agent waits, and the time runs |
| What we have: the bar is modal | | One key | The fault itself |

**Choice:** the first two together. The question shows at once. It has the keys when nobody is typing; when someone is,
Tab gives them to it.

## 3. Impact

- Terminal client: `app.rs` (`key`, `takes_typing`, `placeholder`), `app/screen.rs` (`consent_rows`, `input_view`,
  `focus_hints`), `widgets/question.rs` (the row used outside the full screen).
- The bar as an element, in Rust (`cells`) and TypeScript (`cells-ts`): one more state, `held`. Fixture and golden file.
- Web chat: `consent.component.ts`.
- Desktop app: answers by click only (`ui/catalog/desktop.tsx`, `screen.tsx`, `index.tsx`). Nothing to change.
- Mockup: `design/harness/shared/tui-sheet.js`, the bar and its keys.
- No change on the wire, in the policy or in files kept on disk.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Total |
|---|---|---|---|---|---|---|---|
| A. Wait only (half a second) | 2 | 5 | 5 | 2 | 5 | 5 | 24 |
| B. Tab always | 5 | 3 | 5 | 5 | 4 | 4 | 26 |
| **C. Keys when nobody types, else Tab** | 5 | 5 | 5 | 4 | 4 | 5 | **28** |

## 5. Decision

C. We give up full certainty: someone who begins a message more than half a second after the question appeared, with `y`,
`a`, `n`, `d` or `e` as its first letter, still answers it: the second half of `and` is safe, its `a` typed at an open question is not. The question has been on
screen by then, and any other first letter goes to the message and takes the keys back from the bar. Asking for a second key on
`a` and `d` would close it, at the price of a key in every session: left to the user, noted in decision 0199.

## 6. Design

**The rule**, one function in the terminal client, `bar_has_keys()`. It is true while a question can be answered and:

1. it was given the keys (`given` holds its id: Tab, or a key that moved its cursor), or
2. the message box is empty (blanks do not count), and half a second (`QUIET_MS = 500`) has passed since `other_key`.

`other_key` is stamped by every key and paste the bar did not use itself, wherever it went (a list, a pane, the message),
by the arrival of the question on screen, and by the end of the one before it.

**When the bar has the keys:** as today, except:

- a letter that is no answer goes to the message, if the message box would take it without the question, and the bar gives
  the keys back. When a list or a pane is behind the bar the letter is dropped, as today: there it could remove or stop
  something.
- Shift+Tab gives the keys back to the message.

**When it does not:**

| Key | Does |
|---|---|
| Tab | Gives the keys to the bar. A command being typed (`/mo`) is completed first, when one matches |
| Esc, Ctrl+C | Deny and stop, as today, also over the list of commands |
| Ctrl+D | Leaves, as today |
| Everything else | Goes where it goes with no question: letters, Enter (steer or queue), arrows, paste |

- A double `y` never answers the next question in the queue: the end of the first one starts a new half second.

**What is drawn.** With text in the box and the keys not given (`held`), the choices make room for one line, because
their letters do not work then: `tab answer · or carry on`, two rows under 64 columns. The input is
drawn as it is when a turn runs, with its caret. The footer says `tab answer|esc deny & stop`. Outside the full
screen the key row says `[tab] answer  or carry on`. With no colour the words carry it. With an empty box the choices are
drawn from the start, so nothing jumps for a person who only watches. After Tab the text stays in sight in the box.

**Web chat.** The half second counts from the moment the card is the one that answers. Then it takes the focus, unless the
focus is in a field that holds text. Its keys answer after the same time. Another letter gives the focus back to the field
it came from, which gets the letter.

**What is trusted.** Only the person's own keys and clicks answer. The text of the question comes from the policy
engine; nothing an agent sends reaches `given` or the clock.

**When a part fails:** the clock of the client only moves on ticks of 50 ms; if they stop, Tab still works. No answer in time: denied, as today. Several questions: each has its own id. Client drawn over a slow line:
the clock starts when the question reaches the client, so a late screen shortens the half second.

## 7. Shared patterns

New in `product/patterns.md`: **a question that appears by itself does not take the keys of someone who is typing.**
Places: the terminal's bar and the web chat's card now. Lists of choices asked by an extension: their own item.

## 8. Tasks

1. Mockup: state `held` on the bar, and the input under it.
2. `held` in `cells` and `cells-ts`, fixture and golden file.
3. The rule and the three places that draw it in the terminal client, with tests.
4. The web chat, with tests. Can go beside 3.
5. Docs: `use/permissions.md`, `use/tui.md`, Limits. Pattern. Decision 0199, proposed.

## 9. Targets

- Test: `and then`, question after the `a`: no answer sent, the message reads `and then`, in both screens.
- Test: nobody typing: `y`, `a`, `n`, `d`, `e`, arrows and Enter as today after 500 ms; at 499 ms nothing is answered.
- Test: Tab, then `y` answers with text in the box, and the text is still there after.
- Test: Esc and Ctrl+C deny and stop while held; two questions in a row and a double `y` answer one.
- Test: `then` typed at a bar that has the keys writes `then`.
- Test: a key used by a list stamps the clock, so an Enter right after it allows nothing; `/usr/bin` in the box: Tab gives the keys,
  Esc stops; a letter at the bar over a list is dropped.
- Test: drawn at 80 and 40 columns, with no colour, and outside the full screen.
- Test, web: focus stays in a message box that holds text; the card takes it from an empty one; a key in the first
  half second answers nothing.
- Speed: one comparison for each key; no more redraws than today while a question waits.
- Real terminal: the same story driven by hand, before and after.

## 10. Way back

Revert the commit. Nothing is stored and nothing on the wire changes.

## 11. Attacked before building (P11)

A fresh agent found six holes, all in section 6 now: keys used by lists and panes did not count as typing; a queued question
was open at once; the list of commands ate Tab and Esc; a letter at the bar could reach a list behind it and remove an
extension; the web card lost letters and armed early when it had waited behind another; and `a` as the first letter of a new
message still answers, now said plainly. Smaller ones too: blanks, paste, a way back out of the bar, the 40-column row.
Not taken: Ctrl+C on a selected message still copies, as today.

## 12. Built

- Terminal client: `app.rs` (`bar_has_keys`, `bar_waits`, `completing`, `shows_caret`, `key`), `app/keys.rs`, `app/screen.rs`,
  `widgets/question.rs`; tests `typing_under_consent.rs` (new), `consent.rs`, `design_keys.rs`. The test that held the bar
  modal is gone: this change reverses that rule on purpose.
- Bar drawing: `cells/src/el/chrome.rs`, `cells-ts/src/el/chrome.ts`, their tests, `conformance/design` (source, props, golden).
- Web chat: `consent.component.ts`; tests `consent.spec.ts`, `chat.spec.ts`.
- Board: `design/harness/shared/tui-sheet.js`, state `typing`. The Design canvas is not synced.
- Docs: `use/permissions.md`, `use/tui.md`. Pattern in `product/patterns.md`. Decision 0199, proposed.
- Added while building: after Tab the line under the message says `shift+tab back to your message`.
- Real terminal, `and then` typed across a question: before, the second command was denied and the third barred for the session;
  after, nothing is answered and the message holds `and then`, at 100 and 40 columns.

## 13. Changed by the review (B7)

- "Typing" is text in the message or in the search of the extensions list. Text left in the message counts under an open list
  too: a list that opens by itself in mid-word would else hand the question the next letter. So the bar's words are
  `or carry on`, true over a list as well.
- The client keeps which question is on screen and since when. A new one starts with no keys and no cursor; the end of
  another one changes nothing. Tab hands over nothing in the first half second either.
- An extension cannot empty the message while a question waits, in the terminal and in the web chat.
- A refused paste counts as typing.
- Web card: every key typed elsewhere starts the half second again; a card that left a field alone tries again once it is
  quiet and empty; a held key answers nothing.
- The footer names only Tab and Esc.
- Cost: with no question on screen the new checks stop at one field.
- Not taken: the web card's `Y A N` hints also show while the focus is in a field, as before. At 0 seconds the bar can say
  `tab answer` until the host closes it, a moment later. Esc is still taken first by an open overlay or a scrolled thread, as before.

## 14. After the whole suites (B12)

- No suite fails because of this run. Four scripts that drive a real terminal pressed the answer as soon as the question
  showed: `consent.py`, `git_consent.py` (manual testing), `conpty/pr_board.py`, `scripts/stack/walkthrough.py`. They wait a second now.
- `consent.py` has a new scenario, `typing`, and waits longer for the first question: every extension starts first.
- Ran: `consent.py` 28 checks, `git_consent.py` 6, all pass. Not run: `pr_board.py` (needs GitHub), `walkthrough.py` (needs the stack).
- Speed, measured again on the final code (debug build, 500 messages, two rounds): a key takes 21 to 23 microseconds with a question
  waiting and 26 to 32 without; a frame 3.1 to 3.2 ms with one and 2.9 to 3.0 without. The first measure (22 and 27 microseconds a key)
  was taken before the review's changes. In the loop's record, B5 of the second round was passed with the reason meant for B6, before this
  measure existed; this line is the evidence for it.
