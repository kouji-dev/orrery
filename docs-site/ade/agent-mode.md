---
title: Agent mode
section: ADE
order: 1
---

# Agent mode

> **This ADE is frozen at its last release.** Its successor is `orrery --ade`: see [Moving to orrery --ade](move-to-orrery.md).

The ADE is the Orrery desktop app. It has two modes, switched in the top bar: **Agent mode** and **IDE mode**.

**Agent mode runs Orrery harness sessions, drawn as a chat.** It has no terminal and no CLI agents; those live in [IDE mode](ide-mode.md).

## First open

The ADE does not ship `orrery`. The first time you open Agent mode without it, the ADE offers to install it into `~/.orrery/bin`, from the same release files and checksums as the install scripts. It shows progress, lets you cancel, and says what to do if it fails.

At connect, the ADE checks the harness version. It offers an update, or says that the ADE itself is too old.

The path to the binary is the setting `harness.bin`. Setting it by hand does the same as the install button.

## The rail

The rail lists **every harness session on your machines**, whoever started it: the TUI, the ADE, Orrery Cloud or the phone. Each row shows the machine, the state, the cost and the context. Rows are grouped by repository.

Sessions on other machines appear once you sign in to Orrery Cloud (Settings → Orrery Cloud). An offline session opens in a read-only view instead of being greyed out.

## Orrery Cloud in the ADE

**Use this computer.** After your first Cloud sign-in the ADE asks once: **Use this computer as a machine in Cloud**. Yes joins this computer's node (`orrery node join`, with a one-time token; no device code) and restarts it so it dials the relay. Its sessions then show on your other screens. The answer is remembered; Settings → Orrery Cloud has the same switch. Turning it off stops nothing: remove the machine in Cloud to leave. Opening the ADE again never adds a second machine.

**Status bar.** The Cloud item shows the link, and a click opens Settings → Orrery Cloud.

| Shows | Means |
|---|---|
| `Cloud: signed out` | You are not signed in. |
| `Cloud: connecting…` | Connecting. |
| `Cloud` (green dot) | Connected. Changes from other screens arrive at once. |
| `Cloud unreachable · retry in 12s` | Cloud did not answer. The ADE retries on its own, waiting 1 s up to 30 s; **Retry now** in Settings tries at once. |
| `Cloud: sign in again` | The sign-in expired. Use **Sign in again** in Settings. |

**Auto-reattach.** An open chat reconnects by itself when the link returns and continues from where it stopped, with no Retry.

See [Orrery Cloud and your machines](../use/cloud.md) for joining, config history and continuing offline sessions.

## Start a session

**New session** asks three things:

1. **Machine:** this one, or another on your account.
2. **Repository:** each new session gets its own worktree on a branch `agent/<id>`, so two sessions on one repository never share a folder.
3. **Provider and model:** skipped once `providers.default` is set on that machine. A first-time setup on this machine writes the same keys `orrery providers add` writes. A remote machine without providers says to set them in Orrery Cloud.

## Dropdowns

- **Projects** are ordered by last activity: a worktree created, an agent spawned or launched. The most recent is first.
- **Search** appears on a list of 8 options or more. The query resets each time the list opens.
- **Source branches** are in two groups, **Local** (open) then **Remote**; each folds.
- A **base branch that does not resolve** fails with the fix (fetch it, or pick another) instead of silently starting from HEAD.

**Limits.** Activity outside the app (a plain `git worktree add`) does not count toward the order. A list under 8 options has no search box.

## Work in it

- The chat draws the same thread as the TUI: messages, folded tool lines, reasoning, the consent bar, the status line and the mark.
- Consent prompts appear inline. **Needs you**, in the top bar, counts the prompts waiting across every session; open it to jump to one and answer it.
- The changes column lists the session's live changes. A file opens its diff.
- **Commit**, **Push** and **Open file** run on the session's own machine, as your action, not the agent's. They need no consent prompt and are audited as yours.

A turn typed in the ADE shows in an attached TUI, and the other way round.

### Mods in the panes

- A mod placed in `pane.left` or `pane.right` (the [PR board and Standup](../extend/mods.md), say) is a column beside the thread; several in one pane are tabs, and a click on a tab shows that mod.
- **Left pane · N** and **Right pane · N**, beside the model under the input, show or hide a whole pane. Hidden, its mods keep running and it comes back on the tab it showed.

**Limits**

- Hiding lasts for this session in this window; a new session shows the panes again. The ADE's top bar has no toggle.
- A pane's ✕ closes one mod for the session, not the pane.

## Keys

`Ctrl+K` shows every command. `j` / `k` walk the sessions; `Alt+N` jumps to the next blocked one. Settings → Keymap lists every binding, with a VS Code and an IntelliJ preset.

Related: [Orrery as an agent](orrery-agent.md), [Add-ons](add-ons.md).
