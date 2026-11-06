# Plan 49 · The context the model is sent

**Status.** Written 2026-11-06 for the user's validation. Nothing is built, and nothing starts until the user says so.
**Goal.** A project's instructions and skills reach the model; the model finds what it needs without paying for what
it does not use; a long session keeps working on any window; and every part of it has Orrery's default and a person's
override.
**Covers.** Decisions [0115](../decisions/0115-context-core-default-override.md),
[0116](../decisions/0116-project-instructions-and-root.md),
[0117](../decisions/0117-skills-an-index-and-a-load.md),
[0118](../decisions/0118-finding-tools-on-demand.md),
[0119](../decisions/0119-tool-output-capped-and-cleared.md),
[0120](../decisions/0120-compaction-a-tool-with-a-prompt.md).
**Mockups.** `H2-Context-17-ctxmeter`, `H2-Context-18-context`, `H2-Context-21-compact`, `H2-Sessions-26-skills`,
`H2-Sessions-27-trust`, `H2-Agent-13-toolcard`, `H1-Chrome-09-slash`, `Harness-00-TUI-prototype`,
`ADE-18-chat-extensions` (the ADE and Cloud web), `Phone-05-chat-extensions`. Each new part says "not built · plan 49".
**Evidence.** The v0.3.2 probes behind this are in `docs/release-readiness.md` §0.

## Impact check

- **Levels touched:** Context · memory, Tools, Commands, UI, Config.
- **Invariants:** none moves. Invariants 1, 2 and 8 hold (a builder writes text and never adds a tool). Invariant 3
  holds (`context`, `compactor`, `tools.selector` are the declared fields). Invariant 11 holds (a stop is a value).
- **Decisions amended:** 0080 §2, §3, §5, §6; 0082 §2, §3. Plans 10 and 13.
- **Principle in tension:** "defaults cost nothing". A longer base prompt costs tokens on every call. Measured in
  step 2, and kept short.
- **What breaks:**
  - a session kept in a subfolder's `.orrery` is found only with `--workspace <subfolder>`;
  - a trust answer for a subfolder of a repository does not carry over to the repository root;
  - a tool's output over the new cap is cut for the model;
  - a builder's edits on Claude's newest models were already unsafe, and now the docs say so.

### UX

| Check | Answer |
|---|---|
| What the person sees first | The same banner. On a new repository, the trust screen names the instruction files and skills it found |
| Keys | No new keys except on the existing boards: `ctrl+o` on the marker, `c` in `/context` |
| Loading | `compacting 14 turns…` over the footer; `/context` draws at once from the last call |
| Failure | Every failure says what to do: a compactor that failed, a window too small, a skill that is gone |
| Empty | `/context` on a fresh session; `/skills` with none; no `AGENTS.md` shows nothing at all |
| 80 and 40 columns | Drawn on the boards; the marker and the tool lines shorten rather than wrap |
| No colour | `/context` uses a letter per part; `cleared` and `loaded` are words, not colours |
| No flicker, jump or lost scroll | A clear changes a line's word in place; a compaction adds one line; the original turns stay on screen |

**Against the best CLIs.** Same as Claude Code: an index for skills, deferred MCP tools, `/compact` with a prompt, and
`/context`. Same as Pi: appending tool changes, and lists of files in the summary. Different on purpose:

- a person's prompt can rebuild the top, and any part can be replaced by name;
- the thread keeps the original turns after a compaction;
- `.claude/skills` is not read;
- the model's own compaction prompt never reaches `system`.

### DX

- **Discoverable:** `/context` names the part filling the window and the key that tunes it. `orrery config explain`
  covers every new key.
- **Obvious names:** `systemPrompt`, `systemPromptAppend`, `instructions.files`, `compaction.at`, `tools.clearAt`.
- **A mistake fails with the fix:** a share outside 0 to 1 names the file and line; a builder that answers a tool or
  times out is named with what to do.
- **Declarative first:** the keys tune Orrery's default with no code.
- **An example and a fixture:** step 8 adds an example extension with a `top` and a compactor that answers `top`.

