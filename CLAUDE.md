# What Orrery is

**Orrery is a harness creator.** It gives users an abstract harness they can
customize at **every** level — providers, tools, context, memory, permissions,
commands, UI, orchestration, and **the flow of the loop itself** — and a harness
a user creates runs as a first-class citizen of the `orrery` CLI. The built-in
harness is only the default assembly, made of the same parts anyone else gets.
What stays fixed for every harness is the boundary: the invariants.

The source of truth is **`harness/docs/vision.md`** (target, levels, invariants,
decision index), then **`harness/docs/decisions/`**, then
`harness/docs/architecture.md` where no decision amends it. The ADE is one
client of the harness and lives in its own repository,
[`kouji-dev/orrery-ade`](https://github.com/kouji-dev/orrery-ade)
([platform decision 0027](docs/decisions/0027-repositories-and-builds.md)).

The **platform** — how the harness, the ADE, the relay, Orrery Cloud and the
phone fit together — has its own docs in **`docs/`** (`vision.md`,
`architecture.md`, `decisions/`, `plans/`), kept by the same rules below.

# Docs before features — always

1. **Read first.** Before any new feature or change of behaviour, read
   `harness/docs/vision.md`, every decision in `harness/docs/decisions/` it
   touches, and the plan for that area (`harness/docs/plans/`).
2. **Impact check.** State it in the plan or the reply before writing code:
   which levels, invariants (`vision.md` §4) and decisions the change touches,
   and whether it breaks any of them.
3. **Conflict → stop and ask.** If the change would break an invariant, reverse
   a decision or contradict the target, ask the user. Never change an invariant
   or a decision silently, and never route around one.
4. **Record in the same change.** A settled question gets a new decision
   (`decisions/NNNN-<slug>.md`, format in `decisions/README.md`); `vision.md` is
   updated when the target, a level or an invariant moves; the plan is updated
   when its build steps move. An accepted decision is never edited — a new one
   supersedes it.
5. **Discussions end on paper.** When a design discussion with the user settles
   something, write it into `decisions/` (and `vision.md`'s index), not only in
   chat.

# UX and DX are assessed before anything new — always

The UI is dynamic and abstract; the experience is not optional. UX (the person
using a harness) and DX (the person building one, or an extension, or a client)
are a selling point of the product, so they are checked **before** a feature is
built, not after.

1. **UX check, in the impact check.** For anything a person sees or does: what
   they see first, what the keys do right now, how it looks while it waits
   (loading), when it fails (the message says what to do), when it is empty, at
   80 columns and at 40, without colour, and whether it flickers, jumps or
   loses scroll position. Match the bar set by the best agent CLIs; say where
   we differ and why.
2. **DX check, in the same place.** For anything someone builds against — a
   component, a manifest field, a trait, a command: can they discover it, is
   the name the obvious one, does a mistake fail loudly with a fix in the
   message, is there a working example and a test fixture, and does it stay
   declarative rather than asking them to reimplement our logic.
3. **The UI contract enforces the experience.** Every component, layout or
   interaction the harness declares has a conformance fixture. Every Tier 1
   node and element (consent included) is required: a client that cannot draw
   one is not a client — refused at install and attach, naming what to
   implement, never a fallback
   ([decision 0042](harness/docs/decisions/0042-required-elements-no-fallback.md)). Abstract never means "each client does
   what it likes": the layout, the order, the keys and the states are ours to
   declare and theirs to honour.
4. **Verify it in the real thing.** A UI change is checked in the running TUI
   (or the client it touches), not only in snapshots, before it is called done.

# Designs and apps stay in sync, both ways — always

The mockups live in two places that are one design: the **Design canvas**
(`https://claude.ai/artifact/ddfd4724-f0b2-4ad3-a0ef-08f8ad928042`, files
under `project/`, read and published with the Artifact tool) and its copy in
`design/` (same file names, without `project/`). Neither the canvas, `design/`
nor the apps (ADE, Cloud web, phone, `@orrery/chat`, `@orrery/ui`) diverge.
The ADE is in `kouji-dev/orrery-ade`: its visible changes land here with a
paired pull request (mockups and `docs-site/ade/`), and a redesign here is
built there.

- **App changed → mockups in the same change.** Any change a person can see
  (layout, copy, a control moved, an empty state, a new screen) updates the
  mockups that draw it — usually a `*-00-Prototype.dc.html`, which the other
  artboards import — in `design/` in the same commit **and** on the canvas
  (read the canvas file first; publish only the files changed).
- **Mockup changed → app in the same change.** A redesign in `design/` (or
  synced in from the canvas) is implemented in every app that draws it before
  it is called done; a mockup nobody has built yet is marked as such in its
  plan, not left silently ahead.
- Say in the reply which mockups and which apps the change touched. When the
  canvas is newer than `design/`, sync it in first, then apply the change.

# Everything is documented in the docs app — always

The docs app is **`docs-site/`**: Markdown pages
(`docs-site/<section>/<page>.md`) rendered by `scripts/site/build-docs.mjs`
into `/docs` on orrery.kouji.dev (platform decision 0020 §4). It is the one
place a person or an extension author learns Orrery.

- **Changed → documented in the same change.** Anything someone can see, type,
  configure or build against updates `docs-site/` with it: a command, flag,
  slash command, key, config key, environment variable, extension or manifest
  field, wire or SDK API, install or upgrade step, where files live, and an
  error's fix. A feature is not done until its page says how to use it.
- **No page yet → add one** in the section it belongs to (`start`, `use`,
  `ade`, `extend`, `automate`, `reference`, `work-safely`, with its `section:`
  front matter). Every command is in `reference/cli.md`, every key in
  `reference/config-keys.md`, every variable in `reference/environment.md`.
- **Removed or renamed → the old text goes too.** Never leave a page
  describing behaviour that no longer exists.
- **Check it builds:** `node scripts/site/build-docs.mjs` fails on a broken
  link or anchor; run it after editing `docs-site/`.
- `harness/docs/` (vision, decisions, plans, `running-locally.md`) and
  `docs/` are for building Orrery, not for using it. They link to
  `docs-site/` instead of repeating it.
- Say in the reply which `docs-site/` pages the change touched.

# Configuration is the setup — always

Whatever a command, a flow or the UI configures is a key in `config.toml`,
and writing that key by hand does exactly the same thing
([decision 0003](harness/docs/decisions/0003-config-is-the-setup.md)).

- No hidden state: a flow saves config keys, nothing else. The only state
  outside configuration is runtime state (OAuth tokens, sessions, trust).
- Both routes, always: a setting reachable from a flow is documented as a key
  and settable by hand; a key someone can write by hand is reachable from a
  command or a flow. A feature shows both and tests both — including that the
  file alone reproduces what the flow did.
- Secrets follow the same rule: `apiKey = "…"` or `apiKey = "$VAR"` (the file
  then holds only the variable's name). Literal secrets only in the user
  layer, never in a workspace layer.

# Every feature is tested interactive and non-interactive — always

A feature is not done until it works in **both** modes of the `orrery` binary,
each with a test written for it and a run of the real binary:

- **Interactive:** bare `orrery` — the TUI in a real terminal (driven through
  ConPTY, e.g. `tui_drive.py`, or by hand), the way a person uses it.
- **Non-interactive:** `orrery run -p "…"` (and `--json`), plus `serve` +
  `attach` / the json client where the feature reaches the wire — the way a
  script, CI or another client uses it.

If a feature only makes sense in one mode, say so in the impact check and show
what the other mode does instead (a clear refusal or a fallback, never a hang
or a silent no-op). Use the fixture provider or a local model — no paid API.

# Builds go to the shared target folder — always

Every cargo build, check, clippy and test of this repo, from every worktree,
writes to **one** folder:

```
C:\Users\narut\AppData\Roaming\com.kouji.orrery\worktrees\.cache\cargo\orrery-838ed4c6\target
```

- **Never `<worktree>\target`.** A `target\` folder inside a worktree is a
  mistake (one took 28 GB); say so and offer to delete it.
- Claude's tools get it from `CARGO_TARGET_DIR` in
  `.claude/settings.local.json`. A person's terminal does **not**: every
  build step written for a person (docs, checklists, READMEs) sets it first —
  `$env:CARGO_TARGET_DIR = node ~/.claude/scripts/cargo-shared-target.mjs`,
  which prints this path.
- `orrery` is run from there: `$env:CARGO_TARGET_DIR\debug\orrery.exe`. Its
  extensions are not: `cargo xtask dev-extensions --shipped` copies them into
  `$HOME\.orrery\extensions` (decision 0069). No doc, script or test default
  falls back to `.\target` — when the variable is unset, use the path above
  or stop and say it is unset.
- Before any cargo command, `node ~/.claude/scripts/cargo-shared-target.mjs
  --check` must pass; if it does not, stop and fix it rather than build.

# Working on plan 39 — every extension a process

Rules for implementing [plan 39](harness/docs/plans/39-every-extension-a-process.md)
([decision 0066](harness/docs/decisions/0066-every-extension-is-a-process.md)). They
apply to the main agent and to every subagent it starts.

- **Pick the model by difficulty.**
  - Default to **Haiku 5.5** (`model: haiku`): `effort: medium` for a simple,
    mechanical task, `effort: high` for anything with real logic.
  - Use **Opus 5.5 at `effort: medium`** (`model: opus`) only for a task that is
    really hard: concurrency, protocol or transport design, the supervisor, or
    cross-language work.
- **At most 5 subagents at once**, counting every level. A subagent never
  starts its own subagents.
- **Split work so files don't overlap.** Each subagent owns its files; two
  subagents never edit the same file in one wave.
- **No test runs while implementing.**
  - Subagents write the tests their task needs. They may compile them
    (`cargo check -p <crate> --tests -j 6`, `pnpm exec tsc`) but never run
    them.
  - Running tests is the **last step of a wave**, done by the main agent alone,
    one runner at a time. Run only the specs written or touched; fix; rerun;
    repeat until they pass.
  - Never run two test runners at once, and never run tests from parallel
    subagents. E2E and ConPTY runs count as tests.
- **Before any cargo command,** a subagent runs
  `node ~/.claude/scripts/cargo-shared-target.mjs --check` and stops if it
  fails.
- **No commits** — not even a WIP commit. The user reviews the working tree.

<!-- rtk-instructions v2 -->
# RTK (Rust Token Killer) - Token-Optimized Commands

## Golden Rule

**Always prefix commands with `rtk`**. If RTK has a dedicated filter, it uses it. If not, it passes through unchanged. This means RTK is always safe to use.

**Important**: Even in command chains with `&&`, use `rtk`:
```bash
# ❌ Wrong
git add . && git commit -m "msg" && git push

# ✅ Correct
rtk git add . && rtk git commit -m "msg" && rtk git push
```

## RTK Commands by Workflow

### Build & Compile (80-90% savings)
```bash
rtk cargo build         # Cargo build output
rtk cargo check         # Cargo check output
rtk cargo clippy        # Clippy warnings grouped by file (80%)
rtk tsc                 # TypeScript errors grouped by file/code (83%)
rtk lint                # ESLint/Biome violations grouped (84%)
rtk prettier --check    # Files needing format only (70%)
rtk next build          # Next.js build with route metrics (87%)
```

### Test (60-99% savings)
```bash
rtk cargo test          # Cargo test failures only (90%)
rtk go test             # Go test failures only (90%)
rtk jest                # Jest failures only (99.5%)
rtk vitest              # Vitest failures only (99.5%)
rtk playwright test     # Playwright failures only (94%)
rtk pytest              # Python test failures only (90%)
rtk rake test           # Ruby test failures only (90%)
rtk rspec               # RSpec test failures only (60%)
rtk test <cmd>          # Generic test wrapper - failures only
```

### Git (59-80% savings)
```bash
rtk git status          # Compact status
rtk git log             # Compact log (works with all git flags)
rtk git diff            # Compact diff (80%)
rtk git show            # Compact show (80%)
rtk git add             # Ultra-compact confirmations (59%)
rtk git commit          # Ultra-compact confirmations (59%)
rtk git push            # Ultra-compact confirmations
rtk git pull            # Ultra-compact confirmations
rtk git branch          # Compact branch list
rtk git fetch           # Compact fetch
rtk git stash           # Compact stash
rtk git worktree        # Compact worktree
```

Note: Git passthrough works for ALL subcommands, even those not explicitly listed.

### GitHub (26-87% savings)
```bash
rtk gh pr view <num>    # Compact PR view (87%)
rtk gh pr checks        # Compact PR checks (79%)
rtk gh run list         # Compact workflow runs (82%)
rtk gh issue list       # Compact issue list (80%)
rtk gh api              # Compact API responses (26%)
```

### JavaScript/TypeScript Tooling (70-90% savings)
```bash
rtk pnpm list           # Compact dependency tree (70%)
rtk pnpm outdated       # Compact outdated packages (80%)
rtk pnpm install        # Compact install output (90%)
rtk npm run <script>    # Compact npm script output
rtk npx <cmd>           # Compact npx command output
rtk prisma              # Prisma without ASCII art (88%)
```

### Files & Search (60-75% savings)
```bash
rtk ls <path>           # Tree format, compact (65%)
rtk read <file>         # Code reading with filtering (60%)
rtk grep <pattern>      # Search grouped by file (75%). Format flags (-c, -l, -L, -o, -Z) run raw.
rtk find <pattern>      # Find grouped by directory (70%)
```

### Analysis & Debug (70-90% savings)
```bash
rtk err <cmd>           # Filter errors only from any command
rtk log <file>          # Deduplicated logs with counts
rtk json <file>         # JSON structure without values
rtk deps                # Dependency overview
rtk env                 # Environment variables compact
rtk summary <cmd>       # Smart summary of command output
rtk diff                # Ultra-compact diffs
```

### Infrastructure (85% savings)
```bash
rtk docker ps           # Compact container list
rtk docker images       # Compact image list
rtk docker logs <c>     # Deduplicated logs
rtk kubectl get         # Compact resource list
rtk kubectl logs        # Deduplicated pod logs
```

### Network (65-70% savings)
```bash
rtk curl <url>          # Compact HTTP responses (70%)
rtk wget <url>          # Compact download output (65%)
```

### Meta Commands
```bash
rtk gain                # View token savings statistics
rtk gain --history      # View command history with savings
rtk discover            # Analyze Claude Code sessions for missed RTK usage
rtk proxy <cmd>         # Run command without filtering (for debugging)
rtk init                # Add RTK instructions to CLAUDE.md
rtk init --global       # Add RTK to ~/.claude/CLAUDE.md
```

## Token Savings Overview

| Category | Commands | Typical Savings |
|----------|----------|-----------------|
| Tests | vitest, playwright, cargo test | 90-99% |
| Build | next, tsc, lint, prettier | 70-87% |
| Git | status, log, diff, add, commit | 59-80% |
| GitHub | gh pr, gh run, gh issue | 26-87% |
| Package Managers | pnpm, npm, npx | 70-90% |
| Files | ls, read, grep, find | 60-75% |
| Infrastructure | docker, kubectl | 85% |
| Network | curl, wget | 65-70% |

Overall average: **60-90% token reduction** on common development operations.
<!-- /rtk-instructions -->

---

## Repo layout

- `harness/` — the Orrery Harness runtime (the `orrery` CLI and its crates).
- `cloud/`, `deploy/` — Orrery Cloud. Its workflows run by hand only until Cloud
  work resumes (platform decision 0027 §2).
- `ui/` — the shared design system; `landing/`, `docs-site/` — the site;
  `design/` — the mockups; `docs/` — the platform docs.
- The ADE is **not here**: `kouji-dev/orrery-ade` (decision 0027). It carries a
  stamped copy of `ui/` and the harness TypeScript clients (`vendor/orrery/`), so
  a change to those packages reaches it when it runs `scripts/sync-orrery.mjs`.

**Cargo runs from the repo root.** The root `Cargo.toml` is a virtual
workspace (`resolver = "2"`); its build output goes to the shared target
folder (see "Builds go to the shared target folder"), never in
`<worktree>/target`. Name crates explicitly with `-p`. Shared version pins live
in root `[workspace.dependencies]`; add new shared deps there, not per-crate.
Clippy config for the harness crates is `harness/clippy.toml`.

```bash
cargo test -p orrery-cli          # never --workspace
cargo clippy -p orrery-cli -- -D warnings
```
