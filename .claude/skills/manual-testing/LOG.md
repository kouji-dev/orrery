# Manual test log

Newest first. One entry per session: date, commit, what was tested, and each
failure as `area/step: what happened`.

## 2026-12-08 · feat/improvements_claude-1111 (after v0.30.2, uncommitted) · desktop-terminal.md, by Claude

- H: `desktop/tests/terminals.rs` 29/29 (12 new), keys 18, file_comments 4, files_changes 17, winbuttons 5;
  app: catalog 15, wave3 25, headless 19, chords 5, term_probe 1; sgr.test.ts 20.
- W: dev window on a scratch home, `key_echo.py --claude` as the only session, posted mouse only.
- Found and fixed:
  - B/ctrl+v: sent SYN (0x16), never pasted (Claude got no text). Now pastes, as Windows Terminal.
  - A/alt+letter: sent nothing (Windows' field ate it as a menu key). Now `ESC` + letter, except the window's chords.
  - B/right click and the selection: `selectable`, `onSelectionChange`, `onContextMenu` on nsh's `<Terminal>` never
    reach its root view; now on a wrapper `View` (nsh reports both to the outermost selectable view).
  - B/program copy: OSC 52 was ignored by the emulator; now written to the clipboard.
- W passed: drag selects; right click copies it (clipboard = the dragged text) and sends nothing; right click with
  nothing selected pastes bracketed; a two-line paste is one block (`\r` inside the brackets); the program's OSC 52
  copy lands on the clipboard; the wheel scrolls the scrollback.
- Not run: W caret blink (needs the window focused), alternate screen (`--codex`), resize, wide characters;
  M items (ctrl+c on a real selection, shift+drag, the real Claude Code and Codex).
- Second pass (same day): drops (image, folder, odd path, mouse layer, remote refusal), CSI 6n / CSI c, OSC 10/11,
  focus reports, bell, F-keys, ctrl+_ ctrl+/ ctrl+]: H, terminals.rs 37/37. Found: I/f11: binding it threw (nsh reserves
  it) and every window key stopped; nsh replies to 6n/5n/c went through `typed()` and cleared needs-you.
- ⚠ known: B/selection start: a press on a character's right half starts after it (nsh rounds to the nearest edge).

## 2026-10-22 · feat/harness_claude-0917 (uncommitted plan 39) · every extension a process, by Claude via ConPTY

- Fixture provider; debug binary; extensions staged with `cargo xtask dev-extensions --shipped`
  (ratatui, builtin, git, lsp, theme, views-default, agents, agents-default, subagents,
  workflows, graders, fixture as processes).
- `consent.py --ui rat`: 24/24 at 100 columns. Ink and 40-column/mono not rerun.
- Found and fixed on the way:
  - clients-ratatui/startup: the TUI never drew. A `tty` client was spawned with
    `CREATE_NO_WINDOW` and had no console (`orrery-host-rpc/src/client.rs`).
  - scripts: drivers still ran `orrery install ratatui`. They now copy the shipped
    `extensions/` beside the copied binary.
  - scripts: the `Tui` driver answers ConPTY's `ESC[c` query. Unanswered, ConPTY holds output
    for ~3 s, which looked like a slow start. First draw is 0.3 s warm and 0.5 s cold.
  - scripts: `consent.py` waits for the prompt instead of a fixed 5 s. Freshly copied debug
    exes took 14 s to first draw because of the antivirus scan on first start.

## 2026-09-30 · feat/harness_claude-0917 (uncommitted plan 36 tasks 11-12) · clients as extensions, by Claude via ConPTY

- Fixture provider; debug binary; ratatui and Ink both installed as packages.
- `consent.py --ui both`: 48/48 at 100 columns, 48/48 at 40 mono.
  `sub_agents.py --ui both`: 50/50 at 100, 50/50 at 40 mono (needs
  `PYTHONIOENCODING=utf-8` when output is redirected).
- Non-interactive: `run -p`, `run -p --json` (no client installed), bare piped
  `orrery` (nothing on stdin: exit 2, `no prompt on stdin`; with a prompt: the
  kernel json), `serve` + `attach` over the pipe - pass. HTTP attach and
  declared clients: `orrery-cli --test serve` (clean HOME) and `consent_serve`.
- `extensions/examples/node-client`: installs silently (fixtures pass), `ext
  show` lists client/element/tools; a copy missing `mode` is refused naming it.
- Node client killed by PID: `orrery` exits non-zero and says `client
  "example" exited (...)`, no child left. Kernel killed by PID: client gone.
- Env note: a leftover `[ui.ink]` in the real `~/.orrery/config.toml` fails
  `attach`/bare `orrery` (retired table); serve tests need a clean home.

## 2026-09-30 · feat/harness_claude-0917 · what a client draws, elements, who answers consent (plan 36 tasks 7-9), by Claude via ConPTY

- Fixture provider only. `consent.py --ui both`: ratatui and Ink at 100
  columns (24 checks each) and at 40 mono (24 each) — **pass**, incl. the
  installed Ink package passing the new install check (its manifest declares
  the 15 elements). `sub_agents.py --ui both` at 100 and at 40 mono (25 each)
  — **pass**.
