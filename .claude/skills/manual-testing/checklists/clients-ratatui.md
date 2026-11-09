# Client · ratatui (the reference client)

Launch: `& $orrery` in a real terminal (Windows Terminal), in the scratch
workspace. ratatui is the `ratatui` package (native, installed on first run;
`00-setup.md` §3), so `& $orrery ext list` shows it. Steps marked **[both]** are the UI contract: they must pass in Ink
too (`clients-ink.md`).

## 0 · Terminal and elements (plan 36 tasks 7, 8)

- [ ] `orrery ext show ratatui` → CLIENTS `ratatui  human  ratatui  18
  element(s) drawn` (every Tier 1 element), GRANTS `client: draw, consent,
  tty`, nothing missing.
- [ ] `--ui ratatui` with stdin closed (`< NUL`, output piped) → exit 2 with
  `no terminal to draw in: … orrery run -p, --json, orrery serve`; it does
  not wait.
- [ ] `orrery install <dir>` of a package whose client leaves out any Tier 1
  element (`thread`, `consent`, `toast`, …) is refused naming it and saying
  to implement it; nothing is installed.

## A · First frame

- [ ] [both] Banner: pixel mark + "Orrery" wordmark, version with the client
  beside it (`harness v0.0.0 · ratatui`, `· ink` in Ink; top right of the
  narrow box), workspace (and
  trusted or not), model in use. The mark traces itself as the session opens.
- [ ] [ratatui] Animated mark (plan 38, decision 0043). ConPTY (no GUI):
  `python .claude/skills/manual-testing/scripts/anim_marks.py --bin <orrery.exe>`
  → 0 failed (none/auto/kitty/sixel/glyph, 100 and 40 columns). By hand:
  `ORRERY_GRAPHICS=none` → pixel half-blocks in the 16 x 8 box (braille in the
  title at 40 columns); `ORRERY_THEME=ansi-16` → one glyph; `NO_COLOR=1` → the
  word, no mark.
