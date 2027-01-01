# Orrery: how we work here

**Orrery is a harness creator.** A user customizes a harness at every level (providers, tools, context, memory,
permissions, commands, UI, orchestration, the flow of the loop itself) and what they build runs as a first-class
`orrery` harness. The built-in harness is the default assembly of the same parts. What stays fixed is the boundary: the
invariants.

- **Sources of truth, in order:** `harness/docs/vision.md`, `harness/docs/decisions/`, then
  `harness/docs/architecture.md` where no decision amends it. A decision is cited here by its number:
  `harness/docs/decisions/NNNN-*.md`. The platform (desktop app, relay, Cloud, phone) keeps its
  own in `docs/`, under the same rules.
- **Two products** (0195): **Orrery Desktop** is
  the app (`harness/clients/desktop`, on the library `harness/clients/app`, on Native Shell) and `orrery` is the harness,
  in the terminal. The app's config file is `config-ade.toml`; nothing else is called ADE
  (0196).

## What holds everywhere

- **Everything is customizable; the boundary is not.** An invariant changes only by a decision.
- **Everything that runs is an extension; the core is the boundary**
  (0099). Host code, never published:
  `harness/core/crates` (the policy engine, consent and trust stay here). What creators build with, published to
  crates.io or npm: the SDK. What a person installs, clients and the session store included: an extension with an
  `orrery.toml`, published as release zips. Samples: examples, never published.
  Plan 44 moves the folders; until then, follow the
  rule inside today's folders.
- **UX and DX are the product.** They are checked before building, never after.
- **Abstract UI, one experience.** The harness declares layout, order, keys and states; every client honours them,
  proven by conformance fixtures.
- **UI ground rules** (0091): the TUI first; extensions compose
  catalog components and never draw; new component types only in a person's own client; one fallback order everywhere.
- **One client on Native Shell** (0141): the desktop app is
  written in JSX, as extensions' views are; every agent CLI it knows comes from a launcher extension
  (0148); its setup is `config-ade.toml`
  (0146). `@getorrery/chat` is frozen (fixes
  only). Ink is retired (0154): nothing lands in it.
- **The app is held to ratatui's catalog.** A change to what ratatui draws, its keys or its states lands in
  `harness/clients/app/ui/catalog` in the same change, and the app shows what ratatui's snapshots show for every
  conformance scenario (`harness/clients/app/tests/catalog.rs`).
