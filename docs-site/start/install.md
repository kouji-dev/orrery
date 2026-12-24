---
title: Install
section: Start
order: 1
---

# Install

Orrery is three products. Most people start with Orrery Desktop.

| Product | What it is | Get it | Runs on |
|---|---|---|---|
| **Orrery Desktop** | Every agent in one window: Claude Code, Codex, Orrery's own and more | [Download](https://github.com/kouji-dev/orrery-releases/releases/latest), or from [getorrery.dev](https://getorrery.dev) | Windows 10 and 11, macOS on Apple silicon |
| **The Orrery harness** (beta) | `orrery`, an agent in your terminal that you can shape at every level | [The installer](#install-the-harness) below | Windows, macOS on Apple silicon, Linux |
| **Orrery Cloud** | Your machines and sessions on every screen | Coming soon | |

Orrery Desktop brings its own copy of the harness, so you need only one of them. On Linux there is no Orrery Desktop
yet: use the harness.

## Install Orrery Desktop

1. Open the [latest release](https://github.com/kouji-dev/orrery-releases/releases/latest).
2. On Windows, run `Orrery_<version>_x64-setup.exe`. It installs for your user, with no administrator rights.
3. On a Mac, open `Orrery_<version>_aarch64.dmg` and drag Orrery to Applications.

Then open **Orrery**. [Orrery Desktop](../use/desktop.md) shows the window and the first start. It
[updates itself](../use/desktop.md#updates).

### Open it on a Mac

Orrery is not notarized by Apple yet, so macOS refuses it the first time.

1. Open Orrery. macOS says it cannot verify it, or that it is damaged. Close that.
2. In Terminal: `xattr -dr com.apple.quarantine /Applications/Orrery.app`, or use System Settings → Privacy & Security → **Open Anyway**.
3. Open Orrery again.

**Limits**

- **No Linux build and no Intel Mac build.** On Linux, use the harness.
- **An installed old ADE updates itself to Orrery Desktop.** Your projects and agents come over with one question at the first start ([Coming from another app](../use/desktop.md#coming-from-another-app)).
- **An old ADE installed for all users (0.1.x or 0.2.0, in `C:\Program Files\Orrery`) cannot update itself.** If it keeps asking for administrator rights, uninstall "Orrery" 0.1.x or 0.2.0 in **Settings → Apps**, then install Orrery Desktop.

## Install the harness

The harness is in beta: commands, settings and the extension API can still change between versions.

On Linux, macOS (Apple silicon, M1 and newer) or Git Bash:

```bash
curl -fsSL https://getorrery.dev/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://getorrery.dev/install.ps1 | iex
```

The installer reads the release manifest (`harness-latest.json` in `kouji-dev/orrery-releases`), downloads the `orrery` binary for your machine, and **checks its sha256 before it writes anything**.

It installs `orrery` to:

- `/usr/local/bin` when you are root or it is writable, otherwise `~/.local/bin`;
- `~\.orrery\bin` on Windows, added to your user `PATH`.

Run the installer again to upgrade the binary in place. The next `orrery` updates Orrery's own extensions to match: see [updates](../extend/install.md#orrerys-own-extensions-follow-it).

On Windows, an upgrade removes the `orrery-app.exe` an older version installed, and its Start-menu shortcut.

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
- **macOS builds are not notarized yet.** `curl | sh` is not stopped by Gatekeeper; an archive downloaded in a browser is, until you clear it (see [Open it on a Mac](#open-it-on-a-mac)).
- **A memory limit is not enforced on macOS,** which has no such ceiling: it is reported as unenforced.
- **On Linux and macOS, a node or `serve` socket lives in `/tmp/orrery-<uid>/`,** a folder only you can enter. If something else already holds that name, `orrery` refuses it and says to remove it. A socket left by a crash is cleared at the next start.
- **A very long `TMPDIR` falls back to `/tmp`** for private sockets; if that fails too, the error says to set a shorter one.
- Extensions left unpacked by harness-v0.2.x beside the old `orrery` are ignored by the new one; the first run installs from the release.

## Next

- [Quickstart](quickstart.md): a model and a first answer in two minutes.
