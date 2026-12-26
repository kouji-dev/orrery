# Orrery landing site

Zero-dependency static site implementing the Orrery site designs (Home, Harness, Compare, Docs, Changelog)
designs from the Claude Design handoff. The only build step is
copying the shared design system into `css/` (see "Design system").

| File | Purpose |
|---|---|
| `index.html` | Home: **Orrery Desktop** (section `desktop` of `design/landing/landing.dc.html`), then the harness (beta, with its install box) and Orrery Cloud (coming soon). `#harness` and `#install` stay on it, so links to the old home still land. Its screenshots, `img/desktop-*.png`, are shot at 2x from the `ds-ade-prototype` of `design/desktop/desktop.dc.html` (hero, session and browser with `layout="folders"`, 1440 x 640); shoot them again when that board changes. |
| `harness.html` | The Orrery harness (beta), the **Landing-01** design (section `home`): desktop and phone are one responsive page, breakpoint 820 px. Page CSS is inline; tokens and `.o-*` come from `css/`. |
| `home.js` | Used by `index.html` (install tabs) and `harness.html`: install tabs, the isometric hero (the levels cycle, picks, tilt, the fit to the width), the levels picker. Level data is in `home.data.js`, generated from the mockup. |
| `compare.html` · `compare.js` | **Landing-07** Compare. `compare.js` renders the table from `compare.data.js` (generated from the mockup): five columns wide, Orrery beside one rival when narrow. |
| `extensions/` | **Landing-03/03b** gallery (`index.html`) and **Landing-04/04b** one extension (`extension/?id=<id>`); one responsive page each, breakpoint 820 px. `extensions.mjs` fetches [`extensions.json`](https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json) from `kouji-dev/orrery-releases` in the browser and draws every state (loading, empty, no match, fetch failed, unknown id); `extensions.css` holds the page chrome and both boards. On localhost only, `?index=<url>` reads another file instead; the fixtures live outside the deployed tree in `scripts/site/fixtures/extensions/` (`empty`, `one`, `several`, `many`, `extensions-stats`): `pnpm dlx serve --cors -l 4401 scripts/site/fixtures/extensions`, then `?index=http://localhost:4401/several.json`. The optional `extensions-stats.json` beside the list adds download counts; without it no numbers show. Check: `node --test scripts/site/extensions.test.mjs`. |
| `desktop.html` · `ade.html` | Old addresses: redirect to `/`, keeping the hash, so old links work. Not in the sitemap. |
| `site.js` · `site.icons.js` | Shared: the phone menu, the copy buttons, the inline icons the scripts draw. Brand marks the pages use are in `brand/`, screenshots and the mark in `img/`. `brand/shader/streaks.jpg` is the overlay texture of the home hero's tags and layers, the Design canvas's own file (same as `design/brand/shader/`). |
| `dl-button.js` · `platform.js` | `<orrery-download>`: Orrery Desktop's split download button. Its default is the visitor's platform (`platform.js`, tested by `scripts/site/platform.test.mjs`), the others are in its list. A Mac default appears by itself with the first `.dmg` in a release. |
| `version.js` | Resolves the latest release via one GitHub API call, updates `.js-ver` labels and feeds every `<orrery-download>` its direct installer URLs (`-setup.exe` CTA, `.msi` in the dropdown; the `.dmg` is passed along but not offered while macOS is "coming soon"), falling back to the releases page when offline/rate-limited. |
| `changelog.html` | Changelog page, drawn in the browser from `changelog.json` on `kouji-dev/orrery-releases`. |
| `404.html` | Branded not-found page listing every URL the site publishes, plus the same links as a markdown block for agents. Render static sites have no custom-404 hook, so this only takes effect if the host ever honours a root `404.html` — see "Agent readiness" below. |
| `llms.txt` | [llmstxt.org](https://llmstxt.org/) file: what Orrery is, **when an agent should reach for it**, and links to the other machine-readable files. |
| `robots.txt` | Crawl permissions (wildcard + explicit AI-crawler groups) and the `Sitemap:` pointer. |
| `sitemap.xml` | Generated — `node scripts/landing/gen-sitemap.mjs`. Lists every page except `404.html`, and every docs page (read from `docs-site/`, so no build is needed first), with `lastmod` from git. |
| `install.sh` | The harness installer (`curl -fsSL https://getorrery.dev/install.sh \| sh`): POSIX sh, reads `harness-latest.json` from `kouji-dev/orrery-releases`, verifies the sha256, installs `orrery`; `ORRERY_JOIN_ENV` / `ORRERY_RELAY` also join a relay. Cloud-init on Orrery Cloud instances fetches it (`CLOUD_INSTALL_URL`). Not a page: the sitemap generator only lists `.html`. Tested by `harness/install/test/fake-release.sh`. |
| `install.ps1` | The same for Windows (`irm https://getorrery.dev/install.ps1 \| iex`), into `~\.orrery\bin`. Tested by `harness/install/test/fake-release.ps1`. |
| `og.png` | 1200x630 Open Graph card, rendered from `design/landing/og.html` (`pnpm design`, then a 1200 x 630 screenshot of `/landing/og.html`). |
| `docs/` | Generated — the user docs, rendered from `docs-site/` by `scripts/site/build-docs.mjs` (see "Docs"). Git-ignored except `docs/docs.css` (layout and skin) and `docs/docs.js` (search, drawer, scrollspy). |

## Docs

The user docs (`/docs/`, platform decision 0020 §4) are Markdown in `docs-site/<section>/<page>.md`, each
with front matter (`title`, `section`, `order`). One script renders them, with `marked`, the root package's
only dependency:

```bash
pnpm install                          # once, for marked
node scripts/site/build-docs.mjs      # docs-site/ -> landing/docs/
node --test scripts/site/build-docs.test.mjs
```

It writes `docs/<section>/<page>/index.html` (sidebar, content, table of contents, previous / next,
"Edit on GitHub"), `docs/index.html` and `docs/search.json`, the client-side search index (title, section,
headings, text). The build fails, writing nothing, on a broken internal link or anchor, and on a page the
sidebar does not hold: a folder that is not one of the sections in `SECTIONS`, or front matter that is
missing or names another section. Link between pages with relative `.md` paths
(`../use/providers.md#pick-a-model`); the script turns them into `/docs/...` URLs.

**Clips** (platform decisions 0036 and 0038). A line holding only `![Install an extension](../media/<id>.mp4)`
becomes a looping `<video>` with its poster (`<id>.jpg`) and the alt text as its caption; `docs/docs.js` plays it muted
while it is on screen, and under reduced motion leaves it paused with controls. Every clip has a voice: `docs.js` adds
a **Sound** button beside the caption (`.clip-sound`, an outline `o-btn` with `aria-pressed`), which unmutes the clip, starts
it over and mutes any other clip on the page. The clips live in `docs-site/media/`, made by
`pnpm videos:render <id>` from `videos/scripts/demos/<id>/video.yaml` ([`videos/README.md`](../videos/README.md)).

- A missing clip fails the build, with the command that makes it.
- A clip whose script changed since it was rendered (its `<id>.json` holds the script's hash) is a warning, not a
  failure: `pnpm videos:stale` re-renders those.
- Clips are copied to `docs/media/` on every build; `landing/docs/` stays git-ignored.
- On a phone the clip scales with the column: a 100-column terminal is small there.
- The Sound button needs JavaScript and `IntersectionObserver`; without them the clip has the browser's controls.
- Sound is off again after a page change: the choice is not remembered.

Layout and skin live in `docs/docs.css`; colours, type and components come from `css/*.css`.
The page follows `Landing-02-Docs` and `02b-Docs-phone` (one template, breakpoint 860 px).

## Design system

Every page links `css/tokens.css`, `css/base.css` and `css/components.css`: generated copies of
`ui/styles/` (`@getorrery/styles`, decision 0010), each headed with its source. They are not committed:
Render runs `node scripts/landing-styles.mjs` as its build command, and `landing/css/` is git-ignored.
Never edit them by hand. Pages define no tokens and
no buttons/chips/cards of their own, only page layout; use the `.o-*` classes.

```bash
node scripts/landing-styles.mjs           # write landing/css from ui/styles + site-nav.css (a part of design/design-system/components/bundle.css) + design/landing/shared/site-motion.css (--check is a no-op)
```

Brand: Space Grotesk + JetBrains Mono, on the app's own purple `#a855f7` /
cyan `#22d3ee` tokens. The mark is the epicycle (rosette) shared with the app splash.

## Local preview

```bash
# from the repo root
node scripts/landing-styles.mjs   # css/ is generated, not committed
node scripts/site/build-docs.mjs  # docs/ likewise
pnpm dlx serve landing  # or: python -m http.server -d landing 8080
```

## Updating the changelog

Nothing to do here: `changelog.html` reads `changelog.json` from `kouji-dev/orrery-releases` in the
browser, and a Desktop release adds its entry (`pnpm release:desktop:local publish --summary "…"`).
Limits: without JavaScript or the network the page only links to the GitHub releases; a new entry
shows after about five minutes (GitHub caches the file).

## Deploying to Render

Unchanged from the original setup — see `render.yaml` (repo root) and
`.github/workflows/deploy-landing.yml`:

- `render.yaml` defines the `orrery-landing` **static site** serving this
  folder. `autoDeploy` is off; `buildFilter` is scoped to `landing/**`, `ui/styles/**`,
  `docs-site/**`, the scripts that build them and the two design files they read. Its build command installs the root package
  (`pnpm install --frozen-lockfile --filter orrery-root`, i.e. `marked`), then writes `css/` and
  `docs/`. It's a multi-page site (no SPA rewrite), so `/` serves `index.html` and
  `/changelog.html` serves the changelog directly.
- The GitHub workflow fires Render API deploys via the `RENDER_API_KEY` secret,
  **only** when those same paths change (`scripts/release/workflows.test.mjs` holds the two lists
  together), then reads the live site: home, docs, and both installers against the repository
  (`pnpm release:smoke site`).
- **Go back:** run that workflow by hand with `commit`, the full SHA of the version to serve
  (`gh workflow run deploy-landing.yml -f commit=<sha>`). Limits: the next push to `main` that
  touches the site deploys `main` again, so revert the bad change there too; the live feeds
  (`changelog.json`, `extensions.json`) are read from `orrery-releases` and do not go back with it.

## Agent readiness

The homepage carries `<link rel="canonical">`, the four Open Graph signals and a
`SoftwareApplication` JSON-LD block (identity, `offers`, `featureList`, publisher)
so agents can resolve what Orrery is without executing JavaScript. Its heading
tree is `h1 → h2 → h3`; `.kicker` pins `font-weight` precisely because
"How it works" is an `<h2>` and the UA bold would otherwise show.

Two audit findings cannot be fixed on a Render **static** site, and neither is
attempted here:

- **Custom 404 body.** Static rules are `redirect` (301) or `rewrite` (always
  200) with no status field — a `*` → `404.html` rewrite would serve the error
  page with **200** and break the genuine 404 the site returns today. `404.html`
  ships purely as a hedge in case the host honours it; no rewrite rule exists.
- **`Accept: text/markdown` negotiation** ([acceptmarkdown.com](https://acceptmarkdown.com))
  needs request-time logic — markdown variant, `Vary: Accept`, `406` — which a
  file host does not have.

Both would require moving the landing to a small server runtime.

When adding a page: run `gen-sitemap.mjs` and give it a canonical + OG tags.
`e2e/landing-agent-readiness.spec.ts` fails if a new page is missing from the
sitemap.
