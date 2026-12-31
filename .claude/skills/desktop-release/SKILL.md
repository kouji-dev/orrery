---
name: desktop-release
description: Release the Orrery desktop app (orrery-desktop) for Windows and Mac and keep every public feed right - the GitHub release page, latest.json, changelog.json and extensions.json on kouji-dev/orrery-releases. Use when asked to release the desktop app, cut a patch, publish a view extension, or fix a changelog, release notes or the extension list.
---

# Desktop release

Built and published by the GitHub workflow `Desktop release` (`.github/workflows/desktop-release.yml`), started by hand
on a pushed tag. Never build a release on the owner's PC unless asked: the repository is public, so GitHub's runners
are free. The local scripts (`pnpm release:desktop:local`, `pnpm release:desktop:mac`) stay as the fallback when
GitHub cannot build; plan `docs/plans/19-releases-from-the-owners-pc.md` describes them. Publishing waits for the
user's go-ahead.

## Steps

1. **Notes first.** Add `## X.Y.Z` to `harness/clients/desktop/CHANGELOG.md`: what the person updating sees or can
   do now, one line each, no commit prefixes, no decision numbers. The release refuses to build without it.
2. Bump `harness/clients/desktop/Cargo.toml` and the `orrery-desktop` entry of `Cargo.lock`. Then test the screens as a
   release holds them, which no other check does (a debug build reads them from the checkout):
   `ORRERY_EMBED_SCREENS=1 cargo test -p orrery-desktop --test it -j 10 -- shell::`. It must run more than 0 tests; it costs
   one rebuild there and one back. Commit, tag `vX.Y.Z`,
   push `HEAD:main` (fast-forward), push the tag, `git fetch origin main:main`, check HEAD = main = origin/main.
3. `gh workflow run "Desktop release" -R kouji-dev/orrery --ref main -f tag=vX.Y.Z -f publish=true`, then watch it
   (`gh run watch`). It opens a draft on `kouji-dev/orrery-releases`, builds Windows on Linux (cargo-xwin) and Mac on
   `macos-15`, signs both, installs and starts the Windows installer on a Windows runner (`smoke`), then publishes:
   `latest.json`, the release page's notes (the CHANGELOG section) and the Mac feed. `publish=false` stops at the draft.
   A failed job: read it (`gh run view <id> --log-failed`), then `gh run rerun <id> --failed`; the jobs that passed
   keep their files in the draft. The workflow file comes from `main`, the code and the package script from the tag:
   a fix to the script needs a new tag.
4. `changelog.json`, by hand (below): the workflow does not write it.
5. Read the new entry back: its `type`s, and that the count grew by one.
6. A changed view: bump its `orrery.toml` version, `pnpm release:views publish --only <id> --yes` (it commits
   `extensions.json`). Then check the list (below).
7. Check: the release is "Latest" with 5 assets (the Mac archive is `Orrery_X.Y.Z_aarch64.app.tar.gz` from
   0.30.20; older releases hold `Orrery.app.tar.gz`); `latest.json` and `ade-mac-latest.json` say X.Y.Z with the notes;
   `changelog.json`'s first entry is `vX.Y.Z`. The last three: `pnpm release:smoke desktop --expect X.Y.Z`.

**A bad release:** `pnpm release:rollback desktop vX.Y.Z` (the version to go back to; `--dry-run` first) marks it latest
and puts the Mac feed back. Installed apps do not downgrade: ship a patch too.

## Mac build without GitHub (`scripts/release/mac-build.mjs`)

The fallback when GitHub's Mac runner cannot build. Three hosted Macs, each on a free allowance, asked in this order. One that refuses (out of minutes, billing asked,
no token) is said and the next is tried; `--only <provider>` asks one.

| Provider | Config | Free allowance (2026-12) | Names in `~/.tauri/release.env` |
|---|---|---|---|
| Codemagic | `codemagic.yaml` `desktop-mac` | 250 minutes a month, refilled on the 1st | `CODEMAGIC_API_TOKEN`, `CODEMAGIC_HARNESS_APP_ID` |
| Bitrise | `bitrise.yml` (uploaded by the script before each build) | 6 builds without a card | `BITRISE_API_TOKEN`, `BITRISE_APP_SLUG` |
| CircleCI | `.circleci/config.yml` as the tag has it | 30,000 credits a month, 200 a minute | `CIRCLECI_TOKEN`, `CIRCLECI_PROJECT_SLUG`, `CIRCLECI_DEFINITION_ID` |

