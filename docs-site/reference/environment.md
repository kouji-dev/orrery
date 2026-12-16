---
title: Environment variables
section: Reference
order: 3
---

# Environment variables

A variable and the config key it stands for are the same setting. Where both exist, the variable wins for that one process.

## Using `orrery`

| Variable | Effect |
|---|---|
| `HOME` · `USERPROFILE` | Where `~/.orrery` is: your user layer, trust answers, extensions, skills and agents. |
| `ORRERY_THEME` | The palette the TUI starts in. |
| `NO_COLOR` · `TERM=dumb` | Draw in mono. |
| `NSH_TUI_COLORS` | For `orrery --ade` in a terminal: `truecolor`, `256`, `16` or `mono`, instead of what the terminal says it shows (`COLORTERM`, Windows Terminal's `WT_SESSION`, a `256color` `TERM`; a Windows console that says nothing is taken as true colour). In true colour the ADE draws its own theme; `256` or `16` keeps your terminal's (a light theme, say). |
| `ORRERY_ADE_STATS` | A file `orrery --ade` appends a line to each second it draws or reads input: frames drawn, what asked for them (`shell`, a view's key), a frame's mean and worst time, input events read, and what the shell holds (`js_heap` in bytes, `js_objects`, `nodes`, `node_ids`: read after an idle collection, so it can be seconds old; the views' own are not read). For finding what makes the ADE slow or large; without it nothing is counted. While it is set, Native Shell's frame monitor is on too. Terminal only, not `--window`. |
| `ORRERY_GRAPHICS` | How the animated mark is drawn: `kitty`, `iterm2`, `sixel` or `none`. Overrides the terminal probe. |
| `ORRERY_REDUCED_MOTION` | `1` (or `true`): nothing on screen animates. For a shell that cannot edit config; `ui.motion` wins when set. See [Motion and screen readers](../use/tui.md#motion-and-screen-readers). |
| `ORRERY_SCREEN_READER` | `1` (or `true`): screen-reader mode, inline and mono, each state change one new line. Implies reduced motion. `ui.screenReader` wins when set. |
| `ORRERY_NODE_TOKEN` | The token `orrery attach` presents, instead of `--token`. |
| `ORRERY_NO_AUTOSTART` | `1`: `orrery node join` does not install the start-at-login. Same as `--no-autostart`. |
| `GITHUB_TOKEN` | A GitHub token `orrery install github:...` sends to GitHub: raises the 60-an-hour limit. Else `gh auth token` is used. Never stored. |
| `ORRERY_GITHUB_API` | Where `orrery install` and the first run reach GitHub's API instead of `https://api.github.com`: a URL, or a folder of recorded answers. For tests and mirrors; unset in normal use. |
| `ORRERY_HOME` | The folder used instead of `~/.orrery` for the user layer: `config.toml`, `extensions/`, trust, caches. Set it to keep a second Orrery (a build you are testing) apart from the installed one. The workspace's own `.orrery/` is not affected. |
| `ORRERY_SHIPPED_DIR` | An extra folder of extensions, one `<id>/` each, read as the shipped layer; `acp:` installs also look for an agent's binary in its `acp/`. For tests and the Cloud node image; unset in normal use. |
| `ORRERY_TLS_CA` | A PEM file of extra certificate authorities, for the relay and the control plane. Same as `cloud.tls_ca`. |

## Provider keys

A provider reads the variables it declares when its own table has no `apiKey`, for example `GEMINI_API_KEY` or `ANTHROPIC_API_KEY`. `orrery providers status` shows which one a setup uses.

Any variable can be named from a config file as `"$VAR"`:

```toml
[providers.groq]
apiKey = "$GROQ_API_KEY"
```

## The installer

Read by `install.sh` and `install.ps1` only.

| Variable | Effect |
|---|---|
| `ORRERY_VERSION` | Install this version instead of the latest. |
| `ORRERY_INSTALL_DIR` | Where the binary goes. |
| `ORRERY_WITH_RELAY` | `1` then runs `orrery install relay` (a hidden extension, into `~/.orrery/extensions/relay`); the installer itself downloads the `orrery` binary only. |
| `ORRERY_RELAY` | Join this relay with a device code, then start the node at login. |
| `ORRERY_JOIN_ENV` | A cloud instance's join file: join without a device code. |
| `ORRERY_JOIN_KIND` | In a join file: `instance` (default) or `machine`, the kind of one-time token it holds. |
| `ORRERY_MANIFEST_URL` | The release manifest to read. |

## Set by `orrery` for what it starts

Read these in a client or extension; do not set them yourself.

| Variable | Meaning |
|---|---|
| `ORRERY_ENDPOINT` | The channel a client extension talks to the host on. |
| `ORRERY_TOKEN` | A one-time secret for that channel. |
| `ORRERY_CONFORMANCE` | `1` when `orrery install` starts a client in probe mode to check its fixtures. |
| `ORRERY_TERMINAL` | In every program the node runs in a terminal (an ADE tab): that terminal's id, which `orrery node notify` reads. See [Launchers](../extend/launchers.md#state). |
| `ORRERY_SESSION` | In the same programs: the session's id (today the terminal's id). Child processes inherit it, so an agent you start by hand in a session's shell has it. `orrery command run` acts for it; `--session` overrides. Absent outside Orrery. |
| `ORRERY_NODE_ID` | Beside `ORRERY_SESSION`: the id of the node that started the terminal (its key's fingerprint, as `orrery node list` shows it). `orrery command` and the node commands reach that node; `--node` overrides. Limits: a terminal that outlives its node keeps a stale id, and its calls are refused with the fix until it is started again. Any program in the terminal can change both variables: they choose a target, they prove nothing. |

## The ADE, in development

Read by `orrery-app`, the program `orrery --ade` runs. `orrery --ade` sets the first three itself; set them only
when you start `orrery-app` directly.

| Variable | Effect |
|---|---|
| `ORRERY_NODE` | The node `orrery-app` connects to (`http://127.0.0.1:<port>`), instead of this machine's. Same as `--node`. |
| `ORRERY_WORKSPACE` | The folder agents start in, instead of the current one. Same as `--workspace`. |
| `ORRERY_HARNESS_BIN` | The `orrery` it runs (the node, installs), instead of the one beside it or on `PATH`. |
| `ORRERY_NODE_TOKEN` | The token a node on another machine issued (`orrery node token`). Same as `--token`. |

The old ADE (`orrery-ade.exe`, frozen) reads these. `pnpm dev` in `orrery-ade` sets the first two for a development build ("Orrery Dev"); setting `ORRERY_HARNESS_HOME` also makes the ADE behave as a development build.

| Variable | Effect |
|---|---|
| `ORRERY_HARNESS_BIN` | The `orrery` the old ADE runs, instead of finding one. |
| `ORRERY_HARNESS_HOME` | The harness home for the dev app (node, config, sessions); `pnpm dev` sets `<orrery-ade>/.dev/orrery-home`. |
| `ORRERY_DEV_CLOUD` | `1`: a dev build may use a stored sign-in to a Cloud on this computer (`localhost`, `127.0.0.1`). Without it, a dev build ignores such a sign-in and makes no Cloud connection. |

**Limits**

- `GITHUB_TOKEN` does not open a private repository's zips: the download fails ([Install](../extend/install.md#limits)).
- A dev build never checks `orrery-releases` for updates; Settings says "updates are off in a dev build".
- `ORRERY_DEV_CLOUD` only affects a local Cloud. A sign-in to a Cloud on another host is used as in a release.
