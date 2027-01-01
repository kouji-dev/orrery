# The loops, run by a script

A script owns the order of work. It starts one small Claude Code session per stage, checks facts after each
stage, and lands the result. No skill, no CLAUDE.md and no memory reach a stage session: its job is its prompt.

```text
node .orrery/loop.mjs doctor              is this computer ready
node .orrery/loop.mjs build [--max N]     builder: runs until nothing is ready (or N runs)
node .orrery/loop.mjs ideate [--max N]    ideator: rounds until 40 ideas wait for you (or N rounds)
node .orrery/loop.mjs ideate --from PAGE  ideator: an idea for each feature of a page you name, however many ideas wait
node .orrery/loop.mjs runs                the runs and where each one stands
node .orrery/loop.mjs show RUN            one run's card
node .orrery/loop.mjs deliver RUN         you accept it: it goes to main on origin, with the runs it is built on
node .orrery/loop.mjs sendback RUN "why"  build it again with your remark
node .orrery/loop.mjs drop RUN "why"      delete its branch, its items wait again
node .orrery/loop.mjs index               write .orrery/index/ideas.idx and map.md, and Serena's symbol cache of this folder
node .orrery/loop.mjs check | prove       (used by the script and by a build session) compile or test a run on the bench
```

## Builder

`take -> design -> build -> prove -> review -> land`

| Stage | Who | Reads | Returns | Gate after it |
|---|---|---|---|---|
| take | script | the bucket | up to 5 items | only what you kept, plus `fixesPerRun` standing fixes |
| design | session, read-only | the items, the map | `design.schema.json` | 150 lines at most, files and tests named, paths exist, a conflict with a decision plans a proposed one |
| build | session | the design, its files and ranges | `build.schema.json` | every named file changed, no other without a reason, tests written, docs page touched, comment share |
| prove | script, on the bench | the changed files | pass, or the failures only | every covering test passes |
| review | session, read-only | the design, the diff | `review.schema.json` | no important finding left |
| land | script | | one commit on `run/<id>`, a card | |

- A design that conflicts with a decision is built with a new decision of status proposed, and the card asks you to accept it. A design that would break an invariant is parked.
- A design that finds every item in the code already fills `built` with the proof, a file and its lines for each item. Nothing is built: the run lands as one commit with the bucket lines alone (`chore: built already, ...`), and the card shows the proof for you to check.
- A build may leave the design, with a reason: a file it changed that the design does not name goes in `outside`, and a file the design names that must not change goes in `unchanged`, with the file that holds its change. The reviewer reads both lists and judges them; the card shows the second.
- A docs page, a board in `design/` and a `CHANGELOG.md` need no reason: the rules of the repository ask for them in every change.
- A gate that fails sends the work back to the same session with the reason, `rounds` times at most. Then the run is parked with its reason on the card.
- The tests get their rounds again each time fewer of them fail than ever before in the run, up to three times `rounds` proofs in all: a session that gets there is not parked one test short.
- A parked run that is sent back and lands is still one commit: its `wip: parked` commit is taken into it.
- A run has its own branch `run/<id>` and its own worktree under `loop.worktrees`. Nothing is pushed before you accept it.
- A run starts from the newest landed run that is not in `base` yet, so it has what the runs before it made: a fix is made once, and the runs merge in their order without conflicts. With none waiting it starts from `base`. `runs` says where the next one starts.
- `git diff` on a run's card shows its own change alone. Three answers: `deliver`, `sendback`, `drop`.
- `deliver RUN` is your yes, said once: the run goes to `base` on origin with the runs it is built on, and the `base` of this computer moves too. It is a fast-forward and never forced. Nothing goes during a release.
- When `base` has moved on origin, `deliver` merges it in and runs on the bench the tests that cover all that goes. A conflict or a failing test stops it with nothing pushed.
- Runs that wait for your answer, and runs that are parked, never hold the next one. `build` prints a line as each run lands or is parked: follow its output to read a card while it goes on.
- A run that is sent back after newer runs landed beside it (a parked run, most often) first takes the newest one in. It is then built and proven on top of it, and the next run starts from it. When the two do not merge it stays where it was, and `runs` names it.
- The build does not wait for your answer: it goes on with the next items. An idea that waited for a delivered one (`after`) is free at once, before this folder pulls.
- `loop.startFrom` names a branch that joins runs by hand, for runs that are not built on each other. The next run starts there, and runs that do not hold that branch are passed over. Once `base` holds the branch the key does nothing; a branch that does not exist stops the build with that message.
- A run that later runs are built on cannot be dropped: its work is in them. Drop the newest first, or send it back.
- Cargo and tests run only on the bench (`<worktrees>/bench`), one at a time, with `CARGO_TARGET_DIR` as it is set.
- The bench runs what covers each changed file, and the test files the build names in `tests`, changed or not. A file in a crate that is no code (a text compiled in with `include_str!`, a fixture) is covered by the Rust files of that crate that name it.
- What needs no Keep from you: a crash, a priority 1 security problem, a bug that names a failing test (`failing`). Everything else needs `kept`.
- Past `unreviewed` run branches not merged into `base`, only fixes and kept items of priority 1 are taken.
- A session changes files with Edit and Write, deletes with `git rm` and moves with `git mv`. Every other shell write is refused.

