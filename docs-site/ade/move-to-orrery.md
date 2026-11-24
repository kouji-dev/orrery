---
title: Moving to orrery --ade
section: ADE
order: 0
---

# Moving to `orrery --ade`

**The desktop ADE (`orrery-ade.exe`) is frozen at its last release.** It gets fixes for a broken install or a
security issue only. Its successor is the ADE inside `orrery`: agent CLIs in tabs, extensions' views beside them, in
your terminal or in a window of its own.

## Move over

1. Install `orrery`, which brings the ADE (on Windows, in PowerShell):

   ```powershell
   irm https://getorrery.dev/install.ps1 | iex
   ```

2. Open it in a window:

   ```bash
   orrery --ade --window
   ```

3. The installer adds **Orrery ADE** to the Start menu. If yours is missing (an older install), choose **Add
   Orrery ADE to the Start menu** from its tray icon.
4. Once you have moved, uninstall "Orrery" from **Settings → Apps** if you no longer want the old ADE.

The two can stay installed side by side: the old one is `Orrery` in the Start menu, the new one `Orrery ADE`.

## What carries over, what does not yet

| In the old ADE | In `orrery --ade` |
|---|---|
| IDE mode: any CLI agent in a terminal | Agent tabs: Claude Code, Codex, pi, Gemini CLI, Orrery, or any command ([The ADE](../use/ade.md)) |
| Agent mode: Orrery sessions as a chat | Orrery as an agent tab, drawn by its terminal client |
| Add-ons: extensions | The Extensions screen: the same extensions, managed by `orrery` |
| Files, review, editor, git graph, pull requests, search, worktrees | Not yet: they come back as extensions |
| Tray, updates | The tray, and updates by the installer ([The ADE in a window](../use/ade-window.md)) |

## Limits

- **The old ADE's sessions, worktrees and settings are not imported.** Your agents' own sessions (Claude Code's,
  Codex's) stay where those CLIs keep them, and each CLI resumes them as usual.
- **The editor, review and git features are missing** until their extensions ship. Keep the old ADE for them
  meanwhile.
- **The window's views, tray and Start-menu shortcut are Windows-only** for now.
