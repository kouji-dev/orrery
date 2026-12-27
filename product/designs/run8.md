# run8: Turning error reports off really stops them, and no setting is lost when files are read

One item: `Fmy5oxmw4xu`.

## 1. Problem

- **Who:** a person who unticks Send error reports (Welcome, Settings) or writes `errors = false` under `[feedback]`.
- **What happens today:** the key is saved and never obeyed. `AdeConfig::over` copies each key by hand from one file over the other and
  leaves out `feedback.errors`. `layered` starts from the defaults, so even a person's only file goes through it. The reports keep going,
  and Settings shows Sending again. Released.
- **Same function, same loss:** `updates.extensions`, `new-session.model`, `new-session.effort`.
- **Second cause:** while the file cannot be read (a typing mistake saved during the run), `report_loop` takes the defaults: on. The
  automatic update check does the same with `mode = "off"`.
- **Limits:** a workspace's file still wins key by key over the person's, once the folder is trusted. No new setting, no new question.
- **Done means:** each key written in a file reads back through `load`; with `errors = false`, or a file that cannot be read, nothing is
  posted; a new key that is not merged does not compile without a warning.

## 2. Patterns found (2026-12-27)

| Candidate | Fits | Does not |
|---|---|---|
| Name every field when a struct is taken apart, no `..`: a new field is a compile error ([E0027](https://doc.rust-lang.org/error_codes/E0027.html)), an unused one a warning, and the release refuses warnings | No new code path, no cost | Does not catch a key copied to the wrong place: a test does |
| Merge the files as TOML tables before they become structs (what `merge.rs` does for `config.toml`) | New keys come free | Lists, `[[sessions]]` and `[machines]` have rules of their own here; the error could no longer name the file of a bad value |
| A no that is not obeyed is a known kind of fault: [code-server 5821](https://github.com/coder/code-server/issues/5821) reports the same symptom | Shows the check must read the file back, not only write it | |
| What we have: `target_of` refuses to send feedback while the file cannot be read | The same rule is right for reports | `report_loop` does not use it |

**Choice:** the first, with one test that sets every key; and the rule of `target_of` for the reports.

## 3. Impact

- `orrery-config/src/ade.rs` (`over`), `clients/desktop/src/feedback.rs` (`target_of`, `report_loop`), `clients/desktop/src/update.rs`
  (`auto_check`), `clients/app/src/layout.rs` (`orrery.about`). Docs: `use/desktop.md`, `reference/config-keys.md`.
- Every reader goes through `over`, so all get the four keys: Settings, Welcome, New session, the start's extension updates.
- No change of the file, the wire or a screen's look. A person who had set one of these keys now gets what they asked for.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Total |
|---|---|---|---|---|---|---|---|
| A. Add the four lines | 3 | 4 | 5 | 2 | 5 | 5 | 24 |
| B. Name every field, and a test with every key | 5 | 5 | 5 | 5 | 4 | 5 | 29 |
| C. Merge as TOML tables | 4 | 3 | 4 | 4 | 2 | 3 | 20 |

## 5. Decision

B. We give up brevity: `over` names each field twice. Left as it is: a trusted workspace's `errors = true` wins over the person's
`false`, as every key does; Settings then shows Sending, which is what happens. It is said in the docs.

## 6. Design

- `over(self, closer)` takes `closer` apart by name, and each table in it, with no `..`. Same rules as today for each key.
- `feedback.rs`: `read_feedback(workspace) -> Result<Feedback, Refused>` holds the load and its refusal; `target_of` uses it. The loop
  asks `reports_of(workspace)`: `Err` (cannot be read): nothing is sent, the lines wait (256 KB at most, as today), tried again at the
  next look; `Ok(None)`: what waits is dropped, as today; `Ok(Some)`: sent. The file is read right before the send.
- `auto_check`: a file that cannot be read means no automatic check this time; the app already says the problem.
- `orrery.about`: `feedback.errors` is false while the file cannot be read, so Settings does not say Sending when nothing goes.

## 7. Shared patterns

New in `patterns.md`: "A no is obeyed when the file cannot be read, and every key is merged by name". Used by `over`, the reports,
Send feedback, the automatic check. The rest of the harness is `Fmy5p91utsb`.

## 8. Tasks

1. Tests, seen failing. 2. `over`. 3. The loop, the check, `about`. 4. Docs and `patterns.md`. One person, in order.

## 9. Targets

- A test sets every key of every table, as literals with no `..`, and reads it back through `layered`, alone and over another file.
- The loop's decision: `errors = false` gives none; a broken file is refused; a file with neither gives the service.
- The automatic check asks nothing of the network with a broken file.
- Through the window: the switch pressed writes the key, and `about` then says false.
- No measurable change of the time to read the file.

## 10. Way back

Revert the commit. No data changes.

## 11. After the attack on the design (this section wins over 6)

Taken:

- **Extension updates:** `about` says `extensions: false` while the file cannot be read, and the start updates only when `about` says `true`.
- **Lines written while reports are off** could go if they were turned on again within half an hour. Each look (once a minute) reads the
  file first when something waits, and drops the lines when the answer is no. The switch in Settings and Welcome drops them at once.
- **A file that cannot be read** does not count as a report: the next look tries again.
- **`service()`** with a file that cannot be read is `ask`: nothing restarts by itself.
- `TAKES`, the list of keys an error shows, gets the four keys.
- `AdeConfig::unread`: what holds while the file cannot be read, for the updater and `about`. The reports and Send feedback refuse instead.

Not taken:

- A closer `[feedback] url` gets the person's own `key`. Built, then taken out: a test says on purpose that the two keys come from
  different files, and only a trusted folder can do it. Its own item, `Fmy630jgb2t`.
- A workspace's own no is lost while its trust cannot be read (a broken `config.toml`): its own item, `Fmy62virk7q`.
- Never, chosen during the seconds of a check that ends in an automatic install; notifications that come back while the file is broken;
  the first look a minute after the first start, when Welcome may still be open (decision 0182 asks no question first).

## 12. Built and proved (2026-12-27)

- `read_feedback` and `reports_of` of section 6 are one function, `look`.
- Decision 0182, point 7, says what waits is dropped when a report is due; it is now dropped sooner, at the next look.
- Whole suites: no failure from this run (Rust 3845, 906, 498 and 396 passed; TypeScript and scripts 2105).

- Files: `orrery-config/src/ade.rs`, `app/src/layout.rs`, `app/src/log.rs`, `desktop/src/feedback.rs`, `desktop/src/update.rs`, `desktop/ui/ext-update.ts`;
  tests in `ade.rs`, `layout.rs`, `update.rs`, `desktop/tests/{feedback,boot,common/mod}.rs`; docs `use/desktop.md`,
  `reference/config-keys.md`; `patterns.md`.
- `orrery.about` became a function, so that a test can read its answer.
- Seen failing before the fix: every key read back, and the automatic check with a broken file.
- The app's own report loop, in a throwaway home, a look a minute, reports pointed at an address nobody answers. File with a slip:
  nothing tried, the line kept. `errors = false`: nothing tried, the line dropped. On again: nothing goes. One new error: one try.
- Speed (debug build): two files of 500 sessions read and merged in 3.2 ms, 2.9 before; the merge alone 42 microseconds, 45 before.
- After the review: the waiting file is one for every window of a home, so a window on a folder whose file says no no longer writes
  there; the settings are read each minute (3 ms in a debug build), also when nothing waits. A no given during the start stops
  the extension updates still to come. The test sets three sets of values, so two keys of a table cannot be swapped unseen.
- Not taken: an editor that empties the file for an instant while it saves, at the very moment of the look (once a minute).
- Not run: the app's window. The switch, Welcome and the start are covered by headless tests.
