# 0027 · Two private repositories, public releases and registry, builds inside the free allowance

**Status.** accepted, settled with the user on 2026-10-29; §3 amended by
[0032](0032-sdks-on-npm-and-crates-io.md) (the packages are published, the copy goes); §2's "CI tests run on pull requests" amended by
[0033](0033-ci-tests-run-on-main.md) (tests run on `main` and by hand)
**Date.** 2026-10-29
**Amends.** nothing in the platform docs. The repository layout in `CLAUDE.md` changes with
[plan 15](../plans/15-ade-in-its-own-repository.md).

## Context

- One private repository, `kouji-dev/orrery`, holds everything: the harness, Orrery Cloud, the ADE,
  the site and the mockups. Its releases are built there and published to the public
  `kouji-dev/orrery-releases`.
- The ADE releases v0.24.10 and v0.24.11 were never published. Both runs failed with "Artifact
  storage quota has been hit".
- GitHub Free gives one allowance per account, shared by every private repository: $12 of runner
  time and 500 MB of storage (artifacts and Packages) a month.
  - The workflows kept installers and extension packs as 90-day artifacts: 1.5 GB on average in
    September.
  - macOS minutes cost ten times Linux ones. They took $8.74 of September's $12.
- The owner wants:
  - the ADE in its own repository;
  - everything private except the releases and the registry;
  - no paid build infrastructure.

## Decision

1. **Four repositories.**

   | Repository | Visibility | Holds |
   |---|---|---|
   | `kouji-dev/orrery` | private | the harness, Orrery Cloud, `ui/`, the site (`landing/`, `docs-site/`), `design/`, these docs |
   | `kouji-dev/orrery-ade` | private, new | the ADE, its workflows and its release scripts |
   | `kouji-dev/orrery-releases` | public | every binary and update feed: the ADE's `latest.json`, `harness-latest.json`, `changelog.json`, the extension packs |
   | `kouji-dev/orrery-registry` | public, when built | the extension index ([harness decision 0065](../../harness/docs/decisions/0065-extensions-listed-and-verified.md)) |

   The ADE's updater endpoint stays `orrery-releases/releases/latest/download/latest.json`, so
   installed apps don't notice the split.
2. **Builds run on GitHub-hosted runners in the private repositories, inside the free allowance.**
   - Artifacts passed between jobs are kept one day and deleted once published.
   - The Cloud workflows (`cloud`, `node-image`, `universal-image`, `relay`) run only by hand until
     Cloud work resumes.
   - CI tests run on pull requests and only for the part that changed. The full suites stay local.
   - macOS is built only by a release that ships macOS.
   - A card with a small Actions budget is the insurance against being blocked.
   - No build server before Cloud. Once Cloud runs, its host builds the images too.
   - Private code is never built in a public repository.
   - A self-hosted runner is never attached to a public repository.
3. **The ADE carries a copy of the shared TypeScript packages.**
   - What it copies:
     - `@orrery/protocol`, `ext`, `client`, `cells`, `anim`, `chat`, `styles` and `ui` (~2 MB of
       source);
     - the conformance fixtures its tests read (~3 MB).
   - They live in `orrery-ade/vendor/orrery/`, in the same relative layout as in `orrery`.
   - `scripts/sync-orrery.mjs` copies them from an `orrery` checkout and stamps its commit.
   - They are edited only in `orrery`.
   - They stay source, used through the pnpm workspace as today. There is nothing to build,
     publish or authenticate, and every worktree has them.
4. **The site, the docs app and the mockups stay in `orrery`.**
   - An ADE change a person can see lands with a paired pull request there: the mockups and
     `docs-site/ade/`.
   - The ADE's release asks `orrery` to redeploy the site.
5. **ADE packs come from upstream.**
   - Each index entry holds the upstream URL, our sha256, the archive type, the entry file and the
     launch command.
   - One generic installer downloads, checks and unpacks any of them.
   - rust-analyzer, Node, the Temurin JRE, jdtls, pyright and typescript-language-server are no
     longer rebuilt or re-hosted.
   - Grammars and gopls are still built, because upstream doesn't ship them as binaries.

## Consequences

- [Plan 15](../plans/15-ade-in-its-own-repository.md) moves the ADE out with its history.
- `CLAUDE.md` in each repository describes its own layout. The design-sync and docs rules gain the
  paired pull request.
- Each repository builds into its own cargo target folder. The shared-target script keys the folder
  on the repository.
- Cost: $0 a month while usage stays inside the allowance. Hosting on `orrery-releases` is free at
  any size.
- The pack work (§5) gets an `orrery-ade` plan of its own.

## Open questions

- **Extension authors can't follow links into a private repository.**
  - `docs-site` links to `github.com/kouji-dev/orrery/tree/main/harness/...` in
    `automate/sdk.md`, `extend/clients.md` and `extend/first-extension.md`.
  - `start/install.md` offers `cargo install --git` on the same repository.
  - The SDKs and the examples need a public home before third-party extensions are invited.
- **Windows signing:** Azure Artifact Signing ($9.99 a month, open in the EU to registered companies
  only), or unsigned.
