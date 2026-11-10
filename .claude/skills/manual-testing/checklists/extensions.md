# Extensions

One section per built-in extension. Start each with `& $orrery ext list` (is
it there, and its state: `stopped` / `running` / `parked` / `degraded` /
`skipped`) and `& $orrery ext show <id>` (what it registered). `degraded` for
providers is expected (no `net` grant by default).

## Every extension a process (decision 0066, plan 39)

Build with `cargo xtask dev-extensions --shipped` first (setup step 1, with
the sandbox `HOME`): it copies every extension into
`$env:ORRERY_HOME\extensions\<id>\` (decision 0069). Nothing is read from
beside `orrery.exe`.

- [ ] `ext list` at ≥ 90 columns → ID FROM RUNTIME STATE PID MEM CPU UP
  RESTARTS and a totals line; at 80 → CPU and UP gone; ours show `user` and
  `process`; a skipped or degraded row is followed by
  `<id> is <state>: <reason>`.
- [ ] `ext list` at 40 columns → only ID, STATE, MEM. No colour → states still
  read as words.
- [ ] With `orrery node up` running → `ext list` shows live PID/MEM/CPU/UP;
  `ext ps` lists one row per process, the kernel included.
- [ ] `ext list --watch` → redraws in place every second, no scroll; `--json
  --watch` → one JSON line per tick.
- [ ] In the TUI, `/extensions` → the overlay: same columns, refreshing; `p`
  switches to processes, Enter shows one row's details (FROM, and the copy
  it shadows), Esc closes; 40 columns → ID STATE MEM only, a shadowed copy
  keeps its row; empty → names both folders and `orrery install <source>`.
  Matches `design/harness-list-2/sessions-31-extensions.page.dc.html`.
- [ ] Call a builtin tool (e.g. ask the fixture to read a file) → in Task
  Manager an `orrery-ext-tools-builtin` process appears under `orrery`; it is
  gone after the idle timeout (parked) and starts again on the next call.
- [ ] Kill an extension's process mid-session → the next call restarts it;
  three kills in five minutes → its row says `broken` and names `orrery ext
  show <id>`.
- [ ] `ext list` right after `install` lists what the extension registered
  without starting it (the offers cache); its row says `stopped` until first
  use.
- [ ] Ours off/on (decisions 0068, 0069): `& $orrery remove git` → `turned off`,
  `config.toml` gains `[extensions.git] enabled = false`, the folder in
  `$env:ORRERY_HOME\extensions\git` is untouched; `ext show git` → `turned off by … in <file>`; `git.*` tools
  are gone from a new session. `& $orrery install git` → back on. Writing or
  deleting the key by hand does the same.
- [ ] `& $orrery remove ratatui` → refused: it is the default client.
- [ ] Shadowing: copy `$env:ORRERY_HOME\extensions\git` to
  `<workspace>\.orrery\extensions\git` (trusted workspace) → `ext list` shows
  `git  workspace` in use and `git  user  shadowed` under it; the workspace
  copy is not trusted as ours (its `net`/`creds` go through policy). Delete
  it → the user copy is used again, no shadowed row.
- [ ] Runtime `register` / `unregister`, `ext/call`, policy and router hooks
  (plan 39 P8): no example extension uses them yet. Covered by
  `cargo test -p orrery-host-rpc --test runtime` and
  `pnpm -C harness/extensions/node/ext-sdk test`.
- [ ] An extension sees no host secret: set `ANTHROPIC_API_KEY` in the shell,
  run a process extension that prints its environment → the key is absent.

## Declaring (decision 0010)

- [ ] `[extensions.theme]` with `default = "dark"` → `ext show theme` lists
  its TOOLS with their commands (`show  /theme`, `toggle  /theme toggle`,
  `set`) and STATE — no actions (decision 0020).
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
- [ ] Ask the model `switch to the light theme` → it calls the tool
  `theme.toggle` directly (there is no `call_action` any more).
- [ ] `/theme pink` → `✗ /theme takes nothing after its name, not pink. Try:
  /theme, /theme toggle`.
- [ ] `/` then `th` → the popup lists `/theme` and `/theme toggle` with the
  tools' descriptions.
- [ ] `read_state` of `theme/current` from the model → current value.

## subagents

- Covered in `runs-agents.md` §B.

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

## agents (decisions 0021, 0022, 0023, plan 31)

Setup: `[extensions.agents]` in `~/.orrery/config.toml`; copy
`harness/extensions/crates/orrery-ext-agents/examples/code-reviewer.md`
to `~/.orrery/agents/`.

- [ ] [both] `/agents` → an aligned table: `code-reviewer  /code-reviewer
  user  builtin.read, …, builtin.bash(readonly)  Reviews a change…`.
- [ ] [both] Typing `/agents` whole and Enter runs `/agents`, not `/agents
  create` (the popup lists `/agents` first).
- [ ] No agent files → `/agents` says where to put one, shows the header and
  offers `/agents create`.
- [ ] [both] `/code-reviewer review the last commit` → the agent runs attached
  (panel shows `code-reviewer-1` while it works), then the thread shows
  `▸ code-reviewer · done · Ns` over its first line; ctrl+o opens all of it.
  The next prompt: the main agent knows what it found.
- [ ] `/agents run code-reviewer …` → the same.
- [ ] Ask "review my code" → the model calls `agents.spawn`; the result is
  folded inside that call.
- [ ] The reviewer running `git diff` works; running `rm …` or `ls; rm …` is
  denied: "`code-reviewer` may run `builtin.bash` only for: readonly".
- [ ] [both] `/agents create mycode-reviewer` (real model) → `agent-creator-1`
  in the panel; it asks "global or local?" in the dock (a choice), nothing
  else; then `▸ agent-creator · done` with the path and `/mycode-reviewer`.
  The file has a header **and** a real body (role, how it works, input,
  output, limits, examples). Next session: `/mycode-reviewer` exists.
  The thread shows only its block — none of its own tool calls or
  output; it does not list the whole project. `ctrl+o` opens the block
  to its report: `Created …`, File, Description, Tools, an outline of
  the system prompt, Run it.
- [ ] [both] `/agents create a coach who picks my nutrients` → it infers the
  name (`nutrition-coach` or similar) and writes the whole agent.
- [ ] [both] `/agent create …` (singular) → the same; `/agent` lists.
- [ ] Esc on the question → the creator stops; nothing is written.
- [ ] Ask the main agent "make me an agent that writes SQL" (no command) →
  it calls `agents.create` with fields, or `agents.author`.
- [ ] Non-interactive: `/agents create {"name":"x","description":"d"}` down
  a pipe writes the file directly (no model); `run -p` where the creator
  must ask → refused: "nobody can answer … run `orrery` and type `/agents
  create …`"; no hang. `orrery ext show agents` lists every tool with its
  command.
- [ ] A file with `color: red` → the extension fails to load naming
  `<file>:<line>` and ``unknown key `color` ``; the rest works.
- [ ] `context: fork` in a file → it sees the conversation; `context:
  summary` → refused naming `fresh` and `fork`.
- [ ] Same name in `~/.orrery/agents` and a trusted workspace's
  `.orrery/agents` → `/agents` says `workspace`.

## Client packages (plan 36)

`harness/extensions/examples/node-client`: a client, two tools and an element
in one package. Setup: `& $orrery install ./harness/extensions/examples/node-client`
(Node on PATH).

- [ ] Install prints `installed example-client` and nothing about elements
  (every Tier 1 element is drawn, and each fixture passes in probe mode).
- [ ] `ext show example-client` → CLIENTS `example  named  client.mjs  19
  element(s) drawn`, ELEMENTS `example.note  fallback text`, TOOLS
  `word_count`, `slug`, GRANTS `client: draw, consent, tty`.
- [ ] `& $orrery --ui example` (fixture provider `text-turn.jsonl`), type
  `hi` → the reply streams as plain text; `ctrl+d` leaves.
- [ ] With `tool-call-write-docs.jsonl` and `ask = ["write(./docs/**)"]`: type
  `write it` → `? write … [y] allow once  [a] allow always …`; `y` writes the
  file.
- [ ] Copy the package, delete `"mode"` from `draws` in the copy, install it →
  refused: `client "example" does not draw mode — implement it (see
  extensions/README.md, "Writing a client")`; nothing installed.
- [ ] Copy it, make `fixtures/consent.json` `{"base":{"choices":"x"}}` →
  refused: `client "example" fails its fixtures for consent (…)`.
- [ ] Kill the node client by PID (`Stop-Process -Id <pid>`) → `orrery`
  exits non-zero and says `client "example" exited (…)`; no `node` child is
  left. Kill `orrery` by PID → the client goes with it.

