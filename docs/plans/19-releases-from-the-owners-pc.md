# 19 · Releases from the owner's PC, Codemagic for Mac only

Proposed 2026-11-04, from the discussion after the `harness-v0.3.1` release. **Built. `harness-v0.3.2` and ADE `v0.26.0`
went through it on 2026-11-04.** The decision it needs is written once the owner says it is settled.

**2026-12-29: the reason is gone.** `kouji-dev/orrery` is public, so GitHub's runners cost nothing, and the desktop
release went back to the GitHub workflow (v0.30.21 was the first built there). What follows is kept as the fallback
when GitHub cannot build, and for the harness's local flow. The steps in use are in the `desktop-release` skill.

## Target

- The harness and the ADE release from the owner's PC, by the same flow GitHub runs today: stamp, commit, tag, push,
  build, publish. Windows and Linux builds, npm, crates.io and finishing a release all run here.
- GitHub builds only what needs a Mac, for both products. Nothing else runs there on a tag or a push, apart from
  the site deploy.
- Windows can release as often as wanted, at no cost. Mac is built when asked for and can lag behind.
- A failed build publishes nothing, and a release that fails partway finishes on a rerun.

## Why

All GitHub budgets are $0, with $12 of compute included a month. That covers 3 to 4 release pairs, and $11.08 went
in the first 4 days of November. Renting is not the answer: a Linux machine cannot build the ADE's `.msi` or anything
for Mac, and a Mac costs about $99 a month.

| One release, today | Time | Cost |
|---|---|---|
| Harness: Windows 39 min, 2 Linux 24 min each, Mac 10 min (v0.2.3) | 26–41 min | about $1.35 |
| ADE Windows (v0.25.1) | 34 min | $0.33 |
| ADE Mac (never timed on this workflow) | 20–35 min, estimated | about $1.20–2.20 |

## Today

- **Measured on this PC, dry runs:**

  | | PC | GitHub |
  |---|---|---|
  | Harness Windows, with CI's profile (`CODEGEN_UNITS=1`, strip), `-j 6` | 22.9 min | 39 min |
  | Harness Linux, x86_64 then arm64, first build, WSL at 15 GB | 15.5 + 15.4 min | 24 min each |
  | npm and crates.io dry runs | 7.0 min | |
  | ADE Windows, NSIS and MSI, signed, with its tests | 11.7 min (build 10.3) | 34 min |

  An earlier 14-minute Windows figure lacked `CODEGEN_UNITS=1` and strip, so it was not CI's profile.
- **First real releases, 2026-11-04, warm cache, WSL at 4 GB:** harness tests 10.9 min, dry runs 6.0, Windows 16.6,
  Linux 20.7, Mac on GitHub 11.5, crates.io 3.3. ADE 9.6 in all: tests 2.4, build 6.9.
- **This PC:** i7-12700H, 14 cores, 32 GB RAM. WSL Ubuntu is capped at 4 GB RAM with 8 GB of swap (`~/.wslconfig`).
  The Linux timings above predate the cap.
- **WSL:** `~/orrery-build/{cargo,rustup,target,src,tools,dist}` and `env.sh`, with Rust 1.95.0, Zig 0.13.0,
  cargo-zigbuild 0.23.4, a C compiler and QEMU.
- **Updater key:** `~/.orrery/signing.key` is gone. It was exported from the GitHub secret and verified against
  `C5721A0218E730E5`. It is at `~/.tauri/orrery-ade.key`, and `~/.tauri/release.env` holds it with its password and the
  npm and crates.io tokens.
- **When Codemagic's minutes are used up:** `pnpm release:harness:local patch --mac-on-github` builds the Mac on
  GitHub's runner (`harness-release-mac.yml`) instead. It costs GitHub minutes at the Mac rate.
- **Mac moved to Codemagic, 2026-11-04:** GitHub's $12 ran out on the fourth day of the month, and a harness Mac run
  costs $0.87, so a tag could no longer finish a release. Each repo has a `codemagic.yaml` and shares 500 free minutes a
  month on a personal account. The script starts the build after the tag is pushed and waits for it.
