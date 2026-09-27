# Manual test log

Newest first. One entry per session: date, commit, what was tested, and each
failure as `area/step: what happened`.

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
