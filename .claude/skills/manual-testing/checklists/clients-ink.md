# Client · Ink (Node)

The Ink client is a separate process that attaches over the wire
(`ORRERY_ENDPOINT`), exactly like a third-party client. It has had far less
manual testing than ratatui: walk **every `[both]` step of
`clients-ratatui.md`** first, then the Ink-only steps below. Note every
difference from ratatui in `LOG.md` as `ink/<step>: differs — …`.

Setup: `00-setup.md` §1 (package built) and §3 (Ink installed as a package:
`orrery install ./harness/clients/ink/pkg`).

## What Ink draws (plan 36 task 7)

- [ ] `orrery ext show ink` lists the client (`named`, `dist/index.js`, 18
  elements drawn: the 17 required Tier 1 elements and `fullscreen`), the grants `draw, consent, tty`, and
  no `cannot run` line. Installing `pkg/` prints no element warning.
- [ ] Take `pkg/orrery.toml`, delete any required id from `draws` (`"thread"`,
  `"consent"`, `"banner"`, …), `orrery install` it → refused: `client "ink"
  does not draw <id> — implement it (see extensions/README.md, "Writing a
  client")`, nothing left in `~/.orrery/extensions`.
  There is no warning-and-continue for a missing element.
- [ ] Over HTTP (`orrery serve`): `GET /events?client=x&draws=layout,thread` →
  403 naming the elements it lacks; Ink itself declares its `draws` at attach.
- [ ] `--ui ink` with stdin closed (`< NUL`) exits, no hang.

## A · Launch

- [ ] `& $orrery --ui ink` → the Ink TUI opens fullscreen (alternate screen),
  banner first.
- [ ] Without Node on PATH (new shell with PATH stripped of node) → a sentence
  naming `node` and the runtime, not an errno.
- [ ] Bundle missing (rename `dist/`) → a clear failure naming the entry
  (`dist/index.js`); put it back.
- [ ] `& $orrery ext list` shows `ink` (node, a client, grants `draw consent
  tty`); `& $orrery remove ink` → `--ui ink` says `client "ink" is not
  installed — orrery install <source>`.
- [ ] Standalone: `& $orrery serve --listen 127.0.0.1:0`, then
  `node harness/clients/ink/dist/index.js --endpoint http://127.0.0.1:PORT`
  → attaches; typing runs a turn on the served kernel.
- [ ] No endpoint: `node harness/clients/ink/dist/index.js` → "no endpoint.
  Pass `--endpoint …` or set `ORRERY_ENDPOINT`."
- [ ] `ORRERY_DEBUG=1` on a failure → a stack trace; without it, one sentence.

## B · The contract, again (compare with ratatui side by side)

Open ratatui in one terminal and Ink in another, same provider, same prompt.

- [ ] Banner, footer and the dock look the same (layout, order, words).
- [ ] The status line under the live element (`thinking · Ns`, `running
  shell`, `needs approval`) and the braille mark match.
- [ ] Steering while busy: `↳ steer: …`, same hint text.
- [ ] Background tasks as ratatui (`clients-ratatui.md` §D2): the footer's
  indicator, `/tasks` in the dock, `↑↓`, `x` and a click on `✕` stop a row,
  `esc` closes without stopping the run, `no tasks running` when empty.
- [ ] The task indicator as ratatui (`clients-ratatui.md` §D3): by kind
  (`1 agent`, `2a · 1bg` at 40), `↓` from the newest history focuses it
  (inverse, `›` in mono), `↑` back, `enter` or a click opens the list,
  `esc` closes. No agents panel appears by itself.
- [ ] A view per agent as ratatui (`clients-ratatui.md` §D4): `enter` on an
  agent's row → its view over the whole thread, header pinned; typing steers
  it at once (`to finder-1`); `↓ ↓` → the switcher, `← enter` → main with
  only the block; a process's log read-only; 40 columns mono the same.
- [ ] Switcher states as ratatui (`clients-ratatui.md` §D5): the open view
  inverse; an agent finishing while viewed stays, green behind (`›finder-1
  ✓` mono), header `done` green; leaving it drops it; failed red `✗`,
  stopped dim `■`; 40 columns cut names to 8 characters.
- [ ] An attached agent is one block (`● code-reviewer · running` → the
  same block `▸ code-reviewer · done · Ns`), and a bare `/code-reviewer`
  prints its usage line — as ratatui (`clients-ratatui.md` §B, §D).
- [ ] Questions (`/model`, `/providers`) in the dock; keys the same.
- [ ] Consent bar: `y` `a` `n` `e` the same.
- [ ] Themes and `NO_COLOR` the same.

