# 0020 · Two products, two sites: Orrery (harness + ADE) and Orrery Cloud

**Status.** accepted, settled with the user on 2026-10-19; §2–§3 amended by [0021](0021-the-cloud-landing-is-the-landing-draft.md) (the Cloud landing is the LandingDraft design); §1–§2 addresses amended by [0029](0029-getorrery-dev-three-hosts.md) (getorrery.dev)
**Date.** 2026-10-19
**Amends.** [0003](0003-products-hosting-plans.md) (how the products are presented); the landing
site (`landing/`, its README, `render.yaml`); the Landing artboards in `design/` and on the canvas.

## Context

`landing/index.html`, the live page at orrery.kouji.dev, sells only the ADE. `landing/next/` is a
platform draft that mixes the harness, the ADE and Cloud. The owner wants the open product (the
harness you install and shape, and the desktop app) presented on its own, with documentation and
community extensions, in the spirit of pi.dev. Cloud is a separate product.

## Decision

1. **Orrery** is the open product: the harness (`orrery`, the node, the TUI) and the ADE. Its site
   is `orrery.kouji.dev`, with these pages:
   - Home: install tabs (curl, PowerShell, the ADE download), the levels you can shape, community
     extensions, the ADE, the ways to run it, working safely, one band linking to Cloud;
   - `/docs/`: sections Start · Use · ADE · Extend · Automate · Reference · Work safely;
   - `/extensions/` and `/extensions/<name>/`: the community gallery (harness decision 0065);
   - `/changelog`.
2. **Orrery Cloud** is a separate product with its own page at `orrery.kouji.dev/cloud/`, with its
   own nav and its own pitch: machines, instances, every screen, pricing, self-host. Sign-in goes to
   the web app at `cloud.orrery.kouji.dev`, which is unchanged.
3. **One static site, one deploy.** It is built from `landing/`, as today.
   - The current ADE page merges into the Orrery home.
   - `landing/next/` becomes the Cloud page.
4. **Docs are Markdown in the repository, rendered by one small Node script** into the same static
   site, on the shared design system (`@orrery/styles`, decision 0010). No docs framework.
   - Search is a client-side index the script writes.
   - Each page links "Edit on GitHub".
5. **The site says "Extensions"**, the CLI's word (`orrery install`, `~/.orrery/extensions`).
   "Plugins" is kept as a search alias.
6. **Mockups first.** The Site artboards are drawn in `design/` and on the canvas, desktop and phone,
   and the owner reviews them before the pages are built (the designs and apps rule).

## Consequences

- New artboards:
  - `Site-01` Orrery home
  - `Site-02` Docs
  - `Site-03` Extensions gallery
  - `Site-04` Extension detail
  - `Site-05` Cloud home
- The Changelog and 404 artboards gain the new nav.
- `landing/README.md`, `sitemap.xml`, `llms.txt` and the OG card follow the new pages.

## Open questions

- A separate domain for Orrery Cloud later (for example `orrery.cloud`).
