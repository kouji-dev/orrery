# `@getorrery/app`

What a view of the Orrery ADE (`orrery --ade`) imports (harness decisions
[0142](../../docs/decisions/0142-an-extension-view-draws-and-runs-its-logic.md) and
[0143](../../docs/decisions/0143-the-client-runtime-getorrery-app.md)):

- `@getorrery/app`: state (`agents`, `tabs`, `focused`, `machines`, `theme`, `settings`), commands (`run`,
  `command`, `openTab`), machine calls (`exec`, `readTextFile`, `writeTextFile`, `listDir`, `watch`) and the
  extension's own (`call`, `shared`, `setShared`, `notify`). Every machine call answers a `Result`: a value, a
  `refused` with its fix, or an `error`. Nothing throws for a denial.
- `@getorrery/app/ui`: the nsh components, re-exported from the nsh the app pins (`0.6.1`).
- `@getorrery/app/testing`: `createDouble()`, a bridge that records calls and answers from a table.

The bridge is built into the app; this package forwards to it. How to write a view is
[docs-site/extend/views.md](../../../docs-site/extend/views.md).

```bash
pnpm -C harness/clients/app-sdk-ts exec tsc --noEmit
pnpm -C harness/clients/app-sdk-ts test
```

`types/nsh.d.ts` is a hand-written stand-in for nsh's own declarations (props typed loosely), used to type-check
here and in the examples until the app's build writes nsh's `.nsh/types`.

## Limits

- A view's props for nsh components are not checked by this package's stand-in types: they are, in the app's
  build, by nsh's own declarations.
- The double answers by the exact call spelled out (`exec git diff --numstat`); argument order matters.
- The double's state is not reactive: set it before the code under test reads it.
