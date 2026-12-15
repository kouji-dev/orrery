# 62 · The app heals itself: updates, the node, and the bugs of the Mac log (decision 0180)

**Status.** Waves 1 to 4 built 2026-12-15 on Windows, uncommitted, waiting for review. Specs pass (Files, Changes,
the shell's `node --test`, the registry, the transport, the app's node and host, the desktop's updater, boot and
`local_web`, the config, xtask). T8 was run in the real app (hidden window, a sandbox home, a node built as `old1`
and one as `new1`, a plain shell session): an older node with one running session was replaced and the session
started again; `service = "ask"` left it alone and said so; a note left on disk was finished at the next start; a
file and a folder opened in a web pane were saved as `file:///…` and came back. That run found two bugs, fixed: the
shell did not load (`boot.ts` read `boot` before it was declared), and a saved `file:///` pane was dropped as a
gone session (`orrery-config` `open_tabs`).

Not checked: nothing was looked at on screen (the window stayed hidden: no footer, popup, Settings row, Welcome
offer or local page was seen drawn); a working agent delaying the restart and a session that continues its
conversation (only a shell was run, no agent CLI); the Mac (the relaunch race, the disk-image message, the tray);
both modes of the real binary for `node.info` beyond `--version --json` and the app's own use. Not built: the
clipboard refusal's caller; a test for the SDK's null tabs; the shell-side `node.requests` (the gate is in the
host's `Node::request`); `ORRERY_BUILD` in the release workflows (the build id falls back to git, and a `-dirty` or
unknown id falls back to the binary stamp); the list's CI in `orrery-releases` for the new `release` field.

Source: a Mac log of the desktop app 0.30.5 to 0.30.15. Paths are under `harness/`.

## Impact check

- **Levels:** the node's requests (transport), the app's host, the desktop shell, two view extensions, the registry.
- **Decisions:** 0180 (new) amends 0177, 0167 §1, 0163. No invariant moves: consent, trust and the policy engine are
  untouched; a view's grants do not widen.
- **UX:** an update needs no command. The person sees one footer line after the restart, a waiting line while an
  agent works, and a failure with **Try again**. Differs from tmux-like tools (which never restart a server under
  live panes): we restart because the agents can continue their conversations; screens are lost, and it says so.
- **DX:** `node.info` is the one place a client learns what a node answers; a request an old node lacks is not sent.

## Wave 1: fixes, no design, one patch release

Each line: the fix, where, the spec that holds its test.

- [x] Tabs missing at start read as empty (`filter` of null): `clients/app/ui/sdk/app.ts:79` (or `host.rs:1018`
      answers `[]`). Test: the SDK's app test.
- [x] No `terminal.resize` to an exited terminal: `clients/app/ui/terminal.tsx:483, 530`.
- [x] Changes: an untracked folder (`dir/`) is not read as a file: `extensions/examples/changes/views/changes.ts:577`.
      Test: `extensions/examples/changes/test/changes.test.ts`.
- [x] Changes: the list and the picked file are cleared when the folder changes: `controller.ts:157`,
      `desktop.tsx:171`. *Unverified trigger.* Test: `changes.test.ts`.
- [x] Files tree: a refresh re-lists only folders still reachable from the root: `extensions/views/files/views/tree.tsx:221`.
      Test: `extensions/views/files/test/desktop-bugs.test.ts`.
- [x] The tray child gets the `application` grant: `clients/app/src/window.rs:944`. *Unverified: whether the desktop
      draws the tray child at all.*
- [x] `label` does not reach the input: `clients/app/ui/sdk/ui.tsx:1053, 1065, 2069, 2082`.
- [x] `numberOfLines` moves into `style`: about 52 sites in `clients/app/ui` (chrome, machines, panels, extensions,
      layout, migrate, main). Mechanical.
- [x] Web pane: an address with a scheme that is not http(s) says "Only web addresses open in a web pane. Open a
      file from Files.": `clients/desktop/ui/arrange.ts:222`, `web.tsx:80`. Test: `arrange.ts`'s own checks.
- [x] A view listens to `view.changed` before it starts the watch: `clients/app/ui/sdk/app.ts:157`.
- [x] Log levels: a refusal is not a WARN (`clients/app/src/host.rs:947`); a footer line that is not a failure is
      INFO (`host.rs:622`, `ui/state.ts:254`); a shipped extension that needs installing is INFO (`extensions.rs:76`).
- [x] GitHub 403: with no token it names the limit and a blocked network (the reset time is not said: the headers
      are not read, `shortcut:` in the code):
      `core/crates/orrery-registry/src/github.rs:229`. Test: the crate's github tests.
- [x] The start folder falls back to the person's home folder, never `/`: `clients/app/src/node.rs:559`, `lib.rs:81`.
- [ ] The clipboard refusal: add the bundle's name to the denial's log line, to find the caller. Not found by reading.
- Docs: `docs-site/use/desktop.md` (web pane's message, the 403's text). No mockup changes.

## Wave 2: the node heals itself (decision 0180)

Order matters: each step works alone.

