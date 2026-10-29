# design/

A synced copy of the Orrery **Design canvas** on claude.ai. That canvas is the source; this folder is
a snapshot of it, refreshed on request.

- `canvas.json`: the canvas index (artboards, their frames, order, notes).
- `*.dc.html`: one file per artboard (a Design Component page). They render inside the canvas
  editor; on their own they lack its `support.js` runtime.
- `system/`: the shared design system every artboard links: `tokens.css`, `base.css`, `layout.css`,
  `components.css` and `components.js`. `components.css` is the master; after editing it, run
  `node system/embed-css.mjs` to re-embed it into `components.js`.

| Prefix | What |
|---|---|
| `Main`, `Tokens-*`, `System-00` | Overview, tokens, shared components |
| `ADE-00…14` | ADE design system: principles, color, type, shape, motion, brand, components, shell, keys, git, updates, extensions |
| `App-*` | ADE screens (`App-00` Agent mode prototype, `App-01` Agent mode, `App-02` IDE mode, …) |
| `H1-Chrome-*`, `H1-Content-*` | Harness Tier 1 elements (TUI) |
| `H2-*` | Harness interactions: agent, context, sessions, input, feedback |
| `HS-Screen-*`, `HX-*` | Full TUI screens; light and system themes |
| `Cloud-00…03`, `CloudApp-00…15` | Orrery Cloud (control plane = web app): spec on the ADE system; `CloudApp-00-Prototype` is interactive (instances with a monthly price, providers configured centrally, sessions by repo, live changes, commit/push through permissions), `01…15` mount it at each state |
| `Phone-00…01`, `PhoneApp-00…15` | Phone (Orrery Cloud as a PWA): sizes and components; `PhoneApp-00-Prototype` is interactive, `01…15` mount it at each state |
| `Landing-01…04` | The live landing site (home at 1440 and 390, changelog, 404), rendered headlessly from `landing/` and baked |
| `Landing-05-Platform` | The platform landing draft (`landing/next/`) on the shared system: desktop 1440 and a 390 phone frame side by side; images in `landing-platform/` (Graphite) |

**Generator inputs are not here.** The scripts the generators run headless were frozen from the old
Claude Design export (2026-10-11):
- the TUI sheet is in `harness/clients/conformance/design/source/`;
- the mark is in `harness/clients/conformance/anim/source/`.

When a generator moves to reading the canvas, its frozen copy goes.

Synced 2026-10-14 from canvas version `1791968079-551c` (`Landing-05-Platform` added; the index `canvas.json` is unchanged and does not list it).
