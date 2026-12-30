# Orrery: how we work here

## What Orrery is

**A harness creator.** A user customizes a harness at every level (providers, tools, context,
memory, permissions, commands, UI, orchestration, the flow of the loop itself) and what they
build runs as a first-class `orrery` harness. The built-in harness is only the default assembly
of the same parts. What stays fixed for every harness is the boundary: the invariants.

Sources of truth, in order: `harness/docs/vision.md`, then `harness/docs/decisions/`, then
`harness/docs/architecture.md` where no decision amends it. The platform (harness, desktop app, relay,
Cloud, phone) keeps its own in `docs/`, under the same rules. **Two products**
([decision 0195](harness/docs/decisions/0195-the-desktop-app-replaces-orrery-ade.md)): **Orrery Desktop** is the app (any agent
CLI in sessions, extensions' views; `harness/clients/desktop`, on Native Shell) and `orrery` is the harness, in the terminal.
"The desktop app" below means Orrery Desktop. Its config file keeps the name `config-ade.toml`; nothing else is called ADE
([decision 0196](harness/docs/decisions/0196-nothing-is-left-of-the-old-ade.md)).

## Ideals

- **Everything is customizable; the boundary is not.** An invariant changes only by a decision.
- **Everything that runs is an extension; the core is the boundary**
  ([decision 0099](harness/docs/decisions/0099-everything-that-runs-is-an-extension.md)). Where new
  code goes:
  - host code, never published: `harness/core/crates` (the policy engine, consent and trust stay
    here, never an extension);
  - what creators build with, published to crates.io or npm: the SDK;
  - what a person installs (clients and the session store included): an extension with an
    `orrery.toml`, published as release zips;
  - samples: examples, never published.

  The folders become `core`, `sdk`, `extensions`, `examples` in
  [plan 44](harness/docs/plans/44-everything-that-runs-is-an-extension.md); until then, follow
  the rule inside today's folders.
- **UX and DX are the product.** They are checked before building, never after.
- **Abstract UI, one experience.** The harness declares layout, order, keys and states; every
  client honours them, proven by conformance fixtures. Abstract never means "each client does
  what it likes".
- **Every UI change starts from the ground rules** in
  [decision 0091](harness/docs/decisions/0091-ui-ground-rules.md):
  - the TUI first;
  - extensions compose catalog components and never draw;
  - new component types only in a person's own client;
  - one fallback order everywhere.
- **One client on Native Shell** ([decision 0141](harness/docs/decisions/0141-one-client-on-native-shell.md)): the
  desktop app (`harness/clients/desktop`, on the library `harness/clients/app`) is written in JSX, as extensions' views are; every agent CLI it knows comes from a
  launcher extension ([0148](harness/docs/decisions/0148-every-agent-cli-comes-from-an-extension.md)); its setup is
  `config-ade.toml` ([0146](harness/docs/decisions/0146-the-app-shell-tabs-layout-keys-machines.md)).
  `@getorrery/chat` is frozen (fixes only).
- **The app is held to ratatui's catalog.** A change to what ratatui draws, its keys or its states lands in the
  app's catalog (`harness/clients/app/ui/catalog`) in the same change, and the app shows what ratatui's snapshots
  show for every conformance scenario (`harness/clients/app/tests/catalog.rs`). Ink is retired
  ([decision 0154](harness/docs/decisions/0154-ink-is-retired.md)): nothing lands in it.
- **One list of extensions, two groups** ([decision 0144](harness/docs/decisions/0144-two-kinds-of-extension-one-list.md)):
  Workspace (works with every agent in the desktop app) and Orrery agent (only Orrery's own agent). There are no
  separate IDE add-ons: a language server is an extension. Every screen that lists extensions says which group.
- **Defaults cost nothing.** A part nobody uses adds no work, no round trip, no token.
- **No slop, never lazy.** Text, code and design are made with reasoning and taste, and every part can say why it is there:
  - **before:** open the real source (the code, the screen, the page) instead of guessing, and think of a second way before taking the first;
  - **text:** one concrete thing in each sentence, in plain words. Out goes what would fit any product, what sells, and what says it twice;
  - **code:** it solves the cause and reads like the code around it. No copied block, no option nobody asked for, no comment that repeats its line;
  - **design:** the app's own parts and sizes, real content, every state (empty, long, failed), and one thing that stands out. No decoration, no filler;
  - **after:** look at the result as the person will, beside the best one you know. "Good enough" means do it again. Finish every part, or say which one is missing.
- **Fail loudly, with the fix.** Every error says what to do next.
- **Built for speed and safety, by pattern.** Every part, however low-level, is shaped for performance and
  security first:
  - nothing slow on the UI thread; nothing read from disk twice when it can be cached and invalidated; nothing that
    polls when an event exists; nothing that runs while hidden; no map, queue or log that grows without a bound;
  - every input that crosses a boundary (a view, an extension, a repo's files, the network, another local user) is
    checked in core, by type and not by matching text, and fails closed;
  - when a pattern fits (a cache with its invalidation, a typed error, a registry that forgets what closed, a trust
    check), it is written once as an abstraction and used everywhere the case occurs: no second copy, no one-off;
  - a new one is named in the impact check, and a place that does not follow an existing one is a bug.

## Before building

1. **Read** `vision.md`, every decision the change touches, and the area's plan.
2. **Impact check**, in the plan or the reply: the levels, invariants and decisions touched, and
   whether anything breaks.
   - **UX:** what the person sees first, what the keys do, loading, failure (the message says
     what to do), empty, 80 and 40 columns, no colour; no flicker, jump or lost scroll. Match
     the best agent CLIs and say where we differ and why.
   - **DX:** discoverable, the obvious name, a mistake fails with the fix, a working example and
     a fixture, declarative rather than reimplementing our logic.
3. **Conflict → stop and ask.** Never break an invariant, reverse a decision or route around
   one silently.
4. **Design first.** Anything a person sees (an element, a screen, a state) gets its mockup
   before it is implemented, in every client that draws it: the TUI, the desktop app, Cloud web, the
   phone.

## Decisions and plans

- A settled discussion ends on paper: a new `decisions/NNNN-<slug>.md` (format in
  `decisions/README.md`), its row in `vision.md` §5, and `vision.md` itself when a level or an
  invariant moves. Write it when the user says it is settled, not while it is discussed.
- An accepted decision is never edited. A new one amends or supersedes it, and the old one's
  status says which.
- Plans hold build steps, not rules. A plan moves when its steps move.

## Design stays in sync

- The mockups are `design/` (`*.dc.html` artboards, served by `pnpm design`). The apps (the
  TUI, the desktop app, Cloud web, the phone, `@getorrery/chat`, `@getorrery/ui`) match them. The maintainers
  mirror `design/` to a Design canvas: with access, a change goes to both, and a newer canvas is
  synced in first.
- **App changed → mockups in the same change.**
- **Mockup changed → every app that draws it**, before it is called done. A mockup drawn ahead
  of the code says "not built" on its board and in its plan.

## Everything is documented

`docs-site/` is the one place people learn Orrery. `harness/docs/` and `docs/` are for building
it, and link to `docs-site/` rather than repeat it.

- **Changed → documented in the same change:** anything someone can see, type, configure or
  build against (a command, flag, key, config key, variable, manifest field, wire or SDK call,
  install step, file location, an error's fix). Not done until its page says how to use it.
- **Every page states its rules and its limits:** how to use it, then its restrictions,
  drawbacks and edge cases as short points under **Limits**.
- **Deprecated → said where it is used:** what replaces it, and when it goes.
- **Removed or renamed → the old text goes too.** No page describes behaviour that is gone.
- Every command is in `reference/cli.md`, every key in `reference/config-keys.md`, every
  variable in `reference/environment.md`. A new page goes in its section, with `section:` front
  matter.
- `node scripts/site/build-docs.mjs` after every edit: it fails on a broken link.
- Say in the reply which docs pages, mockups and apps a change touched.

## Every demoable feature has a clip

Platform [decision 0038](docs/decisions/0038-docs-clips-speak-and-every-demoable-feature-has-one.md). The pipeline is
`videos/` ([`videos/README.md`](videos/README.md), the `video-script` skill).

- **Demoable:** anything a person sees or types on a surface the pipeline records: the terminal (`orrery`, its
  commands, keys and screens) and the site. Not yet: the desktop app, Cloud web, the phone.
- **Built or changed → its clip in the same change:** the script in `videos/scripts/demos/<id>/video.yaml`, rendered,
  and embedded in the page that explains it. A changed flow renders its clip again (`pnpm videos:stale`).
- **Every clip speaks and sounds the same:** a `say:` line under every `caption:`. The voice, the bed and the effects
  come from the pipeline, never from the script.
- **The list is plan 20's Clip coverage** ([docs/plans/20-videos-pipeline.md](docs/plans/20-videos-pipeline.md)): a
  new demoable topic gets its row there in the same change. A topic with no clip says why: not recordable yet, or
  nothing to watch.
- **Cannot render** (no VHS, no model key)? Write the script, mark the row `to render` and say so in the reply. Never
  embed a clip that does not exist: the docs build fails on it.

## Extension names and descriptions

What `extensions.json`, `/extensions`, `orrery ext browse`, the site and the desktop app's Add-ons show
comes from `[listing] title` and `[listing] description` in the extension's `orrery.toml`. The
crate's Cargo `description` is for crates.io and is only a fallback. The release refuses text that
breaks these rules (`orrery_ext_api::manifest::listing_problems`, run by `cargo xtask list-entries`).

- **Id** (`[extension] id`): lowercase words joined by `-` (`openai-compat`), never a semver, never
  prefixed `orrery-`.
- **Title**: what a person calls it, 2 to 32 characters, brands spelled as their owners spell them
  (`OpenAI`, `vLLM`, `LSP`), no full stop. Set it whenever the id title-cased reads wrong.
- **Description**: one sentence, 20 to 140 characters, capital letter first, full stop last. It says
  what the person gets, in their words: `Git status, diffs, commits and branches as agent tools.`
- Never in a description: decision or plan numbers, file paths, code or backticks, Markdown, crate
  or type names, how it is built (`over gitoxide`, `SSE parser`), and filler (`as an Orrery
  provider`, `shipped as a first-party extension`).
- Same rules for a third party's list entry: the list's CI checks them.

## Configuration is the setup

Whatever a command, a flow or the UI configures is a key in `config.toml`, and writing the key
by hand does the same ([decision 0003](harness/docs/decisions/0003-config-is-the-setup.md)).

- No hidden state. Only runtime state lives outside config: OAuth tokens, sessions, trust.
- Both routes for every setting, documented and tested, including that the file alone
  reproduces the flow.
- Secrets: a literal `apiKey` only in the user layer; `"$VAR"` anywhere.

## Testing

- Every feature works, and has a test, in **both** modes of the real binary: interactive (bare
  `orrery`, driven through ConPTY or by hand) and non-interactive (`orrery run -p`, `--json`,
  `serve` + `attach`). A mode that cannot apply refuses clearly, never hangs or does nothing.
- A UI change is checked in the running client, not only in snapshots.
- No paid API: the fixture provider or a local model.
- Run only the specs written or touched, one runner at a time.

## Builds

- Cargo runs from the repo root (a virtual workspace): crates by `-p`, never `--workspace`.
  Shared pins in the root `[workspace.dependencies]`; clippy config in `harness/clippy.toml`.
- Build output goes where `CARGO_TARGET_DIR` points when it is set (one folder for every
  worktree), else to cargo's default. Docs, scripts and tests never hardcode a target folder or
  a path on someone's machine.
- **A dev build never touches the installed Orrery's `~/.orrery`.** It runs against a dev home
  (`ORRERY_HOME`, default `~/.orrery-dev`), which gets its extensions the way a user's does, by
  installing them ([decision 0106](harness/docs/decisions/0106-extension-sources-and-validated-local-installs.md)):
  - `pnpm orrery:build` builds `orrery` and stages every extension in `<target>/debug/extensions`;
    it copies nothing;
  - `pnpm orrery:dev [args]` runs the build, after adding `[registry] extensionSources` (that folder)
    to the dev home's `config.toml` when missing: the first run and `orrery install <id>` install
    from the build;
  - `pnpm orrery:where` prints the dev home and the binaries; `pnpm orrery:reset` deletes the dev home;
  - `pnpm desktop:try` prepares the dev home for the desktop app, `pnpm desktop:dev` opens it.

  Guide: `harness/docs/manual-testing.md`.

## Working with subagents

- **Each task the person gives is orchestrated, not done inline.** The main agent splits it into parts that can
  be worked on separately, gives each part to a subagent with its own files and a clear brief, relays what one
  part learns to the others, and integrates: it runs the tests, checks the result in the running app and reports.
  A task too small to split (a one-file fix, a question) is done by the main agent.
- At most 5 at once, counting every level. A subagent never starts its own.
- Each owns its files: two never edit the same file in one wave.
- Pick the model by difficulty: Haiku by default (`effort: medium`, `high` for real logic); Opus
  at `effort: medium` only for the hard parts (concurrency, protocols, transports,
  cross-language work).
- Subagents write and compile their tests (`cargo check -p <crate> --tests`, `pnpm exec tsc`)
  and never run them. The main agent runs them at the end, one runner at a time;
  ConPTY and E2E runs count as tests.

## Commits

None, not even a WIP commit, until the user has reviewed the working tree. Two exceptions, both in the loops
(`.orrery/`): the builder makes one local commit per run on its own branch, never pushed, and carries on without
waiting for the review (`unreviewedRuns` in `.orrery/config.json`); the ideator's script sends its judged ideas to `main`, and only `product/bucket-ideator.jsonl` and
`product/ideas.md`, never during a release.

The loops also build without asking first, big features included, and the user reviews later. Where a feature conflicts with a
decision, the builder writes the new one as **proposed** and leaves the old one untouched until the user accepts it. An
invariant stays closed to them.

**`main` stays up to date.** A reviewed commit reaches `main` in the same step as its branch:
`git push origin HEAD:main`, fast-forward only and never forced, then the local branch too:
`git fetch origin main:main`. A push is not done until local `main` and `origin/main` are the same
commit: check it, every time. If `main` has moved, merge it into the branch first, then push. During
a release, add nothing to `main`: the release pushes its own
commit there by SHA, so a commit in between stops it. Push it once the release has finished.

## Repo layout

- `harness/`: the runtime (the `orrery` CLI and its crates); `harness/docs/`: its vision,
  decisions and plans.
- `cloud/`, `deploy/`: Orrery Cloud. Its workflows run by hand until Cloud work resumes.
- `ui/`: the shared design system. `landing/`, `docs-site/`: the site. `design/`: the mockups.
  `docs/`: the platform docs.
- Extensions are found in `extensions.json` on `kouji-dev/orrery-releases` (public), added to by
  pull request; release zips of Orrery's own extensions are published there too.
