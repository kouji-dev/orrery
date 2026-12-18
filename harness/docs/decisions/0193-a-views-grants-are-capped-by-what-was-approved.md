# 0193 · A view's grants are capped by what was approved

**Status.** rejected (2026-12-18): superseded by [0194](0194-installing-an-extension-approves-what-its-views-ask-for.md)
**Date.** 2026-12-17
**Amends.** nothing. Builds on decision [0143](0143-the-client-runtime-getorrery-app.md) §3 (a view call is checked against
its `[requires]`) and on the install record of audit #7 (`[extensions.<id>] granted`).

## Context

Audit 2026-12-17 item S2: the node checked a view's calls against its extension's `orrery.toml` as the file said
it at that moment. A view allowed to write files could add to its own `[requires]` and get more at its next call,
without the person being asked. The first half of the fix stopped a view writing Orrery's own folders
(`~/.orrery`, any `.orrery/extensions`), but a linked extension's folder (`orrery ext dev`) stays writable, and the
check still trusted the file.

What the person approved was already written down: every consent route (`orrery install`, `orrery ext dev`, the
app's Add-ons with `--yes`, the terminal app's consent asked again) records `[extensions.<id>] granted` in the
layer it installs into, and the harness's loader already cuts an extension process's grants to it
(`orrery_registry::within_record`). Views did not read it.

## Decision

1. **A view call is allowed only when its grant is both in the live `[requires]` and in the approval.** The node
   cuts each manifest it checks to `[extensions.<id>] granted` (`orrery_policy::view::approved`) before any check of
   `orrery_policy::view` reads it: `exec`, read, write, list, watch, `fetch`, and the files an extension's process
   reads for a view's `call`. The app does the same for a pane's `[requires] web`.
2. **Only the person's own `config.toml` approves** (`~/.orrery/config.toml`, or under `ORRERY_HOME`), which no
   view may write. A workspace's `.orrery/config.toml` approves nothing: a view with `write = ["workspace"]` can
   write it.
3. **No record approves nothing** (fail closed). Orrery's views shipped inside the app are unaffected: one that asks
   for `[requires]` already waits until it is installed, which records the approval.
4. **The record stays where it is**: `[extensions.<id>] granted`, one `aspect(target)` per entry, `aspect(*)` for a
   whole aspect (decision 0003: config is the setup; writing it by hand approves the same). No second record.
5. **A refusal reads as today's**: the `[requires]` it lists are the approved ones, and the fix ends "then accept
   the consent again". The terminal app's consent asked again measures a linked view's grown `[requires]` from the
   approval, so a manifest that grew while the app was closed is asked about at the next start.

## Consequences

- An extension installed before audit #7 has no record: its views are refused what they ask for until it is
  installed again (`orrery install <id>`).
- An extension installed into a folder (`orrery install --to workspace`) is refused until it is approved in the
  person's own layer.
- The managed and organisation layers are not read for a view's approval: a managed `granted` narrower than the
  person's does not narrow a view yet.
- `spawn` reaches past it: a view approved to run `orrery`, a shell or any program that writes files can rewrite
  the record through it. This decision does not change what a `spawn` grant means.
- A whole aspect is approved only by `aspect(*)`: `spawn = true` approved as `spawn(git)` is refused every program.
- The node reads the record once and again only when the file's time or size changes; a rewrite within one tick at
  the same size is missed until the next change.
- The record's reading is written twice: in `orrery_registry::within_record` (the loader) and in
  `orrery_policy::view::approved` (views), because the policy crate cannot depend on the registry. A change to the
  format changes both.
- The window app does not ask again when a linked view's `[requires]` grows; its calls are refused with the fix.
- The app's own checks of `openUrl`, another extension's command and `processes()` still read the file alone: they
  move to the cut manifest when the app's host reads it through `approved` too.

## Open questions

- Whether the managed and organisation layers' `granted` should cap views as they cap extension processes.
- Whether the refusal should say "approved" rather than "lists" once the transport can tell an unapproved entry
  from a missing one.