- Real binary, no terminal: `--ui ratatui` with stdin closed and stdout
  piped exits 2 in 0.1 s with `no terminal to draw in …` (it hung before);
  `--ui ink` under the same conditions exits 1, no hang; `run -p`, `run -p
  --json` with ratatui installed — **pass**, no "skipped" line.
- A node test client (`tests/fixtures/client-pkg/consent-client.mjs`) as an
  installed package: required element missing → refused at install and at
  attach naming it; `consent` missing (manifest or declared at attach) → one
  stderr line at attach, ask denied at once naming `client "acme" has no
  consent screen`; grant missing → names the grant; a managed
  `refuse_grants` → names `managed`. Automated in `orrery-cli --test
  client_draws` (13).
- Not walked by hand: the attach line in a live Ink session (the alternate
  screen hides it; it is in scrollback on exit).

## 2026-09-30 · feat/harness_claude-0917 · consent flow (plan 37), by Claude via ConPTY

- Fixture provider (`tool-call-write-docs.jsonl`), `ask = ["write(./docs/**)"]`
  in a sandbox home; `scripts/consent.py`.
- ratatui, 100 columns, every scenario incl. the 60 s expiry: once, always
  (second write asks nothing), deny, deny always (second write refused
  unasked), two writes in one turn, expiry (`denied — no answer in 60 s`) —
  **pass** (29 checks). 40 columns mono, same set minus expiry — **pass** (24).
- Bar at 100: `Allow builtin.write?` · `60 s left · esc deny & stop`, rule and
  resolved target, `y allow once  a allow always  n deny  d deny always  e
  explain`. At 40 the choices stack and `N s left` is the last row.
- Found and fixed: the countdown was dropped at 40 columns (title too full);
  the settled prompt only cleared on re-attach (now `orrery.consent.resolved`
  goes out live).
- Ink: fullscreen Ink passed every scenario at 100 columns before plan 36's
  host change. After it, `--ui ink` (installed package) draws the older
  CONSENT box without the declared screen (keys `a`/`d`, no `y`); **open,
  plan 36's client host**, not fixed here. Note `orrery install <ink> --link`
  needs Developer Mode on Windows.
- Also seen: `ext=ratatui runtime=native … a native extension is compiled in,
  not loaded from disk` warning on `orrery install ratatui` (plan 36, in
  flight).

## 2026-09-30 · feat/harness_claude-0917 (uncommitted, on dfca120) · `--continue` after main finished and its agents worked on (plan 35 A · Open), by Claude via ConPTY + pipe + `run -p`

- Fixture provider, sandbox home, trusted scratch workspace; a scratch
  driver built on `scripts/sub_agents.py`'s `Tui` (spawn one task, main and
  the brief answer in 0.3 s, the agent's pass never ends).
- runs-agents/C (new row), ratatui at 100 columns: main answers, `1 agent`
  works on, `ctrl+d` leaves; `--continue` → `sub-1 interrupted · not
  restarted` leads a turn of its own at once, main answers, no `Continue
  where you left off.` — **pass**, 6/6 checks. Not run: Ink, 40 columns,
  mono.
- `orrery-cli/tests/resume.rs`: pipe `/quit` with only the agent working,
  then `--continue` (main woken, not re-run); `run -p --json` killed while it
  waits for its agent, then `--continue run -p` (the thread names `sub-1`)
  — **pass**, file 7/7.

## 2026-09-30 · feat/harness_claude-0917 (uncommitted, on dfca120; resume work of a parallel agent in the tree) · sub-agents verified end to end (plan 35 Verify), by Claude via ConPTY + cargo tests

- Fixture provider, sandbox home, trusted scratch workspace;
  `scripts/sub_agents.py` extended: finished view green / failed view red in
  the switcher and the header (`✓` / `✗` in mono), gone once left (decision
  0033 §1–2); raw bytes up to quit — nothing drawn with the cursor visible,
  cursor only on an input-box row (0033 §3).
- runs-agents/B6, ratatui and Ink, 100 cols colour: 25/25 each; 40 cols
  colour: 25/25 each; 40 cols mono: 23/23 each (header `✓`/`✗` check added
  after, passes on the screens). Spawn, `3 agents`, main answers, `hello` a
  turn of its own, `↓` indicator, list, sub-1's view, steer, `↓ ↓ ← enter`
  main, `/tasks` `x` on sub-3 (`■`, no `✕`), every report, nothing left.
- Cursor: ratatui ~1 450 shows, every one on the input box, after a
  synchronized frame (`?2026h`, ~1 560 frames); 0 characters written with
  it visible. Ink never shows the terminal cursor (own caret); 0 written
  with it visible. Ink writes ~10–30× more characters than ratatui for the
  same run (whole-frame redraws) — not a flash, noted.
- Fixed (test): `orrery-cli/tests/serve.rs` `outlives_a_client` hung 2/2 —
  its first client was killed after a fixed 50 ms, before its submit landed,
  so no run began and `attach --since 0` waited forever. Now killed once its
  `RUN_STARTED` is read; 4/4.
- Every test in `harness/docs/reference/sub-agent-scenarios.md` run per file
  3×: all pass (counts in plan 35 State, Verify row). No product bug found.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 35 A–C, on 2dd6e8b) · sub-agent scenarios (decision 0034), by Claude via ConPTY + `run -p` + pipe + serve

