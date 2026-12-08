---
name: desktop-release
description: Release the Orrery desktop app (orrery-desktop) for Windows and Mac and keep every public feed right - the GitHub release page, latest.json, changelog.json and extensions.json on kouji-dev/orrery-releases. Use when asked to release the desktop app, cut a patch, publish a view extension, or fix a changelog, release notes or the extension list.
---

# Desktop release

Released from the owner's PC (Windows) and Codemagic (Mac), never the GitHub workflow. Plan:
`docs/plans/19-releases-from-the-owners-pc.md`. Publishing waits for the user's go-ahead.

## Steps

1. **Notes first.** Add `## X.Y.Z` to `harness/clients/desktop/CHANGELOG.md`: what the person updating sees or can
   do now, one line each, no commit prefixes, no decision numbers. The release refuses to build without it.
2. Bump `harness/clients/desktop/Cargo.toml` and the `orrery-desktop` entry of `Cargo.lock`. Commit, tag `vX.Y.Z`,
   push `HEAD:main` (fast-forward), push the tag, `git fetch origin main:main`, check HEAD = main = origin/main.
3. Windows: `pnpm release:desktop:local build`. Mac: Codemagic workflow `desktop-mac` on the tag.
   `pnpm release:desktop:local status` until both say uploaded.
4. `pnpm release:desktop:local publish --yes`. It refuses a dirty worktree: publish from a clean detached worktree
   of the tag (`git worktree add --detach <dir> vX.Y.Z`), then remove it.
5. **`changelog.json`, by hand** (below). The script does not write it.
6. A changed view: bump its `orrery.toml` version, `pnpm release:views publish --only <id> --yes` (it commits
   `extensions.json`). Then check the list (below).
7. Check: the release is "Latest" with 5 assets; `latest.json` and `ade-mac-latest.json` say X.Y.Z with the notes;
   `changelog.json`'s first entry is `vX.Y.Z`.

## changelog.json (kouji-dev/orrery-releases, main)

Read by the site's changelog page (`landing/changelog.html`) and the old ADE's "What's new". Newest first. One entry
per release, written by hand from the CHANGELOG section, never from commit subjects:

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

- `type`: `feat` for something new, `fix` otherwise. One `commits` item per CHANGELOG line.
- Write it through the contents API: read the file and its `sha`, prepend the entry, `gh api -X PUT
  repos/kouji-dev/orrery-releases/contents/changelog.json` with message `chore(changelog): vX.Y.Z`. Read it back and
  check the count grew by one and the first tag.
- Fixing an old entry: edit its `summary` and `msg`s in place; never reorder or drop entries.
- The release page of the same version must say the same thing: `gh release edit vX.Y.Z --notes-file <section>`.

## extensions.json (same repository)

- Every released view is listed at the version of its newest `<id>-vX.Y.Z` release; `updated` is that day.
- `cost` is never listed (not working). `projects` and `performance` ship inside the app, never in the list.
- Compare: `gh release list -R kouji-dev/orrery-releases` against each entry's `version` and `source`.
- Text rules (title, description) are the project's "Extension names and descriptions"; the list's CI checks them.

## Limits

- No signing: Windows SmartScreen warns on a new installer.
- A published zip is never replaced: a changed view needs a new version.
- `changelog.json` holds the app's releases only; a view's release has no entry.
- Never during a release: another commit on `main` (the release pushes by SHA).
