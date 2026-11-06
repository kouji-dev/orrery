# 0034 · Two brand fills, named apart: the gradient and the shader

**Status.** accepted, settled with the user on 2026-11-06
**Date.** 2026-11-06
**Amends.** the Color spec's line in `design/ADE-02-color.dc.html`, "The three-ray gradient belongs to the mark, not
to chrome": it now names both fills and allows the shader for a rare call to action. Additive to
[0010](0010-one-design-system-library.md).

## Context

The design system called two different looks "multi colour". One is a flat gradient of the three brand colours. The
other is the shader field: nine colours under a streak texture, used by `<orr-logo shader>` and Join the waitlist,
which only had a page-local `.wl-shader`. The tray's Update Orrery row (ADE decision 0004) was first drawn with the
wrong one, and nothing in the system let anyone ask for the right one by name.

## Decision

1. **Two classes** in `@getorrery/styles`, `components.css`:

   | Class | What | Use |
   |---|---|---|
   | `.o-fill-gradient` | The three brand colours, flat | The mark's own colours; not chrome |
   | `.o-fill-shader` | Nine colours under the streak texture | A rare call to action |

2. **Dark ink on both.** White fails: 1.81:1 on the cyan end.
3. **A 30% white veil is part of `.o-fill-shader`.** It is the least that keeps dark ink readable under text: 4.64:1
   under the tray row's label, against 2.49:1 with no veil.
4. **Static in the apps.** The landing page's drift is its own; the Motion spec has no decorative loops.

## Consequences

- **Cost:** about 16 KB in `components.css`, for the embedded texture, in every front end that loads it. It is the
  same 320 × 160 copy the logo already embeds.
- **Softer than the landing button:** the veil lightens it, and the texture looks soft on a very large area.
- **Contrast varies:** the streaks differ across a surface. Across the whole tray row the lowest is about 4.47:1, in
  a part with no text. Measure again on a new size.
- **`.o-fill-shader` takes `position: relative` and `::before`,** so it can't use its own `::before`.
- **Native menus can't use either:** the tray's Linux menu stays a plain row.
- **Not migrated:** the landing page keeps `.wl-shader`, because moving it isn't needed and it has no veil.
- `.o-fill-gradient` has no user yet, only its swatch on `System-00-Components`.
- Reference: `design/system/README.md`, "Brand fills". The boards show both on `System-00-Components`.

## Open questions

None.