- Fixture provider, sandbox home, trusted scratch workspace;
  `scripts/sub_agents.py` (new): `spawn_agents` with three tasks, then one
  answer after 15 s for every pass.
- runs-agents/B6, ratatui and Ink at 100 columns, colour: spawn settles in
  `0.1s`, `3 agents`, `views main · sub-1 · sub-2 · sub-3`; main answers;
  `hello` is a turn of its own while the three work; `↓` indicator, `enter`
  list, `enter` sub-1's view, steer `↳ steer pending` → `> only the hex
  code` and a second turn; `↓ ↓ ← enter` back to main; `/tasks` `↓ ↓ x` on
  sub-3 → `■`, `2 agents`, `sub-3 finished · cancelled`; sub-2 and sub-1
  report, `✓ done`, no indicator — **pass**, 15/15 checks in each client,
  the two identical.
- `orrery-cli/tests/sub_agent_scenarios.rs` (new, 4 tests): three at once
  (`run -p --json`, the spawn answered before any brief, briefs side by
  side, each report once), partial refusal (`[tree] maxAgents = 3`, exit
  0), pipe, serve (talk, stop from the list, view + steer) — **pass**. The
  empty-brief fallback through the binary is part A's
  `subagents.rs::three_empty_briefs_cost_no_agent`.
- runs-agents/B6 ⚠: a report reaching main while main's woken run is still
  starting (`ToMain::Queued`) is answered without a `sub-N finished · …`
  line: in `run -p --json` only the waking report was announced of three.
  Open, `orrery-agents` / `session.rs`.
- Not run: 40 columns, mono (`--cols 40 --mono` exists, not driven).

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 35 A) · spawns that never half-fail (decision 0034 §1–§4), by Claude

- Automated only, fixture provider (no terminal session; the ConPTY pass is
  part C's script): `orrery-harness --test briefs` (3), `run_agent`,
  `budgets`, `resume`, `sub_agent_scenarios` (12, B's gap un-ignored and
  passing); `orrery-cli --test subagents` (4, new
  `three_empty_briefs_cost_no_agent`), `agents`, `background`, `resume`,
  `reports`, `serve`, `sub_agent_scenarios` (C's 5) — all pass.
- runs-agents/B6: the three-task spawn answers with `1. started sub-1` …
  before any brief is written; the briefs are asked for side by side;
  thinking-only briefs are asked for twice, then each agent starts from its
  task and its report says `no brief: the model wrote an empty brief (stop:
  end-turn)`; `agent.brief` lines in the audit file with `output_tokens`
  1292, `thinking_tokens` 1292.
- Session `01a0e974`'s "briefs miss the conversation": not a bug — main's
  ~4 300 input tokens were ~4 280 of system prompt and tool schemas; the
  brief calls' 326 / 672 / 678 are the brief prompt plus the whole
  conversation (~40, then ~385 tokens) plus the task.
- serve/`an_agents_view_follows_it_live_and_typing_steers_it` failed once
  under load (`state` still `running` after its fixed 8 s sleep), passed on
  two reruns: timing-bound, not the spawn change. **flaky**.
- Open: a tree whose main run already ended is not carried on by
  `--continue` (plan 35 State, A · Open). Not yet seen by a real model: the
  user's Gemini run (part D).

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 35 B) · sub-agent scenario suite, harness level, by Claude

- Automated only (no terminal session): `cargo test -p orrery-harness --test
  sub_agent_scenarios`, fixture provider scripted by who asks — 11 pass, run
  3× with no flake; the case table is `docs/reference/sub-agent-scenarios.md`.
- runs-agents/nested past `max_depth`: when main's run has already ended, the
  tree stops and nobody is told — both agents `cancelled`, no wake, the key
  named nowhere main reads. Recorded as the ignored
  `a_cap_that_stops_the_tree_while_main_is_idle_tells_main`; **open**.
- Descriptions (0034 §5): `wait_for`, `spawn_agents` (description and
  result), `agents.spawn` reworded; their unit tests pass. Not yet seen by a
  real model: the user's Gemini run of the three-agent prompt (part D).

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 34 B) · sub-agents in the background (decision 0032 §1–§2), by Claude via ConPTY + `run -p` + serve

- Fixture provider, sandbox home, scratch workspace (trust answered `No`);
  a pywinpty + pyte driver: passes `spawn_agents`, brief, `Started sub-1…`,
  the child's answer after 9 s, `Hi!…`, `sub-1 reports…`.
- runs-agents/B5, ratatui at 100 columns colour and 40 mono: the spawn
  returns, main answers, `✓ done`, input free, `1 agent`, `views main ·
  sub-1`; `hello` → its own turn and answer while sub-1 works; sub-1
  finishes → a new turn `sub-1 finished · completed` then main's relay;
  session summary `turns 3` — **pass**.
- The race's other order (sub-1 first to the fixture): `sub-1 finished ·
  completed` inside main's running turn, `hello` a steer, one turn —
  **pass** (the joined path).
- runs-agents/B5: the woken turn has no `✓ done` line — the clients draw the
  outcome only under a typed echo (`clients/ratatui/src/app/screen.rs`
  `outcome:`). Open, clients' side.
- `run -p --json`, 8 runs by hand: every run announced the report and ended
  after main's answer (1 or 2 runs by the race) — **pass**; before a fix, 1
  of 5 lost the report (a child ending as main's run closed); fixed by
  routing under the lock that marks the child done.
- serve + `attach -p`: the client's run ends; the report reaches main with
  nobody attached, once (`orrery-cli/tests/background.rs`) — **pass**.
- Not run: Ink via ConPTY (the host path is shared; Ink's drawing of the
  lead note is the same `note` surface).

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 34 C) · switcher states (decision 0033 §1–§2), by Claude via ConPTY + serve

- Fixture provider (`finder.md`, `glob *` then a 7 s answer), sandbox home,
  trusted scratch workspace; ratatui and Ink, 100 columns colour and 40
  columns mono.
- clients-ratatui/D5, both clients: `/finder …` → `views main · finder-1`
  (`views ›main · finder-1` mono); its view → the entry inverse (bg
  `dee0e2`), header `running` plain; it finishes while viewed → the entry
  stays, green behind (bg `57c98a`), header `done` green; mono `views main ·
  ›finder-1 ✓`, header `done ✓`; focused `[›finder-1 ✓]`; `↓ ↓ ← enter` →
  main, no switcher row — **pass** in both.
- Non-interactive: `serve` + `view.switch` — the footer's `view_states`
  carries `finder-1: running` (`an_agents_view_follows_it_live_and_typing_steers_it`)
  — **pass**. Its older check that the view's header reaches `done` before
  the json client leaves fails in the shared tree (parts A/B in flight); the
  TUI does reach `done`.
- Not run by hand: failed (red `✗`) and stopped (dim `■`) — host, cells and
  client tests cover them; 8-character cut with long names (client tests).

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 34 A) · tool timeouts, briefs, reports (decision 0032 §3–§5), by Claude via `run -p --json`

- Fixture provider, sandbox home, real binary (`orrery-cli/tests/shell.rs`).
- `[budget] toolTimeoutMs = 1500`, `bash` `ping -n 30` with no
  `timeout_ms` → `timed out after 1.5s`, the output so far — **pass**.
- Same key, `timeout_ms: 30000` on a ~3 s command → ran to `after`, no
  timeout: lengthening past the configured clock works — **pass**.
- `toolTimeoutMS = 1500` → start fails naming `toolTimeoutMs` and the file
  — **pass**. Existing `timeout_ms: 2000` check still `timed out after 2s`.
- Default 300 s, brief prompts and the report fallback / process list:
  unit tests only (kernel, config, harness config, `report.rs`, `tasks.rs`).
- Not checked: interactive TUI (same kernel/broker path), a live sub-agent
  leaving `tasks.start` running through the binary, Gemini.
- runs-agents/B3 fixture (`orrery-harness/tests/reports.rs`
  `a_report_reaches_the_wait_once_and_leaves_the_queue`): fails `pending
  (1, 0) ≠ (0, 1)` — the report now lands as steer, not queue; part B's
  routing change, not part A.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 34 D) · no flashing cursor (decision 0033 §3), by Claude via ConPTY byte capture

- Fixture provider, `finder.md` agent (`glob *` then a 7 s answer), sandbox
  home, 100×30. Script: banner opening, `/finder find the biggest folders`,
  6 s of the agent running, `ctrl+d`; every byte kept and scanned for cells
  and cursor moves written while `?25h` holds.
- Before (plan 33 E binary, ratatui): 101 `?25h`, 0 `?25l`, 3072 cells and
  171 moves with the cursor visible — the reported flashing.
- After, ratatui: 200 sync marks, cells mid-session all hidden, 0 moves
  visible; `?25h` only after the move to the caret — **pass**.
- After, Ink (`--ui ink`): the same — **pass**. In both, the only visible
  writes are the exit summary after the terminal is given back.
- Not checked by eye in Windows Terminal: the user's run confirms.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 33 E) · a view per agent (decision 0031 §4–§5), by Claude via ConPTY + serve

- Fixture provider (`finder.md`, `context: fresh`, `tools: [builtin.glob]`;
  passes `glob *` then a 7 s answer), sandbox home, trusted scratch
  workspace; ratatui and Ink, 100 columns colour and 40 columns mono.
- clients-ratatui/D4, both clients: `/finder find the biggest folders` →
  main shows only `● finder · running`, footer `views main · finder-1` and
  `1 agent`; `↓` → `enter tasks · ↓ views`; `enter` → list; `enter` on
  `finder-1` → pinned `finder-1 · running · 5s · 1 turn`, `> find the
  biggest folders`, `● glob *`, input `to finder-1 ›`, hint `enter sends to
  finder-1 · ↓ views`; typed `only count src` → sent at once (no
  `queued:`) → `> only count src` in its thread, its answer, header `done ·
  3 turns`, all without a key; `↓ ↓` → switcher `←→ move · enter switch · ↑
  back · esc input`; `← enter` → main with only `▸ finder · done · 14s`, no
  glob line — **pass** in both.
- [narrow][mono] 40 columns: `● glob *  [ok]`, `views ‹ [finder-1] ›  2/2`,
  focused `views ‹ ›finder-1 ›  2/2`, nothing past 40 — **pass** in both.
- Found and fixed on the way: typing in the view was queued behind the
  attached run (the client's `enter queues`); the switcher repeated its keys
  inline next to the footer's hint; a 2-line placeholder at 40 columns.
- Non-interactive: `serve` + `view.switch` / `run.send`
  (`an_agents_view_follows_it_live_and_typing_steers_it`) — **pass**.
- Not run by hand: a process's log view (client tests cover it), Gemini.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 33 D) · the task indicator (decision 0031 §1–§3), by Claude via ConPTY + serve

- Fixture provider (`spawn_agents` one task, the brief pass, `never-ends`),
  sandbox home, trusted scratch workspace; ratatui and Ink.
- clients-ratatui/D3 at 100 columns, both clients: idle `↓` does nothing;
  `split it` → `1 agent`; `↑` → `split it` from history, `↓` → back to the
  newest line, `↓` → indicator focused (inverse: ink on bg) with `enter tasks
  · ↑ input`; `↑` → input; `↓ enter` → `Tasks 1 · ❯ ● agent sub-1 · count
  the crates … ✕` with `enter view`; `enter` on the row → list closed, thread
  `sub-1 · its own view is not built yet (plan 33 part E)`; `esc` closes,
  `abc` reaches the input; a click on `1 agent` opens the list — **pass** in
  both.
- [narrow][mono] 40 columns, `ORRERY_THEME=mono`: focused → `› 1a`, `enter
  tasks · ↑ input` — **pass** in both.
- Non-interactive: `serve` + `ui.intent` `open` / `view.switch {agent}`
  accepted, `view.switch {}` refused (`orrery-cli/tests/serve.rs`) — **pass**.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 33 B) · budgets (decision 0029), by Claude via ConPTY + the binary

- Fixture provider only, sandbox home, scratch workspace.
- runs-agents/B4 interactive (ratatui, ConPTY 80×24): `orrery --max-turns 1
  --provider fixture:tool-call --provider fixture:text-turn`, trust, prompt →
  `● read Cargo.toml` then `✗ error · the turn reached its limit of model
  passes (budget.maxTurns). Ask ag…`; the next prompt answered normally. The
  message names the key but not `--max-turns` (session.rs, part D's file).
- runs-agents/B4 non-interactive (`orrery-cli/tests/budget.rs`, the real
  binary): 20 tool passes with no cap → exit 0; `--max-turns 1` over
  `maxTurns = 40` → exit 3 `stopped by the turns limit`; `--budget 0.0001`
  and `[budget] maxUsd = 0.0001` with `[prices.fixture]` → exit 3 `stopped by
  the cost limit`; `--budget lots` → exit 2.
- Not run: Ink (no client change in B), a paid provider's real 429.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 33 C) · agents always report (decision 0030), by Claude via ConPTY + the binary

- Fixture replaying session `01a0e778`'s shape (main: `spawn_agents
  max_turns 2` + `wait_for` in one message; the brief; the child twice;
  main's answer), sandbox home, scratch workspace.
- runs-agents/B3 non-interactive: `run -p --json` → exit 0; the `wait_for`
  result is `{"woke":"done","agents":[{"agent":"dir-finder-1","outcome":
  "budget-stop","why":"2 turns","found_so_far":"Largest so far: AppData …",
  "steps":"2 turns · list_agents ×2 … · last: list_agents → cancelled"}]}`;
  one `TEXT_MESSAGE_START` (main's answer only — the report is not re-queued)
  — **pass**. First run counted the call the budget cut off as `failed`:
  **fixed**, only a failure or a denial counts.
- `session show <id> --agent dir-finder-1` → header `agent dir-finder-1
  (spawned by main)`, its task, its thread with tool input and outcomes;
  `--agent nope` → exit 2, `its agents: dir-finder-1` — **pass**.
- runs-agents/B3 interactive, ratatui at 100 columns via ConPTY: one
  `spawn_agents` line, one `wait_for` line, one answer, `✓ done · 4 tools`
  — **pass**. Seen, E's: the child's `● agent.list_agents` line shows in
  main's thread; the `wait_for` outcome is folded. Ink not driven (no client
  change in part C).
- Automated: `orrery-harness/tests/reports.rs` (every outcome kind, no
  double delivery, check-in, blocked, inspect), `report_replay.rs` (session
  `01a0e778`: one spawn, budget stop at the sub-agent cap, main answers from
  the found-so-far), `orrery-cli/tests/reports.rs`.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 33 A) · shell tools on Windows, by Claude via the binary

- Fixture provider, real `cmd.exe`, sandbox home. `run -p --json` with the
  model calling `builtin.bash`: `echo "hello"` → `"hello"` (was
  `\"hello\"`) — **pass**; `powershell -NoProfile -Command "$x=1; $x"` → `1`
  — **pass**; `echo before& ping -n 30 127.0.0.1 > NUL` with `timeout_ms`
  2000 → `timed out after 2s … timeout_ms (at most … ms) … tasks.start` with
  `before` — **pass**; `tasks.start` `echo "from a task"` → the log holds the
  quotes, `tasks.list` names the log — **pass**.
  (`orrery-cli/tests/shell.rs`, `orrery-broker/tests/proc.rs`)
