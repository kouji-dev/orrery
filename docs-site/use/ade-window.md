---
title: The ADE in a window
section: Use
order: 6.6
---

# The ADE in a window

`orrery --ade --window` opens [the ADE](ade.md) in a window of its own instead of the terminal: the same tabs, the
same agents, the same extensions' views. It is the same program as `orrery --ade` (`orrery-app`, installed beside
`orrery`), started with `--window`.

This window draws the terminal's screens, cell for cell. [The desktop app](desktop.md) is the ADE drawn for a
desktop, with its own installer and updates.

```bash
orrery --ade --window
```

On Windows the installer puts `orrery-app.exe` beside `orrery.exe` in `~\.orrery\bin`. The **Orrery ADE** shortcut in
the Start menu runs `orrery-app.exe --window` directly, which is the same thing without a terminal kept open for it.

## Views

Each extension's view draws in its block, as in the terminal: beside the agent (`pane.left`, `pane.right`), under it
(`below`) or in a tab of its own. A click in a view gives it the keys; a click on the shell gives them back.

## The tray

While the window is open, Orrery has an icon in the notification area. A click opens the window; its menu has:

| Item | What it does |
|---|---|
| `<agent>: working` / `needs you` / `done` | One row per agent tab, with its state. Choosing it opens the window on that tab. |
| Open Orrery | Brings the window forward. |
| Add Orrery ADE to the Start menu | Makes the Start-menu shortcut. Shown only while it is missing. |
| Update Orrery | Runs the installer again (see below). |
| Quit Orrery | Closes the window. |

Closing the window quits the app. The agents keep running in this machine's node: `orrery --ade` or the window again
shows them where they were.

## Updates

The ADE updates with `orrery`: one installer brings both. **Update Orrery** in the tray runs it in a PowerShell
window you can watch:

```powershell
irm https://getorrery.dev/install.ps1 | iex
```

When it finishes, the item reads **Restart to use the update**; choose it to start the new version. If it fails,
the PowerShell window says why and waits for Enter; the item then reads **Update Orrery (the last try failed)**.

Running the installer yourself does the same; open the window again afterwards.

## The Start-menu shortcut

**Orrery ADE** is a per-user shortcut in `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Orrery ADE.lnk`. The
installer makes it when it installs `orrery-app.exe`, and says so; an install older than that adds it from the tray. It opens the window in your user folder; New agent asks where each agent runs. Delete the file to remove it.

## Limits

- **Windows only** for views in the window, the tray, the shortcut and Update Orrery. On macOS and Linux the window
  draws the ADE's own screens; extensions' views draw in the terminal (`orrery --ade`) only.
- **No update notice.** Nothing checks for a newer version: Update Orrery is always offered, and reinstalls the same
  version when there is no newer one.
- **Update Orrery is offered only for the installer's folder** (`~\.orrery\bin`). An install with
  `ORRERY_INSTALL_DIR`, or a build from a checkout, is never overwritten: run the installer yourself.
- **The running node keeps the old `orrery`** until it restarts (`orrery node down`, then open the ADE).
- **The leader key works whichever view has the keys;** pressed twice, the view gets it. Checked with a leader
  on `alt`; `ctrl+space` on a real keyboard is not checked by a test.
- **A linked view (`orrery ext dev`) reloads on save**, as in the terminal; a changed `[requires]` is asked
  again when you press Reload.
- **An error a view throws after it started** is not shown in its block in the window; the terminal shows it.
- **One window per start.** Opening the shortcut twice opens two windows on the same node.
- **The console flashes** for an instant when the shortcut starts the app: `orrery-app.exe` is a console program
  that lets its console go once the window opens.