## Reading code by symbol (Serena)

A stage whose row says `"mcp": "serena"` gets five tools: `get_symbols_overview`, `find_symbol`, `find_referencing_symbols`,
`find_implementations`, `find_declaration`. Nothing else of Serena is shown to the session (`loop/serena-read.yml`).

- Install once: `uv tool install serena-agent`. The script finds it on PATH or in `~/.local/bin`. Without it, stages use Read and Grep.
- `node .orrery/loop.mjs index` builds the cache of this folder (`.serena/`, not in git). A run starts from a copy of it.
- To turn it off, take `"mcp"` out of the stage's row in `.orrery/config.json`.

## Ideator

`scout -> screen -> validate -> bucket`. See `ideator.mjs`.

- **By itself** (`ideate`): products take turns. A scout looks where it chooses and returns `ideasPerScout` ideas at most (`stages/scout-looks.md`). It rests while `inbox` ideas wait for your verdict.
- **From a source you name** (`ideate --from https://example.com/features`, or a file of this repository): `survey` lists every feature of the source, and scouts take them `ideasPerScout` at a time (`stages/scout-source.md`). Each feature gives an idea, or a line that says why not. Then the same two judges.
  - `inbox` does not hold it, and no number bounds the ideas: you asked for them.
  - It prints a line for each feature that gave no idea, each idea known already and each idea a judge refused, then the count of each.
  - Stopped halfway, the same command goes on where it was.
- An idea whose title says almost the same as an open idea, or as one you dropped, stops before any judge.

## Rewriting the loops

The old guard (`.orrery/guard.mjs`) asks before a change of the loops' own files, and refuses it inside a running loop.

- On the branch `feat/enhance-loop`, while no loop runs in the folder, it asks and refuses nothing.
- `ORRERY_GUARD=ask` in the environment: what it would refuse becomes a question that waits for your answer.

## Files

| File | Job |
|---|---|
| `.orrery/config.json`, key `loop` | every number: limits, caps, the model, effort, tools and budget of each stage |
| `loop.mjs` | the commands above |
| `loop/conf.mjs` | config and paths; the settings, environment and MCP servers of a stage session |
| `loop/session.mjs` | starts one stage session and reads its answer |
| `loop/runs.mjs` | a run's folder, branch, worktree, commit and card |
| `loop/builder.mjs`, `loop/ideator.mjs` | the order of stages |
| `loop/gates.mjs` | the checks after each stage |
| `loop/bench.mjs` | a run's state on the bench; which commands cover which files |
| `loop/guard.mjs` | the hook before every tool call of a stage session: refuses, and says what to type instead |
| `loop/index.mjs` | `ideas.idx` and `map.md` |
| `loop/serena-read.yml` | which of Serena's tools a session sees |
| `loop/stages/<stage>.md`, `<stage>.schema.json` | a stage's job (40 lines at most) and the shape of its answer. `<stage>-<task>.md`: the part of a brief that differs by task, counted with it |
| `.orrery/runs/<id>/` | `run.json`, `design.md`, `prove.json`, `card.md`. Not in git |
| `.orrery/index/` | generated. Not in git |

## Module contract

Every module is ESM, Node 20.11 or later, no dependency. Paths use `/`. A function that can fail returns `{ ok: false, reasons: [...] }` or throws an `Error` whose message says what to do.

