#!/usr/bin/env node
// Renders the Orrery user docs (docs-site/**/*.md) into the static site, per platform decision 0020 §4:
// Markdown in the repository, one small Node script, no docs framework.
//
//   node scripts/site/build-docs.mjs                      docs-site/ -> landing/docs/
//   node scripts/site/build-docs.mjs --src <dir> --out <dir>
//
// Writes landing/docs/<section>/<page>/index.html, landing/docs/index.html and landing/docs/search.json
// (the client-side search index). landing/docs/ is git-ignored except docs.css, the layout stylesheet.
// Fails, writing nothing, on a broken internal link or anchor, or a page the sidebar does not hold
// (a folder that is not a section, or front matter that is missing or names another section).

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { Marked } from 'marked';
import { SITE_NAV_HEAD, siteNav } from './site-nav.mjs';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');

/** The sidebar, in order. A page lives in docs-site/<slug>/ and says `section: <title>`. */
export const SECTIONS = [
  { slug: 'start', title: 'Start' },
  { slug: 'use', title: 'Use' },
  { slug: 'extend', title: 'Extend' },
  { slug: 'automate', title: 'Automate' },
  { slug: 'reference', title: 'Reference' },
  { slug: 'work-safely', title: 'Work safely' },
];

const REPO_URL = 'https://github.com/kouji-dev/orrery-releases'; // public; the private repo is not linked
const ORIGIN = 'https://getorrery.dev';
const KEEP = new Set(['docs.css', 'docs.js']); // committed beside the generated pages

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const plain = (html) => html.replace(/<\/?(?:p|li|td|th|h\d|pre|div|tr|br|ul|ol|table|blockquote|section|article)\b[^>]*>/g, ' ').replace(/<[^>]+>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&').replace(/\s+/g, ' ').trim();
const slugify = (text) => plain(text).toLowerCase().replace(/[^a-z0-9 _-]/g, '').trim().replace(/[\s_]+/g, '-').replace(/-+/g, '-') || 'section';

/** `---\nkey: value\n---` front matter; values are plain strings, `order` a number. */
function frontMatter(src, file, problems) {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n/.exec(src);
  if (!m) { problems.push(`${file}: no front matter (title, section, order)`); return { meta: {}, body: src }; }
  const meta = {};
  for (const line of m[1].split(/\r?\n/)) {
    const kv = /^(\w+):\s*(.*)$/.exec(line.trim());
    if (kv) meta[kv[1]] = kv[2].replace(/^["']|["']$/g, '');
  }
  for (const k of ['title', 'section', 'order']) if (!meta[k]) problems.push(`${file}: front matter has no \`${k}\``);
  meta.order = Number(meta.order);
  return { meta, body: src.slice(m[0].length) };
}

/** Every page under `src`, in sidebar order. */
function collect(src, problems) {
  const pages = [];
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    if (!entry.isDirectory()) {
      if (entry.name.endsWith('.md')) problems.push(`${entry.name}: not in a section folder, so not in the sidebar (sections: ${SECTIONS.map((s) => s.slug).join(', ')})`);
      continue;
    }
    const section = SECTIONS.find((s) => s.slug === entry.name);
    for (const f of fs.readdirSync(path.join(src, entry.name)).filter((f) => f.endsWith('.md'))) {
      const rel = `${entry.name}/${f}`;
      if (!section) { problems.push(`${rel}: \`${entry.name}/\` is not a sidebar section (add it to SECTIONS in scripts/site/build-docs.mjs)`); continue; }
      const { meta, body } = frontMatter(fs.readFileSync(path.join(src, rel), 'utf8'), rel, problems);
      if (meta.section && meta.section !== section.title) problems.push(`${rel}: says \`section: ${meta.section}\` but lives in the \`${section.title}\` section`);
      const slug = f.slice(0, -3);
      pages.push({ rel, section, slug, meta, body, url: `/docs/${section.slug}/${slug}/` });
    }
  }
  const at = (p) => SECTIONS.indexOf(p.section);
  return pages.sort((a, b) => at(a) - at(b) || a.meta.order - b.meta.order || a.slug.localeCompare(b.slug));
}

/**
 * A docs clip (platform decisions 0036 and 0038): `![alt](../media/<id>.mp4)` on a line of its own. Looping, with
 * its poster, muted until its Sound button (docs.js adds it beside the caption); docs.js starts the clip when it is
 * on screen and never under reduced motion.
 */
const isClip = (href) => /\.mp4$/i.test(href ?? '');
function clip(href, alt, page, clips) {
  const rel = path.posix.normalize(path.posix.join(path.posix.dirname(page.rel), href));
  clips.push(rel);
  const url = `/docs/${rel}`;
  return `<figure class="docs-clip"><div class="frame"><video src="${esc(url)}" poster="${esc(url.replace(/\.mp4$/i, '.jpg'))}" muted loop playsinline preload="none" aria-label="${esc(alt)}" data-clip></video></div><figcaption>${esc(alt)}</figcaption></figure>\n`;
}

/** Markdown -> HTML with heading ids, rewritten .md links (checked later) and escaped code. */
function render(page, byRel) {
  const ids = new Set();
  const headings = [];
  const links = [];
  const clips = [];
  let h1 = esc(page.meta.title);
  const marked = new Marked({
    gfm: true,
    renderer: {
      paragraph({ tokens }) {
        const only = tokens.filter((t) => !(t.type === 'text' && !t.text.trim()));
        if (only.length === 1 && only[0].type === 'image' && isClip(only[0].href)) return clip(only[0].href, only[0].text, page, clips);
        return `<p>${this.parser.parseInline(tokens)}</p>\n`;
      },
      image({ href, title: t, text }) {
        if (isClip(href)) return clip(href, text, page, clips);
        return `<img src="${esc(href)}" alt="${esc(text)}"${t ? ` title="${esc(t)}"` : ''}>`;
      },
      heading({ tokens, depth }) {
        const inner = this.parser.parseInline(tokens);
        if (depth === 1) { h1 = inner; return ''; } // the template draws the h1
        let id = slugify(inner);
        for (let n = 2; ids.has(id); n++) id = `${slugify(inner)}-${n}`;
        ids.add(id);
        if (depth <= 3) headings.push({ depth, id, text: plain(inner) });
        return `<h${depth} id="${id}"><a class="docs-anchor" href="#${id}" aria-hidden="true" tabindex="-1">#</a>${inner}</h${depth}>\n`;
      },
      link({ href, title: t, tokens }) {
        const inner = this.parser.parseInline(tokens);
        let out = href;
        if (!/^[a-z][a-z0-9+.-]*:/i.test(href)) {
          const [target, anchor] = href.split('#');
          if (!target) links.push({ url: page.url, anchor, href });
          else if (target.startsWith('/')) links.push({ url: target, anchor, href });
          else {
            const rel = path.posix.normalize(path.posix.join(path.posix.dirname(page.rel), target));
            const to = byRel.get(rel);
            out = to ? to.url + (anchor ? `#${anchor}` : '') : href;
            links.push({ url: to ? to.url : null, anchor, href });
          }
        }
        return `<a href="${esc(out)}"${t ? ` title="${esc(t)}"` : ''}>${inner}</a>`;
      },
      table(token) {
        const cell = (c, tag) => `<${tag}${c.align ? ` style="text-align:${c.align}"` : ''}>${this.parser.parseInline(c.tokens)}</${tag}>`;
        const head = token.header.map((c) => cell(c, 'th')).join('');
        const body = token.rows.map((r) => `<tr>${r.map((c) => cell(c, 'td')).join('')}</tr>`).join('');
        return `<div class="tbl"><table class="o-table"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>\n`;
      },
      code({ text, lang }) {
        // ```python file=<path from the repo root>: the block is that file, read now, so a page never shows a stale copy
        // and never links into the private repository for it.
        const file = /(?:^|\s)file=(\S+)/.exec(lang ?? '')?.[1];
        if (file) {
          const at = path.resolve(repo, file);
          if (!at.startsWith(repo + path.sep) || !fs.existsSync(at)) throw new Error(`${page.rel}: \`file=${file}\` is not a file in this repository`);
          text = fs.readFileSync(at, 'utf8').replace(/\r\n/g, '\n').replace(/\n+$/, '');
        }
        const cls = lang ? ` class="language-${esc(lang.split(/\s/)[0])}"` : '';
        return `<div class="o-code"><pre><code${cls}>${esc(text)}</code></pre></div>\n`;
      },
    },
  });
  const html = marked.parse(page.body);
  const first = /<p>([\s\S]*?)<\/p>/.exec(html);
  return { html, title: page.meta.title, h1, headings, links, clips, ids, description: first ? plain(first[1]).slice(0, 200) : page.meta.title };
}

/**
 * Docs clips whose script changed since they were rendered: `<id>: …` lines, a warning, never a failure.
 * A clip's manifest (`media/<id>.json`) holds the hash of `videos/scripts/**\/<id>/video.yaml` it was made from.
 */
export function staleClips(src, scripts = path.join(repo, 'videos', 'scripts')) {
  const media = path.join(src, 'media');
  if (!fs.existsSync(media)) return [];
  const find = (dir, name) => {
    for (const e of fs.existsSync(dir) ? fs.readdirSync(dir, { withFileTypes: true }) : []) {
      if (!e.isDirectory()) continue;
      const d = path.join(dir, e.name);
      if (e.name === name && fs.existsSync(path.join(d, 'video.yaml'))) return path.join(d, 'video.yaml');
      const hit = find(d, name);
      if (hit) return hit;
    }
    return null;
  };
  const out = [];
  for (const f of fs.readdirSync(media).filter((f) => f.endsWith('.json'))) {
    const id = f.slice(0, -5);
    const meta = JSON.parse(fs.readFileSync(path.join(media, f), 'utf8'));
    const script = find(scripts, id);
    if (!script) { out.push(`${id}: no videos/scripts/**/${id}/video.yaml made it; delete docs-site/media/${id}.*`); continue; }
    const hash = crypto.createHash('sha256').update(fs.readFileSync(script, 'utf8')).digest('hex');
    if (hash !== meta.script) out.push(`${id}: its script changed since the clip was made; run pnpm videos:render ${id}`);
  }
  return out;
}

const ICONS = {
  search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
  'arrow-left': '<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
  'arrow-right': '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
  menu: '<path d="M4 6h16"/><path d="M4 12h16"/><path d="M4 18h16"/>',
  'panel-left': '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>',
  'chevron-down': '<path d="m6 9 6 6 6-6"/>',
};
const icon = (name, px = 14) => `<span class="o-icon" style="width:auto;height:auto;display:inline-flex;line-height:0"><svg width="${px}" height="${px}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg></span>`;

/** The site bar: the shared <orr-site-nav> (scripts/site/site-nav.mjs, the Landing-02 boards). */
const siteBar = siteNav('docs');

const siteFoot = `<footer class="foot"><div class="foot-in">
  <span class="l"><orr-logo wordmark></orr-logo></span>
  <nav><a href="/docs/">Docs</a><a href="/extensions/">Extensions</a><a href="/changelog.html">Changelog</a><a aria-disabled="true">Cloud</a><a href="${REPO_URL}">GitHub</a></nav>
  <span class="r">© 2026 Orrery</span>
</div></footer>`;

function sidebar(pages, current) {
  const search = `<div class="sbox">${icon('search')}<input class="o-input" type="search" id="docs-q" placeholder="Search docs" aria-label="Search docs" autocomplete="off"><span class="hint">⌘ K</span></div>`;
  const ver = '<div class="ver"><span>orrery <b class="js-harness-ver">latest</b> · latest</span></div>';
  const secs = SECTIONS.map((s) => {
    const items = pages.filter((p) => p.section === s).map((p) =>
      `<a href="${p.url}"${p === current ? ' class="on" aria-current="page"' : ''}>${esc(p.title)}</a>`).join('');
    return items ? `<div class="dsec"><h4>${esc(s.title)}</h4>${items}</div>` : '';
  }).join('\n');
  return `${search}${ver}${secs}<p class="nomatch" id="docs-none" hidden></p>`;
}

function shell({ title, description, canonical, sidebarHtml, main, toc = '', mobileTitle = 'Docs' }) {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)}</title>
<meta name="description" content="${esc(description)}">
<link rel="canonical" href="${ORIGIN}${canonical}">
<meta property="og:title" content="${esc(title)}">
<meta property="og:description" content="${esc(description)}">
<meta property="og:url" content="${ORIGIN}${canonical}">
<meta property="og:image" content="${ORIGIN}/og.png">
<link rel="icon" type="image/svg+xml" href="/img/mark.svg">
<link rel="stylesheet" href="/css/tokens.css">
<link rel="stylesheet" href="/css/base.css">
<link rel="stylesheet" href="/css/components.css">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&family=JetBrains+Mono:wght@400;500;600;700&family=Space+Grotesk:wght@400;500;600;700&display=swap">
<link rel="stylesheet" href="/docs/docs.css">
${SITE_NAV_HEAD}
</head>
<body>
<div class="lp site app" data-theme="graphite" data-preset="nebula">
<div class="lp-glow"></div>
${siteBar}
<div class="dbar"><button class="o-btn o-btn--outline o-btn--sm" type="button" id="docs-open">${icon('panel-left')}Docs</button><span class="t">${esc(mobileTitle)}</span></div>
<div class="scrim" id="docs-scrim"></div>
<div class="docs">
<aside class="dside" aria-label="Documentation">
${sidebarHtml}
</aside>
<main class="dmain">
${main}
${siteFoot}
</main>
${toc}
</div>
</div>
<script src="/orr-logo.js" defer></script>
<script src="/version.js" defer></script>
<script src="/docs/docs.js" defer></script>
</body>
</html>
`;
}

/** Build the docs. Throws, having written nothing, when any page or link is wrong. */
/** Published pages that are gone, and the page that took over: old links (the old ADE's among them) still land. */
const MOVED = [
  ['use/ade', 'use/desktop'],
  ['use/ade-window', 'use/desktop'],
  ['use/ade-extensions', 'use/desktop-extensions'],
  ['ade/move-to-orrery', 'use/desktop'],
  ['ade/agent-mode', 'use/desktop'],
  ['ade/ide-mode', 'use/desktop'],
  ['ade/add-ons', 'use/desktop-extensions'],
  ['ade/orrery-agent', 'use/desktop'],
];

export function build({ src = path.join(repo, 'docs-site'), out = path.join(repo, 'landing', 'docs') } = {}) {
  const problems = [];
  const pages = collect(src, problems);
  const byRel = new Map(pages.map((p) => [p.rel, p]));
  for (const p of pages) Object.assign(p, render(p, byRel));

  const byUrl = new Map(pages.map((p) => [p.url, p]));
  for (const p of pages) {
    for (const l of p.links) {
      if (l.url === null) { problems.push(`${p.rel}: broken link \`${l.href}\`: no such page`); continue; }
      if (!l.url.startsWith('/docs/')) continue; // the rest of the site is not ours to check
      const to = byUrl.get(l.url.endsWith('/') ? l.url : `${l.url}/`);
      if (l.url !== '/docs/' && !to) problems.push(`${p.rel}: broken link \`${l.href}\`: no such page`);
      else if (to && l.anchor && !to.ids.has(l.anchor)) problems.push(`${p.rel}: broken link \`${l.href}\`: ${to.rel} has no heading #${l.anchor}`);
    }
    for (const rel of p.clips) {
      if (!rel.startsWith('media/')) problems.push(`${p.rel}: a clip lives in docs-site/media/, not ${rel}`);
      else if (!fs.existsSync(path.join(src, rel))) problems.push(`${p.rel}: no clip docs-site/${rel}; render it: pnpm videos:render ${path.posix.basename(rel, '.mp4')}`);
    }
  }
  if (problems.length) throw new Error(`docs build failed:\n  ${problems.join('\n  ')}`);

  // Clean what an earlier build wrote, keep the committed stylesheet.
  fs.mkdirSync(out, { recursive: true });
  for (const e of fs.readdirSync(out)) if (!KEEP.has(e)) fs.rmSync(path.join(out, e), { recursive: true, force: true });
  // Docs clips: the .mp4, its poster; the manifest stays in the repository.
  if (fs.existsSync(path.join(src, 'media'))) {
    fs.mkdirSync(path.join(out, 'media'), { recursive: true });
    for (const f of fs.readdirSync(path.join(src, 'media')).filter((f) => /\.(mp4|jpg)$/.test(f))) fs.copyFileSync(path.join(src, 'media', f), path.join(out, 'media', f));
  }

  pages.forEach((p, i) => {
    const prev = pages[i - 1];
    const next = pages[i + 1];
    const links = p.headings.map((h) => `<a class="l${h.depth}" href="#${h.id}">${esc(h.text)}</a>`).join('');
    const toc = p.headings.length ? `<aside class="toc" aria-label="On this page"><div class="toc-in"><h4>On this page</h4>${links}</div></aside>` : '';
    const onpage = p.headings.length
      ? `<button class="onpage" type="button" id="docs-onpage" aria-expanded="false">${icon('menu')}On this page${icon('chevron-down')}</button><div class="toclist" id="docs-toclist" hidden>${links}</div>\n`
      : '';
    const pager = `<div class="pn">${
      prev ? `<a rel="prev" href="${prev.url}"><div class="k">${icon('arrow-left', 12)}Previous</div><div class="t">${esc(prev.title)}</div></a>` : '<span></span>'}${
      next ? `<a class="nx" rel="next" href="${next.url}"><div class="k">Next${icon('arrow-right', 12)}</div><div class="t">${esc(next.title)}</div></a>` : ''}</div>`;
    const main = `<div class="crumb"><a href="/docs/">Docs</a><span class="sep">/</span><a href="/docs/#${p.section.slug}">${esc(p.section.title)}</a><span class="sep">/</span><span class="cur">${esc(p.title)}</span></div>
<div class="dhead"><h1 class="h1">${p.h1}</h1><a class="lp-btn lp-btn--ghost lp-btn--sm" href="${REPO_URL}">GitHub</a></div>
<div class="dmeta"><span>docs-site/${p.rel}</span></div>
${onpage}<div class="prose">
${p.html}</div>
${pager}`;
    const dir = path.join(out, p.section.slug, p.slug);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'index.html'), shell({
      title: `${p.title} · Orrery docs`, description: p.description, canonical: p.url,
      sidebarHtml: sidebar(pages, p), main, toc, mobileTitle: p.title,
    }));
  });

  for (const [from, to] of MOVED) {
    if (!pages.some((p) => p.url === `/docs/${to}/` || p.url === `/docs/${to}`)) continue;
    fs.mkdirSync(path.join(out, from), { recursive: true });
    fs.writeFileSync(path.join(out, from, 'index.html'), `<!DOCTYPE html>\n<html lang="en"><head><meta charset="UTF-8" /><title>Moved</title><meta name="robots" content="noindex" /><meta http-equiv="refresh" content="0; url=/docs/${to}/" /></head><body><p>This page moved to <a href="/docs/${to}/">/docs/${to}/</a>.</p></body></html>\n`);
  }

  const home = SECTIONS.map((s) => {
    const items = pages.filter((p) => p.section === s);
    return items.length ? `<section><h2 id="${s.slug}">${esc(s.title)}</h2><ul>${items.map((p) =>
      `<li><a href="${p.url}">${esc(p.title)}</a> <span>${esc(p.description)}</span></li>`).join('')}</ul></section>` : '';
  }).join('\n');
  fs.writeFileSync(path.join(out, 'index.html'), shell({
    title: 'Orrery docs', canonical: '/docs/',
    description: 'How to install, use, extend and automate Orrery, the harness you shape, and its desktop app.',
    sidebarHtml: sidebar(pages, null),
    main: `<div class="dhead"><h1 class="h1">Orrery docs</h1></div>\n<div class="prose docs-index">\n<p>Orrery Desktop runs every agent in one window; its harness, in beta, is yours to shape at every level. Start with <a href="${pages[0]?.url ?? '/docs/'}">${esc(pages[0]?.title ?? '')}</a>.</p>\n${home}</div>`,
  }));

  const search = pages.map((p) => ({
    title: p.title, section: p.section.title, url: p.url,
    headings: p.headings.map((h) => h.text), text: plain(p.html),
  }));
  fs.writeFileSync(path.join(out, 'search.json'), JSON.stringify(search));
  return pages.map((p) => ({ url: p.url, rel: p.rel, title: p.title }));
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  const arg = (name) => { const i = process.argv.indexOf(name); return i > 0 ? path.resolve(process.argv[i + 1]) : undefined; };
  try {
    const pages = build({ src: arg('--src'), out: arg('--out') });
    for (const w of staleClips(arg('--src') ?? path.join(repo, 'docs-site'))) console.warn(`warning: stale clip ${w}`);
    console.log(`docs: ${pages.length} pages -> ${path.relative(repo, arg('--out') ?? path.join(repo, 'landing', 'docs')) || '.'}`);
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
