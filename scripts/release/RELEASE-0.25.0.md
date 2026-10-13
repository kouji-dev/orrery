# Release 0.25.0 — the ADE binary rename

0.25.0 renames the desktop app's binary from `Orrery.exe` to `orrery-ade.exe`, so
it no longer shares an image name with the harness CLI `orrery.exe` (a
`taskkill /IM orrery.exe` or a PATH lookup for `orrery` could hit the app).
Only the binary moves. These **never** change: `productName` "Orrery", the window
title "Orrery", the install folder `%LOCALAPPDATA%\Programs\Orrery`, the
identifier `com.kouji.orrery`, the crate `orrery-ade` and the lib `orrery_ade_lib`.

Everything below is prepared on the branch; nothing ships until the user runs the
release. Do not run any step without the user's go-ahead.

## What is in the change

| Piece | Where | What it does |
|---|---|---|
| Binary name | `ade/src-tauri/tauri.conf.json` `mainBinaryName = "orrery-ade"` | The bundle ships `orrery-ade.exe` (the crate's own bin name, so no copy under another name in `target/`). |
| NSIS hook | `ade/src-tauri/nsis/hooks.nsh` (`bundle.windows.nsis.installerHooks`) | After install, before the app starts: deletes a stale `$INSTDIR\Orrery.exe` and retargets the desktop / Start menu shortcuts still pointing at it. On uninstall (not update) the stale binary goes too. tauri's template already does both when the uninstall key records `MainBinaryName`; the hook covers installs that lack it. |
| MSI | `ade/src-tauri/wix/main.wxs` (unchanged) | `MajorUpgrade Schedule="afterInstallInitialize"` removes the old product, `Orrery.exe` included, before the new files land. Shortcuts target `[!Path]`, the new binary. |
| Updater relaunch | `ade/src-tauri/updater-stub/src/main.rs` `APP_EXE`, `relaunch_target` (shipped in 0.24.10) | The 0.24.10 stub is handed `--app …\Orrery.exe` and relaunches the sibling `orrery-ade.exe` when the install left one. |
| Hook detection | `ade/src-tauri/src/agents/adapters/mod.rs` `LEGACY_HOOK_STEMS` (shipped in 0.24.10) | Agent hooks written by `Orrery.exe` are recognised and replaced by the `orrery-ade.exe` ones, not kept beside them. |
| Guards | `ade/src-tauri/src/update.rs` `rename_tests` | `mainBinaryName`, the stub's `APP_EXE` and the hook's single `Delete` agree; product name, identifier and title unchanged. |

## Gate: 0.24.10 adoption first

Why: an app older than 0.24.10 hands its own stub `…\Orrery.exe` and relaunches
exactly that. After a 0.25.0 install that file is gone (or stale), so the old
updater either fails to relaunch or relaunches the stale binary, which offers the
update again — a loop. 0.24.10's stub prefers `orrery-ade.exe`. So 0.24.10 must be
**published** (it is on `main`, not yet released — GitHub Actions quota) and most
active installs must have taken it before 0.25.0 goes out.

How to see it (no telemetry exists for versions in the field; GitHub download
counts are the only signal):

```bash
node ade/scripts/download-stats.mjs          # per tag: setup.exe, msi, update-checks
node ade/scripts/download-stats.mjs --json   # snapshot it; counts are cumulative
```

- The in-app updater downloads the release's own `-setup.exe` / `.msi`, so the
  `v0.24.10` installer count includes in-app updates.
- Gate passes when the `v0.24.10` installer count (setup.exe + msi) has reached
  the order of the active base — at least the installer count of the most-used
  recent release (e.g. `v0.24.9`) — and has flattened for a week (no fresh
  arrivals means those who update have updated).
- Plus the user's explicit go-ahead. The gate is a judgement call, not a script.

Someone who skips 0.24.10 entirely (a very old install) can still reinstall from
the landing page; the NSIS hook clears the stale binary in that case.

## Release steps (only on the user's go-ahead)

1. Merge the branch into `main` in the Desktop main checkout (memory: release flow).
2. Confirm `ade/src-tauri/tauri.conf.json` still has `"mainBinaryName": "orrery-ade"`.
3. Rehearse locally first — the workflow publishes straight to
   `kouji-dev/orrery-releases` with `--latest` (no draft), so this is the last
   look. Build `pnpm -C ade tauri build`, then install the `-setup.exe` over a
   0.24.10 install on a test account or VM (never the user's own install):
   - `%LOCALAPPDATA%\Programs\Orrery` holds `orrery-ade.exe` and no `Orrery.exe`;
   - the desktop and Start menu shortcuts open the app;
   - `~/.claude/settings.json` has one Orrery hook group per event, pointing at
     `orrery-ade.exe` (after the app reinstalls hooks);
   - the same with the `.msi` over a 0.24.10 MSI install.
4. From `main`, clean tree:
   ```bash
   pnpm -C ade release                       # = node scripts/release/bump.mjs release → 0.25.0
   # or stop before the push:
   cd ade && node scripts/release/bump.mjs release --no-push
   ```
   `bump.mjs` takes `release` (next minor) or `patch`; there is no `minor` kind.
   It stamps package.json / tauri.conf.json / Cargo.toml + Cargo.lock, commits
   `release: v0.25.0`, tags `v0.25.0` and pushes; the tag runs
   `.github/workflows/release.yml`.
5. After it is out, on a 0.24.10 install: in-app update to 0.25.0 relaunches the
   app (stub log `%TEMP%\orrery-updater.log`: `relaunch target …\orrery-ade.exe`).

## Rollback

- **Workflow failed before `gh release create`:** delete the tag
  (`git push origin :refs/tags/v0.25.0`, `git tag -d v0.25.0`) and revert the
  `release: v0.25.0` commit. Nothing reached users.
- **Published, found within hours:** delete the `v0.25.0` release in
  `kouji-dev/orrery-releases`; `releases/latest/download/latest.json` then
  resolves to v0.24.10 again and nobody else is offered 0.25.0. Those who already
  updated stay (the updater never downgrades). Then ship the fix as 0.25.1.
- **Published and adopted:** ship **0.25.1** with the fix
  instead, keeping `mainBinaryName = "orrery-ade"`. Renaming back to `Orrery` is
  not a rollback: the 0.25.0 stub is handed `…\orrery-ade.exe` and relaunches
  that path, which a rename back would remove, so it would need a stub change
  shipped first (the same two-step as 0.24.10 → 0.25.0).
- A user stuck on a stale binary: uninstall from Settings → Apps, then install
  the current `-setup.exe` from the landing page (settings live in
  `%APPDATA%\com.kouji.orrery`, kept unless "delete app data" is ticked).
