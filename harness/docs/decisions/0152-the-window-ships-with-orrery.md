# 0152 · The window ships with `orrery`: one app binary, the harness's installer, a tray

**Status.** superseded by [0195](0195-the-desktop-app-replaces-orrery-ade.md); was accepted · 2026-11-22 (decided while building [plan 53](../plans/53-one-product-on-native-shell.md) F4;
waits for the user's review)
**Date.** 2026-11-22
**Amends.** decision [0141](0141-one-client-on-native-shell.md) (its open question: same binary or a second
executable; its Limit on the window's installer, updater and tray); decision
[0150](0150-what-building-the-ade-settled.md) §7 (the window draws views)

## Context

- `orrery --ade` runs `orrery-app`, found beside `orrery` (decision 0146 §6). The terminal surface and the window
  are the same program; `--window` picks the window.
- `orrery` has no updater: the installer (`install.ps1`, `install.sh`) is run again, reads `harness-latest.json`,
  checks the archive's sha256 and replaces the binary in place.
- nsh's `nsh-updater` updates one packaged nsh app from its own `latest.json` (GitHub's `releases/latest`, which on
  `orrery-releases` is the old ADE's, never the harness's). nsh's Windows backend has a tray (`nsh/desktop`'s `Tray`)
  and embeds an app as a child window of another.

## Decision

1. **One app binary, `orrery-app`, beside `orrery`.** It draws in the terminal, and in a window with `--window`. Not
   folded into `orrery`: the harness stays free of nsh's window stack, and a person who never opens the ADE never
   loads it.
2. **The window draws extensions' views** on Windows: each view runs in a child window over the block the shell laid
   out (cells of 8 by 16 points). macOS and Linux draw the shell alone until their backends embed child views.
3. **A tray on Windows, with `--window` only:** each agent and its state (a choice opens the window on that tab),
   Open Orrery, Add Orrery ADE to the Start menu (while the shortcut is missing), Update Orrery, Quit Orrery.
   Closing the window quits; the agents keep running in the node.
4. **The app updates with `orrery`, by the installer.** No updater of its own, no `nsh-updater`: one install has one
   update path. From the tray, Update Orrery runs the installer in a console the person sees, into the folder it
   runs from, then offers a restart. It is offered only when the app runs from the installer's folder
   (`~\.orrery\bin`).
5. **The release ships `orrery-app.exe` in the Windows archive**, beside `orrery.exe`. Linux (static musl) and macOS
   archives keep `orrery` alone for now.
6. **The Start-menu shortcut "Orrery ADE" runs `orrery-app.exe --window`**, the same as `orrery --ade --window`
   without a console kept open for it. It is per-user, made by the installer or, for an install that predates it,
   from the tray, never unasked.

## Consequences

- The release builds `--package orrery-app` for Windows (`scripts/release/local-harness.mjs`,
  `.github/workflows/harness-release.yml`); `cargo xtask package-extensions` puts it in the archive and
  `install.ps1` copies it (both outside the change that wrote this decision: plan 53 F4 lists them).
- The old ADE's last update points to `orrery --ade --window` ([note](../../../docs/plans/53-f4-old-ade-pointer.md)).
- Docs: `docs-site/use/ade-window.md`.

**Limits.**
- **Windows only** for views in the window, the tray, the shortcut and the update item.
- **No update notice.** Nothing checks for a newer version: the tray offers Update Orrery every time, and the
  installer reinstalls the same version when there is none.
- **The leader is the shell's only while the shell has the keys:** a view's child window that has the focus takes
  every key until the shell is clicked.
- **A linked view reloads in the window from its block's Reload**, not on save, and its `[requires]` is not asked
  again there.
- **A window view's runtime error** is not shown in its block (the terminal's is): nsh's Windows view reports none.
- **The update replaces `orrery.exe` while the node runs** (renamed aside, as the installer does); the node keeps the
  old version until it restarts.

## Open questions

- An update notice: a check of `harness-latest.json` that costs nothing when nobody opens the tray.
