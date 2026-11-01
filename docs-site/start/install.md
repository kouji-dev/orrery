---
title: Install
section: Start
order: 1
---

# Install

Orrery has two parts you can install on their own:

- **`orrery`**, the command-line harness: the TUI, one-shot runs, the node.
- **The ADE**, the desktop app. Its Agent mode runs `orrery` sessions; its IDE mode runs any CLI agent.

You only need the ADE if you want the desktop app. Everything in these docs works with `orrery` alone.

## Install `orrery`

On Linux, macOS (Apple silicon) or Git Bash:

```bash
curl -fsSL https://getorrery.dev/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://getorrery.dev/install.ps1 | iex
```

The installer reads the release manifest (`harness-latest.json` in `kouji-dev/orrery-releases`), downloads the archive for your machine and **checks its sha256 before it writes anything**.

It installs `orrery` to:

- `/usr/local/bin` when you are root or it is writable, otherwise `~/.local/bin`;
- `~\.orrery\bin` on Windows, added to your user `PATH`.

Release builds carry every provider. Run the installer again to upgrade in place.

### Installer settings

All optional, as environment variables:

| Variable | What it does |
|---|---|
| `ORRERY_VERSION=0.2.0` | Install that version instead of the latest. |
| `ORRERY_INSTALL_DIR=DIR` | Install into `DIR`. |
| `ORRERY_WITH_RELAY=1` | Also install `orrery-relay`, for a self-hosted relay. |
| `ORRERY_RELAY=URL` | Then join that relay with a device code and start the node at login. |
| `ORRERY_JOIN_ENV=FILE` | A cloud instance's join file: join without a device code. |
| `ORRERY_MANIFEST_URL=URL` | Read another release manifest (a mirror, a test). |

```bash
curl -fsSL https://getorrery.dev/install.sh | ORRERY_VERSION=0.2.0 sh
```

### Check it

```bash
orrery --version
orrery providers
```

`--version` prints the version. `orrery providers` lists every model provider installed. The installer puts Orrery's own extensions (the tools, the providers, the terminal client) in `~/.orrery/extensions`; running it again updates them.


## Install the ADE

Download the installer from the [latest release](https://github.com/kouji-dev/orrery-releases/releases/latest): `-setup.exe` or `.msi` on Windows. A macOS build is not published yet.

The ADE does not ship `orrery`. The first time you open Agent mode without it, the ADE offers to install it into `~/.orrery/bin`, from the same release files and checksums as the scripts above. See [Agent mode](../ade/agent-mode.md).

### ADE updates

The ADE installs its updates for you, into `%LOCALAPPDATA%\Programs\Orrery`, without asking for administrator rights, then starts again. From 0.25.0 its program file is `orrery-ade.exe` (it was `Orrery.exe`). The update replaces it, and the Desktop and Start-menu shortcuts and the agent hooks move to the new name.

**Limits**

- **Automatic installs stop after 3 tries of one version.** If an update installs but the same version is still offered when the ADE comes back, the ADE stops installing it at startup. It opens normally, and the update notice still offers **Install**. The installer's log is `%TEMP%\orrery-updater.log`.
- **An install for all users from 0.1.x or 0.2.0 (`C:\Program Files\Orrery`) cannot update itself.** The update package is per-user, so the old copy restarted itself, found the same update and asked for administrator rights again. From 0.25.1, once you allow that prompt, the update disables the old copy, so it cannot restart, and uninstalls it. If you refuse the prompt each time, the old copy keeps asking: uninstall "Orrery" (version 0.1.x or 0.2.0) from **Settings → Apps**.
- **From 0.24.x to 0.25.0 the ADE did not start again after updating**: the 0.24.x updater restarted the old `Orrery.exe`. Open Orrery from the Start menu. From 0.25.1 the installer starts it.
- **Taskbar pins you made yourself still point at `Orrery.exe`.** Pin Orrery again after updating to 0.25.0 or later.
- Progress, the install log (`%TEMP%\orrery-after-install.log` for the step that runs after the install) and the failure state are Windows-only. macOS is not published.

## Next

- [Quickstart](quickstart.md): a model and a first answer in two minutes.
