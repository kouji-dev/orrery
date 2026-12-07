#!/usr/bin/env node
// The shared site header, <orr-site-nav> (<ds-site-nav> in the design system's bundle: its parts site-nav.css and components/site-nav.js, the
// Landing-* boards): one markup for every landing page and the docs.
//
//   node scripts/site/site-nav.mjs   writes it into the landing pages, replacing
//                                    their header and phone menu, links the scroll
//                                    motion (design/landing/shared/site-motion.css; not the
//                                    docs), and copies the css and js beside them.
//
// build-docs.mjs imports siteNav() for the docs pages.
//
// The version badge is the harness's (`.js-harness-ver`, filled by version.js
// from harness-latest.json); the desktop app's version stays on its download buttons.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { part } from '../design/bundle-source.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const LANDING = path.join(ROOT, 'landing');
const REPO_URL = 'https://github.com/kouji-dev/orrery-releases';
/** What the badge says before version.js has read harness-latest.json. */
export const HARNESS_VERSION = 'v0.2.2';

const LINKS = [
  ['harness', 'Harness', '/#harness'],
  ['desktop', 'Desktop', '/desktop.html'],
  ['docs', 'Docs', '/docs/'],
  ['extensions', 'Extensions', '/extensions/'],
  ['compare', 'Compare', '/compare.html'],
  ['changelog', 'Changelog', '/changelog.html'],
];

const ext = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"></path></svg>';
const burger = '<svg class="sn-burger" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"></path></svg>';
const close = '<svg class="sn-x" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18"></path></svg>';

/** The header for `page` (one of LINKS' keys, `home` or `404`), as the boards draw it. */
export function siteNav(page) {
  const links = LINKS.map(([key, label, href]) =>
    key === page ? `<a href="${href}" class="on" aria-current="page">${label}</a>` : `<a href="${href}">${label}</a>`,
  ).join('');
  return `<orr-site-nav page="${page}">
<div class="sn-in">
<a class="sn-brand" href="/" aria-label="Orrery home"><orr-logo wordmark=""></orr-logo><span class="sn-tags"><span class="sn-b sn-attn">BETA</span><span class="sn-b sn-ver js-harness-ver">${HARNESS_VERSION}</span></span></a>
<nav class="sn-links" aria-label="Site">${links}<a aria-disabled="true">Cloud<span class="sn-soon">soon</span></a><a class="sn-menu-only" href="${REPO_URL}" rel="noopener">GitHub ↗</a></nav>
<div class="sn-r"><a class="sn-gh" href="${REPO_URL}" rel="noopener">${ext}GitHub</a><a class="sn-install" href="/#install">Install</a><button class="sn-menu" type="button" aria-label="Menu" aria-expanded="false">${burger}${close}</button></div>
</div>
</orr-site-nav>`;
}

/** The tags the element needs in <head>. */
export const SITE_NAV_HEAD = '<style>a[aria-disabled="true"]{cursor:default}</style>\n<link rel="stylesheet" href="/css/site-nav.css">\n<script src="/site-nav.js" defer></script>';

const PAGES = {
  'index.html': 'home',
  'desktop.html': 'desktop',
  'compare.html': 'compare',
  'changelog.html': 'changelog',
  'extensions/index.html': 'extensions',
  'extensions/extension/index.html': 'extensions',
};

/** `html` with its old header (and the phone menu after it) swapped for the element. */
export function withSiteNav(html, page) {
  const nl = html.includes('\r\n') ? '\r\n' : '\n';
  let s = html.replace(/\r\n/g, '\n');
  const old = /<header class="nav">[\s\S]*?<\/header>\n?(<nav class="mnav"[\s\S]*?<\/nav>\n?)?/;
  const now = /<orr-site-nav[\s\S]*?<\/orr-site-nav>\n?/;
  const re = now.test(s) ? now : old;
  if (!re.test(s)) throw new Error(`no site header to replace (page ${page})`);
  s = s.replace(re, siteNav(page) + '\n');
  // Scroll motion (site-motion.css): the landing pages only, never the docs.
  if (!s.includes('/css/site-motion.css')) s = s.replace('<link rel="stylesheet" href="/css/site-nav.css">', '$&\n<link rel="stylesheet" href="/css/site-motion.css">');
  if (!s.includes('/site-nav.js')) s = s.replace('</head>', SITE_NAV_HEAD + '\n</head>');
  // Cloud is not open yet: its links go nowhere, and the cursor says so.
  if (!s.includes('a[aria-disabled')) s = s.replace('</head>', '<style>a[aria-disabled="true"]{cursor:default}</style>\n</head>');
  // The footer's brand badge too: the harness's version, not the desktop app's.
  s = s.replace(/o-badge o-badge--neutral js-ver" style="font-family:var\(--font-mono\)">v[0-9.]+/g,
    `o-badge o-badge--neutral js-harness-ver" style="font-family:var(--font-mono)">${HARNESS_VERSION}`);
  return s.replace(/\n/g, nl);
}

if (import.meta.url === `file://${process.argv[1].replace(/\\/g, '/')}` || process.argv[1]?.endsWith('site-nav.mjs')) {
  // the design system names its elements ds-…; the site keeps orr-…
  // site-nav.css and components/site-nav.js are parts of design/design-system/components/bundle.css and bundle.js
  const source = (from) => (from === 'site-motion.css' ? fs.readFileSync(path.join(ROOT, 'design/landing/shared', from), 'utf8')
    : part(ROOT, from.endsWith('.css') ? 'bundle.css' : 'bundle.js', 'design-system/' + from));
  const copy = (from, to, shape = (s) => s) => fs.writeFileSync(to, shape(source(from)).replace(/\bds-(?=[a-z])/g, 'orr-'));
  copy('site-nav.css', path.join(LANDING, 'css/site-nav.css'));
  // the design system's element sits on its kit (ds.Base, the DS queue); the site gets it back as a self-contained script
  copy('components/site-nav.js', path.join(LANDING, 'site-nav.js'), (js) => js
    .replace(/^\(self\.DS = self\.DS \|\| \[\]\)\.push\(function \(ds\) \{(\r?\n)/m, "(() => {$1  if (customElements.get('ds-site-nav')) return;$1")
    .replace('class SiteNav extends ds.Base {', 'class SiteNav extends HTMLElement {')
    .replace(/^ +super\.(connected|disconnected)Callback\(\);.*\r?\n/gm, '')
    .replace("ds.define('ds-site-nav', SiteNav);", "customElements.define('ds-site-nav', SiteNav);")
    .replace(/^\}\);(\r?\n)?$/m, '})();$1'));
  copy('site-motion.css', path.join(LANDING, 'css/site-motion.css'));
  for (const [file, page] of Object.entries(PAGES)) {
    const at = path.join(LANDING, file);
    fs.writeFileSync(at, withSiteNav(fs.readFileSync(at, 'utf8'), page));
  }
  console.log(`site-nav: ${Object.keys(PAGES).length} pages`);
}