- [x] **T1 Build id.** `orrery-cli` gets the commit at build time (a `build.rs`, the release workflows pass it);
      `orrery --version --json` shows it. Files: `core/crates/orrery-cli`, `.github/workflows/desktop-release.yml`,
      the harness release workflow.
- [x] **T2 `node.info`.** `{ build, requests }` in `core/crates/orrery-transport/src/node.rs` (beside
      `sessions.folders`, :958). The request list comes from the same table that routes them, never a second list.
      Test: the transport's node tests; interactive and `serve` + `attach`.
- [x] **T3 The app reads it.** `clients/app/src/node.rs`: `ours()` compares build ids (the size-and-date stamp
      goes); `fits()` reads `requests`; a node with no `node.info` is older. The host answers `node.requests` to the
      shell; `clients/desktop/ui/main.tsx:99` and every caller of a newer request check it first.
- [x] **T4 Mockups first.** In `design/desktop/desktop.dc.html` (existing boards, no new file): the footer lines
      (updated, waiting, failed), the update popup's sentence, Settings › Updates' new row.
- [x] **T5 The restart.** `clients/app/src/node.rs` + `clients/desktop/ui` (a `heal.ts` beside `pause.ts`, on
      `lifecycle.ts`'s `start` and `continueLast`): note the running sessions to `<home>/node/restart.json`, stop the
      node, start the new one, start them again, delete the note. Waits while any session is working or needs you;
      **Restart now** skips the wait. A note found at start is finished first.
- [x] **T6 `[updates] service`** (`restart` | `ask`): `config-ade.toml`, Settings › Updates, the file alone does the
      same. Docs: `reference/config-keys.md`, `use/desktop.md`.
- [x] **T7 The updater.** `clients/desktop/src/update.rs`: the popup says how many sessions continue; on a Mac the
      relaunch waits for the old process to exit (*unverified race*); a copy run from the disk image says "Move
      Orrery to Applications to get updates"; a feed with no build for this system says so.
- [x] **T8 Proof** (in the real app on Windows; the working-agent delay and the Mac remain, see Status)**.** A test with two builds of the node (an old build id and a new one) and the fixture provider:
      idle sessions restart and continue; a working one delays it; a kill between stop and start finishes at the
      next start; `service = "ask"` does not restart. Then the real window on Windows, then the Mac.
- [x] Clip: not recordable (the desktop app is not a surface the pipeline records): a row in plan 20 saying so.

## Wave 3: larger items

- [x] Install without the GitHub API: a list entry carries its tag and asset name, downloaded from
      `releases/download`; ETag on the API calls that remain. `orrery-registry` (`list.rs`, `github.rs`), the list's
      CI in `orrery-releases`.
- [x] First run offers the shipped views that need a consent (`lsp`, `performance`, `projects`) in the window:
      `clients/app/src/first_run.rs`, the Welcome screen. Mockup first.
- [ ] The memo panic (no change on our side: it is nsh's, the trigger is the rows' content changing, not item identity; the report for Native Shell is written, not filed) (`nsh-base` `tree.rs:1098`, still in 0.8.1): our Tree keeps its items stable and keyed by path
      (`clients/app/ui/sdk/ui.tsx:1216`, `extensions/views/files/views/tree.tsx`); report it to Native Shell.

## Wave 4: a web pane opens files and folders from the disk (decision 0181)

Settled as decision 0181 (amends 0178 §3 to §5): the app serves what was typed on loopback
(`http://127.0.0.1:<port>/<token>/…`, one token per root, read-only, a listing for a folder); the bar shows and
`[[tabs]] panes` saves `file:///…`.

- [x] Decision 0181, its row in `vision.md`, 0178 marked amended.
- [x] Mockup: the bar with a path, the folder listing, the refusal (`design/desktop/desktop.dc.html`, the web
      browser states).
- [x] Built: `clients/desktop/src/local_web.rs` (`orrery.serveLocal`), `ui/arrange.ts`, `ui/web.tsx`; docs
      `use/desktop.md`.

Limits found while building: a file is read whole (no `Range`: a large video does not seek); **Open in your
browser** is refused for a local page; a path that fails is still saved in `[[tabs]]`; Files has no "Open in a web
pane" yet.

## Risks

- **Local files in a web pane (Wave 4):** a page from the disk runs its scripts; with route A anything on this
  computer that learns the port and token could read the served folder while the pane is open.

- **A restart ends what a terminal holds:** screens, scrollback, a shell's state, a program left running. Stated in
  0180; the footer names each session that did not continue.
- **Continue picks the wrong conversation** for a launcher with `continue` only when two sessions share a folder.
- **Half a restart:** the node stopped and the new one does not start. The note stays; nothing runs until it does.
- **Two windows at once** (the desktop app and `orrery --ade`) both find the older node: the note's file is the
  lock; the second waits for the first.
- **An agent that never idles** delays the restart without end; `Restart now` is the way out.
- **Old nodes in the field** (before T2) have no build id: they are restarted once, by the first app with T5.
- **Wave 1 touches Changes' shared controller:** run its specs and Files' before the release.
- **Not covered:** a node on a remote machine; moving live terminals between nodes.