- **One list of extensions, two groups** (0144):
  Workspace (every agent in the desktop app) and Orrery agent (only Orrery's own). A language server is an extension.
  Every screen that lists extensions says which group.
- **Configuration is the setup** (0003): whatever a command, a
  flow or the UI configures is a key in `config.toml`, and writing the key by hand does the same. Both routes are
  documented and tested. Only runtime state lives outside config: OAuth tokens, sessions, trust. A literal `apiKey`
  only in the user layer; `"$VAR"` anywhere.
- **Defaults cost nothing.** A part nobody uses adds no work, no round trip, no token.
- **No slop, never lazy.** Text, code and design are made with reasoning and taste, and every part can say why it is there:
  - **before:** open the real source (the code, the screen, the page) instead of guessing, and think of a second way before taking the first;
  - **text:** one concrete thing in each sentence, in plain words. Out goes what would fit any product, what sells, and what says it twice;
  - **code:** it solves the cause and reads like the code around it. No copied block, no option nobody asked for, no comment that repeats its line;
  - **design:** the app's own parts and sizes, real content, every state (empty, long, failed), and one thing that stands out. No decoration, no filler;
  - **after:** look at the result as the person will, beside the best one you know. "Good enough" means do it again. Finish every part, or say which one is missing.
- **Fail loudly, with the fix.** Every error says what to do next.
- **Speed and safety, by pattern.**
  - Nothing slow on the UI thread; nothing read from disk twice when it can be cached and invalidated; no polling when
    an event exists; nothing runs while hidden; every map, queue and log has a bound.
  - Every input that crosses a boundary (a view, an extension, a repo's files, the network, another local user) is
    checked in core, by type and not by matching text, and fails closed.
  - A pattern that fits (a cache with its invalidation, a typed error, a registry that forgets what closed, a trust
    check) is written once and used everywhere. A new one is named in the impact check; a place that does not follow
    an existing one is a bug.

## Before building

1. **Read** `vision.md`, every decision the change touches, and the area's plan.
2. **Impact check**, in the plan or the reply: the levels, invariants and decisions touched, and whether anything breaks.
   - **UX:** what the person sees first, what the keys do, loading, failure (the message says what to do), empty, 80
     and 40 columns, no colour; no flicker, jump or lost scroll. Match the best agent CLIs and say where we differ and why.
   - **DX:** discoverable, the obvious name, a mistake fails with the fix, a working example and a fixture, declarative
     rather than reimplementing our logic.
3. **Conflict → stop and ask.** Never break an invariant, reverse a decision or route around one silently.
4. **Design first.** Anything a person sees gets its mockup before it is implemented, in every client that draws it:
   the TUI, the desktop app, Cloud web, the phone.

## In the same change

| What changed | What changes with it |
|---|---|
| Anything someone can see, type, configure or build against | Its page in `docs-site/`: how to use it, then **Limits** (restrictions, drawbacks, edge cases). Every command is in `reference/cli.md`, every key in `reference/config-keys.md`, every variable in `reference/environment.md`. A new page has `section:` front matter |
| Something removed, renamed or deprecated | The old text goes too. A deprecation says, where it is used, what replaces it and when it goes |
| An app's UI | Its board in `design/` (`*.dc.html`, served by `pnpm design`). A changed board changes every app that draws it. A board drawn ahead of the code says "not built" on the board and in its plan. With access to the maintainers' Design canvas, a change goes to both, and a newer canvas is synced in first |
| Something a person sees or types in the terminal or on the site | Its clip (platform decision 0038, `videos/README.md`, the `video-script` skill): `videos/scripts/demos/<id>/video.yaml` with a `say:` under every `caption:` (the voice, the bed and the effects come from the pipeline), rendered, embedded in its page, and its row in the Clip coverage of `docs/plans/20-videos-pipeline.md`. A changed flow renders again (`pnpm videos:stale`). A topic with no clip says why in its row. Cannot render: mark the row `to render` and say so. Never embed a clip that does not exist |
| A discussion the user calls settled | A new `decisions/NNNN-<slug>.md` (format in `decisions/README.md`), its row in `vision.md` §5, and `vision.md` itself when a level or an invariant moves. An accepted decision is never edited: a new one amends or supersedes it, and the old one's status says which |
| An extension's name or description | `[listing] title` and `description` in its `orrery.toml`: what the person gets, in their words, brands spelled as their owners spell them, never a crate name or how it is built; a title whenever the id title-cased reads wrong. Its id: lowercase words joined by `-`, never a semver, never prefixed `orrery-`. `cargo xtask list-entries` refuses the rest (`orrery_ext_api::manifest::listing_problems`) |

- `docs-site/` is the one place people learn Orrery. `harness/docs/` and `docs/` are for building it, and link there.
- `node scripts/site/build-docs.mjs` after every docs edit: it fails on a broken link.
- Plans hold build steps, not rules.
- Say in the reply which docs pages, mockups, clips and apps a change touched.

## Testing

- Every feature has a test in **both** modes of the real binary: interactive (bare `orrery`, through ConPTY or by hand)
  and non-interactive (`orrery run -p`, `--json`, `serve` + `attach`). A mode that cannot apply refuses clearly.
- A UI change is checked in the running client, not only in snapshots.
- No paid API: the fixture provider or a local model.
- Run only the specs written or touched, one runner at a time.

## Builds

- Cargo runs from the repo root: crates by `-p`, never `--workspace`. Shared pins in the root
  `[workspace.dependencies]`; clippy config in `harness/clippy.toml`.
- Build output goes where `CARGO_TARGET_DIR` points. Docs, scripts and tests never hardcode a target folder or a path
  on someone's machine.
- **A dev build never touches the installed Orrery's `~/.orrery`.** It runs against a dev home (`ORRERY_HOME`, default
  `~/.orrery-dev`), which installs its extensions as a user's does
  (0106). The commands
  (`pnpm orrery:build`, `orrery:dev`, `orrery:where`, `orrery:reset`, `desktop:try`, `desktop:dev`):
  `harness/docs/manual-testing.md`.

## Subagents

- A task is orchestrated, not done inline: the main agent splits it, gives each part to a subagent with its own files
  and a clear brief, relays what one part learns, then integrates, runs the tests and checks the running app. A one-file
  fix or a question is done by the main agent.
- At most 5 at once, counting every level. A subagent never starts its own. Two never edit the same file in one wave.
- Haiku by default (`effort: medium`, `high` for real logic). Opus at `effort: medium` only for the hard parts:
  concurrency, protocols, transports, cross-language work.
- Subagents write and compile their tests (`cargo check -p <crate> --tests`, `pnpm exec tsc`) and never run them. The
  main agent runs them at the end, one runner at a time. ConPTY and E2E runs count as tests.

## Commits

- **None, not even a WIP commit, until the user has reviewed the working tree.**
- **The loops (`.orrery/`) are the two exceptions.** The builder makes one local commit per run on its own branch
  and carries on without waiting for the review (`unreviewedRuns` in `.orrery/config.json`). A run is pushed only
  once the user has accepted it: `node .orrery/loop.mjs deliver <run>` then sends it to `main` with no second
  question, fast-forward only, never during a release. The
  ideator's script sends its judged ideas to `main`: only `product/bucket-ideator.jsonl` and `product/ideas.md`, never
  during a release. The loops build without asking first, big features included. Where a feature conflicts with a
  decision, the builder writes the new one as **proposed** and leaves the old one untouched. An invariant stays closed
  to them.
- **`main` stays up to date.** A reviewed commit reaches `main` with its branch: `git push origin HEAD:main`
  (fast-forward only, never forced), then `git fetch origin main:main`. It is not done until local `main` and
  `origin/main` are the same commit: check it, every time. If `main` has moved, merge it into the branch first. During
  a release, add nothing to `main`: the release pushes its own commit there by SHA.

## Not obvious from the tree

- `cloud/`, `deploy/`: Orrery Cloud. Its workflows run by hand until Cloud work resumes.
- Extensions are found in `extensions.json` on `kouji-dev/orrery-releases` (public), added to by pull request; release
  zips of Orrery's own extensions are published there too.
