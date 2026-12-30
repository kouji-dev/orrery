# Run 21: An edit lands on Windows line endings, and write does not destroy what read could not show

Items: `Fmy5kymxeu7` (bug, P1), `Fmy5ki9oc69` (bug, P1). One file: `harness/extensions/crates/orrery-ext-tools-builtin/src/files.rs`.

## 1. Problem

| | Who | Today | Done means |
|---|---|---|---|
| A | A person whose agent works on a file in Windows-1252 or UTF-16 | `read` shows `�` for each byte it cannot decode and says nothing. `edit` refuses and advises `write`. `write` knows the old bytes were not text and replaces them: every accented letter is gone, no copy, nothing asked | After a read, a refused edit and a tried write the file is the same, byte for byte, and the agent knows why |
| B | A person on Windows whose agent changes several lines of a file with `\r\n` | `edit` compares the exact text, so lines sent with `\n` never match; a new line put in place of one line gets `\n`, in a file of `\r\n` | The edit lands, and every byte outside the replaced text is as it was |

Limits: no new permission, no new question, no more reads than today, one result never longer than its cap.

## 2. Patterns found (checked 2026-12-28)

| Candidate | What it does | Fits |
|---|---|---|
| [Pi's edit tool](https://unpkg.com/@mariozechner/pi-coding-agent@0.73.1/dist/core/tools/edit-diff.js), source read | Turns the whole file and both texts to `\n`, replaces, then writes all of it with the first ending the file has | Finds the match. In a file with both kinds it changes lines nobody edited, and a lone `\r` too |
| Ignore line endings when looking, and map the place back to the file's own bytes | Only the matched text is replaced | Yes: chosen |
| A tag on each line that `read` prints | Exact places, no text to repeat | More tokens on every read, another shape for the tool |
| What we have: exact only | | No |

For A nothing is needed but to refuse: `read`, `write` and `edit` already hold the bytes. The node refuses bytes that are not UTF-8 for the views too (`orrery-transport/src/view.rs`).

## 3. Impact

`files.rs` and its tests, `docs-site/use/tools.md`, the changelog. No wire, no config, no decision, no invariant, no screen. The extension runs with the last release's host as well: it asks nothing new of it.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| Compare without line endings, mapped back | 5 | 5 | 5 | 5 | 4 | 5 | **29** |
| Turn the whole file, as above | 3 | 4 | 5 | 3 | 5 | 5 | 25 |
| Also ignore spaces and quotes | 4 | 3 | 4 | 2 | 2 | 4 | 19: it can change the wrong place |

## 5. Decision

The first, and `write` refuses what is not text. We give up: replacing such a file in one `write` (delete it first), and keeping its encoding when it changes (a later idea).

## 6. Design

**What counts as text:** valid UTF-8 without a zero byte (UTF-16 with no mark is valid UTF-8 full of them). A character cut by the end of the part that was read is not an error (`Utf8Error::error_len` is `None`); at the true end of the file it is.

- **`write`**, before anything is written: the part of the old file that was read is not text → `invalid-input`, which says that what the file holds would be lost, to change it with `bash`, or to delete it first to replace it whole. A file that is missing, not readable by this call, or longer than the call's ceiling with a readable start is written as today.
- **`edit`**: same test, before it looks for a place: one letter such as `=` is found in UTF-16 too, and what goes in breaks it. Its message names `bash` only.
- **`read`** ends with one line when something it shows was not text. Its room is kept inside the result's cap. A character cut because only the start of a line is held is not counted.
- **`edit`, finding the place:** the file and `old_text` are compared with `\r\n` as `\n`, and each match is mapped back to the bytes of the file, so a place never splits a `\r\n`. Several places are refused without `replace_all`, also when they differ in line endings only.
- **`edit`, the new text's line endings:** those of the replaced text when it has one kind; when it has none, that of its own line, or of the line before at the end of the file. As it was sent when the replaced text has both kinds or the file has no line ending.
- **An edit about line endings** (the two texts differ in nothing else, or `old_text` ends with `\r`) is exact and goes in as it was sent, but skips a `\n` that already has its `\r`.
- An empty `old_text` is refused unless the file is empty: with `replace_all` it went between all characters.

**Failure paths:** stopped while reading → nothing written, as today. The file changes between the read and the write → as today, not made worse.

## 7. Shared patterns

None added. "Is this text" is one function, used by the tools that need it.

## 8. Tasks

1. Tests, seen failing. 2. `write` and `edit` refusals. 3. `read`'s line. 4. Line endings. 5. Docs, changelog. One file, so no subagent.

## 9. Targets

- A Latin-1, a UTF-16 with a mark and one without: `read`, `edit`, `write` → same bytes, and each names a way to go on. UTF-8 with accents, an empty file and a missing one are written as today.
- A character cut at the ceiling does not refuse the write. A result with the new line stays under its cap.
- `\r\n` file, old text with `\n`: only the replaced bytes differ. The reverse too. Mixed file: the lines around keep theirs. Two loose matches: refused, nothing written. A match that starts or ends at a `\r\n` leaves no lone `\r`.
- Speed: a loose edit in a 1 MiB file under 50 ms, release build.

## 10. Way back

Undo the commit. No data has a new shape.

## 11. Known limits

- Under `orrery run -p`, where no rule allows `bash`, such a file cannot be changed at all. That is meant: better than losing it.
- `write` on a `\r\n` file writes what it was given: a whole file sent with `\n` becomes one of `\n`.
- A file this call may write but not read is still replaced without a look.
- The first byte that is not text comes after the call's ceiling (1 MiB): `write` does not see it, and replaces the file. Reading on would cost every write of a big file.
- `write` drops a byte order mark the new text does not have.
- A miss does not say yet which lines come closest: filed as an item of its own.

## 12. The attack on the design

A fresh reviewer read the first version, which looked for the exact text before anything else. Taken: that match could split a `\r\n` (a lone `\r`, or `\r\r\n`), and hid the other places of a mixed file, so there is one way of looking now; a cut line is no fault; an empty `old_text`; "delete it first" now comes with "only if nobody needs what it holds". Said as a limit: a big file whose first such byte comes late.

## 13. Results

- Four new tests, all seen failing first; 58 of `tools.rs` and 12 unit tests pass.
- Speed (test build, with the diff, 1 MiB): one place in 40,000 lines 27 ms; 40,000 places 92 ms; 300,000 places on one line 408 ms, before 148 ms.

Files: `files.rs` and `tests/tools.rs` of the built-in tools, `docs-site/use/tools.md`, `harness/CHANGELOG.md`.

## 14. Review

Three fresh reviewers. Changed: `edit` refuses a file with zero bytes (it changed UTF-16 without a mark when the text was one letter); the words of the messages and the page. Left: a skipped `\n` of a `\r\n` can hide a place that overlaps it, in an edit about line endings only.

Also in this run: the caption of the `settings-40` mockup (`design/harness/harness.dc.html`) still described another screen since run 4.

## 15. Together

The merger, a fresh agent, ran the suites: built-in tools 70 of 70; `orrery-harness` 434 pass and 1 fail (`tests/no_vendor_names.rs:263`, in crates this run does not touch, on main before it); the docs build, 52 pages.

- Its one finding of the run: the mockup of the refused edit (`design/harness/shared/tui-sheet.js`, drawn in `design/harness/harness-components.dc.html`) still offered `write` to replace the file. It shows the new message now.
- Not of this run, corrected with it because it gates every run: `scripts/loops.test.mjs` passed 1 of 23 since main asks for a card before a draft is validated and added `.orrery/card.mjs`. Its drafts get the smallest card, and the copy of the scripts holds the new file: 23 of 23.
- Not run: the `orrery-cli` suite and the real binary in both modes after the last rebase (run at B10, before it).
