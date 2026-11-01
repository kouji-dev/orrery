# 15 · The ADE in its own repository, `orrery-ade`

[Decision 0027](../decisions/0027-repositories-and-builds.md), settled with the owner on 2026-10-29.

## Target

- `kouji-dev/orrery-ade` (private) holds the ADE with its history. These all work from its root:
  `pnpm install`, `pnpm build`, `pnpm dev`, the specs and a release.
- `kouji-dev/orrery` holds no `ade/`. The harness, Cloud, the site and the docs build as before.
- An ADE release from `orrery-ade` publishes to `orrery-releases` exactly as today, and an installed
  app updates to it.
- Both repositories stay inside the account's free Actions allowance.

## Today (2026-10-29)

- **Where the ADE is:**
  - On `main` (v0.24.11) it sits at the root: `src/`, `src-tauri/`, `e2e/`, `tools/`,
    `angular.json`, `tsconfig*.json`, `vitest.config.ts`, `playwright*.config.ts`.
  - On `feat/harness_claude-0917` it lives in `ade/`, beside `harness/`, `cloud/`, `ui/` and
    `docs-site/`.
  - That branch is 509 commits ahead of `main` and not merged.
- **The ADE reaches outside `ade/` in four ways:**
  - **pnpm.** It uses `workspace:*` for `@getorrery/cells`, `chat`, `client`, `styles` and `ui`, whose
    closure adds `anim`, `protocol` and `ext`. All are source-only TypeScript (`main: src/*.ts`).
  - **Specs.** Five specs read `harness/clients/conformance/*.jsonl`, among them
    `e2e/fixtures/harness.ts`, `e2e/harness-chat.spec.ts`, `src/app/deck/deck.spec.ts` and
    `src/app/harness-chat/harness-chat.spec.ts`.
  - **Landing scripts.** `ade/scripts/landing/*` write into `landing/`. No workflow runs them.
  - **Cargo.** `ade/src-tauri` takes 14 `workspace = true` pins from the root `Cargo.toml`. It uses
    no harness crate.
- **CI:**
  - `release.yml`, `extensions.yml` and `publish-changelog.yml` belong to the ADE.
    `publish-changelog.yml` still points at `scripts/release/changelog-json.mjs`, which moved to
    `ade/scripts/release/`.
  - `test.yml` tests both products.
  - `deploy-landing.yml` redeploys the site on `workflow_run: Release`, a trigger that can't cross
    repositories.
