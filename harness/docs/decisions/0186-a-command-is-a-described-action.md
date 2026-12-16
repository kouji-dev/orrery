# 0186 · A command is a described action

**Status.** accepted
**Date.** 2026-12-16
**Amends.** the views' `command` / `run` pair (`docs-site/extend/views.md`, "Another extension's command"): it gains a description, checked input and a result. Nothing is removed.


## Context

A view adds a command in code (`command(name, handler)`) and another extension calls it (`run(name, args)`) after
naming it under `[requires] ui = ["run:<name>"]`. The arguments are an untyped list, nothing describes them, "ok"
means delivered and no result returns, and the app learns a command exists only once its view has loaded. Nothing
can list what an extension offers, so a menu item, the palette or an agent cannot build on it.

## Decision

1. **A command may carry a descriptor**: `id`, `title`, `description`, `input` (named, typed fields), `returns`
   (optional) and `exposed` (decision 0188). It is the shape of a tool's description.
2. **Two ways to give it, one structure.** In code, as an argument of `command` (TypeScript) and of the Rust SDK's
   equivalent; or in the manifest under `[action.<id>]`. Both are optional. When both describe one id they must
   agree, else the extension fails to load with the two lines named.
3. **A described command's input is checked by the app** before the handler runs. A call that does not fit is
   refused with the field and what it wants.
4. **The handler's result returns to the caller** (`run` resolves to it), checked against `returns` when given.
5. **The handler is told who calls**: an extension, a menu, the palette, a key or an agent; the session and the
   node when there is one.
6. **A command declared in the manifest is known before its view loads.** A call to it loads the view first. One
   declared only in code is unknown while its view is closed: it is not listed and cannot back a menu item then.
7. **A command with no descriptor works as today**: untyped arguments, no result, not listed.
8. **Consent is unchanged**: a caller still names each command of another extension it runs.

## Consequences

- The SDKs (`@getorrery/app`, the Rust view SDK), the manifest (`orrery-ext-api`), the host's routing and the test
  double change together; `docs-site/extend/views.md` and `manifest.md` say both forms.
- **A described command is a public contract.** Once another extension calls it, a changed input breaks that
  caller. No version rule yet (open question).
- **Loading a view on a call** costs its memory and a delay on the first call.
- Only a view's commands: a tool of the Orrery agent or a CLI subcommand is not an action.

## Open questions

- A version rule for an action's input once others depend on it.
- Whether the undescribed form is deprecated, and when.
