# 0180 · An updated app restarts its node and continues its sessions

**Status.** accepted · 2026-12-15 (the user, in session, on a Mac log of the desktop app 0.30.5 to 0.30.15: "we need
to make the update/openning automate and fix these issues on its own.. for better UX DX"; asked which rule for an
older node that holds sessions, picked "restart automatically and reopen each session with its agent's resume
command")
**Date.** 2026-12-15
**Amends.** decision [0177](0177-a-sessions-folder-is-a-workspace-running-or-not.md) (Consequences: "a node older
than this refuses `sessions.folders`; the app carries on"); decision
[0167](0167-tabs-hold-panes-and-a-session-runs-open-or-not.md) §1 (the app may stop and start a session itself, at
an upgrade); decision [0163](0163-the-desktop-client.md) (what an update does to the node). Desktop app and the
terminal ADE; the local node only.

## Context

- A node owns its sessions' terminals. Nothing moves a terminal to another node process.
- The app knew "this node is mine" by the size and date of the `orrery` binary beside it. An update changes the
  binary, so after every update with sessions running the node was "not ours", held sessions, and stayed, with one
  line in the log. On the Mac it stayed five releases (0.30.11 to 0.30.15).
- The app did not know what a node can answer. It sent `sessions.folders` to a node that predates it, at every
  change of the sessions, and dropped the refusal: folders as tabs had nothing behind them.
- `orrery --version` is the crates' version, which a desktop release does not bump; no build is told from another.
- The desktop app already stops, starts and continues a session (0167), and Pause / Run all does it for all of them.

## Decision

1. **A node says what it is.** `node.info` answers `{ build, requests }`: the build's id (the commit it was built
   from, set at build time) and every request name it answers. The app's own build id is the same value. A node
   that refuses `node.info` is an older one.
2. **"Mine" is the build id,** not the binary's size and date. A node of another build is *older* (or newer: a
   newer node is kept, and the app says to update the app).
3. **The app asks only for what the node answers.** A request missing from `requests` is not sent; what depends on
   it is not shown, and nothing is logged for it.
4. **An older local node is replaced by the app, on its own,** at the start that finds it and while the app runs:
   - no session running: at once, as today;
   - sessions running, none working: the app notes which run, stops the node, starts the new one, and starts each
     noted session again: **Continue** when its launcher can (0167), else **Start**;
   - an agent working or asking (needs you): the restart waits until none is, and the window says so, with
     **Restart now**.
5. **What is noted is written before the node stops** (runtime state in the Orrery home, not configuration), so a
   crash or a quit halfway is finished at the next start.
6. **The window says what happened,** in the footer: `service updated · 5 sessions continued, 2 started again`,
   and for each session that did not come back, why and what to do.
7. **The update popup says it before installing:** how many sessions run and that they continue after the update.
8. **`[updates] service`** in `config-ade.toml`, also in Settings › Updates: `"restart"` (default) does §4;
   `"ask"` never restarts on its own: the window shows the older service with **Restart now** and §3 applies until
   then.

## Consequences

- **A restarted session loses its screen and scrollback** (0166 keeps them only while the terminal lives). A plain
  shell loses its state: it starts fresh in its folder. A program left running in a shell ends.
- **Continue is the launcher's word:** a launcher with `continue` only (Codex, Gemini) picks the *last*
  conversation in that folder, which may be another session's when two share a folder; a launcher with neither
  starts fresh. A conversation the CLI no longer has starts fresh, and the footer says so.
- **A terminal that belongs to no session** (the dock's terminals) is closed with the node and not started again.
- **An agent that works for hours delays the restart for hours;** until then §3 hides what the old node lacks.
- **Remote machines are not restarted:** a node on another machine is updated there; §1 to §3 apply to it.
- **Nodes built before this decision** have no `node.info`: they are older, and are told from each other only by
  the requests they refuse, as today.
- **The new node does not start** (binary missing, home not writable): the old one is already gone. The sessions
  stay noted, the window says why with **Try again**, and nothing runs until it starts.
- Costs one request at each connection. The build id needs the commit at build time: a build outside git says
  `unknown` and is never "mine" for another build.
- Rules out, for now: moving live terminals to a new node (per-OS handle passing; a bug loses sessions).

## Open questions

- Whether "working" should also wait for a shell with a foreground program (the node does not know it today).
- Whether the terminal ADE (`orrery --ade`) restarts the same way or only asks: built for the desktop app first.