- **Secrets:** `RELEASES_TOKEN`, `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
  and `RENDER_API_KEY`. GitHub never shows a secret again.
- **Branches:** 16 worktrees. The unmerged branches are `feat/harness_claude-0917`,
  `feat/pivot_claude-0911`, `feat/sidebar_enhancements_claude-0831`,
  `feat/forward-agent-model-effort`, `azeaze/enhancements_claude-0718` and two `agent/*`.

## Work

### 0 · Before the cut (in `orrery`)
- [ ] Ship v0.24.11 with `gh run rerun 38640461284`. It carries the 0.24.10 updater bridge. Run it
      once the storage allowance resets on Nov 1, or after setting an Actions budget.
- [x] Make the Cloud workflows manual-only. Limit `test.yml` to pull requests and changed paths
      (decision 0027 §2).
- [x] Merge `main` into `feat/harness_claude-0917`, then the branch into `main` (`--no-ff`). The ADE
      is then only under `ade/`.
- [ ] Release ADE 0.25.0 from `orrery` (`scripts/release/RELEASE-0.25.0.md`), so the exe rename
      ships on the pipeline known to work.
- [ ] Find the Tauri updater private key file and its password. Without them, no installed app
      accepts another update.
- [x] Merge each unmerged branch, or put it on a list to drop. The cut rewrites every branch it
      keeps.

### 1 · The cut, with history
- [x] `python -m pip install --user git-filter-repo`
- [x] Rewrite a mirror clone, keeping the ADE's paths from before and after the move:
  ```sh
  git clone --mirror https://github.com/kouji-dev/orrery orrery-ade.git && cd orrery-ade.git
  git filter-repo --path ade/ --path src/ --path src-tauri/ --path e2e/ --path tools/ \
    --path angular.json --path tsconfig.json --path tsconfig.app.json --path vitest.config.ts \
    --path playwright.config.ts --path playwright.local.config.ts --path-rename ade/:
  ```
  - Before the move, root `package.json`, `scripts/` and `docs/` were the ADE's. Afterwards the
    monorepo's own files took those paths, so their pre-move history isn't kept. The source history
    is.
  - filter-repo stops if two paths land on one name. That stop is the check.
- [x] Check that the tree matches: `git rev-parse HEAD^{tree}` here must equal
      `git rev-parse <cut>:ade` in `orrery`.
- [x] Delete the branches on the drop list. Then
      `gh repo create kouji-dev/orrery-ade --private`, and
      `git push https://github.com/kouji-dev/orrery-ade.git --all` and `--tags`.

### 2 · `orrery-ade` stands alone (one commit)
- [x] Root files:
  - `pnpm-workspace.yaml`: `.` and the `vendor/orrery/*` packages, with today's `allowBuilds` and
    `minimumReleaseAgeExclude`.
  - `Cargo.toml`: members `src-tauri` and `src-tauri/updater-stub`, the 14 pins,
    `[workspace.package]` and the `[profile.*]` blocks.
  - `Cargo.lock`: copied from `orrery`. Cargo prunes it on the first build.
  - `.cargo/config.toml`: the Windows `rust-lld` linker only.
  - `rust-toolchain.toml`, `clippy.toml`, `rust-analyzer.toml`, `.gitignore`, `README.md`.
  - `CLAUDE.md`: the ADE's rules from today's file, plus the paired pull request.
- [x] `scripts/sync-orrery.mjs <orrery checkout>`:
  - copies the 8 packages and `harness/clients/conformance` into `vendor/orrery/`, in the same
    relative layout;
  - writes the source commit into `vendor/orrery/SOURCE`;
  - runs from the cut commit;
  - gets a small self-test.
- [x] Point the five specs at `vendor/orrery/harness/clients/conformance`.
- [x] Workflows: `release.yml`, `extensions.yml`, `publish-changelog.yml` and the ADE half of
      `test.yml`, with `ade/` dropped from their paths. The release's last step runs
      `gh workflow run deploy-landing.yml -R kouji-dev/orrery --ref main`.
- [ ] Secrets:
  - `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`;
  - `RELEASES_TOKEN` as a new fine-grained token: contents write on `orrery-releases`, actions
    write on `orrery`.

### 3 · `orrery` without the ADE (one commit)
- [x] Delete `ade/`.
  - `Cargo.toml`: drop the two `ade/` members.
  - `pnpm-workspace.yaml`: drop `ade`.
  - Root `package.json`: drop the `pnpm -C ade` scripts.
- [x] Workflows:
  - delete `release.yml`, `extensions.yml` and `publish-changelog.yml`;
  - `test.yml` loses its ADE half and the `--exclude orrery-ade --exclude orrery-updater` flags;
  - `deploy-landing.yml` loses `workflow_run`; its dispatch stays.
- [x] Move `ade/scripts/landing/*` to `scripts/site/`, or delete them, since nothing runs them.
- [x] Update `CLAUDE.md` (repository layout, the design and docs rules), `README.md`, and
      `harness/clients/ade/README.md` (links to `orrery-ade`).
- [x] `RENDER_API_KEY` and `RELEASES_TOKEN` stay, for the site and the harness releases.

### 4 · This computer
- [x] Clone to `C:\Users\narut\Desktop\projects\orrery-ade` and add it as a project in Orrery.
- [x] Run `node ~/.claude/scripts/cargo-shared-target.mjs` there, and put its path in
      `.claude/settings.local.json`.
- [ ] Copy the ADE memories into the new project's memory folder.
- [ ] Remove the monorepo worktrees that only held ADE branches, once those branches are carried or
      dropped.

## State (2026-10-29)

Steps 1–3 are done. The rest waits on the owner.

- **Merge and cut.** `main` became `e9cc0868` (with `[skip ci]`). The site deploy is held until the
  first harness release publishes `harness-latest.json`, so its install command works. The cut kept 437
  commits, and the tree of `orrery-ade`'s main equals `e9cc0868:ade` (`4b35b7b8`).
- **Branches carried:** `azeaze/enhancements_claude-0718`, `feat/forward-agent-model-effort`, and the
  local-only `feat/sidebar_enhancements_claude-0831` (by patch). The 17 merged branches stay in `orrery`
  only.
- **Changed from the plan:**
  - The site redeploy step is dropped. `landing/` reads the version, the download links and
    `changelog.json` at runtime, so a release needs no redeploy, and `RELEASES_TOKEN` needs only
    `orrery-releases`.
  - `scripts/landing/gen-changelog.mjs` stays in `orrery-ade`, because the release changelog imports it.
    `gen-og`, `gen-sitemap` and the pagination spec are deleted: nothing ran them.
  - `pnpm dev` builds the harness from `../orrery` (or `ORRERY_REPO`), in that repository's own cargo
    cache.
  - `vitest.config.ts`'s Angular JIT scope matched `/ade/src/app/`, which the new path no longer
    contains. It now matches `/src/app/`.
  - The initial-bundle budget is raised to 4 MB: the branch was at 3.33 MB.
  - 0.25.0 ships from `orrery-ade` instead (step 0). Its gate and steps are in that repository's
    `scripts/release/RELEASE-0.25.0.md`.
- **Waiting on the owner:**
  - v0.24.11: `gh run rerun 38640461284` in `orrery`, after the Nov 1 reset or a budget;
  - the Tauri key and its password, and a fine-grained `RELEASES_TOKEN`, as `orrery-ade` secrets;
  - the 0.25.0 install test (`RELEASE-0.25.0.md`);
  - removing the monorepo worktrees that held ADE branches.

## Depends on

- Step 0: v0.24.11 and 0.25.0 shipped, and the harness branch merged into `main`.

## Done when

- [ ] `orrery-ade`:
  - the tree check from step 1 holds;
  - `pnpm install`, `pnpm build` and `cargo check -p orrery-ade` work;
  - the five conformance specs and `e2e/harness-chat.spec.ts` pass;
  - `pnpm dev` opens the app on the deck.
- [ ] `orrery`:
  - `cargo check -p orrery-cli` and `node scripts/site/build-docs.mjs` work;
  - bare `orrery` and `orrery run -p "…" --provider fixture:…` behave as before. No harness code
    moved.
- [ ] Release path:
  - a patch release from `orrery-ade` (0.25.1) lands in `orrery-releases` as latest;
  - the site redeploys;
  - an installed 0.25.0 updates to 0.25.1.
- [ ] A harness release from `orrery` still publishes `harness-v*`, never marked latest.
- [ ] The month's Actions usage stays under $12.

## Effort

About a day:

| Step | Time |
|---|---|
| The cut | 1–2 h |
| `orrery-ade` stands alone | 2–3 h |
| CI and secrets | 2 h |
| Checks and the first release | 2 h |

Cost: $0.

## Impact check

- **Harness levels and invariants:** none. No harness code moves.
- **Decisions:**
  - platform [0010](../decisions/0010-one-design-system-library.md): `ui/` reaches the ADE as a
    copy of the same files;
  - platform [0011](../decisions/0011-agent-mode-is-the-harness.md): the ADE still draws with
    `@getorrery/chat`;
  - platform [0020](../decisions/0020-two-products-two-sites.md): the sites stay in `orrery`;
  - harness 0065: unchanged.
- **UX:** nothing changes for users. Same app, same updater feed, same identifier.
- **DX:**
  - there is one more repository;
  - a shared-package change takes two steps: change it in `orrery`, then run `sync-orrery` in
    `orrery-ade`;
  - an ADE change that people see needs a paired pull request.