- The three configs run one body, `scripts/release/mac-ci.sh <tag> <out-dir> [--sign]`: a build change goes there,
  never into a config. A config keeps only its tag, its artifact folder and (Codemagic) the signing and upload.
- Bitrise builds the tag's code with this working tree's `bitrise.yml`: a tag older than `mac-ci.sh` (0.30.19 and
  older) fails there; build it on Codemagic or CircleCI, which use the tag's own config.
- Codemagic holds the signing key and `GH_TOKEN` (group `desktop_release`): it signs and uploads into the **draft**.
- **Bitrise and CircleCI hold no secret.** Their build is unsigned and uploads nothing. `fetch` downloads its `.dmg`
  and `Orrery_X.Y.Z_aarch64.app.tar.gz` here, signs the archive with this PC's key and uploads the three files into the release,
  a draft or a published one (then `pnpm release:desktop:local publish` again for the Mac feed). Never add the
  signing key or a GitHub token to either.
- Never print a token.
- Bitrise reads the repository through a read-only deploy key; CircleCI's GitHub App is installed on `orrery` only.
  On CircleCI only the script starts a build (the tag's config and code): a pipeline without its `tag` parameter runs nothing.
  Its token (`CIRCLECI_TOKEN`) needs Write access: a Read one answers 404.
- The harness's Mac build is not covered: it stays on Codemagic (`pnpm release:harness`).

## changelog.json (kouji-dev/orrery-releases, main)

Read by the site's changelog page (`landing/changelog.html`) and the old ADE's "What's new". Newest first. One entry
per release, written by `publish` from the CHANGELOG section and `--summary`, never from commit subjects:

```json
{
  "tag": "v0.30.3",
  "channel": "beta",
  "date": "December 8, 2026",
  "ref": "<7-char commit of the tag>",
  "summary": "One sentence a person understands: the headline of the release",
  "commits": [
    { "type": "fix", "hash": "<same ref>", "scope": "desktop", "msg": "One CHANGELOG line" }
  ]
}
```

- `type`: `feat` for something new, `fix` otherwise, guessed from the wording ("Fixed", "Fewer", "no longer" are fixes).
  One `commits` item per CHANGELOG bullet.
- A tag already listed is left as it is, so a second `publish` (the Mac joining) needs no `--summary`.
- Fixing an entry, by hand: read the file and its `sha`, `gh api -X PUT
  repos/kouji-dev/orrery-releases/contents/changelog.json` with message `chore(changelog): vX.Y.Z`; edit its `summary` and `msg`s in place; never reorder or drop entries.
- The release page of the same version must say the same thing: `gh release edit vX.Y.Z --notes-file <section>`.

## extensions.json (same repository)

- Every released view is listed at the version of its newest `<id>-vX.Y.Z` release; `updated` is that day.
- `performance` ships inside the app, never in the list.
- Compare: `gh release list -R kouji-dev/orrery-releases` against each entry's `version` and `source`.
- Text rules (title, description) are the project's "Extension names and descriptions"; the list's CI checks them.

## Limits

- The Windows app is cross-built on Linux: only the `smoke` job runs it on Windows (silent install, `orrery --version`,
  the extensions are there, the app stays up 20 seconds). Nobody clicks through it before it is public.
- A cold build is about 25 minutes for Windows and 20 for Mac; GitHub sometimes cancels a Mac job that waited too long
  for a runner: rerun it.
- cargo-xwin downloads Microsoft's CRT and Windows SDK, under their licence, at each cold build.
- No signing: Windows SmartScreen warns on a new installer.
- A published zip is never replaced: a changed view needs a new version.
- `fetch` wants `Orrery_X.Y.Z_aarch64.app.tar.gz`: a Bitrise or CircleCI build of 0.30.19 or older is refused.
- `changelog.json` holds the app's releases only; a view's release has no entry.
- Never during a release: another commit on `main` (the release pushes by SHA).