## Steps

Order: the user's, 2026-11-06. Each step ends with its specs passing and its docs written. Test rules are in the root
`CLAUDE.md`: both modes, no paid API, one runner at a time, and only the specs touched.

### 0 · Paper and mockups

- [x] Decisions 0115 to 0120, and their rows in `vision.md` §5.
- [x] This plan, and the notes in the plans and sections they amend.
- [x] Boards updated, each new part marked "not built · plan 49".
- [x] docs-site says what is true today, with its Limits.
- [x] The user validates. Then the decisions become `accepted`. Accepted on the user's "go ahead continue", 2026-11-06.
- [x] Boards mirrored to the Design canvas, after validation (2026-11-06; the four that differed were behind the repository). 39 boards were already ahead of it on 2026-11-06, and plan 45 A5 is open.
- [x] The interactive prototypes `App-00`, `CloudApp-00` and `PhoneApp-00` gain these states, after validation. `Harness-00` has the commands only. The static boards are the contract until then.

### 1 · The bugs

- [x] Skills come from `resolved.manifest` (`cmd/skills.rs`). Test: a project with only `.orrery/skills/`, no config file.
- [x] `compact_once` passes the whole view. Test: an elided file read reaches the summariser.
- [x] The tool list goes out once. Test: the recorded request holds no `# Tools` for a provider with native tools.
- [x] Find why a 30 KB read stops a 20k window at about half of it, and fix it.
- [x] The stop message says the context does not fit, names what fills it, and gives a fix that works.
- **Docs:** remove those limits from `extend/skills.md` and `extend/context-and-memory.md`.

### 2 · The project root, instructions, the base prompt

- [x] The root is found (0116 §1); `Setup` carries `cwd` beside `workspace`; relative paths and `bash` stay in `cwd`.
- [x] `TopBuilder` in `orrery-kernel`, with Orrery's default behind it (0115 §5). In process only for now.
- [x] Instruction files, their order, trust, and the `instructions.share` cut (0116 §2).
- [x] A folder's file when the model works there (0116 §3).
- [x] The base prompt text, and the environment lines; the date goes in the log (0116 §4).
- [x] `systemPrompt`, `systemPromptAppend`, `--system-prompt`, `--append-system-prompt`, documented and tested.
- [x] The trust screen lists what it found, in ratatui and Ink.
- [x] Measure the base on a local model. Say in the plan what it cost and what it changed.
  **Measured 2026-11-06, qwen3-coder on Ollama, one run each:** the base and environment are 588 characters, about 150 tokens. A no-skill question took one tool either way. With the base, "Review src/app.py" read the file and answered without the skill; with the one-sentence old base it did load the skill, after wandering through 8 tools. One run proves little: it did not make this model better, and it cost little.
- **Tests:** a recorded request for each case; `run -p` and ConPTY at 80 and 40; from a subfolder; untrusted; no files.
- **Docs:** `use/config.md`, new `use/instructions.md`, `work-safely/trust.md`, `reference/cli.md`,
  `reference/config-keys.md`.

### 3 · Skills: an index and a load

- [x] The new roots, `.agents/skills` included (0117 §2).
- [x] The index per agent, its budget, `disable-model-invocation` (0117 §3).
- [x] Core's `skill.load`, and `/skill:<name> [args]` (0117 §4).
- [x] `/skills` shows the four states, in ratatui, Ink and `@getorrery/chat`.
- [x] A skill's load is one folded tool line in every client.
- [x] Measure on a local model: does it load the skill when it should?
  **Measured 2026-11-06, same model, after the wording changed as the risk below says:** "Before you start, read this list. If a description fits the task, your first step is `skill.load`." Review: 0 of 3 runs loaded it. Release notes: 1 of 2, after 4 other tools. No skill: 1 tool, none loaded. Ollama gave it 16k and the prompt fit, so nothing was cut. **The wording did not fix it: this model skips the index.** Not measured on Claude. `/skill:<name>` always applies. What to do next is the user's call: see State.
