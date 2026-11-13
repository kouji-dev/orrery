# UI and UX · audit 2026-11-12

The TUI (ratatui), run on `harness-v0.4.0` through a headless recorder. Ink, `@getorrery/chat`, the ADE and Cloud
web were not run. Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** The screen is clean and the errors are good. The input cannot be edited, the first screen offers the
one provider most people do not have, and the key sheet lists keys that do nothing.

## What works

- `NO_COLOR`, `mono` and `ansi-16` themes (`clients/ratatui/src/host.rs:119`, `app/screen.rs:128-129`).
- An untrusted folder starts with tools off, and says so on the banner (M).
- The exit line gives the session id and the resume command (M).
- A cost line, a context meter, a command menu with tab completion (M: recordings).

## Items to work on

- [x] **73 · The TUI input is append-only** · P1 · plan 52 D3
  - Where: `harness/clients/ratatui/src/composer.rs:215-222`, `:256`: a character is pushed, backspace pops,
    everything else is ignored.
  - Proof (M): `hello wrold`, Left ×3, `X` sends `hello wroldX`. `abc def`, Ctrl+A, `1`, Delete, `2` sends
    `abc defa12`: Ctrl+A typed an "a".
  - Read: the rule is stated for every client, "The caret is always at the end"
    (`harness/clients/ink/src/catalog.ts:17`), so the change is to the catalog, not only to ratatui.
  - Fix: a caret index; left, right, home, end, delete, word moves and word delete; a Ctrl chord never types its
    letter. Ink and `@getorrery/chat` in the same change; the mockup first.
  - Check: the same keys send `hello wrXold`; Ctrl+A types nothing.

- [x] **72 · The first run offers one provider and asks for an endpoint URL** · P1 · plan 52 B2
  - Where: `orrery-cli/src/flows/setup.rs:75-79` (lists installed providers only); `cmd/first_run.rs:63`.
  - Proof (M): the first-run recording shows `openai-compat · not set up` as the only choice, then "Endpoint URL
    (e.g. http://localhost:8080/v1)".
  - Fix: `/providers` lists Orrery's own providers and installs the one picked.
  - Touches decision 0103 §3: see [decisions-to-revisit.md](decisions-to-revisit.md).

- [x] **79 · The key sheet lists keys that do nothing** · P2 · plan 52 B6
  - Where: `clients/ratatui/src/app/screen.rs:113-116`.
  - Proof (M): `@` opens nothing, `esc esc` does nothing, `shift+tab` toasts "permission modes: only default is
    wired in this harness" (`app/keys.rs:284-290`).
  - Fix: remove them until each is built.

- [x] **80 · No syntax highlighting** · P2 · plan 52 E1
  - Read: `clients/cells/src/el/markdown.rs:171-177` draws every fenced line in one style; no `syntect` or
    `tree-sitter` in any `Cargo.toml` (M: grep).

- [x] **81 · No web fetch or search tool** · P2 · plan 52 E2
  - Proof (M): 11 tools on the wire, none web; none among the 22 extensions `orrery ext browse` lists.
  - opencode, Claude Code, Gemini CLI, Codex and Amp ship one ([competitors.md](competitors.md)).

- [x] **82 · No resume inside the TUI; input history dies with the session** · P2 · plan 52 E3
  - Proof (M): `/res` answers "no command /res"; only `--continue` and `--resume <ID>` exist.
  - Read: history is a `Vec` in `composer.rs`; no code writes it to disk (M: grep).
  - Pi has `/resume`, `/tree`, `/fork`, `/export`.

- [x] **95 · The TUI ignores a resize and miscounts wide characters** · P2 · plan 52 F6
  - Read: `clients/ratatui/src/host.rs:533` drops every event it does not name, and nothing calls `resize`
    (`app.rs:912`). `clients/cells/src/lib.rs:62` and `clients/ratatui/src/paint.rs:367` count one cell per `char`;
    neither crate uses `unicode-width` (M: grep).
  - Cost: an idle screen is not redrawn after a resize; CJK and emoji overwrite the next cell.
  - Fix: forward the resize; use display width.

- [x] **104 · The trust notice prints three times** · P3
  - Proof (M): `orrery ext list` in an untrusted folder.

- [x] **105 · No reduced-motion or screen-reader mode** · P3
  - Read: no hit for either in `clients/ratatui`, `cells` or `anim` (M: grep).

- [x] **111 · A panel says "Turn running" when no turn runs** · P3
  - Proof (M): with `/extensions` or `/ps` open and no turn, the input reads "Turn running · enter queues". In the
    same recording the banner image is drawn over the `/extensions` header.

Related, in other files: a long line stalls the screen ([algorithms.md](algorithms.md), item 91); the idle screen
redraws 20 times a second after a turn ([performance.md](performance.md), item 110); an open panel grows the host's
memory ([memory.md](memory.md), item 109).

## Not checked

- Ink, `@getorrery/chat`, the ADE, Cloud web, the phone.
- 80 and 40 columns, and a narrow terminal.
- A real screen reader.
- Image paste, an external editor, a vim mode: none found by grep; none tried.
