# Manual test log

Newest first. One entry per session: date, commit, what was tested, and each
failure as `area/step: what happened`.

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
