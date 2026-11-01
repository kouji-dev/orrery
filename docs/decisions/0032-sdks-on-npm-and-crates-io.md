# 0032 · The SDKs are published: `@getorrery/*` on npm, `orrery-*` on crates.io, with every harness release

**Status.** accepted, settled with the user on 2026-11-01
**Date.** 2026-11-01
**Amends.** [0027](0027-repositories-and-builds.md) §3 (the ADE's copy of the shared TypeScript
packages) and its open question "the SDKs and the examples need a public home".

## Context

- The ADE builds from a stamped copy of eight TypeScript packages (`vendor/orrery/`, 0027 §3). Every
  harness change that the ADE needs is a 400-file sync commit, and nobody outside the two private
  repositories can build a client or an extension against the SDKs.
- On npm the scope `@orrery` belongs to an unrelated package and `@kouji` to another user;
  `@getorrery` (the domain, decision 0029) is free. crates.io has no scopes; every `orrery-*` name the
  SDK crates use is free, the bare `orrery` is taken.
- A crate is refused by crates.io while one of its dependencies is not on it.

## Decision

1. **npm, under `@getorrery`.** The eight packages are renamed from `@orrery/*` and published:
   `protocol`, `client`, `cells`, `anim`, `chat`, `ext`, `styles`, `ui`. Each ships built JavaScript
   with its type declarations (`tsc`; the two Angular libraries through ng-packagr, since Angular does
   not compile TypeScript from `node_modules`), `styles` ships its CSS and token files.
2. **crates.io, under the existing names.** The crates an author builds against, and every crate
   they depend on, are published: `orrery-proto`, `orrery-wit`, `orrery-ext-api`, `orrery-ext-sdk`,
   `orrery-client`, `orrery-agui`, `orrery-transport`, `orrery-jsonrpc`, `orrery-grader`,
   `orrery-provider`, `orrery-session`, `orrery-policy`, `orrery-config`, `orrery-audit`. Every other
   crate says `publish = false`.
3. **One version, one release.** The packages and the crates carry the harness version and are
   published by the harness release (`harness-vX.Y.Z`), after the binaries. `pnpm release:harness`
   stamps them all.
4. **The ADE depends on the published versions.** `vendor/orrery/` and `scripts/sync-orrery.mjs`
   go once a harness release has published the packages.

## Consequences

- The source of the 14 crates and the 8 packages is public, under the MIT licence the workspace
  already declares. The repositories stay private.
- Publishing is permanent: crates.io only yanks a version, npm unpublishes within 72 hours only. A
  broken version is fixed by the next patch release.
- A release that fails halfway can leave some packages on the new version and some on the old; the
  publish steps skip what is already published, so re-running the release finishes it.
- npm provenance needs a public source repository, so the packages carry none.
- Two secrets on `kouji-dev/orrery`: `NPM_TOKEN` (an automation token for `@getorrery`) and
  `CARGO_REGISTRY_TOKEN`.
- Extensions written for `orrery` up to 0.2.0 import `@orrery/ext`; from the next release the
  binary provides `@getorrery/ext`.
- Build steps: [plan 18](../plans/18-sdks-on-npm-and-crates-io.md).

## Open questions

- Whether the internal crates pulled in by dependency (`session`, `provider`, `policy`, …) should be
  split so that fewer of them have to be public.