- [ ] [ratatui] Windows Terminal >= 1.22 (Sixel), real window: run
  `orrery` bare (no override). The pixel Monogram, in brand colours and fine 4 px squares (6 px on a 13 px cell, centred), shows in the banner as a picture (the status line's mark is the sharp vector, about 11.5 px, smooth-edged), not
  half-blocks; it stays still at rest and the status mark animates (type a prompt: `thinking` planet pulse, then `done`);
  scroll the thread up until the banner leaves: the mark disappears with no
  leftover pixels, and a scroll back shows it again; resize the window: the
  mark re-scales once, no smear; the mark in a 2-cell status never moves the
  row. `ORRERY_GRAPHICS=none` → the pixel mark instead. Colours look smooth
  (no banding), background shows through.
- [ ] [ratatui] WezTerm (Kitty), real window: same checks; additionally exit
  with ctrl+d: no image is left on the screen afterwards. `ORRERY_GRAPHICS=iterm2`
  also works in WezTerm.
- [ ] [both] Nothing set up (rename `~/.orrery/config.toml` aside first) →
  `/providers` opens by itself. Restore the file afterwards.
- [ ] [both] Providers set up, none in use → `/model` opens.
- [ ] [both] A model in use → the prompt, with a caret; footer shows mode,
  key hints, tokens, cost, model.
- [ ] [both] Context % is the last prompt against the model's own window
  (decision 0070): a fixture stream reporting `input_tokens: 66000` reads
  33% with no `[windows]` key, 6% with `[windows."fixture"] tokens =
  1000000`; `config explain 'windows."fixture".tokens'` names the file. A
  priced model shows `$`; Claude Haiku 5.5 / Sonnet 5.5 are priced.

- [ ] [both] Opens before extensions are up (decision 0071). ConPTY:
  `python harness/core/crates/orrery-cli/tests/conpty/startup.py --bin <orrery.exe>`
  → 0 failure(s) (ratatui and Ink, 80 and 40 columns; `--ui rat|ink`). By hand, right after
  `cargo xtask dev-extensions --shipped` (fresh executables): the banner is up
  in ~2 s with `starting extensions… · messages wait` under the input; a
  message typed then shows `… · 1 waiting` and is answered once they are up;
  ^D while starting quits at once.

- [ ] [both] The welcome (Try / Tips) goes away on the first line typed —
  a prompt or a command (`/help`).

## B · A turn

- [ ] [both] Type `say hi`, Enter → the prompt echoes, `thinking · Ns` with
  the braille mark under the last element, then text streams in.
- [ ] [both] Finished turn plays `done · Ns` once, then settles into
  scrollback.
- [ ] [both] Reasoning (Gemini thinking models) is folded; `ctrl+o` or a
  click opens / folds the newest.
- [ ] [both] An agent's result block (`▸ code-reviewer · done`): `ctrl+o`
  opens and folds the newest; a click on its header toggles it.
- [ ] [both] One block from spawn to end (decision 0025): with an agent
  file and a slow fixture (`delay_ms`), `/code-reviewer review the diff` →
  `● code-reviewer · running` over its step, then the **same** block
  becomes `▸ code-reviewer · done · Ns` — never a second block, and not
  counted in the footer's tasks (it is attached). Asked of the model (`agents.spawn`) the running
  block sits under the call and folds into it when it returns. `[mono]`:
  the state is a word (`running`, `done`, `stopped`).
- [ ] [both] Ask for a file: `read notes.txt` → one folded line
  `● read notes.txt`, no output (decision 0024). A sub-agent's calls show
  the same way.
- [ ] [both] Several calls, then `ctrl+o` → the **last** one opens (its
  arguments and whole output); `ctrl+o` again folds it. A click on an
  earlier call's line opens that one. A call that listed hundreds of files
  stays one line until opened — no lag.
- [ ] [both] Long reply follows its tail; `pgup`/`pgdn` scroll, `end`
  follows again, `esc` returns to the input.
- [ ] [both] Long thread: a click on the scrollbar (right column) jumps
  there — its top row to the oldest; a drag follows the pointer; past
  the bottom it follows again. Shift+drag still selects text.
- [ ] [both] Task manager (or `Get-CimInstance Win32_Process`): a tool's
  shell, the Ink `node`, MCP servers sit under `orrery.exe`; killing
  `orrery` (by its PID) ends them all.

## C · While busy (decision 0008)

- [ ] [both] Type during a turn → hint says `type to steer · esc to
  interrupt`; Enter → `↳ steer: …` in the thread and the agent's next step
  uses it.
- [ ] [both] `esc` → the turn stops at once (`stopped`), input stays.
- [ ] [both] `ctrl+c` twice within 2 s → quit, also mid-run (the run is stopped first) and with text typed (the first clears it); `ctrl+d` → quit at
  once, busy or not: what runs ends `closed`, not cancelled, and
  `--continue` carries it on (decision 0028).
  The session summary is printed to the normal screen.

## D · Commands and the dock

- [ ] [both] `/` → popup of commands with arguments; `↑↓` move, `tab`
  completes, `enter` runs.
- [ ] [both] Commands are alphabetical (`/agents` before `/agents create`);
  with more than 6, `↓` past the sixth scrolls the popup and every command
  is reachable (the design has no "more" marker).
- [ ] [both] A tool command typed bare that needs a field (`/code-reviewer`
  with nothing after it) → no form: `✗ error · usage: /code-reviewer
  <task> · task: What it should do` (decision 0025); nothing runs.
- [ ] [both] `/help` lists every command, including extension ones
  (`/theme` when `[extensions.theme]` is declared).
- [ ] [both] `/model` → the question sits in the **dock** above the input,
  under a titled rule; `↑↓ enter` picks; it closes into one `✓` line
  (`✗` on esc).
- [ ] [both] `/providers gemini` → the provider page; "change key" masks the
  key as typed, the hint line says what to paste; esc cancels, nothing saved.
- [ ] `?` on an empty input → every key, filtered as you type.
- [ ] `ctrl+k` → palette of commands and settings.
- [ ] `ctrl+r` → search what you sent before.
- [ ] `shift+↑` → select last prompt: `c` copy, `r` retry, `e` edit.
- [ ] `!git status` → output shown; sent with the next message.

## D2 · Background tasks (decision 0027)

The subagents panel (L2·14) is gone: nothing appears in the dock by itself
while sub-agents work.

- [ ] [both] Ask for sub-agents (`split it`, fixture `spawn_agents`) → the
  footer's indicator says what runs by kind (§D3); it counts down as they
  finish. [narrow] at 40 columns it stays, short; the model is cut first.
- [ ] [both] `/tasks` (also while a run works: it opens at once, never
  `queued:`) → `Tasks N` in the dock: `❯` on the first row; each
  row `● agent sub-1 · <task>   12s  ✕` (a process: `proc`/`process`, its
  command, `:port`). Finished rows stay, dimmed, with their word (`✓ done`,
  `■ stopped`) and no `✕`. The footer says `↑↓ move · enter view · x stop · esc close`.
- [ ] [both] `↑↓` moves the cursor; typing goes nowhere while the list is
  open; `x` on a running row stops it (its row turns `■ stopped`, the count
  goes down); `x` on a finished row does nothing.
- [ ] [both] A click on a running row's `✕` stops that row; elsewhere on
  the row nothing.
- [ ] [both] `esc` closes the list, the input has the keys again — and a
  run still working is **not** stopped by that esc. (`enter` on a row asks
  for its view, §D3.)
- [ ] [both] Nothing running: `/tasks` → `Tasks 0` · `no tasks running`;
  `esc` closes it.
- [ ] [mono] `ORRERY_THEME=mono` → states are words (`[running]`,
  `[stopped]`); [narrow] 40 columns cut the label (`…`), keep age, port
  and `✕`.

## D3 · The task indicator (decision 0031 §1–§3)

- [ ] [both] Nothing running → no indicator; `↓` on the input walks history
  only.
- [ ] [both] `split it` → the footer says `1 agent` (sub-agents and attached
  agents such as `/code-reviewer …` are agents; a `tasks.start` process is
  `1 background task`: `2 agents · 1 background task`). [narrow] 40 columns
  → `1a`, `2a · 1bg`.
- [ ] [both] Send a line, then `↑` → history; `↓` → back to the newest
  (empty) line — **not** the indicator yet; `↓` again → the indicator is
  focused: drawn inverse, the footer says `enter tasks · ↑ input`. [mono]
  `› 1a` instead of inverse.
- [ ] [both] Focused: `↑` or `esc` → back to the input; typing a letter →
  back to the input, the letter typed.
- [ ] [both] Focused: `enter` → the tasks list opens (a click on the
  indicator does the same), `❯` on the first row, footer `↑↓ move · enter
  view · x stop · esc close`.
- [ ] [both] In the list: `enter` on an agent's row → the list closes and the
  agent's view opens (§D4); `enter` on a process → its log (§D4).
- [ ] [both] `esc` in the list → closed; typing reaches the input.

## D4 · A view per agent (decision 0031 §4–§5, plan 33 E)

Setup: `[extensions.agents]` and an agent file with `context: fresh` and
`tools: [builtin.glob]` (`finder.md`); fixture passes `look` (a `glob`) and
`answer` (`delay_ms: 7000`, then text) — `clients/conformance`'s
`ui-agent-view` has the shapes.

- [ ] [both] `/finder find the biggest folders` → main's thread shows only
  `● finder · running` over its step; the footer shows `views main ·
  finder-1` over its row, and `1 agent`.
- [ ] [both] `↓` → indicator, `enter` → list, `enter` on `finder-1` → the
  whole thread area is its view: pinned header `finder-1 · running · 5s · 1
  turn` and a rule; its brief `> find the biggest folders`; `● glob *` as
  one line; main's banner and turns are gone. The input reads `to finder-1 ›
  Type to steer it`, hint `enter sends to finder-1 · ↓ views`; the switcher
  selects `finder-1`.
- [ ] [both] Watch: the header's age and turns tick, its answer appears when
  its pass ends — no key pressed.
- [ ] [both] Type `only count src` + `enter` (while the attached run works:
  never `queued:`) → `↳ steer pending: only count src` until its thread has
  it, then `> only count src` and its next answer; at the end the header says
  `done · 3 turns`.
- [ ] [both] `↓` (indicator, when something runs) then `↓` → the switcher
  focused (cursor inverse), footer `←→ move · enter switch · ↑ back · esc
  input`; `←` `enter` → main's thread as it was, with only the block
  (`▸ finder · done · 14s`), none of the agent's tool lines.
- [ ] [both] `↑` on the switcher → the indicator (or the input); `esc` → the
  input; a letter → typed.
- [ ] [both] A process's view (`enter` on a `proc` row) → header `pnpm dev ·
  running · 2m · :5173 · log`, its log's last lines, following it; the input
  is read-only (`log` label); `↓` still reaches the switcher.
- [ ] [narrow][mono] 40 columns, `ORRERY_THEME=mono` → header `finder-1 ·
  running · 5s · 1 turn`, `● glob *  [ok]`, switcher `views main ·
  ›finder-1` (names cut to 8 characters); focused `views main ·
  [›finder-1]`; nothing past 40.
- [ ] [both] Quit on an agent's view, `--continue` → opens on main's.
- Inline mode (not fullscreen) has no views (decision 0031 q1).

## D5 · Switcher states (decision 0033 §1–§2, plan 34 C)

Setup as §D4.

- [ ] [both] Before opening it: `views ›main · finder-1` in mono; in colour
  `main` inverse, `finder-1` plain (running).
- [ ] [both] Open `finder-1` (§D4) → its entry inverse (ink behind); header
  state `running` plain.
- [ ] [both] Wait for its answer while on its view → the entry stays, now
  green behind the text; header `done` green. Mono: `›finder-1 ✓`, header
  `done ✓`.
- [ ] [both] `↓ ↓ ← enter` → main; `finder-1` is gone from the switcher (the
  row is gone when only main is left); it is still in `/tasks` (`done`) and
  `agent_inspect`.
- [ ] [both] An agent that fails (a budget stop: `--max-turns`-capped
  sub-agent) while nobody looks leaves the switcher at once; opened from
  `/tasks` it is back, red (`name ✗`). One stopped with `x` in `/tasks`
  while its view is open is dim (`name ■`).
- [ ] [narrow] 40 columns: names keep their first 8 characters
  (`dir-find`); too many to fit → `views ‹ name ›  i/n`.

## D6 · The context (plan 49)

In a repository with an `AGENTS.md`, a `.orrery/skills/review/SKILL.md`, started from a subfolder and trusted.

- [ ] `/context` → by part: base, instructions, tools, skill index, loaded, results, messages, free; below, what is loaded and cleared, who answers the top, when it compacts. At 40 columns the legend sits under the grid; with `NO_COLOR` each cell is its letter.
- [ ] `/skills` → `review` says `in the index`; after `/skill:review check this` it says `loaded`.
- [ ] `/skill:review check this` → the line asked for it, then a turn; the model has the body and your words.
- [ ] `/mods:create a PR board` → the line shows as typed, then a turn: the agent asks what it shows and where, sketches it, asks where to keep it; `/skills` lists `create-mod` as yours only. Non-interactive: `orrery run -p "/mods:create a PR board"` (fixture provider) exits 0; `run -p "/skill:nope"` exits 2 naming the skills there are.
- [ ] `/compact keep the retry` → `compacting N turns…`, then `history summarized · by you · N turns · a → b tok · ctrl+o`, and `focus keep the retry` under it. `ctrl+o` opens the summary. At 40 columns `summarized · by you · ctrl+o` with the stats below.
- [ ] `/compact` on a fresh session → `nothing to compact yet`.
- [ ] `/compact` during a turn → `/compact waits for this turn to end · esc takes it back`; Esc takes it back; left alone it runs after the turn.
- [ ] `compactor = "nope"` in config → refused at start, naming it. A compactor that fails → `✗ <name> failed`, the history unchanged, and what to do.
- [ ] A read of a big file → the card says `cut for the model · <path> · ctrl+o`; the thread still shows all of it.
- [ ] Past 70% of the window (`[windows."<model>"] tokens` low) → one notice `cleared N old results · Nk freed · /context`, and the old card's line says `cleared from the model's view` in place, with no jump.
- [ ] Near the window's end → a notice five points before `compaction.at`, then the marker.
- [ ] A context that cannot fit → `This does not fit the model's window`, what fills it, and `/context` and `/model` as the fix. Never `maxTokens`.

## E · Consent

- [ ] [both] Ask for a write (`create a.txt with "x"`) with consent on →
  consent bar directly above the input; `y` once, `a` always, `n` deny
  (the model gets the denial as a value), `e` the whole request.

## F · Looks

- [ ] [both] Without `[extensions.theme]`: `/theme` previews `graphite`, `paper`, `ansi-16`, `mono` as you
  move; Enter keeps it; `ORRERY_THEME=paper` starts in it. With it declared,
  `/theme` is the extension's (`extensions.md`: `light`/`dark` switch paper
  and graphite) and ctrl+k → `ui.theme` opens
  the picker.
