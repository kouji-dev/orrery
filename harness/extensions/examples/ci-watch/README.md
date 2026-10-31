# `ci-watch`

A resident extension that shows CI status in the TUI, written in Python with raw JSON-RPC
and no SDK. It shows that any language that speaks the wire can place surfaces. Plan 41
W4.2; decisions [0088](../../../docs/decisions/0088-one-call-places-a-surface.md) and
[0089](../../../docs/decisions/0089-extensions-that-show-ui-stay-resident.md).

## What it shows

| Where | What | Drawn as |
|---|---|---|
| Right pane, `CI` | Flaky tests over the last seven days | a `bars` chart; a client without `chart` draws the `table` fallback |
| Band, `Deploy` | Deploy progress, `deploy web 7/10` | a `progress` surface |
| Status line | `ci ✓ 12` | one `ui/status` segment, key `ci` |

- It draws at load, in the pane's loading state, and redraws every 30 seconds.
- `/ci refresh`, or F5, redraws it now. The tool is `refresh`, and the agent can call it too.

## Install and run

```bash
orrery install ./harness/extensions/examples/ci-watch --yes
```

`--yes` grants the `ui` request. Without it, the request is denied and the ledger records the
install as `degraded`. Then open `orrery`. The pane is on the right
of the thread and the band sits above the input. Check the install with `orrery ext list`.

To remove it: `orrery remove ci-watch`.

## Limits

- **Resident:** it keeps one Python process for the whole session, about 7.4 MB
  ([decision 0089](../../../docs/decisions/0089-extensions-that-show-ui-stay-resident.md)).
- **Fake data:** `fetch_ci` in `main.py` returns fixed numbers. No network is touched.
  Real CI polling belongs in that function, on the timer, never inside a draw.
- **Python on PATH:** the runtime starts `python main.py` and probes `python --version`.
  A system with only `python3` on PATH does not start it. Python 3.8 or newer.
- **Clients:** the pane and the band show in clients that draw placements. A client that
  cannot draw `chart` shows the table. A client that draws neither shows nothing for them
  (decision 0087).
- **Refresh is a full redraw:** every 30 seconds, the chart and the band are re-sent.
- **The agent can refresh:** `refresh` is a tool, so the model may call it. Its call stays
  in the history.
- **Stopped, not gone:** if the process crashes, the pane shows `stopped`, with `/ext restart ci-watch`.
- **No config:** the refresh interval and the key are constants and the manifest. Override
  the key with `[keys]` in `config.toml`.

## Check

From this folder:

```bash
python -m unittest discover -s test
```

Checks that the frames read back, that the `ui/show` and `ui/status` calls carry their required
fields, and that the manifest's placements, key and tool match the code. The manifest checks
need Python 3.11+.
