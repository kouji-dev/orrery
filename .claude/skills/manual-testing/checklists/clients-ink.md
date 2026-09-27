# Client · Ink (Node)

The Ink client is a separate process that attaches over the wire
(`ORRERY_ENDPOINT`), exactly like a third-party client. It has had far less
manual testing than ratatui: walk **every `[both]` step of
`clients-ratatui.md`** first, then the Ink-only steps below. Note every
difference from ratatui in `LOG.md` as `ink/<step>: differs — …`.

Setup: `00-setup.md` §1 (bundle built) and §3 (`[ui.ink]` registered).

## A · Launch

- [ ] `& $orrery --ui ink` → the Ink TUI opens fullscreen (alternate screen),
  banner first.
- [ ] Without Node on PATH (new shell with PATH stripped of node) → a sentence
  naming `node`, not an errno (the `probe`).
- [ ] Bundle missing (rename `dist/`) → a clear failure naming the file; put it
  back.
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
- [ ] The agents panel (sub-agents) appears in the dock and goes away when
  the run ends (`runs-agents.md` §B).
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
- [ ] Reattach: kill nothing — close the Ink window only, then start it again
  with the same `--endpoint` and `--session` → the thread comes back from
  `seq` (resume on the wire).
- [ ] A `custom` surface with no registered renderer draws its `fallback`.

## Known differences

Record here, dated, anything ratatui does that Ink does not yet (e.g. a key
not implemented), so the next run does not rediscover it.

- ⚠ 2026-09-26: `ctrl+d` does not quit in fullscreen (ratatui does). The
  `^D` handler in `src/app.tsx` skips fullscreen, and `fullscreen.tsx` does
  not handle it.
- 2026-09-26: three automated Ink conformance cases fail independently of
  plan 27 (the `@orrery/cells` import against the third-party proof,
  `cancel-midturn`). Check `esc` mid-turn by hand here.
