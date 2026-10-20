---
title: Agent mode
section: ADE
order: 1
---

# Agent mode

The ADE is the Orrery desktop app. It has two modes, switched in the top bar: **Agent mode** and **IDE mode**.

**Agent mode runs Orrery harness sessions, drawn as a chat.** It has no terminal and no CLI agents; those live in [IDE mode](ide-mode.md).

## First open

The ADE does not ship `orrery`. The first time you open Agent mode without it, the ADE offers to install it into `~/.orrery/bin`, from the same release files and checksums as the install scripts. It shows progress, lets you cancel, and says what to do if it fails.

At connect, the ADE checks the harness version. It offers an update, or says that the ADE itself is too old.

The path to the binary is the setting `harness.bin`. Setting it by hand does the same as the install button.

## The rail

The rail lists **every harness session on your machines**, whoever started it: the TUI, the ADE, Orrery Cloud or the phone. Each row shows the machine, the state, the cost and the context. Rows are grouped by repository.

Sessions on other machines appear once you sign in to Orrery Cloud (Settings → Orrery Cloud).

## Start a session

**New session** asks three things:

1. **Machine:** this one, or another on your account.
2. **Repository:** each new session gets its own worktree on a branch `agent/<id>`, so two sessions on one repository never share a folder.
3. **Provider and model:** skipped once `providers.default` is set on that machine. A first-time setup on this machine writes the same keys `orrery providers add` writes. A remote machine without providers says to set them in Orrery Cloud.

## Work in it

- The chat draws the same thread as the TUI: messages, folded tool lines, reasoning, the consent bar, the status line and the mark.
- Consent prompts appear inline. **Needs you**, in the top bar, counts the prompts waiting across every session; open it to jump to one and answer it.
- The changes column lists the session's live changes. A file opens its diff.
- **Commit**, **Push** and **Open file** run on the session's own machine, as your action, not the agent's. They need no consent prompt and are audited as yours.

A turn typed in the ADE shows in an attached TUI, and the other way round.

## Keys

`Ctrl+K` shows every command. `j` / `k` walk the sessions; `Alt+N` jumps to the next blocked one. Settings → Keymap lists every binding, with a VS Code and an IntelliJ preset.