- runs-agents/C4 interactive (TUI through ConPTY): not driven this session;
  the TUI reaches the same tool and broker path.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 32 D1) · tasks, core and host (decision 0027), by Claude via the binary

- Fixture provider, real processes (a shell loop printing `tick`), sandbox
  home. `run -p --json`: `tasks.start` → `tasks.list` → `tasks.stop` →
  `orrery.task` `running`, `stopped`; the tree is gone (its log stops
  growing) — **pass**. A process left running dies when `run -p` exits —
  **pass**. Pipe: `/tasks` → `no tasks`; `/tasks stop t9` → `no task t9:
  there are none` — **pass**. (`orrery-cli/tests/tasks.rs`)
- Harness, real processes: survives a cancelled run, killed with the
  session (`killed`), `lost` after a crash on `--resume`, never restarted;
  Esc on an attached task stops it and its sub-agent (`stopped`, kept) —
  **pass**. (`orrery-harness/tests/tasks.rs`)
- The TUI side over this host: D2's ConPTY run below.
- runs-agents/B "producer stays Thinking after its sub-agent is stopped":
  not reproduced with a finishing fixture (`stopping_the_only_sub_agent_wakes_its_producer`);
  D2's fixture ends in `never-ends`, which repeats for the producer's next
  pass.