- **Tests:** a recorded request holds the index and no body; a load appends the body and the path; scope refused.
- **Docs:** `extend/skills.md`, `use/tui.md`, `reference/cli.md`, `reference/config-keys.md`.

### 4 · Finding tools

- [x] `tools.search` answers schemas, 5 by default (0118 §3).
- [x] `found` lives until a checkpoint (0118 §4).
- [x] The default offer: `builtin` and core tools declared, `tools.deferAt`, `deferred` per group (0118 §1).
- [x] One line per searchable group in the top (0118 §2).
- [x] A search is one folded tool line in every client.
- **Tests:** a found tool stays across turns; a call with no search fails with what to do; the offer is stable between
  checkpoints.
- **Docs:** `extend/tool-offer.md`, `extend/mcp.md`, `reference/config-keys.md`.

### 5 · Tool output

- [x] The cap, relative to the model's window, and the output folder (0119 §1).
- [x] The capped line in every client, with `ctrl+o`.
- **Tests:** a 200 KB read on a 16k and a 1M window; the file holds all of it; `session rm` removes it.
- **Docs:** `extend/context-and-memory.md`, `reference/config-keys.md`.

### 6 · The provider operations

- [x] Additive capabilities (0115 §6).
- [x] Anthropic: a `system` message for an added instruction; `defer_loading` and `tool_reference`; `clear_at`;
      reasoning handled at a rebuild and inside a turn.
