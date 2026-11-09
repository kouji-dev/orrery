# `ci-watch-toml`

CI status in the right pane from one line of `orrery.toml` and one mod file. No process, no
code: `runtime = "none"`. Plan 50; decision
[0124](../../../docs/decisions/0124-mods-a-surface-is-one-json-file.md). The guide is
[Mods](../../../../docs-site/extend/mods.md).

Its pane is the declared twin of [`ci-watch`](../ci-watch), the code-mode version. Here a file
feed fills it; there a Python process does.

## What it shows

| File | Role |
|---|---|
| `orrery.toml` | `[surface.ci] path = "./ci.json"`, and `read` over `.ci/**` |
| `ci.json` | the mod: `place`, `title`, a `file` feed of `.ci/status.json`, and the A2UI surface (the workflow and status, `N failed of M`, a `Rerun` button per job, an `Explain` button) |
| `.ci/status.json`, in the workspace | the data; `status.example.json` here is a sample |

- `Rerun` on a job sends `Rerun the CI job <name> and tell me whether it passes now` to the
  agent (`prompt.send`, its context read from that job's row).
- `Explain` sends `Explain why CI failed, from .ci/status.json`.
- Both go to the agent as `ci-watch-toml`'s message, never as the person's.
- A feed that fails (no file, bad JSON) keeps the last rows and shows its `error` in a callout.
- F6 focuses the pane, Tab moves between the buttons, Esc dismisses the pane.

## Install and run

```bash
orrery install ./harness/extensions/examples/ci-watch-toml --yes
mkdir -p .ci && cp ./harness/extensions/examples/ci-watch-toml/status.example.json .ci/status.json
orrery
```

`--yes` grants the `read` of `.ci/**` and `run.send`; the install shows the mod's reach card
(it reads `.ci/status.json`, fetches nothing, sends prompts). Rewrite `.ci/status.json` (a CI job, a
script, a watcher) and the pane follows within about a second.

To remove it: `orrery remove ci-watch-toml`.

## Limits

- **Its buttons use the host's events only.** A declared mod has no process: `prompt.send`,
  `prompt.stage`, `state.*`, `feed.refresh`, `surface.*` and `notify` work; an event of its own
  is refused at load. The code-mode `ci-watch` hears its own events and changes the data itself.
- **Polled once a second.** A change shows up to about 1.2 s late.
- **`ci.json` is read once,** at session start: edit it, then start a new session.
- **A bad or missing `.ci/status.json`** (not JSON, over `limits.feedBytes`, a denied read)
  keeps the last good rows drawn and shows the reason and its fix in the callout.
- **The prompt text is the row's:** a job name with spaces goes in as is. It is never run
  through a shell.
- **Narrow:** when the pane would be too narrow it folds into one band row, `▸ CI`.
- **Every accepted change is logged** in the session, so a file rewritten often grows the log.

## Check

From this folder:

```bash
orrery ui preview ./orrery.toml --name ci --width 40 --data preview.json
```

checks the mod file as the host loads it (its shape, the surface against the catalog, the feed,
the events), prints its reach card, then draws it with `preview.json` laid over its data model
(`{"feeds": {"status": {"rows": [ <status.example.json> ]}}}`). Through the binary:
`orrery-cli`'s `tests/components.rs` (`run -p --json`, a file change as a `/data` delta) and the
ConPTY proof `tests/conpty/components.py`.
