# 0069 · Extensions live in `.orrery/extensions`, ours included

**Status.** accepted · 2026-10-23 (the user, in session); §3 amended by
[0104](0104-one-extension-zip-discovery-and-install-from-a-repo.md): installers no longer copy extensions; the first run installs the defaults ([0103](0103-the-defaults-install-on-first-run.md)).
**Supersedes.** [decision 0068](0068-shipped-extensions-trust-grants-and-off.md) §1 (trusted by
location in a folder beside the binary); answers [decision 0066](0066-every-extension-is-a-process.md)
open question 2 with its other option
**Amends.** [plan 39](../plans/39-every-extension-a-process.md) T4.2, T4.4, P9

## Context

Plan 39 shipped our extensions as a read-only `extensions/` folder beside `orrery`, found from the
running binary's own path. That made a build's extensions invisible unless you knew where the exe
was, tied them to one copy of the binary, and gave Orrery a third place to look that a person
never configures. The person's rule is simpler: extensions are in `.orrery/extensions`, the user's
or the project's, and nowhere else.

## Decision

1. **Two places, both listed.** Extensions load from `~/.orrery/extensions` (the user layer, `HOME`
   then `USERPROFILE`) and `<workspace>/.orrery/extensions` (the folder `orrery` runs in, or
   `--workspace`; a trusted workspace only). Nothing is read from beside the binary.
   `ORRERY_SHIPPED_DIR` remains as an extra folder that only tests and a node's container sessions
   set (the session's `orrery` is handed the node's Linux extensions at `/opt/orrery/extensions`);
   a person's `orrery` never has it.
2. **The closer one is used, and the listing shows both.** For one id the workspace copy is used.
   `orrery ext list`, `/extensions` and `--json` list every copy with where it comes from (`FROM`:
   `user` / `workspace`); a copy hidden by a closer one is listed as `shadowed`, under the one in
   use.
3. **Ours get there by copying.** The installers (`install.sh`, `install.ps1`, the ADE's harness
   install, the node image) copy the release archive's `extensions/` into `~/.orrery/extensions`,
   replacing the folders of the ids it carries and leaving every other folder alone.
   `cargo xtask dev-extensions` builds and copies the same way into `$HOME/.orrery/extensions`
   (a sandbox when `HOME` points at one).
4. **Updated by hand.** Nothing refreshes on its own. Running the installer again (or
   `dev-extensions`) is the update; an id turned off stays off, because that is configuration
   (`[extensions.<id>] enabled = false`).
5. **Trusted by id in the user layer.** An extension in `~/.orrery/extensions` whose id is one of
   ours (a list compiled into `orrery`) is trusted and granted what it declares, as 0068 §2–4
   granted the shipped folder. The same id in a workspace layer is a project's code and gets no
   such trust: policy and consent decide, as for any third-party extension.
6. **Off and on.** `orrery remove <one of ours>` writes `enabled = false` and keeps the folder;
   `orrery install <id>` turns it back on. The default client (`ratatui`) is still refused.

## Consequences

- A dev build and an installed Orrery share `~/.orrery/extensions` unless `HOME` is a sandbox:
  `dev-extensions` without one replaces the installed copies, and re-running the installer puts
  them back.
- An upgraded `orrery` runs the extensions already copied until the installer runs again; the API
  stays `orrery-ext/1` (invariant 10), so an older copy still loads.
- Anything that can write to the home folder can place a trusted extension under one of our ids.
  Accepted for now; signing the release archive together (plan 39 Later) is where that tightens.

## Open questions

- Whether `orrery install <one of ours>` should also fetch a newer copy (today: re-run the
  installer).