- [ ] [both] [mono] `$env:NO_COLOR=1` → no colour, a spinner glyph leads the
  status words; nothing is only colour-coded.
- [ ] [both] [narrow] Resize to 80 then 40 columns mid-turn → no crash, no
  flicker, no lost scroll; footer and hints truncate sensibly.
- [ ] [both] Fewer than 2 rows → still usable (spinner glyph mode).
- [ ] [both] No flashing cursor (decision 0033 §3): while the banner's mark
  traces itself, and while `/finder …` runs (its mark spinning), no `|` or
  block flickers on the logo, on the agent's mark or in the input; the only
  cursor is the steady block after what is typed. Byte check:
  `p34D/capture.py` (ConPTY) → `cells_written_visible` only the exit
  summary, `moves_while_visible: 0`.

## G · Session

- [ ] [both] `/new` → a fresh conversation in the same process.
- [ ] [both] `/cost` → what each prompt cost; with Gemini a real `$0.00xx`,
  never `$ —` (decision 0019). The footer's `$` and each turn's outcome line
  agree with it.
- [ ] [both] Quit (`ctrl+d`, or `ctrl+c` twice) → the exit summary on the
  normal screen: duration, `cost  $… · N tokens`, turns, and
  `resume  orrery --resume <id>`.
- [ ] [both] Copy that exact command → the same session opens.
- [ ] [both] `/new`, one turn, quit → the summary names the **new** session.
- [ ] Quit, then `& $orrery --continue` → same session (see `runs-agents.md`).
