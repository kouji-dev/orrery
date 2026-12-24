# 0194 · Installing an extension approves what its views ask for

**Status.** accepted; §5 ended by [0195](0195-the-desktop-app-replaces-orrery-ade.md)
**Date.** 2026-12-18
**Amends.** supersedes proposed decision [0193](0193-a-views-grants-are-capped-by-what-was-approved.md) (rejected).
Restates decision [0143](0143-the-client-runtime-getorrery-app.md) §3: a view call is checked against its
extension's `[requires]`.

## Context

Audit 2026-12-17 item S2 found that a view that may write files could add to its own `[requires]`. Two fixes were
built: a view may not write Orrery's own folders (`~/.orrery`, any `.orrery/extensions`), and, as proposed decision
0193, every view call was cut to `[extensions.<id>] granted` in the person's `config.toml`.

The cap refused real views after an update: four first-party views gained `read = ["workspace"]`, their new
`[requires]` was not in the old record, and they were refused what they asked for. The window app has no screen to
ask again, so nothing told the person how to get them back short of installing each again.

The owner settled it: a person who installs a view already knows what it does, so installing it accepts what it
asks for.

## Decision

1. **A view's grants are its installed `orrery.toml`'s `[requires]`**, read as the file is now. Every check of
   `orrery_policy::view` (`exec`, read, write, list, watch, `fetch`, `openUrl`, `run`, a pane's `web`) reads them.
2. **Installing or updating the extension is the approval.** `[extensions.<id>] granted` does not cap a view, and no
   view is asked again or refused because its `[requires]` grew in an install or an update.
3. **A view still never writes Orrery's own folders** (`~/.orrery` or `ORRERY_HOME`, any `.orrery/extensions`), so
   it cannot rewrite an installed `orrery.toml`.
4. **What stays:** `orrery install` and `orrery ext dev` show what an extension asks for and record `granted`; the
   loader still cuts an extension *process* to that record (`orrery_registry::within_record`); every input a view
   sends is still checked by type in core.
5. **A linked (`orrery ext dev`) view whose `[requires]` grows while the terminal app runs is asked again there**, as
   before 0193 (decision 0147 §4).
6. **A refusal's fix names the manifest only**: add the grant to `[requires]` in its `orrery.toml`. It no longer says
   "then accept the consent again".

## Consequences

- An update can grow a view's permissions with no prompt. What it asks for stays visible: its list entry (the
  capabilities `orrery ext browse` shows) and the app's Add-ons show what it asks for.
- A linked `ext dev` folder is the author's own: a view allowed to write it can grow its own `[requires]`, and the
  window app does not ask again for it. Only installed copies are out of a view's reach.
- `spawn` still reaches past the folder guard: a view allowed to run a shell or `orrery` can change what any program
  can. This decision does not change what a `spawn` grant means.
- The `granted` record is now read only by the loader for extension processes; views and processes are approved by
  different things (the manifest and the record).
- Nothing is cached for views beyond the manifest itself: a call costs one `stat` of `orrery.toml`.
- No extension installed before audit #7 needs installing again for its views to work.

## Open questions

- Whether an update that grows a view's `[requires]` should at least say so (a notice, not a prompt).