## 2026-09-28 · feat/harness_claude-0917 (uncommitted plan 32 D2) · background tasks in the clients (decision 0027), by Claude via ConPTY

- Fixture provider (`spawn_agents` one task, the brief pass, `never-ends`),
  sandbox home, trusted scratch workspace; ratatui and Ink.
- clients-ratatui/D2 at 100 columns, both clients: `/tasks` idle →
  `Tasks 0 · no tasks running`, esc closes; `split it` → footer `1 task`;
  `/tasks` while the run works → the list at once (first run: it was
  `queued:` behind the run — **fixed**, now sent at once); `x` → `■`, count
  gone; esc closes, the run keeps working; a click on `✕` stops the row —
  **pass** in both.
- [narrow][mono] 40 columns, `ORRERY_THEME=mono`: `[running] agent sub-1 ·
  count…  8s ✕`, `1 task` kept — **pass** in both.
- Seen, not the clients': after its only sub-agent is stopped the main turn
  stays `Thinking` (the `spawn_agents` call still waits).

## 2026-09-27 · feat/harness_claude-0917 (uncommitted plan 32 A) · quit is not cancel (decision 0028), by Claude via ConPTY + pipe

- Fixture provider (`spawn_agents` one task, the brief pass, then
  `never-ends`), sandbox home, trusted scratch workspace.
