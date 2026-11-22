---
title: Install
section: Start
order: 1
---

# Install

Orrery has two parts you can install on their own:

- **`orrery`**, the command-line harness: the TUI, one-shot runs, the node.
- **The ADE**, the desktop app. Its Agent mode runs `orrery` sessions; its IDE mode runs any CLI agent. It is frozen
  at its last release: its successor is `orrery --ade` ([moving over](../ade/move-to-orrery.md)).

You only need the ADE if you want the desktop app. Everything in these docs works with `orrery` alone.

| What | Comes with | Opens with |
|---|---|---|
| `orrery`, the harness | the installer below | `orrery` |
| The ADE in this terminal | the installer below on Windows (`orrery-app.exe` beside `orrery.exe`); on Linux and macOS not yet: `cargo build -p orrery-app` in a checkout | `orrery --ade` |
| The ADE in a window (Windows) | the installer below | `orrery --ade --window`, or **Orrery ADE** in the Start menu ([The ADE in a window](../use/ade-window.md)) |
| The old desktop ADE (frozen) | its own download, below | **Orrery** in the Start menu |

## Install `orrery`

On Linux, macOS (Apple silicon, M1 and newer) or Git Bash:

```bash
curl -fsSL https://getorrery.dev/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://getorrery.dev/install.ps1 | iex
```

The installer reads the release manifest (`harness-latest.json` in `kouji-dev/orrery-releases`), downloads the archive for your machine, **the `orrery` binary, and on Windows `orrery-app.exe` (the ADE) beside it**, and **checks its sha256 before it writes anything**.

It installs `orrery` to:

- `/usr/local/bin` when you are root or it is writable, otherwise `~/.local/bin`;
- `~\.orrery\bin` on Windows, added to your user `PATH`.

Run the installer again to upgrade the binary in place. The next `orrery` updates Orrery's own extensions to match: see [updates](../extend/install.md#orrerys-own-extensions-follow-it).

### Installer settings

All optional, as environment variables:

| Variable | What it does |
|---|---|
| `ORRERY_VERSION=0.2.0` | Install that version instead of the latest. |
| `ORRERY_INSTALL_DIR=DIR` | Install into `DIR`. |
| `ORRERY_WITH_RELAY=1` | Then run `orrery install relay`, for a self-hosted relay. |
| `ORRERY_RELAY=URL` | Then join that relay with a device code and start the node at login. |
| `ORRERY_JOIN_ENV=FILE` | A cloud instance's join file: join without a device code. |
| `ORRERY_MANIFEST_URL=URL` | Read another release manifest (a mirror, a test). |

```bash
curl -fsSL https://getorrery.dev/install.sh | ORRERY_VERSION=0.2.0 sh
```

### Check it

![Check the installed version](../media/version-check.mp4)

```bash
orrery --version
orrery providers
```

`--version` prints the version. `orrery providers` lists every model provider installed. The first `orrery` run installs the defaults (`ratatui`, `openai-compat`, `builtin`) into `~/.orrery/extensions` and creates `~/.orrery/config.toml`; `orrery install <id>` adds any other.

**Limits**

- **The first run needs the network**, to fetch the three defaults from the release at this version; offline it says what is missing and the commands to run.
- **Only `openai-compat` is a provider by default.** Set its base URL and key, or install another provider.
- **`ORRERY_WITH_RELAY` needs the network and a release that carries the relay.** If `orrery install relay` fails, the installer says so and the `orrery` binary stays installed. The relay no longer lands on `PATH`: it is an extension.
- **Linux builds are the static musl ones.**
- **No Intel Mac build.** The installer says so and stops. To know which Mac you have: Apple menu → About This Mac shows `Chip: Apple M…` on Apple silicon and `Processor: Intel` on Intel.
- **macOS builds are not notarized yet.** `curl | sh` is not stopped by Gatekeeper; an archive downloaded in a browser is, until you clear it (see [Open the ADE on a Mac](#open-the-ade-on-a-mac)).
- **A memory limit is not enforced on macOS,** which has no such ceiling: it is reported as unenforced.
- **On Linux and macOS, a node or `serve` socket lives in `/tmp/orrery-<uid>/`,** a folder only you can enter. If something else already holds that name, `orrery` refuses it and says to remove it. A socket left by a crash is cleared at the next start.
- **A very long `TMPDIR` falls back to `/tmp`** for private sockets; if that fails too, the error says to set a shorter one.
- Extensions left unpacked by harness-v0.2.x beside the old `orrery` are ignored by the new one; the first run installs from the release.


## Install the ADE

Download it from the [ADE page](https://getorrery.dev/ade.html), whose button defaults to your platform, or from the [latest release](https://github.com/kouji-dev/orrery-releases/releases/latest): `-setup.exe` or `.msi` on Windows. A macOS build (`.dmg`, Apple silicon) is not published yet; the button offers it from the first release that has one.

The ADE does not ship `orrery`. The first time you open Agent mode without it, the ADE offers to install it into `~/.orrery/bin`, from the same release files and checksums as the scripts above. See [Agent mode](../ade/agent-mode.md).

### Open the ADE on a Mac

Once a macOS build is published: it is not notarized until Orrery has an Apple Developer account, so macOS refuses it the first time.

1. Open the `.dmg` and drag Orrery to Applications.
2. Open Orrery. macOS says it cannot verify it, or that it is damaged. Close that.
3. In Terminal: `xattr -dr com.apple.quarantine /Applications/Orrery.app`, or use System Settings → Privacy & Security → **Open Anyway**.
4. Open Orrery again.

### ADE updates

The ADE installs its updates for you, into `%LOCALAPPDATA%\Programs\Orrery`, without asking for administrator rights, then starts again. Its program file is `orrery-ade.exe`; the Desktop and Start-menu shortcuts and the agent hooks point at it.

**Limits**

- **Automatic installs stop after 3 tries of one version.** If an update installs but the same version is still offered when the ADE comes back, the ADE stops installing it at startup. It opens normally, and the update notice still offers **Install**. The installer's log is `%TEMP%\orrery-updater.log`.
- **An install for all users from 0.1.x or 0.2.0 (`C:\Program Files\Orrery`) cannot update itself.** The update package is per-user, so the old copy restarted itself, found the same update and asked for administrator rights again. From 0.25.1, once you allow that prompt, the update disables the old copy, so it cannot restart, and uninstalls it. If you refuse the prompt each time, the old copy keeps asking: uninstall "Orrery" (version 0.1.x or 0.2.0) from **Settings → Apps**.
- **Updating from 0.24.x to 0.25.0, the ADE did not start again by itself.** Open Orrery from the Start menu. From 0.25.1 the installer starts it.
- **A taskbar pin you made before 0.25.0 no longer opens the ADE.** Pin Orrery again.
- The step that runs after an install logs to `%TEMP%\orrery-after-install.log`. All of this is Windows-only; macOS is not published yet.

## Next

- [Quickstart](quickstart.md): a model and a first answer in two minutes.