- [x] OpenAI-compatible, Ollama, vLLM, Gemini: the fallbacks.
- [x] Context sections move to the tail; the breakpoint follows.
- [x] **Real calls on Claude, approved by the user first:** a load, a clear and a compaction, reading
      `input_transformations`. A mock cannot prove this. The user chose `claude-haiku-5-5` over the newest model, for cost.
  **Haiku 5.5, 2026-11-06:** one session of 33 requests and one of 4, all 200, about $0.02 reported: a load, clears up to 18
  tool uses, compaction by hand and in a turn, `thinking_dropped` on what the edit broke, and a search whose `tool_reference`
  the API accepted, after which the model called the deferred tool. **Enforcement, read with a probe on Haiku 5.5:** this
  account is not enforced by default (an edited replay answered 200, and with the header alone `thinking_mismatch_allowed`);
  Orrery's `drop_block` opts its requests in, so they behave as on an enforced account. `clear_at` and `system` messages do not
  apply to Haiku.
  **Run 2026-11-06, approved by the user, through a local forwarder that read each response.** A private build had the
  endpoint guards open so the operations went through it; nothing of that is in the tree. `claude-sonnet-5-5`, one session, 24
  requests, all 200:
  - a load: `load` was the model's first call, unasked (also on `claude-fable-5-1`, with the operations off);
  - a clear: `applied_edits` reported 3, then 6 tool uses, 4,230 tokens (12 and 8,436 in the run before it);
  - a compaction: by hand, in a turn and at a turn's start. Blocks the edit broke came back as `thinking_dropped`,
    `prefix_binding_mismatch`, and nothing was refused. An honest replay answered `input_transformations: []`;
  - accepted by the API: `system` messages, `defer_loading`, `exclude_tools`, `block_binding`.
  **`clear_at`, one request on `claude-sonnet-5-5`, approved by the user:** the shape the builder writes, under its beta, sent
  directly and not through the binary, answered 200. That proves the API takes it, not that the section is gone at the next
  user message; the rest rests on recorded requests. Fable 5.1 ran only with the operations off.
  **What the run found, all fixed here, each with a test:** signed reasoning was never sent back, because a process
  extension builds a provider per stream (Anthropic, Gemini, OpenAI); the host assumed `cache: false`, so Claude was never
  cached; `message_delta` repeats the input counts, so tokens and cost were double; a counter's guess ran 1.7x low, so a window
  overflowed before compaction (the model's own count now corrects it); the server's report was added up, though it clears
  anew on each request; and `grep` searched `sessions.db-wal`.
- **Tests:** recorded requests per provider; the prefix of each request is byte-identical to the last between
  checkpoints.
- **Docs:** `use/providers.md`, `extend/context-and-memory.md`.

### 7 · Compaction, clearing, `/context`

- [x] `compaction.at`, checked before each pass (0120 §2).
- [x] `/compact [N] [prompt]` and `orrery session compact` (0120 §2).
- [x] The prompt in the summary and, from a person, in the top (0120 §3).
- [x] The rebuild at a checkpoint (0120 §4), and what follows it (0120 §6).
- [x] Clearing (0119 §2) and its notice.
- [x] `/context` and `orrery context <session>` (0115 §7).
- [x] The host sends the marker, the notice and the grid; ratatui, Ink and `@getorrery/chat` draw them. Ink matches
      ratatui's snapshots.
- **Tests:** `run -p`, `--json`, `serve` + `attach`, and ConPTY at 80 and 40; a person's prompt in the recorded `system`;
  the model's prompt never there; a failed compactor leaves history unchanged; a turn in flight waits.
- **Docs:** `extend/context-and-memory.md`, `use/sessions.md`, `use/tui.md`, `reference/cli.md`,
  `reference/config-keys.md`, `extend/the-loop.md`.

### 8 · Your override, over the wire

- [x] `context/top` in `wire.rs` and `context-api.json`, with `limits.interceptorMs."context.top"` (0115 §5).
- [x] `compactor/compact` may answer `top` (0120 §4).
- [x] The Rust and TypeScript SDKs, each with a binding test.
- [x] A `context.top` session entry; replay shows it.
- [x] An example extension with a `top` and a compactor, with a fixture.
- **Tests:** the example under `run -p --json`, `serve` and ConPTY; a builder that times out at `start` and at `turn`;
  an answer too big for the window.
- **Docs:** `extend/context-and-memory.md`, `extend/the-loop.md`, `extend/context-api.md`, `extend/first-extension.md`.

## Not in this plan

Written down so they are not picked up by accident: a default offer that changes by task, semantic tool search, rules by
file path, `SYSTEM.md`, `.claude/skills`, `skill.run`, attaching file contents after a checkpoint, server-side
compaction, clearing by price, and sub-agents replacing the base prompt.

## Risks

- **Index-only skills:** a model can skip a skill it should have read. Step 3 measures it. If it fails, the index's wording
  changes first.
- **Clearing and compaction lose detail.** The thread and the store keep everything, but the model does not see it.
- **The Claude check cannot be proven on a mock.** Step 6 needs one real call, approved first.
- **Moving the root** is the riskiest change for existing users: state and trust both follow it. Release notes say so.
- **Client work:** steps 3, 4, 5 and 7 change all three clients in one change (decisions 0096 and 0101).
- **A base prompt is opinion.** It can make a model worse. It is measured, and replaceable from the first day.
- **Pi and Claude Code move fast.** The comparison in the decisions is dated 2026-11-06.

## State

Built 2026-11-06, in the working tree, uncommitted until the user reviews it. Proof: `orrery-harness/tests/context_plan.rs`,
`orrery-cli/tests/context.rs`, `orrery-cli/tests/conpty/context.py`, `ratatui/tests/plan49.rs`, `ink/test/catalog.test.tsx`,
`chat-angular/test/context-states.spec.ts`, Anthropic's `tests/request.rs`.

Open:

- **`H2-Sessions-40` on the Design canvas** is 25280 tall there and 27229 in `design/`: that board is plan 43's, and only moved here.
- **The ADE and the phone.** The ADE's agent view (`ADE-18`) waits for its bump to `@getorrery/chat`; the phone (`Phone-05`)
  is not built. Both stay marked "not built · plan 49".
- **A small local model skips an index-only skill.** On Claude the model loaded it first thing in each run (step 6). What to do
  for small models is the user's call; `/skill:<name>` always applies.

Known limits of the clients: a cleared note adds one row to a folded call; inline mode with no screen doc draws no notes; the ADE and Cloud prototypes' slash lists lack `/context` and `/skill:`. After a resume, what a provider cleared is drawn from its count, oldest first.
