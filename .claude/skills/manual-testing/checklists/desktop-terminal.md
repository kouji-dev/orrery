# Desktop: a session's terminal (keys, mouse, clipboard, agents)

What a person does in a session of `orrery-desktop` (a terminal running a shell, Claude Code or Codex) and what the
program must receive. Each step says how it is proved:

- **H**: a headless test (`harness/clients/desktop/tests/terminals.rs`, named in brackets) checks the bytes sent,
  the clipboard or the screen.
- **W**: the real dev window, by posted mouse and the byte-logging program below; no keystroke is ever posted.
- **M**: by hand. Held modifiers with a real selection, and the real agents on the person's
  own sign-in: Claude never starts one that way. Section J starts the real one on a mock.

## The byte-logging program (W)

`scripts/key_echo.py` stands in for an agent: it sets the modes an agent sets (`--claude`: bracketed paste, focus
reports, OSC 52 copy on `c`; `--codex`: bracketed paste, alternate screen, the kitty keyboard query; `--mouse`: SGR
mouse reports) and prints every byte it receives as hex, one read per line, into its screen and `key_echo.log`.
Run it as a session: a `[[shells]]` entry with `command = "python"`, `args = ["<path>/key_echo.py", "--claude"]`,
and a `[[sessions]]` entry using it, in `~/.orrery-dev/config-ade.toml`; restart the dev window and open the session.

## A. Typing

- [ ] H Letters reach the program once each, editing in the middle sends nothing twice [ctrl_left_goes_to_the_program…]
- [ ] H `enter` sends `\r`; `shift`/`ctrl`/`alt`+`enter` send `ESC CR` (Claude Code's new line) [shift_ctrl_and_alt_enter…]
- [ ] H `ctrl+j` sends `\n` (Codex's new line)
- [ ] H `esc` sends `ESC` (Claude Code: interrupt; twice: rewind)
- [ ] H `tab` `\t`, `shift+tab` `ESC [Z` (Claude Code: cycle modes)
- [ ] H `backspace` `DEL` (0x7f), `ctrl+backspace` `BS` (0x08), `delete` `ESC [3~`
- [ ] H Arrows `ESC [A`…; after `ESC [?1h` (application cursor) `ESC O A`…
- [ ] H `home`/`end`, `pageup`/`pagedown` reach the program
- [ ] H `ctrl`+letter sends its control byte for every letter a terminal keeps: `ctrl+a e u k r l d z g o t`
- [ ] H `alt`+letter sends `ESC` + letter (`alt+b`, `alt+f`), except a chord the window keeps [alt_b_and_alt_f…]
- [ ] M A held key repeats; an input method (Japanese, Chinese) commits once
- [ ] M Typing fast while the program floods output loses nothing

## B. Interrupt, copy and paste

- [ ] H `ctrl+c` with nothing selected sends `0x03` (interrupt) [ctrl_c_with_nothing_selected…]
- [ ] M `ctrl+c` with a selection copies it and sends nothing; a second `ctrl+c` interrupts
- [ ] H `ctrl+v` (not the byte SYN) pastes the clipboard's text, bracketed (`ESC [200~ … ESC [201~`) once the program asked (`?2004h`),
      plain otherwise; a multi-line paste is one block and does not submit [ctrl_v_pastes…]
- [ ] H A paste with only an image on the clipboard types the saved image's path [a_paste_with_an_image…]
- [ ] H The program's own copy (OSC 52, Claude Code's) lands on the clipboard [a_programs_osc52_copy…]
- [ ] H Right click with nothing selected pastes [a_right_click_with_nothing_selected_pastes]
- [ ] W A drag selects; right click then copies it (read the clipboard), and sends nothing to the program
- [ ] W The selection's first character is the one pressed (⚠ known 2026-12-08: a press on its right half starts
      after it; nsh rounds to the nearest edge)

## C. Mouse

- [ ] H A program reading the mouse (`?1000h ?1006h`) gets press and release in SGR [a_press_on_a_terminal_reading…]
- [ ] H Under `?1003` every move is reported [every_move_is_reported_under_1003]
- [ ] H With no mouse mode a press sends nothing [a_terminal_whose_program_reads_no_mouse…]
- [ ] W The wheel scrolls the scrollback with no mouse mode; with one, it sends wheel reports
- [ ] M `shift`+drag selects while the program reads the mouse
- [ ] H `ctrl`+click on a printed URL opens it; never a `file:` link [ctrl_over_a_printed_url…]

## D. Screen

- [ ] W The caret sits on its cell and blinks; hollow when the window is not focused
- [ ] W Alternate screen (Codex, `--codex`): enters and leaves, the shell's screen comes back whole
- [ ] W Resizing the window resizes the program (its `stty size` / the log's resize line)
- [ ] W Wide characters (CJK, emoji) take two cells; colours (16, 256, truecolor) as the program sets them
- [ ] H Find (`ctrl+f`) counts matches; `esc` gives the keys back [the_find_row_counts…]

## E. The app's chords in a terminal

nsh's Terminal binds every `ctrl`+letter first, so those always reach the program (Find catches `ctrl+f`'s byte).
The window keeps its other chords while a terminal has the keys (check `Settings › Keys`):

