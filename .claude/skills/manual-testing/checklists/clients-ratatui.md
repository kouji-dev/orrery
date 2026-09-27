# Client · ratatui (the reference client)

Launch: `& $orrery` in a real terminal (Windows Terminal), in the scratch
workspace. Steps marked **[both]** are the UI contract: they must pass in Ink
too (`clients-ink.md`).

## A · First frame

- [ ] [both] Banner: pixel mark + "Orrery" wordmark, version with the client
  beside it (`harness v0.0.0 · ratatui`, `· ink` in Ink; top right of the
  narrow box), workspace (and
  trusted or not), model in use. The mark traces itself as the session opens.
- [ ] [both] Nothing set up (rename `~/.orrery/config.toml` aside first) →
  `/providers` opens by itself. Restore the file afterwards.
- [ ] [both] Providers set up, none in use → `/model` opens.
- [ ] [both] A model in use → the prompt, with a caret; footer shows mode,
  key hints, tokens, cost, model.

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
- [ ] [both] `ctrl+c` twice on an empty input → quit; `ctrl+d` → stop and quit.
  The session summary is printed to the normal screen.

## D · Commands and the dock

- [ ] [both] `/` → popup of commands with arguments; `↑↓` move, `tab`
  completes, `enter` runs.
- [ ] [both] Commands are alphabetical (`/agents` before `/agents create`);
  with more than 6, `↓` past the sixth scrolls the popup and every command
  is reachable (the design has no "more" marker).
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
