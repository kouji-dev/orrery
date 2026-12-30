# 0208 · A pinned folder stays open and first

**Status.** proposed
**Date.** 2026-12-30
**Amends.** 0164 §9 (the keys of `[[folders]]`), 0179 §1 and §5 (the order of the top bar, and closing a folder's tab)

## Context
The top bar lists the open folders in the file's order, so opening a folder listed above another moves that one's tab.
Each tab has its ✕ beside the name, and one slip closes the folder's tab.

## Decision
- A `[[folders]]` row may say `pinned = true`. The call `orrery.folderPin` writes it, with `open = true`; unpinning
  removes it and leaves the folder open. Writing the key by hand does the same.
- A pinned folder is open in every start. The top bar draws pinned folders first, each group in the file's order. The
  sidebar's rows do not move.
- A pinned tab has a pin where the ✕ is. The pin is not a button: unpinning is in the folder's menu and in the command
  `pin-folder`, which has no chord of its own.
- The host refuses to close or delete a pinned folder, whoever asks, and says to unpin it first. Rename and reorder
  stay.
- A crowded bar draws pinned tabs 48 points wide (the folder's plate and the pin), and the others share what is left.
- A repository's `config-ade.toml` pins nothing: the window cannot change its list of folders, so Pin is off there.
- No action of the app pins or unpins, and extensions are not told which folder is pinned.

## Consequences
- The top bar's order differs from the sidebar's once a folder is pinned. Next and previous folder follow the bar.
- A later call that closes, deletes, moves or renames a folder for someone else refuses a pinned one by itself.
- Orrery Desktop 0.30.21 ignores `pinned` and may close or delete the folder; a version before it does not start
  with the key. 0.30.21 and earlier refuse the whole file when `[keys.bind]` holds `pin-folder`.
- The pin is a rule of the app, not a lock: a program that can write the person's files can remove it.
- Desktop only: folders exist nowhere else.

## Open questions
A default chord for `pin-folder`. Whether extensions read `pinned`, when a folder can be an extension's own.
