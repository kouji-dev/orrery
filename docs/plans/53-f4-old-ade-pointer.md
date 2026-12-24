# Plan 53 F4 · The old ADE's last update: the text it shows

**Out of date (2026-12-23).** `orrery --ade` is removed (harness decision [0195](../../harness/docs/decisions/0195-the-desktop-app-replaces-orrery-ade.md)):
the old ADE should point to Orrery Desktop, https://getorrery.dev/#install. The words below are not to be shipped as they are.

**For `kouji-dev/orrery-ade`.** Platform decision [0040](../decisions/0040-the-ade-is-the-orrery-app.md) §3: when the
app ships its window, the ADE's last update tells people to install the orrery app, and its download page says the
same. This note holds the words; the change itself is made in that repository, in its last release, by its own
pull request. Nothing here touches it.

**Ship it only after** a harness release whose Windows archive carries `orrery-app.exe` and whose `install.ps1`
copies it (plan 53 F4). Before that, the steps below would install an `orrery` with no ADE.

## The notice (shown once at start, then from the Help menu)

Title: **The ADE has moved into Orrery**

> This app is no longer updated. The ADE now comes with `orrery`: your agent CLIs in tabs, extensions' views beside
> them, in a terminal or a window of its own.
>
> 1. Install Orrery: in PowerShell, `irm https://getorrery.dev/install.ps1 | iex`
> 2. Open it: `orrery --ade --window`
> 3. From its tray icon, choose **Add Orrery ADE to the Start menu**.
>
> This app keeps working, with fixes for a broken install or a security issue only. Files, review, the editor and git
> come to the new ADE as extensions; keep this one for them meanwhile.

Buttons: **How to move** (opens `https://getorrery.dev/docs/ade/move-to-orrery.html`) · **Later**.

## The update notice (the updater's release notes)

> The last update of this app. The ADE has moved into Orrery: `irm https://getorrery.dev/install.ps1 | iex`, then
> `orrery --ade --window`. See https://getorrery.dev/docs/ade/move-to-orrery.html

## The download page (`landing/ade.html` in the orrery repository, not the ADE's)

Heading: **The ADE is now part of Orrery.** Body: the three steps above. The old download stays below, under
"The previous desktop app (no longer updated)".

## Limits

- **The docs URL** assumes the site's page for `docs-site/ade/move-to-orrery.md`; check it once the site is built.
- **The new ADE has no import** of the old one's sessions, worktrees or settings.
- **macOS and Linux** users of the old ADE have no published build of it; the notice is for Windows.
