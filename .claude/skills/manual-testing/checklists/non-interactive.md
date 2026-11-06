# Non-interactive

Every feature also works (or refuses clearly) without a terminal. Streams are
under `harness/clients/conformance/streams/`; `$s` below is that folder.

## A · `run -p`

- [ ] `& $orrery --provider fixture:$s\text-turn.jsonl run -p "hi"` → the
  final text only, exit `0` (`$LASTEXITCODE`).
- [ ] `--json` added → one AG-UI event per line (`RUN_STARTED` …
  `RUN_FINISHED`), `seq` increasing, no log lines mixed in.
- [ ] Tool round trip: `--provider fixture:$s\tool-call.jsonl --provider
  fixture:$s\text-turn.jsonl --json run -p "read notes.txt"` →
  `TOOL_CALL_RESULT` carries the real file contents.
- [ ] Real model (Gemini): `& $orrery run -p "Reply with exactly: ok"` → `ok`.
- [ ] Nothing set up → refuses (a one-shot has nobody to ask), names what to
  do, exit ≠ 0.
- [ ] Wrong flag → exit `2`; missing key → exit `5`; a cap exceeded → exit `3`.
- [ ] `--json` never prompts: a flow needing an answer refuses instead of
  hanging.
- [ ] Any `run -p` → stderr ends with `session <id> · $… · N tokens ·
  resume: orrery --resume <id>`; stdout is only the answer.
- [ ] `--json` → stdout is still pure AG-UI (every line has `seq`);
  `RUN_FINISHED.result.micro_usd` is the cost; the session line is on stderr.
- [ ] `run -p "…" --resume <that id>` → same session.

## A2 · The context (plan 49)

- [ ] From a subfolder of a repository: one `.orrery`, at the root; `--json session list` from the root sees the session; `Working folder:` in the request says the subfolder.
- [ ] `orrery context <id> --json` → `parts`, with no model called.
- [ ] `orrery session compact <id> --keep 1 --prompt "…" --json` → `compacted: true`; on a fresh session `compacted: false`, `why: nothing to compact`.
- [ ] `orrery run -p` that cannot fit → exit 3, what fills the window, `orrery context` as the fix.
- [ ] `--system-prompt`, `--append-system-prompt` reach the request; `[tools] clearAt = 7` fails at load with `config.toml:<line>`.
- [ ] `orrery session rm <id> --yes` takes `<state>/output/<id>` with it.

## B · The stdin pipe

- [ ] `"Reply with exactly: one" | & $orrery` → events on stdout, no banner.
- [ ] Two turns: send a line, wait for `RUN_FINISHED`, send the next → both
  on one branch (turn 2 sees turn 1).
- [ ] Two lines at once → second gets `branch … is busy` (expected).
- [ ] `/model` down the pipe → a `STATE_DELTA` with a pending surface; answer
  with `{"intent":{"surface":"<id>","value":{"choice":"…"}}}`.
- [ ] Closing stdin → exit `0` once the running turn finished.
- [ ] Bare `& $orrery` with stdin closed and output piped (`< NUL | cat`, no
  `--json`, no client named) → the machine role: stderr says `no prompt on
  stdin … orrery run -p`, exit `2`. Never a silent exit `0`. With a prompt on
  stdin it prints the kernel's json events.

## C · `serve` + `attach`

- [ ] `& $orrery serve --listen 127.0.0.1:0` → prints the endpoint, keeps
  running without a client.
- [ ] `& $orrery attach <endpoint>` (and `--ui ink`) → draws the session.
- [ ] Steer over the wire:
  `POST /control {"t":"run.send","session":"<id>","input":{"text":"use vitest"},"target":"steer"}`
  → `started` with no run going, `delivered` during one.
- [ ] Two clients attached → both see the same events.
- [ ] A client over HTTP says what it draws when it attaches:
  `GET /events?client=acme&draws=layout,thread,…`. Missing any Tier 1 element
  → `403` naming it. One that declares nothing (the json watcher, curl) can
  watch but cannot answer consent.

## D · Afterwards

- [ ] `session list` → the sessions just made.
- [ ] `replay <id> --json` → the same events, no model call.
- [ ] `telemetry -n 5`, `ledger -n 20` → what was asked and decided.
