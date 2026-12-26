# @getorrery/styles

The Orrery design system as CSS, for every front end (ADE, Cloud web + phone, `@getorrery/chat`, landing).
Source-only: no build step. Decision [0010](../../docs/decisions/0010-one-design-system-library.md), plan [08](../../docs/plans/08-shared-design-system.md).

| File | What |
|---|---|
| `tokens.css` | Every token: Graphite + Paper surfaces, ink, accent roles, semantics, `--st-*`, `--vcs-*`, `--log-*`, `--syn-*`, `--term-*`, type, space, density, radius, motion, z. Themes: `data-theme="graphite"` / `"paper"`, or the app names `"orrery"` / `"orrery-light"`; `:root` is Graphite. |
| `base.css` | Reset, body type, links, focus ring, scrollbars, selection, `code` / `kbd` / `pre`, utilities. |
| `layout.css` | App frame and flow: `.o-app`, `.o-topbar`, `.o-sidebar`, `.o-main`, `.o-split`, `.o-row` … |
| `components.css` | The `.o-*` component classes (the contract `@getorrery/ui` renders). Reference: `design/design-system/README.md`. |
| `kouji.css` | kouji-ui's theme (`--kj-*` for both themes) and the overrides that make every `kj-*` look like its `.o-*` twin. |
| `index.css` | All of the above, in order. |
| `tokens.ts` / `tokens.json` | Generated: every colour token resolved to hex, `{ graphite, paper }`, for non-CSS clients (Ink, Monaco, canvas). |
| `syntax.ts` | `tokenize` / `highlight` / `lang` / `color` for js/ts, rust, json, toml, css, md (the canvas's `OrrSyntax`). |

## Use

```jsonc
// angular.json "styles", in this order
"node_modules/@kouji-ui/themes/src/base.css",
"node_modules/@kouji-ui/themes/src/density.css",
"node_modules/@kouji-ui/core/overlay/overlay.css",
"node_modules/@kouji-ui/components/src/overlay/overlay.css",
"node_modules/@getorrery/styles/index.css",
"src/styles.css"   // page layout only
```

Import order inside `index.css`: `tokens` → `base` → `layout` → `components` → `kouji`. Fonts (Inter, JetBrains
Mono, Space Grotesk) are linked from the app's `index.html`, as the desktop app and Cloud do today.

```ts
import { tokens, tokenColor, themeName } from '@getorrery/styles/tokens';
import { tokenize, highlight, lang } from '@getorrery/styles/syntax';
```

## Rules

- **Apps define no tokens and override no `kj-*` selector.** A missing token or look is added here (or upstream in
  kouji-ui, after asking); the app keeps only its page layout.
- **Never rename an `.o-*` class**: `@getorrery/ui` and the canvas build against them.
- The design system mirrors this package: `design/design-system/tokens.css` (+ `tokens.json` made from it), and the base, layout and components parts of `design/design-system/components/bundle.css` and `bundle.js`. Edit here, then `pnpm -C ui/styles sync-design`.
- `tokens.json` holds literal colours, radii, spacing and type only. What it cannot hold (a `var()`, a `color-mix()`, sizes, weights, shadows, density) is written to the `tokens-rest.css` part of `bundle.css` by the same command, because a Design System card compiles its tokens from `tokens.json` alone. Keep one declaration per `--name: value;` in `tokens.css`, each ending with `;`.
- After editing `tokens.css`: `pnpm -C ui/styles gen`. `pnpm -C ui/styles check` fails when `tokens.ts` / `tokens.json`
  or the canvas mirror are stale.