- ratatui and Ink (100 cols): `split it` → `sub-1` in the agents panel →
  `ctrl+d` → exits in 0.1s; `orrery --continue` → the run starts by itself,
  `[resumed] These agents were interrupted … sub-1 (created by main)`, then
  the answer — **pass** in both.
- ratatui and Ink: `split it` → Esc Esc (`× interrupted`) → `ctrl+d` →
  `--continue` → the welcome, nothing starts — **pass** in both.
- Ink did not exit after `ctrl+d`, busy or idle: `waitUntilExit` resolved
  but the open subscription kept Node alive, and `--ui ink` waited on it.
  Fixed: the wrapper exits once stdout is flushed. The old ⚠ "Ink `ctrl+d`
  does not quit in fullscreen" no longer reproduces; removed.
- `serve` mid-agent, stopped by `CTRL_BREAK` (a new process group; the
  ConPTY driver's `` is not delivered as a signal) → exits `0`;
  `--continue run -p "go on" --json` → `[resumed] … sub-1` — **pass**.
- Pipe and `run -p`: `orrery-cli/tests/resume.rs` (quit mid-agent, kill
  mid-agent, cancel then `--continue`, empty session skipped).
- Not driven by hand: `/code-reviewer` then `ctrl+d` (covered by
  `orrery-harness/tests/resume.rs`), the terminal window closing, `run -p`
  `^C` in a real console.

## 2026-09-27 · feat/harness_claude-0917 (uncommitted plan 32 C) · surface ids (decision 0025), by Claude via ConPTY + pipe

- Fixture provider, an agent file in a sandbox home, a review pass with
  `delay_ms: 4000`.
- ratatui (80, 40, 60 cols) and Ink (80): `/code-reviewer review the diff` →
  `● code-reviewer · running` / `review the diff`, then the same block
  `▸ code-reviewer · done · 4s` with `+1 lines · ctrl+o` — **pass** in both;
  no agents-panel row.
- Model's call (`review my code` → `agents.spawn`): the running block under
  the call, folded into it as `⎿ ▸ code-reviewer · done` — **pass** in
  both. With plan 32 B the block appears once the brief pass is spent
  (nothing to draw before the agent exists).
- Bare `/code-reviewer` → `✗ error · usage: /code-reviewer <task> · task:
  What it should do` — **pass** in both; down a pipe it is the `RUN_ERROR`.
- `run -p --json`: one `STATE_DELTA` at `/surfaces/<id>` (`running`), then
  the `TOOL_CALL_RESULT` surface under the same id (`done`) — **pass**.

## 2026-09-27 · feat/harness_claude-0917 (uncommitted plan 32 B) · briefs (decision 0026), by Claude via ConPTY

- Fixture provider (passes: `agents.spawn` call, brief, review, answer);
  `[extensions.agents] dirs = [<a folder with code-reviewer.md>]`; a trusted
  scratch workspace; ratatui at 100×30.
- runs-agents/B2: `review my code` → `● agents.spawn code-reviewer`, then
  `▸ code-reviewer · done` with the review pass's text (so the brief pass was
  spent first), then the answer; the brief's text never in the thread; the
  turn says `114 tok` — the brief's 100 + 14, charged to the main agent —
  **pass**.
