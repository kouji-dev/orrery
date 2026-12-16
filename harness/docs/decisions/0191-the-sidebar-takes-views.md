# 0191 · The sidebar takes views, at its top and its bottom

**Status.** accepted
**Date.** 2026-12-16
**Amends.** the places of a view (`docs-site/extend/views.md`, "Places"): two more.


## Context

A view's places are `pane.left`, `pane.right`, `below`, `tab`, `footer` and `popup`. All but the footer follow a
session. The desktop's sidebar is the one area always in sight that belongs to no session, and nothing can go
there: a view about several sessions (a backlog, pull requests waiting) has to sit in a session's pane.

## Decision

1. **Two places**: `sidebar.top` (over the folders and sessions) and `sidebar.bottom` (under them).
2. **A view there is a section**: its title as a header that folds it, its content under. There is no limit on
   how many there are.
3. **Each section has a set height**: `height` on the view, a share of the sidebar's height (`"30%"`) or pixels
   (`"240px"`); `"25%"` when it gives none. The person can set another in `[layout]`. The section never grows
   past it: scrolling inside is the view's own to do, in the container it draws.
4. **The folders and sessions stay in the middle** and have no set height: they fill what the sections leave and
   scroll there. The sidebar as a whole does not scroll.
5. **Several views stack** at each end in the layout's order; the person moves or hides each as any view
   (`[layout]`).
6. **A folded-away sidebar hides them**; the view keeps running as any hidden view does.
7. **A client with no sidebar** (the terminal ADE) shows the view at `pane.left`: the one fallback order of
   decision 0091.

## Consequences

- The sections take their heights first and the sessions list gets the rest. The list keeps room for three rows:
  when the sections ask for more than that leaves, each is cut by the same share, and the view scrolls what no
  longer fits.
- A share follows the window: a `%` section changes height when the window does; a `px` section does not.
- A view that does not scroll its own content loses what is under its height: nothing scrolls it for the view.
- A folded section is its header only, whatever its height.
- A view does not know its width (as today): a section is as narrow as the sidebar.
- Mockup first (`design/desktop`, the sidebar with a section at each end, folded and open), then the manifest, the
  host's placing, the shell, and a conformance fixture for the fallback.
- Docs: `extend/views.md` (Places, Limits), `extend/manifest.md`, `use/desktop.md`.

## Open questions

- None. Ruled out in the same discussion: a badge on a session's row is not allowed, and no other new place (a
  top bar button) is added; only the sidebar.
