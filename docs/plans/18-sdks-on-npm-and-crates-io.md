# 18 · Publish the SDKs on npm and crates.io

Decision [0032](../decisions/0032-sdks-on-npm-and-crates-io.md), settled with the owner on 2026-11-01.

## Target

- Every `harness-vX.Y.Z` release publishes `@getorrery/{protocol,client,cells,anim,bind,chat,ext,styles,ui}` (`bind` joined with plan 42: `chat` depends on it)
  on npm and the 14 SDK crates on crates.io, at version X.Y.Z, after the binaries.
- The ADE installs `@getorrery/*` from npm; `vendor/orrery/` is gone.

## Work

### 1 · Rename
- [x] `@orrery/*` → `@getorrery/*` everywhere but accepted decisions: package names, imports, path
      mappings, the host that provides `@getorrery/ext` to Node extensions, docs, mockups.

### 2 · npm
- [x] Each package builds to `dist/` (JavaScript + `.d.ts`; ng-packagr for `chat` and `ui`;
      `styles` as files) with `files`, `exports`, `publishConfig.access = public`, no `private`.
- [x] `scripts/release/publish-npm.mjs`: builds and publishes in dependency order, skips a version
      already on npm, `--dry-run` packs only.
- [x] `bump-harness.mjs` stamps the eight `package.json` versions and their `@getorrery/*` ranges.

### 3 · crates.io
- [x] The 14 crates carry `description`, `repository`, `license`, `readme` or none; every other
      crate `publish = false`.
- [x] `bump-harness.mjs` stamps the 14 versions and their `[workspace.dependencies]` entries.
- [x] `cargo publish --dry-run` for the 14 passes locally.

### 4 · Release
- [x] `harness-release.yml`: a `packages` job after `publish` (secrets `NPM_TOKEN`,
      `CARGO_REGISTRY_TOKEN`); a dry run packs and `cargo publish --dry-run`s without publishing.
- [ ] Owner: npm org `getorrery`, the two tokens as secrets.

### 5 · The ADE
- [ ] After the first publish: `@getorrery/*` from npm in `orrery-ade`, imports renamed,
      `vendor/orrery/` and `scripts/sync-orrery.mjs` removed.

### 6 · Docs
- [x] `docs-site/automate/sdk.md`, `extend/first-extension.md`, `reference/`, `docs/deployment.md` §1.

## Risks

- **Permanent:** a published version cannot be deleted (crates.io yanks, npm 72 hours). Dry runs first.
- **Half a release:** a failure mid-publish leaves mixed versions; re-running skips what is published.
- **Public internals:** `session`, `provider`, `policy` and the rest of the 14 become public source.
- **Old extensions:** extensions importing `@orrery/ext` break on the next `orrery`; none are
  published yet.
- **Slower releases:** the packages job adds a few minutes to every harness tag.