- Non-interactive: `orrery-cli/tests/subagents.rs`
  `a_sub_agent_starts_from_the_brief_its_creator_wrote` (`run -p --json`,
  `briefPrompt` from the file) — **pass**.
- Ink not driven this time.

## 2026-09-27 · folded tool lines (decision 0024), by Claude via ConPTY

- Fixture provider; a main-agent turn running `glob **` over 300 files, then
  `bash echo beta-output`.
- ratatui and Ink: both calls drawn as one line each, no output; `ctrl+o`
  opens the last (bash) and folds it again; a click on the glob line opens
  it (the listing, bottom-pinned) — **pass** in both.
- A sub-agent's calls: checked on the wire (`orrery-cli/tests/agents.rs`
  `an_agents_tool_calls_reach_the_thread_as_calls`), not in a terminal.

## 2026-09-27 · the agent-creator (decision 0023), by Claude via ConPTY + pipe

- Fixture provider (the creator's passes: `agents.write`, then its report),
  sandbox home with `[extensions.agents]`.
- ratatui and Ink: `/agents create mycode-reviewer` → `▸ agent-creator ·
  done · 1s` with its report; `~/.orrery/agents/mycode-reviewer.md` written
  whole — **pass** in both. The panel line was not caught mid-run: the
  fixture finishes in about a second.
- Pipe: the creator's `agents.ask-person` question arrives as a pending
  question; answering `local` writes into the workspace — **pass**.
  `run -p`: the question is refused with what to do — **pass**.
- `ask` is a core agent tool name, so the extension's `agents.ask` was
  silently left out of the registry; renamed `agents.ask-person`. A reserved
  name should fail loudly at registration (open).

## 2026-09-27 · `/agents create <text>` parsing, by Claude via ConPTY + pipe

- The user's three lines (`personal trainer, he is a coach…`,
  `personal-trainer`, `personaltrainer`) failed with an empty name: the
  text went to `arg`, which `agents.create` read only as JSON. Fixed:
  `x-seed` pre-fills the form (plan 30 State).
- ratatui and Ink: the form opens pre-filled (`personal-trainer`, the
  description); Enter ×5 writes `personal-trainer.md` — **pass** in both.
- `/code-reviewer review the diff` still runs at once (no form) — **pass**.
- Known, not fixed: in the form, a label that fills its column runs into
  the value (`When to use ithe is a coach`), in both clients.

## 2026-09-27 · slash popup scrolls, alphabetical, by Claude via ConPTY

- Sandbox home with `[extensions.theme]` + `[extensions.agents]` (13 commands),
  fixture provider. ratatui and Ink: `/` lists `/agents`, `/agents create`,
  `/agents run`, `/cost`, `/help`, `/mcp` first; `↓` ×12 scrolls to
  `/theme toggle` selected — **pass** in both.

## 2026-09-27 · plan 31 (decisions 0021, 0022, the agents extension), by Claude via ConPTY

- Fixture provider; sandbox home with `[extensions.agents]` and
  `~/.orrery/agents/code-reviewer.md`.
- ratatui and Ink: `/agents` lists (with `/code-reviewer`); `/code-reviewer
  review the diff` → `▸ code-reviewer · done · 0s` + `Two findings.` +
  `+2 lines · ctrl+o`; `/agents create` bare → dock form, filled → file
  written and reads back — **pass** in both.
- Found: `/agents` + Enter ran `/agents create` (popup listed the longer
  command first) — **fixed** in both clients (a command sorts before the ones
  it leads).
