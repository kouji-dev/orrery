# 0121 · Orrery's own extensions follow it, and a round dot in the status line

**Status.** accepted — settled by the user on 2026-11-06
**Date.** 2026-11-06
**Amends.** decision [0103](0103-the-defaults-install-on-first-run.md) (only a first run installs), decision [0113](0113-the-monogram-is-the-mark.md) §4 (braille in the status line), plan [48](../plans/48-claude-code-route.md) step 17 (the list entry, ahead of step 16).

## Context

Testing 0.3.3 on a Mac showed three things.

Running the installer again replaces the `orrery` binary and nothing else. A new host with an old
`ratatui` draws the new logo's grey `idle` in the banner, because the old client does not know `static`.
Reproduced with released binaries: 0.3.3 with its own client draws `ff5d9e`, 0.3.3 with the 0.3.2
client draws `868788`, and `orrery install ratatui` puts it right. Nothing warned, and `orrery ext list`
showed no version.

At 4 x 4 braille the Monogram no longer looks like the logo, and most states barely change there.

`orrery install claude-code` failed on 0.3.3 while the welcome line named it, and the extension could
not be found in `/extensions`, where a person looks for it.

## Decision

1. **A start updates Orrery's own extensions to this Orrery's version.** Bare `orrery` and `orrery run`
   do it, on the first run's one line, saying `Updating`. It reads local files first, so a start with
   nothing to do costs no request.
2. **Only what came from Orrery's releases:** `[extensions.<id>] source` starts with
   `github:kouji-dev/orrery-releases#`. A folder install, a link, an extension turned off, and any run with
   `[registry] extensionSources` are left alone.
3. **An update grants nothing new.** What it could do stays. What the new version newly asks for is not
   granted, because nobody was asked; `orrery install <id>` asks.
4. **A failure never stops the start.** It opens with what is there, warns once with the commands, and
   tries again an hour later.
5. **`[registry] autoUpdate = false` turns it off.** Written by hand or with `orrery config set
   registry.autoUpdate false`. Default `true` (decision 0003).
6. **`orrery ext list` has a VERSION column.**
7. **The status line without images is one round dot.** A terminal without images, truecolor or sixteen
   colours, draws the definition's glyph in the first of the two cells, in the state's colour:
   `· • ● ◉ ● •` at 140 ms, `waiting` at half that speed, `idle`, `done` and `error` holding `◉`. Mono keeps
   `[state]`. Image terminals keep the vector, and the banner keeps its half blocks. A definition with no
   glyphs keeps its braille.
8. **`claude-code` is on the list.** It leaves `hidden`, so `/extensions`, `orrery ext browse` and the ADE's
   Add-ons offer it and `orrery install claude-code` works by name. It is still never installed by
   default (0114 §1), and it is not in `OURS`, so `spawn(claude)` still needs a person's yes.

## Consequences

- An upgrade costs one download per extension, once, on the next start.
- A client and its host stay at one version, so a client need not handle much older hosts for long.
- `claude-code` is offered before plan 48 step 16, the real call on a real login. Its page says so.
- The status dot says the state by colour and motion, not by shape. The words beside it say it too.

### Limits

- **Another `orrery` running.** On Windows a running extension's program cannot be replaced: the update
  fails, warns, and tries again in an hour.
- **Offline.** One failed try can take up to 20 seconds, at most once an hour.
- **The warning is short-lived in a terminal.** It stays two seconds before the TUI takes the screen, then
  scrolls back when the TUI exits.
- **A script's first run after an upgrade downloads.** `orrery run` prints what it does on stderr; set
  `registry.autoUpdate = false` where a run must not touch the network.
- **The inline watching view keeps its older mark.** A client watching without the full screen still draws
  the two-row braille mark beside the turn, from its own frames.
- **Fonts.** `◉` is in the Geometric Shapes block: a font without it shows its fallback, in the same cell.
- **Extensions of other authors are not updated.** `/extensions` shows their updates, as before.
