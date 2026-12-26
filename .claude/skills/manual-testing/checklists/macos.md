# macOS (Apple silicon)

The proof that the harness works on a Mac. There is no Mac in CI, so this is run by hand on the release's
`aarch64-apple-darwin` deliverables, in Terminal.app and one other terminal (iTerm2 or Ghostty). A throwaway home
keeps it apart from a real one: `export ORRERY_HOME=$(mktemp -d)`.

## 1 · Install and first run

- [ ] `curl -fsSL https://getorrery.dev/install.sh | sh` ends with `installed …/orrery`.
- [ ] `orrery --version` prints the version. Not "Killed: 9": that means a bad signature.
- [ ] Bare `orrery` shows one line changing in place (`Installing defaults · ratatui 1 of 3 · downloading · 2s`), ending on `✓ Installed ratatui, openai-compat, builtin`, **then opens the TUI**. This is
  where it used to hang forever.
- [ ] A second bare `orrery` opens with nothing installed again.
- [ ] While it is open, in another terminal: `ps -o pid,pgid,tpgid,stat,comm -ax | grep orrery`. No `T` in `STAT`, and
  `orrery-ratatui` has the same `PGID` as `orrery`, equal to `TPGID`.

## 2 · The real-terminal script

From a checkout of this branch, built with `cargo xtask dev-extensions --shipped --no-install`:

- [ ] `python3 harness/core/crates/orrery-cli/tests/pty/bare_orrery.py --bin <target>/debug/orrery` exits 0.

## 3 · The terminal

- [ ] Keys: Ctrl+C, Esc, arrows, Enter, Tab. Quit leaves the shell usable (`stty -a` shows `icanon`).
- [ ] `orrery &` stops as any TUI does, and `fg` brings it back.
- [ ] Closing the terminal window ends `orrery` and `orrery-ratatui`.
- [ ] Colours in Terminal.app (no truecolor) and iTerm2 (truecolor). Copy: note if OSC 52 does nothing in Terminal.app.
- [ ] With `TMPDIR=/tmp/$(printf 'x%.0s' {1..100}) orrery`: it still opens, its socket under `/tmp`.

## 4 · A turn, and the tools

- [ ] `orrery run -p "hi" --provider fixture:harness/clients/conformance/streams/text-turn.jsonl` answers.
- [ ] With a real provider: the `bash` tool runs in `/bin/sh`, and read, write, edit, grep and glob work.
- [ ] `/ps` shows memory for each extension, close to Activity Monitor's Memory column.

## 5 · The node

- [ ] `orrery node up --install` says it starts at every login. `launchctl print gui/$(id -u)/dev.orrery.node` lists it.
- [ ] `~/Library/LaunchAgents/dev.orrery.node.plist` holds your `PATH`.
- [ ] Log out and in: `orrery node status` says running. A session there finds Homebrew's tools.
- [ ] Running `node up --install` twice does not fail.
- [ ] `orrery node down --uninstall` removes the file, and `launchctl print …` no longer finds it.

## 6 · Serve and attach

- [ ] `orrery serve` in one terminal, `orrery attach` in another: frames, a turn, and quitting both.

- [ ] While it serves: `ls -ld /tmp/orrery-$(id -u)` shows `drwx------`, and the socket is inside it.
- [ ] As another user on the Mac, `orrery attach pipe:<name>` fails.
- [ ] Kill the node with `kill -9`: `orrery node up` starts again, clearing the old socket.
- [ ] With `/tmp/orrery-$(id -u)` replaced by a link or a `chmod 755` folder: start and attach both refuse, saying to remove it.

## 7 · The site

- [ ] `getorrery.dev/ade.html` in Safari on the Mac: the button says `Mac build coming soon` until a `.dmg` is
  published, then `Download for Mac · Apple silicon`, with Windows in its list.
- [ ] `getorrery.dev/#install` starts on the `macOS · Linux` tab.

## Limits

- Not covered: Intel Macs, which have no build. The desktop app has its own checklist in its repository.
- Do not run these with a real API key in a copied config: use the fixture provider, or a throwaway home.
