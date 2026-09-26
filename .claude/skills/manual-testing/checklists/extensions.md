# Extensions

One section per built-in extension. Start each with `& $orrery ext list` (is
it there, `ok` / `degraded`?) and `& $orrery ext show <id>` (what it
registered). `degraded` for providers is expected (no `net` grant by default).

## Declaring (decision 0010)

- [ ] `[extensions.theme]` with `default = "dark"` → `ext show theme` lists
  its actions (`toggle`, `set`, `command`), state, `/theme`.
- [ ] Old `extensions = ["theme"]` → still works, warns with the table to
  write.
- [ ] A bad parameter → start fails naming the key.

## builtin (read, write, edit, bash, grep, glob)

- [ ] `read notes.txt`, `grep hello`, `find every .txt` → each call drawn
  `▾ ✓ builtin.<tool>` with its output.
- [ ] `write a.txt` / `edit a.txt` → consent bar (see
  `permissions-trust.md`), file changes on disk only after `y`.
- [ ] `run git status` → `builtin.bash` output.

## git (status, log, show, diff, blame)

- [ ] In the scratch repo: `what changed?` → `git.status` / `git.diff`.

## lsp (hover, definition, references, diagnostics)

- [ ] In a Rust or TS project: `where is X defined?` → `lsp.definition`
  (needs the language server installed; a missing one fails naming it).

## theme (worked example)

- [ ] `/theme` → `theme: dark` (the declared default).
- [ ] `/theme toggle` → `theme is now light`; `/theme` again → `theme: light`.
- [ ] `/theme pink` → error saying to type `/theme` or `/theme toggle`.
- [ ] ctrl+k → `ui.theme` still opens the palette picker.
- [ ] Non-interactive: `"/theme toggle" | & $orrery` → `theme is now light`.
- [ ] Watch over the wire (decision 0016), with `orrery serve` running:
  `state.watch` theme/current → `{"watch":N,"value":"dark"}`; `/theme toggle`
  in a client → an `orrery.state.changed` frame with that id on `attach --ui
  json`; `state.watch` theme/history → refused, naming `theme.history`;
  `state.unwatch` → `{"stopped":true}`.
- [ ] [both clients] `/theme toggle` to `light` → the whole screen redraws in
  paper (light bg #f2f2f2, dark text); the banner's pixel mark turns to the
  light frames (deep-violet core). `/theme toggle` again → graphite.
- [ ] `NO_COLOR=1` → toggling changes nothing on screen (mono stays mono).
- [ ] `ORRERY_THEME=paper` with `default = "dark"` → starts paper; the first
  `/theme toggle` then applies (decision 0017).
- [ ] Ask the model `switch to the light theme` → it calls
  `call_action(extension="theme", action="toggle")`.
- [ ] `read_state` of `theme/current` from the model → current value.

## subagents

- Covered in `runs-agents.md` §B.

## pool (decision 0014)

- Covered in `runs-agents.md` §C3.

## Event bus and lifecycle (for extension authors, decision 0014)

- [ ] A Node extension calling `ctx.events.subscribe(["agent"], cb)` hears
  `spawned` / `changed`; a bad kind is refused naming the kinds; `stop()`
  ends it.
- [ ] An extension registering a tool named `agent_done` → refused (ledger
  `Reserved`); a closer layer's `builtin.bash` still shadows ours.

## workflows (orchestrator)

- [ ] `& $orrery workflow` → lists declared workflows; `workflow check`
  validates; `workflow run <name>` runs, same output and exit codes as before
  plan 27.

## memory-file

- [ ] Tell the model `remember that I prefer tabs`, `/new`, ask `what do I
  prefer?` → recalled from memory.

## agents-default (planner, executor, verifier, compactor, summariser)

- [ ] `ext show agents-default` lists them; a workflow step naming one gets
  that role's tools only.

## graders / eval

- [ ] `& $orrery eval run <suite>` → report; `eval compare`, `eval replay`.

## skills

- [ ] `/skills` lists; `/skills add` writes `~/.orrery/skills/<name>/SKILL.md`;
  the model sees it from the next message. `orrery skills` = same list.

## MCP

- [ ] `/mcp add` a server (saved to the user layer); restart; `orrery mcp`
  lists it connected; the model can call its tools.

## Node extensions (rpc)

- [ ] Install one from `harness/extensions/node/` (see
  `docs/plans/18-writing-an-extension.md`), `ext test <id>` boots its guest,
  its tools and offers appear in `ext show`.

## agent-personas (decision 0013, plan 28)

Setup: `[extensions.agent-personas]` in `~/.orrery/config.toml`; copy
`harness/extensions/crates/orrery-ext-agent-personas/examples/code-reviewer.md`
to `~/.orrery/agents/`.

- [ ] [both] `/agents` → an aligned table: `code-reviewer  user
  builtin.read, …, builtin.bash(readonly)  Reviews a change…`.
- [ ] No persona files → `/agents` says where to put one and shows the header.
- [ ] Ask "have the code reviewer look at my last change" → the model calls
  `spawn_agents` with `agent: code-reviewer`; the agents panel shows
  `code-reviewer-1`; the tool line says ``model … (from agent `code-reviewer`)``
  when the persona sets one.
- [ ] The reviewer running `git diff` works; running `rm …` or `ls; rm …` is
  denied: "`code-reviewer` may run `builtin.bash` only for: readonly".
- [ ] `spawn_agents { agent: "writer" }` (unknown) → "no agent `writer`; these
  exist: code-reviewer".
- [ ] A file with `color: red` → the extension fails to load naming
  `<file>:<line>` and ``unknown key `color` ``; `orrery ext list` shows it
  failed, the rest works.
- [ ] Same name in `~/.orrery/agents` and a trusted workspace's
  `.orrery/agents` → `/agents` says `workspace`.
- [ ] Non-interactive: `"/agents" | & $orrery` lists them;
  `orrery ext show agent-personas` shows `/agents`.