- [ ] H VS Code preset: `ctrl+w` and `ctrl+b` (Claude Code's run in background) reach the program; `alt+n` is the
      window's and sends nothing; `alt+b` is Meta+b [under_vscode_ctrl_letters_stay_the_terminals…]
- [ ] M VS Code preset: `ctrl+enter` is Commit, `alt+d` the mode, `alt+1`…`9` the tabs: the program never gets them
- [ ] H Orrery preset: only the leader (`ctrl+space`) and the listed chords are taken [the_orrery_presets_ctrl_f…]

## G. Drag and drop

nsh takes file drops only (`onFileDrop`): text, links or images dragged from a browser are not received.

- [ ] H One file, two files, a folder, an image (`.png`), a path with spaces, parentheses and non-Latin letters:
      each path typed once, quoted as `quotePath` quotes it, a space after [files_dropped…, a_dropped_…]
- [ ] H A drop while the program reads the mouse (Claude Code) still types the paths [a_drop_on_the_mouse_layer…]
- [ ] H A drop on a session on another machine refuses and says to copy the file there [a_drop_on_a_remote…]
- [ ] M Drag a file from Explorer onto Claude Code: the path lands in its prompt; an image path is attached as an image
- [ ] M Drag text from a browser onto a session: nothing happens (⚠ known: nsh 0.6.1 takes files only)
- [ ] M Drag a screenshot straight from the Snipping Tool preview: it arrives only if Windows hands it over as a file

## H. What a program asks the terminal

- [ ] H Cursor position (`CSI 6n`) and device attributes (`CSI c`) are answered (Codex and other crossterm programs
      ask at start) [a_cursor_position_query…, a_device_attributes_query…]
- [ ] H Colour queries (`OSC 10 ?`, `OSC 11 ?`) are answered with the window's text and background colours (Codex
      and Claude Code pick light or dark from them) [osc_10_and_11…]
- [ ] H Focus reports (`?1004h`): `ESC [I` when the session gets the keys, `ESC [O` when it loses them [focus_reports…]
- [ ] H The bell (`BEL`) marks the session as needing you [the_bell…]
- [ ] H Bracketed paste (`?2004h`) and application cursor (`?1h`) as above; mouse modes as section C
- [ ] W Synchronized output (`?2026h`, Claude Code's): no torn frames while it redraws (⚠ the emulator ignores the
      mode: a frame can show half drawn for one paint)
- [ ] M The title a program sets (`OSC 0`/`OSC 2`) is not shown: the tab keeps the session's name (by design)
- [ ] M Hyperlinks a program prints with `OSC 8` show as text; `ctrl`+click opens the ones whose text is a URL

## I. More of the agents' own keys (H for the bytes, M for the agent's answer)

- [ ] H `ctrl+_` / `ctrl+/` send `0x1f` (undo in Claude Code and readline), `ctrl+]` `0x1d`
- [ ] H `f1`…`f12` (not `f11`: the window's full screen) and `insert` send xterm's bytes (vim, htop, Midnight Commander) [f1_to_f12…]
- [ ] H `alt+v` sends `ESC v`: Claude Code on Windows pastes a clipboard image with it
- [ ] M Claude Code: `ctrl+r` searches history, `ctrl+o` shows the transcript, `ctrl+t` the todo list, `ctrl+g` opens
      the editor, `esc esc` rewinds, `!` runs a shell command, `@` completes a file, `/` lists commands
- [ ] M Codex: `ctrl+t` the transcript, `esc` edits the previous message, `ctrl+c` twice quits

## J. Everything the app does with an agent (R: the real Claude Code, by a test)

These start the `claude` on the PATH against a mock on this computer: no account, no cost, nothing leaves it. Run them
after a change of the launcher (`orrery-ext-provider-claude-code/orrery.toml`) and with a new version of Claude Code:

```bash
cargo test -p orrery-app --test agent_ask -- --ignored real_claude
cargo test -p orrery-cli --test real_claude -- --ignored
```

| What uses an agent | H, over a fake one | R |
|---|---|---|
| The line of a session, the description of a folder | `app/tests/agent_ask.rs`, `desktop/tests/written_lines.rs` | yes |
| Settings › Your agent, every model and effort, Cost | `settings_agent.rs`, `settings_cost.rs` | yes, the page by hand |
| The words a line is written from, the state on a tab | `orrery-node/tests/terminals.rs` | yes |
| Allow and Deny in Needs you | `needs_answer.rs`, `terminals.rs` | yes, in `manual` mode |
| Text sent to a session: a comment, a review, a ticket, a first prompt | `send_text.rs`, `threads.rs`, `new_agent.rs`, the views' own tests | yes: one paste, refused while it asks |
| New session's Model and Effort, Start of a stopped session, a saved agent | `new_agent.rs`, `lifecycle.rs`, `view_runs.rs` | yes |
| Sessions an agent creates and removes | `session_create_remove.rs`, `session_actions.rs` | no |
| Orrery's own agent as a session | `orrery_session.rs` | no: the fixture provider |

- [ ] Whether the lines are any good, read by a person. It asks the real model on `ANTHROPIC_API_KEY`, under a cent:
      `cargo test -p orrery-app --test agent_ask -- --ignored --nocapture paid`
- [ ] M Codex, Gemini CLI, Copilot, Cursor and pi: no test starts them. They write no line and get no Allow or Deny.

## F. The real agents (M, by the person)

Each with a real session, signed in by the person:

- [ ] Claude Code: type, edit the middle of a line, `shift+enter` new line, paste a multi-line block, `esc`
      interrupts, `ctrl+c` twice exits, `shift+tab` cycles modes, select its output and copy it (`ctrl+c` and right
      click), its own copy (`/copy`) lands on the clipboard, an image paste attaches the image
- [ ] Codex: type, `ctrl+j` new line, paste, `esc` interrupts, `ctrl+c` exits, its full screen leaves the shell
      whole on exit, copy its output
- [ ] PowerShell: `ctrl+left`/`right` by word, `ctrl+c` cancels the line, `ctrl+v` pastes, `ctrl+r` history search
- [ ] Git Bash or WSL: `ctrl+a`/`e`, `alt+b`/`f`, `ctrl+r`, `ctrl+d` exits