```js
// conf.mjs (written)
home, conf, paths { home, runs, index, stages, worktrees, bench, guard, cli }
stage(name) -> { name, model, effort, tools, mcp?, budget, writes }
settingsFor(stage, cwd) -> object for --settings;  mcpFor(stage, cwd) -> { mcpServers };  envFor(stage, runId, cwd) -> env;  findSerena();  usesSerena()

// git.mjs (written)
git(dir, ...args), quiet(f), exists(dir, ref), changed(dir) -> [{ path, status }], snapshot(dir) -> sha, addedDiff(dir, files?) -> text, stat(dir) -> [{ path, added, removed }]

// session.mjs
findClaude() -> path                       // ORRERY_LOOP_CLAUDE overrides it: a .mjs path is run with node (the tests' stub)
buildArgs({ stage, settingsFile, mcpFile, schema, resume, sessionId }) -> string[]      // pure
buildPrompt(stage, vars) -> string         // stages/<stage>.md with {{name}} replaced; a missing name throws
runStage({ stage, cwd, prompt, run, resume }) -> Promise<{ ok, output, text, sessionId, costUsd, usage: { in, out, cacheRead, cacheWrite }, denials: [], turns, ms, error }>
                                           // output = the answer in the stage's shape. ok is false when the session failed or gave no such answer.

// runs.mjs
nextRunId() -> 'run<N>'                    // after the highest number in the bucket and in .orrery/runs
chain() -> { ref, lacks: ['run<N>'] }      // where the next run starts, and the landed runs that wait and are not in it
openRun({ subject, items, base }) -> run   // writes run.json, makes branch run/<id> and its worktree. base: chain().ref
loadRun(id), saveRun(run), listRuns() -> run[]
record(run, { stage, round, ok, reasons, sessionId, costUsd, usage, ms })     // appends to run.stages and saves
land(run, { subject, body }) -> sha        // bucket lines + one commit on the branch, card, worktree removed
park(run, reason)                          // card with the reason; worktree removed; branch deleted when it holds no commit of its own
drop(run, reason)
deliver(run, prove) -> Promise<{ sha, runs: ['run<N>'], local }>     // pushes to conf.base on origin; prove = bench.prove, called only when the base has moved
card(run) -> markdown
spent(stages) -> number                    // USD of these records. A resumed session reports its cost since it began, so a session counts once
unreviewed() -> string[]                   // run branches not merged into conf.base
// run = { id, subject, items: [{ id, title, kind, priority, detail, kept }], base, start, branch, dir, status: 'open'|'landed'|'parked'|'dropped', stages: [], sessions: { design, build, review }, reason?, sha?, at }

// gates.mjs (pure)
kindOf(path) -> 'source'|'test'|'docs'|'mockup'|'decision'|'plan'|'product'|'loop'|'other'
designGate(design, { caps, fileExists }) -> { ok, reasons }
buildGate({ design, answer, changed, diff }, { caps }) -> { ok, reasons }        // changed from git.changed, diff from git.addedDiff
reviewGate(review) -> { ok, reasons }
commentShare(diff) -> { lines, comment, share }                                   // added non-blank source lines only

// bench.mjs
plan(changed, { root }) -> { check: [cmd], test: [cmd], skipped: [{ path, why }] }     // pure. cmd = { cwd, bin, args, covers: [paths] }
check(runDir) -> Promise<{ ok, commands: [{ line, ok, ms, tail }], skipped }>           // mirrors the run to the bench first
prove(runDir, { also }) -> Promise<same>                                                // also: test files to run, changed or not

// guard.mjs
decide(input, ctx) -> { deny: 'reason with the fix' } | null     // pure. input = the hook's JSON; ctx = { stage, runDir, home, caps, sizeOf(path), webCalls }

// index.mjs
ideasIdx(items) -> text;  map(root) -> text;  writeIndex() -> { ideas, map }    // paths written

// builder.mjs
take(all, { unreviewed, taken, built }) -> { items, subject } | null     // pure. built: ids that count as built, whatever the bucket says
build({ max }) -> Promise<run[]>
// ideator.mjs
ideate({ max }) -> Promise<{ rounds, added }>
ideateFrom(source) -> Promise<{ read, added, refused, left, known }>                 // counts: features read, ideas added, refused by a judge, features with no idea, ideas known already
```

## Limits

