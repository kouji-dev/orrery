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

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { Marked } from 'marked';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');

/** The sidebar, in order. A page lives in docs-site/<slug>/ and says `section: <title>`. */
export const SECTIONS = [
  { slug: 'start', title: 'Start' },
  { slug: 'use', title: 'Use' },
  { slug: 'ade', title: 'ADE' },
  { slug: 'extend', title: 'Extend' },
  { slug: 'automate', title: 'Automate' },
  { slug: 'reference', title: 'Reference' },
  { slug: 'work-safely', title: 'Work safely' },
];

const EDIT_BASE = 'https://github.com/kouji-dev/orrery/edit/main/docs-site';
const ORIGIN = 'https://orrery.kouji.dev';
const KEEP = new Set(['docs.css']); // committed beside the generated pages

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

/** Markdown -> HTML with heading ids, rewritten .md links (checked later) and escaped code. */
function render(page, byRel) {
  const ids = new Set();
  const headings = [];
  const links = [];
  let h1 = esc(page.meta.title);
  const marked = new Marked({
    gfm: true,
    renderer: {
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
      code({ text, lang }) {
        const cls = lang ? ` class="language-${esc(lang.split(/\s/)[0])}"` : '';
        return `<div class="o-code docs-code"><pre><code${cls}>${esc(text)}</code></pre></div>\n`;
      },
    },
  });
  const html = marked.parse(page.body);
  const first = /<p>([\s\S]*?)<\/p>/.exec(html);
  return { html, title: page.meta.title, h1, headings, links, ids, description: first ? plain(first[1]).slice(0, 200) : page.meta.title };
}

function sidebar(pages, current) {
  return SECTIONS.map((s) => {
    const items = pages.filter((p) => p.section === s).map((p) =>
      `<li><a href="${p.url}"${p === current ? ' aria-current="page"' : ''}>${esc(p.title)}</a></li>`).join('');
    return items ? `<section><h2>${esc(s.title)}</h2><ul>${items}</ul></section>` : '';
  }).join('\n');
}

function shell({ title, description, canonical, sidebarHtml, main, toc = '' }) {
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
<link rel="stylesheet" href="/css/tokens.css">
<link rel="stylesheet" href="/css/base.css">
<link rel="stylesheet" href="/css/components.css">
<link rel="stylesheet" href="/docs/docs.css">
</head>
<body class="docs">
<header class="docs-top"><a class="docs-brand" href="/">Orrery</a> <a href="/docs/">Docs</a> <a href="/extensions/">Extensions</a> <a href="/changelog.html">Changelog</a></header>
<div class="docs-layout">
<nav class="docs-sidebar" aria-label="Documentation">
${sidebarHtml}
</nav>
<main class="docs-content">
${main}
</main>
${toc}
</div>
</body>
</html>
`;
}

/** Build the docs. Throws, having written nothing, when any page or link is wrong. */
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
  }
  if (problems.length) throw new Error(`docs build failed:\n  ${problems.join('\n  ')}`);

  // Clean what an earlier build wrote, keep the committed stylesheet.
  fs.mkdirSync(out, { recursive: true });
  for (const e of fs.readdirSync(out)) if (!KEEP.has(e)) fs.rmSync(path.join(out, e), { recursive: true, force: true });

  pages.forEach((p, i) => {
    const prev = pages[i - 1];
    const next = pages[i + 1];
    const toc = p.headings.length
      ? `<aside class="docs-toc" aria-label="On this page"><h2>On this page</h2><ul>${p.headings.map((h) =>
          `<li class="docs-toc-${h.depth}"><a href="#${h.id}">${esc(h.text)}</a></li>`).join('')}</ul></aside>`
      : '';
    const pager = `<nav class="docs-pager" aria-label="Previous and next">${
      prev ? `<a rel="prev" href="${prev.url}"><span>Previous</span> ${esc(prev.title)}</a>` : '<span></span>'}${
      next ? `<a rel="next" href="${next.url}"><span>Next</span> ${esc(next.title)}</a>` : ''}</nav>`;
    const main = `<article>
<p class="docs-kicker">${esc(p.section.title)}</p>
<h1>${p.h1}</h1>
${p.html}</article>
${pager}
<p class="docs-edit"><a href="${EDIT_BASE}/${p.rel}">Edit on GitHub</a></p>`;
    const dir = path.join(out, p.section.slug, p.slug);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'index.html'), shell({
      title: `${p.title} · Orrery docs`, description: p.description, canonical: p.url,
      sidebarHtml: sidebar(pages, p), main, toc,
    }));
  });

  const home = SECTIONS.map((s) => {
    const items = pages.filter((p) => p.section === s);
    return items.length ? `<section><h2 id="${s.slug}">${esc(s.title)}</h2><ul>${items.map((p) =>
      `<li><a href="${p.url}">${esc(p.title)}</a> <span>${esc(p.description)}</span></li>`).join('')}</ul></section>` : '';
  }).join('\n');
  fs.writeFileSync(path.join(out, 'index.html'), shell({
    title: 'Orrery docs', canonical: '/docs/',
    description: 'How to install, use, extend and automate Orrery, the harness you shape, and its desktop app.',
    sidebarHtml: sidebar(pages, null),
    main: `<article><h1>Orrery docs</h1>\n<p>Orrery is a harness you install and shape at every level. Start with <a href="${pages[0]?.url ?? '/docs/'}">${esc(pages[0]?.title ?? '')}</a>.</p>\n${home}</article>`,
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
    console.log(`docs: ${pages.length} pages -> ${path.relative(repo, arg('--out') ?? path.join(repo, 'landing', 'docs')) || '.'}`);
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
