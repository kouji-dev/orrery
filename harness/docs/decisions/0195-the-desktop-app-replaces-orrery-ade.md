# 0195 · The desktop app replaces `orrery --ade`

**Status.** accepted · 2026-12-23 (the user, in session: "remove the orrery --ade and its code … the desktop app is
what replaces it")
**Date.** 2026-12-23
**Amends.** decision [0140](0140-one-product-the-agent-workspace.md) (one install, two ways in: `orrery --ade` was
the second); supersedes decision [0152](0152-the-window-ships-with-orrery.md) (the window ships with `orrery`); amends
decision [0141](0141-one-client-on-native-shell.md) (the client's terminal surface is gone), decision
[0163](0163-the-desktop-client.md) (a feature is no longer shown in two clients), decision
[0194](0194-installing-an-extension-approves-what-its-views-ask-for.md) §5 (only the terminal app asked again), decision
[0155](0155-the-ade-runs-json-surfaces-through-the-node.md) (the surface ran in the terminal app; see Limits);
platform decision [0040](../../../docs/decisions/0040-the-ade-is-the-orrery-app.md) (the ADE is Orrery Desktop)

## Context

- Two apps drew the same sessions, extensions and launchers: `orrery --ade` (in a terminal, or a window drawn in
  cells) and Orrery Desktop. Each change to the shell was built, tested and documented twice.
- Orrery Desktop has its own installer, updater, tray and window, and does what the terminal app did except the
  points under Limits.

## Decision

1. **`orrery --ade` and `orrery --ade --window` are gone**, with the `orrery-app` binary, its terminal loop, its cell
   window and its shell. The command line refuses `--ade` as it refuses any unknown flag.
2. **Two products, two installs.** Orrery Desktop is the app: any agent CLI in sessions, and extensions' views.
   `orrery` is the harness, in the terminal.
3. **`harness/clients/app` stays as a library.** It is the engine Orrery Desktop runs on: the node, `config-ade.toml`,
   views, launchers, the catalog and `@getorrery/app/ui`. It has no binary and no shell of its own.
4. **`config-ade.toml` and `orrery ade import` keep their names.** Orrery Desktop reads that file, and renaming it
   would break the setup of everyone who has one.
5. **The harness's installer removes what an older one left**: `orrery-app.exe` and the "Orrery ADE" Start-menu
   shortcut that points at it. If the file is in use, the installer warns and still succeeds.
6. **The view SDK keeps `desktop` and the terminal drawing of its components.** The catalog tests hold the app to
   ratatui's snapshots with it, and a published view may read the flag.

## Consequences

- A change to the shell is made once, in `harness/clients/desktop`.
- The docs pages of the terminal app are removed. `use/desktop.md` is the app's page.
- The rules only the terminal app proved about `agent.send`, `agent.open`, `saved.remove` and `openTab` are tested in
  Orrery Desktop (`desktop/tests/view_runs.rs`).

**Limits.**
- **Linux has no app**, only the harness in the terminal, until Orrery Desktop is built for Linux.
- **There is no app over SSH.** The terminal app could run in a remote shell; Orrery Desktop reaches the other
  computer instead ([0161](0161-a-machine-is-reached-over-ssh-or-the-relay-never-both.md)).
- An extension's JSON surface placed beside an agent is not drawn by Orrery Desktop, and it was not before. The
  harness's own client still draws it.
- A script that calls `orrery --ade` gets an unknown-flag error, with no pointer to the desktop app.

## Open questions

- Whether `config-ade.toml` gets a name without "ade", with a migration.