- **A headless session cannot ask you anything.** Its questions go on the run card; the build does not wait.
- **A fresh session per stage reads again** what the last one read. The design hands over files and line ranges to keep that small.
- **The guard reads a command's text,** not what a script inside it does. Cargo, tests and commits are therefore done by the script, and a session's shell is an allow list.
- **The gate takes a build's reason as given.** It checks that `outside` and `unchanged` carry one, not that it is true: the reviewer and you judge it. Docs pages, boards and changelogs pass with no reason at all, so a build can change one the run has nothing to do with.
- **A run that fails `rounds` rounds is parked,** not forced through. Its branch stays when it holds work.
- **Runs are built on each other, so they are reviewed in their order.** A run cannot be accepted without the runs under it, and a fault in one is in every run after it until it is fixed.
- **A run that is sent back after a later run started from it** gets a commit that the later runs lack. So does a late run when another run lands during its send-back, or when the two do not merge. `runs` names them. They meet in `base` when both are delivered, with a merge that is proven; to join them before that, merge them into one branch and name it in `loop.startFrom`.
- **A run that took another in is more than one commit:** its own, the merge, and its `wip: parked` commit when it had one.
- **Past `unreviewed` runs that wait (15), the build takes fixes and kept items of priority 1 only.** That is the one way waiting runs slow it down.
- **The chain does not follow `base`.** What reaches `base` while runs wait is not in the next run, and merging the runs is then a merge, not a fast-forward.
- **An idea that waits for another idea (`after`)** waits until that one is in `base`: a landed run that you have not accepted does not free it.
- **`deliver` is the approval.** The script does not know what you agreed to: whoever types the command says so, for the run and for every run under it. It never runs by itself, and a run is never delivered because it landed.
- **A delivery publishes.** The repository is public: the code, the proposed decisions and the docs pages of features that are not released yet go online with it.
- **A fast-forward is delivered without a new proof:** each run was proven when it landed, on the runs under it. Only a `base` that has moved is proven again, and then by the covering tests alone, never a whole suite.
- **The `base` of this computer does not move while a folder has it checked out.** `deliver` says so; pull there.
- **This folder is not pulled by the script.** Its files stay as they are until you pull `base` in it.
- **The map and Serena's cache are of this folder,** not of the runs that wait: a file they added is not on the map, and is indexed in the run.
- **The bench does not know which tests failed before the run.** A test that already fails on the base and sits in a file the run touches is the run's to fix, and costs it rounds. Failing tests are counted from the output's lines (`... FAILED`, `not ok`), which is a measure of progress and no exact number.
- **"Built already" is the design session's judgment,** from reading the code: no test runs for it. The gate only checks that the proof names a file that exists. Such a run cannot be sent back: drop it and its items wait again, and write on the idea what is missing, or the next design says the same.
- **A file that is no code is found by its name only.** The bench looks for the file's name in the Rust files of its crate (`src/` and `tests/`). A file read through a path built at run time, named from another crate, or used by a script has no command: the card says so, and it is yours to check.
- **The bench is one folder:** two proofs never run at once on a computer.
- **A crate that names its test programs** (`autotests = false`, as the desktop app) has a test file run through the program that lists it: `--test it -- keys::`. The list itself runs only the tests written in it. A program placed with `path =` is not followed, and a file no program lists is named on the card as never run.
- **The cost on a card is Claude Code's own figure at API prices,** not a charge. A round that resumes a session adds only what that round cost.
- **The bench sets no processor affinity.** Cargo and tests inherit it from the shell that starts the script: set it there when Windows puts builds on the slow cores.
- **No key in the environment.** The script removes `ANTHROPIC_API_KEY` before it starts a session, so runs use your login.
- **End-to-end specs are named, not run,** unless `loop.bench.e2e` is true: they need a built app.
- **Bugs need your Keep** until something records a failing test for them.
- **Serena only reads.** Its edits save through the language server, and rust-analyzer then runs `cargo check` in the run's folder. So edits stay with Edit and Write.
- **Serena starts rust-analyzer in the run's folder,** which compiles the build scripts there into `CARGO_TARGET_DIR`. That is cargo outside the bench, small, once per run.
- **Serena's cache is copied into every run:** 129 MB here, deleted with the run's folder. Without the copy the first symbol search indexes the whole repository (181 s here, 24 s with it).
- **Serena's REPL is off** (`--agent-interface tools`): it runs Python, which the guard cannot read.
- **The validator has no web tools.** It checks an idea against the code, not its links: those are listed under "Not checked" in the idea's detail.
- **A source has no cap.** It costs one scout session for each `ideasPerScout` features and two judge sessions for each idea: a page of 55 features is about 10 scouts and up to 110 judges. The first line says how many features there are: stop it then if that is too many, and the place is kept.
- **What a scout leaves out of a source is printed, not stored:** keep the output. Ideas that a judge refused are in the private pool, with the reason.
- **The survey reads what the page shows.** A feature behind a login, drawn by a script, or on a page nothing links to is missed, and a session has `caps.webCalls` web calls (30). What it could not open is printed.
- **A second source replaces an unfinished one,** and says how many of its features stay unread.
- **"Almost the same" is measured on titles** (8 words of 10). An idea you dropped can come back under other words: the scout reads open ideas only.
- **The ideator has no tournament.** Every feature that passes the four tests and the validator reaches you: nothing ranks good features against each other.
- **One run at a time.** Two `build` commands at once would take the same items.
- **The old loop is still here** (`workflow.md`, `step.mjs`, the skills). Both must not run on the same bucket at once.