## C · Ink-specific

- [ ] Settled turns go to native scrollback (`<Static>`): after quitting, the
  conversation is still scrollable in the terminal.
- [ ] Paste a multi-line block → stays one message (no premature send on the
  embedded newline).
- [ ] Control characters in pasted text are dropped, not echoed.
- [ ] `ctrl+o` folds / opens the last expandable item (a tool line, an
  agent's result, or reasoning); a click on a tool line opens that one.
- [ ] Resize quickly several times → no duplicated lines, no torn frame.
- [ ] No terminal cursor at all (decision 0033 §3): the caret is painted, so
  nothing blinks or jumps on the logo, a running agent's mark or the input
  while they animate — also with `2>err.log` (Ink's own hide goes to
  stderr; ours goes to stdout, in every frame). After quitting, the shell's
  cursor is back.
- [ ] Reattach: kill nothing — close the Ink window only, then start it again
  with the same `--endpoint` and `--session` → the thread comes back from
  `seq` (resume on the wire).
- [ ] A `custom` surface with no registered renderer draws its `fallback`.

## E · The mark (plan 38, decision 0043)

Ink draws the banner's logo (16 × 8 cells) and the status line's 2 cells from
the host's `orrery.ui.anim` definition, through `@getorrery/anim`: an **image**
(Kitty, iTerm2, Sixel) where the terminal answers for one, the **pixel** mark
(`▀` half blocks) in truecolor, a **glyph** in mono. Rebuild the binary and
the package first (`cargo build -p orrery-cli`, `pnpm -C harness/clients/ink
run package`, `orrery install ./harness/clients/ink/pkg`); the package ships
`@resvg/resvg-js` (check `pkg/node_modules/@resvg/`).

Automated (ConPTY answers no image protocol; it forces one to check the bytes):

```powershell
python .claude/skills/manual-testing/scripts/mark.py --bin $orrery
```

- [ ] All checks PASS: pixel at 100 columns (animating status mark), 40
  columns (no banner box, status mark stays), mono glyph, Sixel and Kitty
  bytes inside `?2026` at the banner box, placement deleted on exit,
  `ORRERY_GRAPHICS=none` writes no query.

By hand, in a terminal that shows images (the fixture provider; no key):

```powershell
& $orrery --ui ink --provider fixture:harness/clients/conformance/streams/never-ends.jsonl
```

- [ ] **Windows Terminal >= 1.22 (Sixel).** Open a new tab, run the line above.
  The vector mark (gradient ring, glow) sits in the banner's 16 × 8 box, the
  facts to its right untouched, and pulses about every 3 s. Type `hi`, Enter: a
  2-cell mark in the status line animates for the turn and the banner mark
  stays. Resize the window and drag the divider: the mark is redrawn once at the
  new size, no leftover image, no flicker. Press `esc`, then `ctrl+c` twice: the
  screen goes back to the shell with no image left behind. If nothing shows,
  force it: `$env:ORRERY_GRAPHICS='sixel'`.
- [ ] **WezTerm (Kitty).** WezTerm answers the Kitty query only with
  `enable_kitty_graphics = true` in `wezterm.lua`; otherwise force it with
  `$env:ORRERY_GRAPHICS='kitty'`. Same checks as above, plus: scroll the thread
  until the banner leaves the top (the image goes with it, no stray copy), scroll
  back (it returns), open `/model` over it (the image does not paint over the
  dock), quit (nothing left in the terminal's scrollback).
- [ ] `$env:ORRERY_GRAPHICS='none'` → the half-block pixel mark, no query
  written. `$env:NO_COLOR='1'` → one glyph (`✻`) in the box, no image even where
  images work.
- [ ] 40 columns: the banner box drops, the status mark stays (an image only
  when the terminal draws one).
- [ ] Break the rasteriser (rename `pkg/node_modules/@resvg` in the installed
  copy under `~/.orrery/extensions/ink/`) → Ink still starts and draws the pixel
  mark; nothing is printed into the screen (`ORRERY_DEBUG=1` shows why on
  stderr).

## Known differences

Record here, dated, anything ratatui does that Ink does not yet (e.g. a key
not implemented), so the next run does not rediscover it.

- 2026-09-26: an automated Ink conformance case fails independently of
  plan 27 (`cancel-midturn`). Check `esc` mid-turn by hand here. (The
  `@getorrery/cells` import against the third-party proof is settled
  2026-10-10: the proof names the published packages, `@getorrery/anim` and
  `@getorrery/cells` among them.)
