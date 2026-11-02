# 0100 · Finding, installing and updating extensions from the harness

**Status.** accepted · 2026-11-01 (the user, in session); §1 and §2 amended by [0107](0107-extensions-list-rows-search-box-and-arrows.md) (two-line rows, the search box at the top, the arrows); §4 by [0108](0108-extensions-attach-on-reload.md) (the summary says to type `/extensions reload`).
**Date.** 2026-11-01
**Amends.** decision [0098](0098-install-by-runtime-and-managing-extensions.md) §3 (the five acts
get their shape in `/extensions`: one list, a selection, batches, updates). Builds on
[0083](0083-asking-and-telling-the-person.md) (the host tells the person), [0003](0003-config-is-the-setup.md)
(every choice is a config key) and [0099](0099-everything-that-runs-is-an-extension.md) (built-ins
update with Orrery; the list's `kinds`).

## Context

- `/extensions` today shows what is loaded and its processes. Decision 0098 gave it the five acts
  (browse, install, load/unload, remove, update) without saying how a person sees and uses them.
- A person learns that an extension has a new version only by looking.
- Installing several extensions means one command each, with nothing showing how far each got.

## Decision

1. **`/extensions` is one list of every extension**, installed or not: the list
   (`extensions.json`, and any configured index) and what is installed locally. Each row has:
   - a marker: **●** installed, **○** not installed, **↑** an update is available; an unloaded
     extension is dimmed;
   - its name;
   - a small subtitle: installed shows its version, kinds and loaded or unloaded; not installed
     shows its kinds, author and description; a built-in says "comes with Orrery".

   Filters **All · Installed · Updates** (Tab). **`/`** searches name, description, author, tags
   and kinds; Esc clears the search.

2. **Select, then act, on one extension or several.** ↑↓ (or j k) move; **Space** selects or
   unselects the row (several may be selected); **`i`** installs the selection, or the row under
   the cursor when nothing is selected; **`u`** updates it; **`x`** removes it, asking whether to
   keep its configuration (kept by default); **`l`** loads or unloads it; **Enter** opens its
   details; Esc leaves the search, then the selection, then closes.

3. **One consent for a batch, every extension's asks shown.** The consent screen lists each
   extension of the batch with its grants and its build step; "yes" installs them all, and any one
   can be unticked first. Consent comes after download and verify (decision 0099 §6).

4. **Progress for each, a summary at the end.** Each extension of a batch shows its step
   (download, verify, consent, dependencies, build, then ✓ done or ✗ failed with its fix). A
   failure does not stop the others; the batch ends with a summary line ("3 installed, 1 failed:
   see its fix"). The list stays usable while it runs.

5. **Updates are found and offered.** An extension has an update when its list entry's version
   is newer than the installed one. When the harness opens, **after the screen is drawn**, it
   checks in the background, from the cached list refreshed at most once a day
   (`[extensions] checkUpdates = "daily"`, or `"off"`). If any can be updated, a notice says how
   many and offers **to update them all** (`/extensions update`, or **`U`** in `/extensions`) or
   to review them (`/extensions`, filter Updates). Dismissed, the notice does not come back for
   the same set of updates. An updated extension that is loaded restarts, and what it placed on
   screen comes back. **Built-ins are not offered here**: they update with Orrery, through Orrery's
   own update notice (decision 0098 §2).

6. **Without a screen, the same acts are commands.** `orrery ext browse [--updates]`,
   `orrery ext install <id>…`, `orrery ext update <id>… | --all`, each with `--json`.
   `orrery run -p` and `--json` never check for updates.

7. **The same list everywhere.** The ADE's Add-ons and the chat show the same markers, subtitles,
   selection, batch progress and update notice, each in its own form.

## Consequences

- `/extensions` (ratatui and Ink together, decision 0096), the ADE's Add-ons and the chat gain
  the list, the selection, the batch consent and the progress.
- The harness gains a background update check at start, with its config key and its notice.
- `orrery ext` gains `browse --updates`, multi-id `install` and `update --all`.
- Drawbacks:
  - The update check fetches the list once a day when the harness opens, unless turned off.
  - Approving a batch at once makes it easier to say yes to more than one meant; each
    extension's asks are listed to keep it readable.
  - Restarting an updated extension interrupts what it was doing.
  - An extension installed from a source not in the list (a git URL, a local path) is never
    checked automatically; `orrery ext update <id>` checks its source when asked.