- **Workflows:** the harness has `harness-release-mac.yml` and the ADE has `release-mac.yml`, both by hand, the way out if
  Codemagic is lost. `release-npm.yml` runs on a `harness-v*` tag again (2026-12-18): it publishes the
  `@getorrery/*` packages and nothing else; a version already on npm is skipped, so it is safe beside the PC's own
  npm step. `harness-release.yml`, `release-crates.yml`, `test.yml` and the ADE's
  `release.yml` are ignored: their automatic triggers are commented out and they still run by hand. A push to main
  starts only `deploy-landing.yml`.
- **Scripts that carry over:** `bump-harness.mjs`, `publish-npm.mjs`, `publish-crates.mjs`, `merge-list.mjs`,
  `make-manifest.mjs`; in the ADE `bump.mjs`, `make-latest-json.mjs`, `changelog-json.mjs`, `stage-updater-stub.mjs`.

## New

### Where each step runs

| Step | Where |
|---|---|
| Stamp, commit, tag, push | PC |
| Tests | PC, the commands in `test.yml`, as a gate before anything is pushed |
| Harness Windows; ADE Windows (NSIS and MSI) | PC, in a clean checkout |
| Harness Linux x86_64 and arm64 | PC, one WSL instance, one cache |
| npm | GitHub, `release-npm.yml` on the tag (the PC's step skips what is already there) |
| crates.io, the ADE's dependency bump | PC |
| Checksums, install test, `harness-latest.json`, extensions list, publishing, changelog | PC |
| Harness Mac | Codemagic, started by the script before the push, from a private branch: the install scripts expect all four targets |
| ADE Mac | Codemagic, only when asked for |
| Desktop app Mac | `pnpm release:desktop:mac start`: Codemagic `desktop-mac` (codemagic.yaml), then Bitrise (bitrise.yml), then CircleCI (.circleci/config.yml), the first that accepts; from the tag `vX.Y.Z`. All three run one body, `scripts/release/mac-ci.sh <tag> <out-dir> [--sign]`; the update archive is `Orrery_X.Y.Z_aarch64.app.tar.gz`, its version signed with it. Codemagic holds the updater key and uploads into the draft; Bitrise and CircleCI hold no secret: `pnpm release:desktop:mac fetch` downloads their build to the owner's PC, signs it there and uploads it. Added 2026-12-17, after Codemagic cut its free Mac minutes from 500 to 250 a month (2026-12-16) |
| Site deploy | GitHub, under a minute a deploy |

### The harness flow

Steps run by what they depend on, not one long line. The tag is pushed only after all three platforms pass, because a
pushed tag that fails stays behind, as `harness-v0.3.0` did.

```
checkout -> tests, alone -> stamp -> draft, private branch
  -> dry runs -> Windows  |  Linux  |  Mac            nothing public yet
  -> upload, push main and the tag                    only once all of those passed
  -> crates.io  |  npm publish
  -> install test, un-draft, harness-latest.json, extensions list  |  npm visible -> ADE bump
```

1. **Check first:** clean tree on the right commit, pinned tools, tokens, the key, free disk. Each failure says the fix.
2. **Test, alone:** timing tests fail under load, so nothing runs beside them.
3. **Stamp, commit, tag, locally** (`bump-harness.mjs --no-push`).
4. **Open the draft and push the commit to `release/harness-vX.Y.Z`.** The repo is private and the draft does not show.
5. **Build side by side:** dry runs then Windows (they share a build folder), both Linux targets, Mac on Codemagic, which
   uploads into the draft.
6. **Upload** the local archives, **push** the commit and tag atomically, delete the private branch.
7. **Publish:** crates.io and npm side by side, then checksums, install test, un-draft, `harness-latest.json`, extensions list.
8. **Wait for npm to serve the packages, then open the ADE bump.** The release does not wait for this: the binaries need
   nothing from npm, and only the ADE's lockfile does.

**When something fails,** only what depends on it stops:

| What fails | What happens | Public |
|---|---|---|
| Tests | Everything stops | Nothing |
| A dry run or a build | The push never happens. Builds running beside it finish, and the rerun reuses them | Nothing |
| crates.io or npm publish | The other one finishes, nothing after them starts, `--resume` | The tag, and what was published |
| Install test or un-draft | The lists stay old. The npm wait and the ADE bump carry on, `--resume` | The tag and the packages |
| npm never serves a package | Only the ADE bump is held back, `--resume` | The release |

The failure is printed at once. Nothing is killed, so no build is left half-done in WSL. Each step prints its start and end
time, and side-by-side output carries a `[windows]`, `[linux]`, `[mac]` label.

A rerun carries on: published versions are skipped, uploads replace, an unchanged file is left alone. A build is reused
only when the source tree is the same, so after a fix, all three build again and replace what is in the draft.

### The ADE flow

1. Check, stamp, commit, tag locally (`bump.mjs --no-push`), test.
2. Build in the clean checkout, with `release.env` loaded by the script alone. Keep both `.exe` and `.msi`.
3. Push, open the draft, upload, write `latest.json` with Windows only, publish as latest, append the changelog.
4. `pnpm release:mac <tag>` starts the Mac workflow when wanted.

### Mac gets its own update file

One `latest.json` holds one version, so a Windows-only release would leave Mac apps with no entry.

- Installed Windows apps keep reading `releases/latest/download/latest.json`. That URL is built into them.
- The Mac app reads `ade-mac-latest.json` on `orrery-releases` main, as the harness has `harness-latest.json`, through
  `tauri.macos.conf.json`. No Mac install exists yet, so this costs nothing now and would be hard to change later.
- The Mac workflow builds from the tag, uploads into that version's release and updates the file. It signs with
  the GitHub secret.
- The site's Mac button reads the same file, because the latest release may have no `.dmg`.

### Cache

- **WSL:** one fixed folder, `~/orrery-build`, on WSL's own disk, never `/mnt/c`. The source is unpacked with
  `git archive <tag>` into the same `src/` each time, so cargo keeps its dependencies between releases.
- **Windows:** a fixed clean worktree per repo, and the repo's shared cargo cache.
- **Cap:** prune above 60 GB. WSL's disk file does not shrink by itself, and the real limit is the free space on `C:`.
- **Lost cache:** one slow rebuild. `wsl --unregister` is the only thing that wipes the WSL one.

### Secrets

- `~/.tauri/release.env` holds the updater key and password, `NODE_AUTH_TOKEN` and `CARGO_REGISTRY_TOKEN`, copied from
  the GitHub secrets. Only this account can read it.
- Only the release scripts load it, and they pass values to the step that needs them. It never goes into a shell
  profile or a Windows-wide variable, since every process would inherit it, agents included.

### Cost and time

| | Today | New |
|---|---|---|
| Windows-only ADE release | 34 min, $0.33 | PC, $0 |
| Harness release | 26–41 min, about $1.35 | 110 min one step at a time (0.3.4). 70 min side by side (0.3.5), public after 64: tests 10, dry runs 11 then Windows 43, Linux 30, Mac 12, crates.io 4, npm 1 |
| ADE Mac release | Part of each tag | When asked for, about $1.20–2.20 |
| $12 a month covers | 3–4 pairs | About 4–6 pairs with Mac, or 20 harness releases alone, with Windows free |

## Work

### 1 · Prepare
- [x] Install the C compiler and QEMU in WSL.
- [x] Copy the npm and crates.io tokens from GitHub into `release.env`.
- [ ] Back up `~/.tauri/release.env` outside this PC (owner).

### 2 · Measure
- [x] Both Linux targets in WSL, empty, publishing nothing.
- [x] The ADE on Windows, NSIS and MSI. WiX works on this PC.
- [x] Linux under the 4 GB cap, with a warm cache: 20.7 min for both targets.

### 3 · Clear the ground
- [x] Fix `a_package_client_receives_the_definition_first` (`orrery-cli/tests/anim.rs`), red on main since 2026-11-02.
- [x] Run the rest of `test.yml`'s list locally and fix what that uncovers.

### 4 · The harness script
- [x] `pnpm release:harness:local <kind> [--dry-run] [--resume <tag>] [--no-tests] [--jobs N]`.
- [x] Steps side by side by what they depend on, Mac before the push.
- [x] That order proven by a real release, with its times written above. *(`harness-v0.3.5`, 2026-11-07.)*
- [x] Same pins, flags and smoke tests as CI: toolchain, `--remap-path-prefix`, `SOURCE_DATE_EPOCH`, arm64 under QEMU.
- [x] The test gate passing, in the real release.

### 4b · The desktop app's script
- [x] `pnpm release:desktop:local build [--dry-run] [--no-build] | status | publish [--yes]`
      (`scripts/release/local-desktop.mjs`): the Desktop release workflow's steps, run on the PC for Windows and on
      the Mac for macOS, from the tag `vX.Y.Z` of the desktop crate's version. Signing key from the environment or
      `~/.tauri/release.env`; `gh` logged in.
- [x] The notes: the version's `## X.Y.Z` section of `harness/clients/desktop/CHANGELOG.md` becomes the release
      page and `latest.json`'s `notes` (the update prompt). No section, or an empty one, refuses `build` and `publish`.
- [x] Proven by a real release (v0.30.1, 0.30.2).
- Limits: no cross build (each system builds its own); it never bumps, commits, tags or pushes; no install test;
  a published Windows installer is never replaced.

### 4c · View extensions, each its own release
- [x] `pnpm release:views build [--only id,…] | status | publish [--only id,…] [--yes]`
      (`scripts/release/local-views.mjs`). Every folder of `harness/extensions/views/` but the ones its `EXCLUDED`
      names (`cost`: broken; `projects`, `performance`: built-ins of the harness release); Changes lives there
      too (`harness/extensions/views/changes`, moved out of the examples 2026-12-17). Each one: its `orrery.toml`, `README.md` and `views/` zipped as
      `<id>-<version>-none.zip` (with a `SHA256SUMS`) into `dist-views/<id>-v<version>/`; `publish` makes the release
      `<id>-v<version>` on `kouji-dev/orrery-releases` (never the latest) and one commit to its `extensions.json`
      (`builtin: false`, `kinds: ["ui"]`, source `github:kouji-dev/orrery-releases#<id>@<version>`), checked by the
      list's own rules first. It prints the plan and asks for `publish` unless `--yes`.
- [ ] Proven by a real publish. Only `build` and `status` were run.
- Limits:
  - JSX views only: a Rust view (`[surface.*] rust`) is refused; release it with the harness.
  - A published zip is never replaced: the same bytes are skipped as up to date, other bytes are refused until
    `[extension] version` is bumped. The zip is stored, not deflated, with LF line ends, so every machine packs the
    same bytes; the cost is a larger download (30 to 220 KB a view).
  - The manifest is read by a small TOML reader: `'literal'` strings, inline tables and `[[arrays of tables]]` are
    refused, naming the line.
  - An id the list already holds as a built-in or another author's is refused.
  - The installer scans the first 100 releases of the repository (46 today); past that, a view's release is not found.
  - It never bumps, commits, tags or pushes this repository; `gh` must be logged in.

### 5 · The ADE script
- [x] `pnpm release:local <kind> [--dry-run] [--resume]`, following the flow above.
- [x] `make-latest-json.mjs`: `--only windows|darwin`, and the Mac file written separately.
- [x] `pnpm release:mac <tag>`.

### 6 · GitHub becomes Mac only
- [x] `harness-release-mac.yml`: a tag builds Mac and uploads into the draft.
- [x] `release-mac.yml`: by hand, Mac only, writing `ade-mac-latest.json`.
- [x] The old workflows are ignored, not removed: triggers commented out, runnable by hand as the way out if this
      PC is lost.
- [x] A published release accepts new assets on `orrery-releases`: immutable releases are off.

### 7 · The Mac's update file
- [x] `tauri.macos.conf.json` points at `ade-mac-latest.json`.
- [x] The site's Mac button reads it (`landing/version.js`).
- [x] Tests for the file.

### 8 · First real run
- [x] `harness-v0.3.2` through the script. The Linux x86_64 install test passed.
- [ ] Install the published Windows and Mac binaries and run them.
- [x] ADE `v0.26.0`: Windows only.
- [ ] Update an old install in Windows Sandbox. This is also the first real test of `adopt_icon.rs`.
- [ ] First Mac build on GitHub, then the checklist in the ADE's `docs/platform.md` on a real Mac.

### 9 · Paper
- [ ] Platform decision: releases run from the owner's PC. It amends 0027 (builds on GitHub) and 0033 (tests on main).
- [ ] ADE decision amending 0003: Mac ships when asked for, not from every tag.
- [ ] Update `docs/platform.md` in the ADE.

## Risks

- **One personal machine.** Malware here reaches the updater key and the npm and crates tokens, so it could publish in
  the owner's name or sign an update for every user. On GitHub those secrets sat apart from daily work.
- **No outside record.** A GitHub run shows what was built from which commit, and a local build does not. The script
  can only reduce this: clean checkout, the tag only, and the tag's commit named in the release notes.
- **A crash partway.** npm and crates.io versions cannot be reused or deleted, so publishing comes last and reruns skip
  what is done. A half-published version still cannot be taken back.
- **Busy PC.** A release takes the machine over for over an hour, even at `-j 6`, and it has to stay on until it
  finishes. Windows and Linux now build at once, 12 jobs for about 20 minutes, so that stretch is heavier than before.
  On 2026-11-04 a test run was stopped for low memory with 5.7 GB free, so close heavy apps first. `--jobs 4` lowers it.
- **WSL at 4 GB.** Docker Desktop shares the cap, and a Linux build that overflows into swap gets slower. `--jobs 4`
  lowers the peak if it crawls.
- **A test that rewrites a tracked file.** On a checkout with CRLF, vitest rewrites the Ink snapshot files with LF: the
  same content, yet git called the tree changed and the stamp refused it (`harness-v0.5.0`, second run). Those files
  now check out with LF (`.gitattributes`), and after the gate the script refreshes the index when nothing really
  changed, and stops with the list when something did. A file a test leaves untracked still stops the stamp.
- **A failure can take a while to end.** It is printed at once, but the run exits only when what is beside it has
  finished: up to about 20 minutes during the builds, up to 30 during the npm wait.
- **Mac minutes on a run that stops.** The Mac starts before Windows and Linux have passed, so a local build failure
  can still spend about 13 of Codemagic's minutes, and a fix spends them again.
- **What stays behind a stopped run.** The draft stays until the rerun, and it does not show publicly. The private branch
  is deleted; if that delete fails, the rerun replaces the branch.
- **Binaries before packages.** The release can be public while npm still holds a package, 14 to 17 minutes
  for `bind` on 0.3.3 and 0.3.4. The ADE bump waits for it; someone installing `@getorrery/*` by hand in that window gets the old version.
- **Not the same bytes as CI.** Same pins and flags, but a different machine. The first local release needs its install
  tested, not only its build.
- **Versions drift.** A Mac user can sit versions behind Windows. Harness Mac cannot lag without changing the install
  scripts, which is why it keeps its $0.60.
- **Disk.** Caches grow, and `C:` is at 72%. Without pruning, a release fails partway through a build.
- **Windows build path.** The MSI needs WiX, and WiX needs VBScript, which Windows is phasing out. It works on this PC
  today. If Windows removes it, existing MSI installs are the problem to solve first.
- **npm can hold a version.** It accepted `@getorrery/bind@0.3.2` and served it minutes after the 10-minute check gave
  up; `bind@0.2.2` took about 55 minutes. The packages that need it cannot install until then. `--resume` finishes.
- **A crash nobody explained.** The first attempt at 0.3.2 died in checkout with exit 139 while its output went through a
  pipe, with no Windows crash record. Writing to a file, the same run went through. Nothing was public yet.
- **Codemagic.** 500 minutes are shared by both products, one build at a time, and no `target/` fits its 3 GB cache, so every
  build is cold. Past the minutes a release stops before anything is public, until they refill or GitHub's job runs it. It
  also holds the ADE's updater key.
- **Mac still unproven.** Nothing has run on a real Mac. Whether it can run a test
  `.dmg` is open, and so is the fallback.
- **GitHub's self-hosted fee** does not apply: no runner is self-hosted here.

## Open questions

- Who tests Mac, and on what.
- Whether `release.env` in plain text is enough, or it should be encrypted and ask for a passphrase at release time.
- Whether `deploy-landing.yml` also moves, for GitHub to be strictly Mac only.

## Not in this plan

Self-hosted runners and a rented VPS, which the discussion ruled out. The rest of the logo sync. The consent for
variables in decision 0112's open questions. Merging the ADE branch to main and its next release, which step 8 uses
but does not depend on.

## Depends on

Nothing.

## Done when

- One command on this PC releases the harness, with every target live and installable, and the same for ADE Windows.
- `orrery --version` from the published install works on Windows, Linux and Mac.
- An installed ADE updates itself from a release built here.
- A failure injected at each step leaves nothing public or finishes on a rerun.
- A month of normal releases stays inside the $12.