- Found: result text carried the tree's `[code-reviewer-1 finished ·
  completed]` label — **fixed** (the block already names it).
- Found: every spawn forked the creator's conversation (not fresh) —
  **fixed**: `fresh_branch` (decision 0022).

## 2026-09-27 · plan 30 (decision 0020, everything is a tool), by Claude via ConPTY

- Fixture provider; `[extensions.theme] default = "dark"` in a sandbox home.
- ratatui and Ink: `/theme` → `theme: dark`; `/theme toggle` → `theme is now
  light`; `/theme pink` → `✗ /theme takes nothing after its name, not pink.
  Try: /theme, /theme toggle`; `/th` in the popup lists `/theme` and
  `/theme toggle` with the tools' descriptions — **pass** in both.
- Non-interactive: `/theme`, `/theme toggle`, `/theme pink` down a pipe;
  `run -p --json` where the model calls `theme.toggle` directly; `serve` +
  `state.watch` while the model toggles — **pass**.

## 2026-09-26 · plan 29 (decision 0014), by Claude via ConPTY

- Fixture provider; `spawn_agents` of two tasks, then `never-ends.jsonl`.
- ratatui and Ink: agents panel shows both sub-agents; Esc stops them and the
  run, panel gone — **pass** in both.
- ratatui and Ink: kill mid-run, `--continue` → `[resumed] … sub-1 (created by
  main), sub-2 (created by main) …`, not re-run — **pass** in both.
- Found and fixed on the way: Ink (external clients) never auto-continued a
  cut-off run on `--continue`; a stopped run left an agent's `ask` waiting for
  its full timeout; a pool agent that finished before `join` lost its report.

## 2026-09-26 · feat/harness_claude-0917 · agent personas (plan 28), by Claude via ConPTY

- Sandbox home: `[extensions.agent-personas]`, `~/.orrery/agents/code-reviewer.md`;
  fixture passes: a `spawn_agents { agent: "code-reviewer" }` pass, then text.
- ratatui and Ink: `/agents` lists `code-reviewer  user  builtin.read,
  builtin.bash(readonly)  Reviews a change for bugs`; "review my change" →
  `spawned code-reviewer-1`, and `code-reviewer-1` shows in the agents panel
  while it runs — **pass** in both.
- extensions/agent-personas: first run typed `/agents` into the trust prompt
  of a fresh home — a test-script issue, not the product.

## 2026-09-26 · feat/harness_claude-0917 · real cost + resume on exit (decision 0019), by Claude

- CLI through the binary (`tests/cost.rs`): priced fixture → `$0.0008`,
  `session <id> … resume: orrery --resume <id>` on stderr, the id resumes,
  `telemetry` shows `cost=`; `--json` stays AG-UI with `micro_usd` in
  `RUN_FINISHED`; unpriced → `$ —` naming the `[prices]` key — **pass**.
- ConPTY, fixture priced by `[prices.fixture]`, ratatui and Ink: outcome
  line `823 tok · $0.0008`, footer `823 · $0.0008`; ctrl+c twice → exit
  summary `cost $0.0008 · 823 tokens` and `resume orrery --resume <id>` —
  **pass** in both.
- Real Ollama (`qwen3:4b`, local, free): usage read back (1756 in / 165 out),
  `$0.00`, `telemetry` → `cost=$0.00` — **pass**.
- ratatui under ConPTY at 110 columns: footer's right edge cut
  (`$0.000`, model missing); whole at 100, and whole at 110/120 in the
  buffer test — a ConPTY width artefact, not the footer. Recheck in Windows
  Terminal.
- Ink: after the summary prints on ctrl+c ×2 the Node process was still
  alive 4 s later (ratatui exits at once). Recheck by hand.

## 2026-09-26 · light/dark design (decision 0017), by Claude via ConPTY

- Fixture provider, sandbox home with `[extensions.theme] default = "dark"`.
- ratatui and Ink: start graphite (ink3 #8a8b8c, ac #c39afc); `/theme toggle`
  → paper colours on screen (ink3 #636363, ac #7d3fc0, ink #3b3b3b, panel2
  #e8e8e8, light pixel mark #b23aa8…) and OSC 11 `#f2f2f2` sent; toggle back →
  graphite and OSC 111 sent — **pass** in both.

## 2026-09-26 · feat/harness_claude-0917 · one context API, `watch` everywhere (decision 0016), by Claude via ConPTY

- Fixture provider, `[extensions.theme]` declared in a sandbox home.
- ratatui and Ink, now watching `theme.current` through `watch`: `/theme`,
  `/theme toggle`, `/theme` → `dark`, `now light`, `light` — **pass** in both.
- The watch itself (value now, change, unwatch, private refused) is proved by
  the control-wire test (`serve.rs`), the Node guest test (`host-rpc`), and
  the SDK tests; the palette is unchanged by design (`TODO(design)`).

## 2026-09-27 · feat/harness_claude-0917 · children, thread noise, mouse, creator report (by Claude via ConPTY)

- Fixture provider; both clients.
- Children: a bash call's `cmd.exe`/`PING.EXE` and the Ink `node` are
  children of `orrery`. New: one process-wide job — a killed `orrery` no
  longer orphans its `--ui` client (test failed before: "the client outlived
  the harness").
- Thread noise: the agent-creator globbing 60 files → none of it in the
  thread; only `▸ agent-creator · done` — **pass** in both (was: the whole
  listing, as main-thread text).
- Mouse: click at the scrollbar's top jumps to the banner; ctrl+o opens the
  creator's report; a click on its header folds it — **pass** in both.
- The report shape (Created …, File, Description, Tools, System prompt, Run
  it) shows whole when opened.

## 2026-09-26 · feat/harness_claude-0917 · `/theme [toggle]` (decision 0015), by Claude via ConPTY

- Fixture provider, `[extensions.theme] default = "dark"` in a sandbox home.
- ratatui and Ink: `/theme` → `theme: dark`; `/theme toggle` → `theme is now
  light`; `/theme` → `theme: light` — **pass** in both.
- Palette unchanged on toggle: expected, behind `TODO(design)`.

## 2026-09-26 · feat/harness_claude-0917 (uncommitted plan 27 work) · Ink smoke, by Claude via ConPTY

- Build: `cargo build -p orrery-cli --features openai-compat` (gemini in),
  `pnpm -C harness/clients/ink run build`; `[ui.ink]` added to
  `~/.orrery/config.toml`.
- `orrery --ui ink --provider fixture:text-turn.jsonl` → banner, prompt, one
  turn (`> hello`, answer, `✓ done`), footer tokens — **pass**.
- clients-ink/A: `ctrl+d` does **not** quit Ink in fullscreen; ratatui quits.
  Cause: `clients/ink/src/app.tsx` returns early for `^D` when fullscreen
  ("the screen has every key") and the fullscreen screen does not handle it.
  **Parity bug, open.**
