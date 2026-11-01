// The extensions gallery (/extensions/) and one extension (/extensions/extension/?id=<id>).
//
// Data: one JSON file, extensions.json on kouji-dev/orrery-releases (main), fetched in the browser
// (raw.githubusercontent.com serves `Access-Control-Allow-Origin: *`). Shape, schema 1:
//   { "schema": 1, "extensions": [ { "id", "name", "description", "author", "source",
//     "repository", "version", "keywords": [], "capabilities": [], "sha256"? } ] }
// On localhost only, `?index=<url>` reads another file instead (fixtures: scripts/site/fixtures/extensions/).
//
// Everything in the file is someone else's text: it is escaped, and only https: URLs become links.
// The pure helpers are exported for scripts/site/extensions.test.mjs (`node --test scripts/site/extensions.test.mjs`).

export const INDEX_URL = 'https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json';
export const INDEX_PAGE = 'https://github.com/kouji-dev/orrery-releases/blob/main/extensions.json';
export const INDEX_EDIT = 'https://github.com/kouji-dev/orrery-releases/edit/main/extensions.json';
export const PUBLISH_DOCS = '/docs/extend/publish/';
const PAGE_SIZE = 12;

// Category chips: a keyword names one when it is one of these (singular or plural).
export const KINDS = ['tools', 'providers', 'agents', 'workflows', 'skills', 'mcp', 'clients', 'views', 'graders', 'memory', 'session'];

const LOCAL = new Set(['localhost', '127.0.0.1', '[::1]', '::1']);

/** The URL to fetch: the public file, or `?index=` when the page is served from localhost. */
export function indexUrl(loc) {
  const override = new URLSearchParams(loc.search).get('index');
  return override && LOCAL.has(loc.hostname) ? override : INDEX_URL;
}

const str = (v) => (typeof v === 'string' ? v.trim() : '');
const strs = (v) => (Array.isArray(v) ? v.map(str).filter(Boolean) : []);

/**
 * Check the document and keep the entries that can be shown.
 * Throws on a document that is not schema 1; skips (and reports) an entry without an id or a source.
 */
export function normalize(doc) {
  if (!doc || typeof doc !== 'object' || Array.isArray(doc)) throw new Error('the file is not a JSON object');
  if (doc.schema !== 1) throw new Error(`schema ${JSON.stringify(doc.schema)} is not one this page reads (it reads 1)`);
  if (doc.extensions !== undefined && !Array.isArray(doc.extensions)) throw new Error('`extensions` is not an array');
  const seen = new Set();
  const list = [];
  const skipped = [];
  for (const [i, raw] of (doc.extensions || []).entries()) {
    const e = raw && typeof raw === 'object' ? raw : {};
    const id = str(e.id);
    const source = str(e.source);
    if (!id || !source) { skipped.push(`entry ${i}: needs an id and a source`); continue; }
    if (seen.has(id)) { skipped.push(`entry ${i}: id \`${id}\` is listed twice`); continue; }
    seen.add(id);
    const keywords = strs(e.keywords);
    list.push({
      id, source, order: i,
      name: str(e.name) || id,
      description: str(e.description),
      author: str(e.author),
      repository: str(e.repository),
      version: str(e.version),
      keywords,
      capabilities: strs(e.capabilities),
      sha256: /^[0-9a-f]{64}$/i.test(str(e.sha256)) ? str(e.sha256).toLowerCase() : '',
      kind: kindOf(keywords),
    });
  }
  return { list, skipped };
}

export function kindOf(keywords) {
  for (const k of keywords) {
    const w = k.toLowerCase();
    const hit = KINDS.find((kind) => kind === w || kind === w + 's' || (kind === 'mcp' && w === 'mcp-server'));
    if (hit) return hit;
  }
  return '';
}

/** `read($WORKSPACE/**, ./x)` → { grant: 'read', scope: ['$WORKSPACE/**', './x'] }. */
export function parseCapability(text) {
  const open = text.indexOf('(');
  if (open < 0 || !text.endsWith(')')) return { grant: text.trim(), scope: [] };
  return {
    grant: text.slice(0, open).trim(),
    scope: text.slice(open + 1, -1).split(',').map((s) => s.trim()).filter(Boolean),
  };
}

export function filterSort(list, { q = '', kind = 'all', sort = 'listed' } = {}) {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const out = list.filter((e) => {
    if (kind !== 'all' && e.kind !== kind) return false;
    const hay = [e.id, e.name, e.description, e.author, e.source, ...e.keywords].join(' ').toLowerCase();
    return words.every((w) => hay.includes(w));
  });
  if (sort === 'az') out.sort((a, b) => a.name.replace(/^@[^/]+\//, '').localeCompare(b.name.replace(/^@[^/]+\//, '')));
  else out.sort((a, b) => a.order - b.order);
  return out;
}

/** Only an https: URL becomes a link; anything else is shown as text. */
export function safeUrl(u) {
  try { return new URL(u).protocol === 'https:' ? new URL(u).href : ''; } catch { return ''; }
}

/** Where a source's package lives, as a page a person can open. */
export function sourcePage(source) {
  const [kind, ...rest] = source.split(':');
  const name = rest.join(':');
  if (kind === 'npm' && name) return { label: 'npm', url: `https://www.npmjs.com/package/${name}` };
  if ((kind === 'crate' || kind === 'crates-io') && name) return { label: 'crates.io', url: `https://crates.io/crates/${encodeURIComponent(name)}` };
  if (kind === 'github' && name) return { label: 'GitHub', url: safeUrl(`https://github.com/${name.split('#')[0]}`) };
  const url = safeUrl(source.replace(/^git\+/, ''));
  return url ? { label: 'git', url: url.replace(/\.git$/, '') } : null;
}

export const installCmd = (e) => `orrery install ${e.id}`;
export const sourceCmd = (e) => `orrery install ${e.source}`;

export function reportUrl(e) {
  const title = `Report: ${e.id}${e.version ? ' ' + e.version : ''}`;
  const body = `Extension: ${e.id}\nVersion: ${e.version || '(unknown)'}\nSource: ${e.source}\n\nWhat does it do that it should not?\n`;
  return `https://github.com/kouji-dev/orrery-releases/issues/new?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`;
}

export const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// ------------------------------------------------------------------ DOM

// Icons site.icons.js does not carry (lucide, 24px grid).
const ICONS = {
  search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
  alert: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  'arrow-right': '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
  'chevron-left': '<path d="m15 18-6-6 6-6"/>',
  'chevron-right': '<path d="m9 18 6-6-6-6"/>',
  file: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>',
  repo: '<path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20"/>',
  package: '<path d="m7.5 4.27 9 5.15"/><path d="M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z"/><path d="m3.3 7 8.7 5 8.7-5"/><path d="M12 22V12"/>',
};
function icon(name, px = 14) {
  if (ICONS[name]) return `<svg width="${px}" height="${px}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`;
  return window.ORRERY_ICON ? window.ORRERY_ICON(name, px) : '';
}
const ico = (name, px) => `<span class="o-icon" style="width:auto;height:auto;display:inline-flex;line-height:0">${icon(name, px)}</span>`;
const fillIcons = (root) => root.querySelectorAll('[data-icon]').forEach((el) => {
  el.innerHTML = icon(el.dataset.icon, el.dataset.icon === 'layers' ? 24 : 14);
  el.style.cssText = 'width:auto;height:auto;display:inline-flex;line-height:0';
  el.removeAttribute('data-icon');
});

const copyBtn = (text, label) => `<button class="o-btn o-btn--ghost o-btn--sm o-btn--icon" type="button" aria-label="Copy ${esc(label || text)}" data-copy="${esc(text)}">${ico('copy', 14)}<span class="lbl">Copy</span></button>`;
const cmd = (text) => `<div class="cmd"><span class="p" aria-hidden="true">$</span><span class="t" title="${esc(text)}">${esc(text)}</span>${copyBtn(text)}</div>`;
const link = (url, inner, cls = '') => (url ? `<a${cls ? ` class="${cls}"` : ''} href="${esc(url)}" rel="noopener">${inner}</a>` : inner);
const author = (e) => (e.author ? link(safeUrl(`https://github.com/${encodeURIComponent(e.author)}`), esc(e.author)) : 'unknown author');
const detailUrl = (e) => `/extensions/extension/?id=${encodeURIComponent(e.id)}${keepIndex()}`;
// On localhost, carry ?index= over to the detail page so a mock file stays in use.
function keepIndex() {
  const i = new URLSearchParams(location.search).get('index');
  return i && LOCAL.has(location.hostname) ? `&index=${encodeURIComponent(i)}` : '';
}

function wireCopy(root) {
  root.addEventListener('click', (ev) => {
    const b = ev.target.closest('[data-copy]');
    if (!b) return;
    window.orreryCopy && window.orreryCopy(b, b.dataset.copy);
    b.classList.add('copied');
    clearTimeout(b._c);
    b._c = setTimeout(() => b.classList.remove('copied'), 1500);
  });
}

async function load() {
  const url = indexUrl(location);
  const res = await fetch(url, { cache: 'no-cache' });
  if (!res.ok) throw new Error(`the server answered ${res.status}`);
  let doc;
  try { doc = await res.json(); } catch { throw new Error('the file is not valid JSON'); }
  const out = normalize(doc);
  if (out.skipped.length) console.warn('extensions.json: skipped', out.skipped);
  return { ...out, url };
}

function failure(err, url, retry) {
  const box = document.createElement('div');
  box.className = 'o-empty-s';
  box.setAttribute('role', 'alert');
  const why = String((err && err.message) || err);
  box.innerHTML = `<b>Could not load the extension list</b><p>${esc(why[0].toUpperCase() + why.slice(1))}. Check your connection and try again, or open the file itself: <a href="${esc(url)}" rel="noopener">${esc(url)}</a></p><div class="acts"><button class="o-btn o-btn--outline o-btn--sm" type="button">Try again</button></div>`;
  box.querySelector('button').addEventListener('click', retry);
  return box;
}

// ------------------------------------------------------------------ gallery

function card(e) {
  const caps = e.capabilities.map((c) => `<span class="gr" title="${esc(c)}">${esc(parseCapability(c).grant)}</span>`).join('');
  return `<article class="card">
<div class="top"><a class="nm" href="${detailUrl(e)}">${esc(e.name)}</a><span class="o-badge o-badge--neutral">Listed</span>${e.kind ? `<span class="kind">${esc(e.kind)}</span>` : ''}</div>
<p class="desc">${esc(e.description || 'No description.')}</p>
<div class="meta"><span class="by">${author(e)}</span>${e.version ? `<span class="sep">·</span><span>${esc(e.version)}</span>` : ''}</div>
<div class="grs"><span class="lab">Asks for</span>${caps || '<span class="gr none">nothing</span>'}</div>
${cmd(installCmd(e))}
<div class="bot"><a href="${detailUrl(e)}" aria-label="Details of ${esc(e.name)}">Details${ico('arrow-right', 12)}</a><a class="rep" href="${esc(reportUrl(e))}" rel="noopener" aria-label="Report ${esc(e.name)}">${ico('alert', 12)}Report</a></div>
</article>`;
}

function gallery() {
  const $ = (id) => document.getElementById(id);
  const grid = $('x-grid'), count = $('x-count'), chips = $('x-chips'), pager = $('x-pager');
  const S = { q: '', kind: 'all', sort: 'listed', page: 0 };
  let all = [];

  const empty = (title, body, acts) => `<div class="o-empty-s"><b>${title}</b><p>${body}</p><div class="acts">${acts}</div></div>`;

  function draw() {
    const list = filterSort(all, S);
    const pages = Math.max(1, Math.ceil(list.length / PAGE_SIZE));
    S.page = Math.min(S.page, pages - 1);
    const shown = list.slice(S.page * PAGE_SIZE, (S.page + 1) * PAGE_SIZE);
    grid.setAttribute('aria-busy', 'false');
    if (!all.length) {
      count.textContent = 'No extensions listed yet';
      grid.innerHTML = empty('No extensions listed yet',
        'The list is empty for now. Publish an extension, then open a pull request on <code>kouji-dev/orrery-releases</code> adding its entry to <code>extensions.json</code>. It shows here once a maintainer merges it.',
        `<a class="o-btn o-btn--outline o-btn--sm" href="${PUBLISH_DOCS}">How to list one</a><a class="o-btn o-btn--ghost o-btn--sm" href="${INDEX_EDIT}" rel="noopener">Open a pull request</a>`);
    } else if (!list.length) {
      count.textContent = `Showing 0 of ${all.length} extensions`;
      grid.innerHTML = empty('No extension matches', `Nothing matches${S.q ? ` “${esc(S.q)}”` : ''} with these filters. Try another word, or clear the filters.`,
        '<button class="o-btn o-btn--outline o-btn--sm" type="button" data-reset>Clear filters</button>');
    } else {
      count.textContent = `Showing ${shown.length} of ${list.length} extension${list.length === 1 ? '' : 's'}${list.length < all.length ? ` · ${all.length} in all` : ''}`;
      grid.innerHTML = shown.map(card).join('');
    }
    // Chips: All, then only the categories some entry has.
    const kinds = KINDS.filter((k) => all.some((e) => e.kind === k));
    chips.hidden = !kinds.length;
    chips.innerHTML = ['all', ...kinds].map((k) => {
      const n = k === 'all' ? all.length : all.filter((e) => e.kind === k).length;
      const label = k === 'all' ? 'All' : k === 'mcp' ? 'MCP' : k[0].toUpperCase() + k.slice(1);
      return `<button class="o-chip" type="button" aria-pressed="${S.kind === k}" data-kind="${k}">${label}<span class="c">${n}</span></button>`;
    }).join('');
    pager.hidden = pages < 2;
    pager.innerHTML = pages < 2 ? '' :
      `<button class="pg-b" type="button" data-page="${S.page - 1}" aria-label="Previous page"${S.page === 0 ? ' disabled' : ''}>${ico('chevron-left', 14)}</button>` +
      Array.from({ length: pages }, (_, i) => `<button class="pg-b" type="button" data-page="${i}"${i === S.page ? ' aria-current="page"' : ''} aria-label="Page ${i + 1}">${i + 1}</button>`).join('') +
      `<button class="pg-b" type="button" data-page="${S.page + 1}" aria-label="Next page"${S.page === pages - 1 ? ' disabled' : ''}>${ico('chevron-right', 14)}</button>`;
  }

  $('x-q').addEventListener('input', (ev) => { S.q = ev.target.value; S.page = 0; draw(); });
  $('x-sort').addEventListener('change', (ev) => { S.sort = ev.target.value; draw(); });
  // draw() replaces the chips and the pager, so focus goes back to the matching new button.
  chips.addEventListener('click', (ev) => { const b = ev.target.closest('[data-kind]'); if (b) { S.kind = b.dataset.kind; S.page = 0; draw(); chips.querySelector(`[data-kind="${S.kind}"]`).focus(); } });
  pager.addEventListener('click', (ev) => { const b = ev.target.closest('[data-page]'); if (b && !b.disabled) { S.page = +b.dataset.page; draw(); grid.scrollIntoView({ block: 'start' }); (grid.querySelector('.nm') || grid).focus(); } });
  grid.addEventListener('click', (ev) => { if (ev.target.closest('[data-reset]')) { S.q = ''; S.kind = 'all'; S.page = 0; $('x-q').value = ''; draw(); $('x-q').focus(); } });
  wireCopy(document.body);

  async function start() {
    grid.setAttribute('aria-busy', 'true');
    count.textContent = 'Loading extensions…';
    grid.innerHTML = '<div class="card skel" aria-hidden="true"></div>'.repeat(3);
    try {
      const { list, url } = await load();
      all = list;
      $('x-n').textContent = String(all.length);
      $('x-a').textContent = String(new Set(all.map((e) => e.author).filter(Boolean)).size);
      if (url !== INDEX_URL) $('x-src').textContent = `local · ${url}`;
      draw();
    } catch (err) {
      grid.setAttribute('aria-busy', 'false');
      count.textContent = 'The extension list did not load';
      grid.replaceChildren(failure(err, indexUrl(location), start));
    }
  }
  start();
}

// ------------------------------------------------------------------ one extension

function detail() {
  const body = document.getElementById('x-body');
  const crumb = document.getElementById('x-crumb');
  const main = document.getElementById('main');
  const id = (new URLSearchParams(location.search).get('id') || '').trim();
  crumb.textContent = id || 'Unknown';
  wireCopy(document.body);

  const notFound = () => {
    document.title = 'Extension not found — Orrery';
    body.innerHTML = `<div class="o-empty-s" style="margin-top:28px"><b>${id ? `No extension called “${esc(id)}”` : 'No extension given'}</b><p>${id ? 'It is not in the list. It may have been renamed or removed, or the link has a typo.' : 'This page needs <code>?id=&lt;extension id&gt;</code>.'} Browse the gallery instead.</p><div class="acts"><a class="o-btn o-btn--outline o-btn--sm" href="/extensions/">All extensions</a></div></div>`;
  };

  function draw(e) {
    document.title = `${e.name} — Orrery extensions`;
    crumb.textContent = e.name;
    const page = sourcePage(e.source);
    const repo = safeUrl(e.repository);
    const caps = e.capabilities.map(parseCapability);
    const rows = caps.map((c) => `<tr><td class="gk">${esc(c.grant)}</td><td class="sc">${c.scope.length ? c.scope.map(esc).join(', ') : '<span class="o-table__muted">anything</span>'}</td></tr>`).join('');
    body.innerHTML = `
<section class="xhead">
<div class="ic">${ico('layers', 24)}</div>
<div style="min-width:0">
<div class="tt"><h1 class="h1">${esc(e.name)}</h1><span class="o-badge o-badge--neutral">Listed</span>${e.kind ? `<span class="kind">${esc(e.kind)}</span>` : ''}</div>
<p class="lede">${esc(e.description || 'No description.')}</p>
<div class="by"><span>by <b>${author(e)}</b></span>${e.version ? `<span class="sep">·</span><span style="font-family:var(--font-mono)">${esc(e.version)}</span>` : ''}<span class="sep">·</span><span style="font-family:var(--font-mono);overflow-wrap:anywhere">${esc(e.source)}</span></div>
</div>
</section>
<div class="xgrid">
<div class="xd">
<h2>What it asks for</h2>
<p class="sub">This is what <code>${esc(installCmd(e))}</code> shows you before anything runs. You decide each line; denying one disables the tools that need it and the rest keep working.</p>
${caps.length ? `<table class="o-table o-table--flush"><thead><tr><th scope="col">Grant</th><th scope="col">Scope</th></tr></thead><tbody>${rows}</tbody></table>` : '<p class="sub">Nothing: it asks for no capability.</p>'}
<h2>About</h2>
<div class="readme"><div class="rh">${ico('file', 12)}extensions.json · ${esc(e.id)}</div><div class="rb">
<p>${repo ? `The README, its tools and how to configure it are in ${link(repo, 'its repository', 'lnk')}.` : 'The entry names no repository: read the package itself before you install it.'}</p>
${e.keywords.length ? `<div class="tags" aria-label="Keywords">${e.keywords.map((k) => `<span class="gr">${esc(k)}</span>`).join('')}</div>` : ''}
</div></div>
<h2>Version</h2>
<p class="sub">The version the list names, and its hash when the entry pins one.</p>
<div class="vers">
<div class="vrow"><span class="v">${esc(e.version || 'unversioned')}</span><span><span class="o-badge o-badge--neutral">Listed</span> <span style="margin-left:6px">latest</span></span><span class="sha">${e.sha256 ? `sha256 ${esc(e.sha256.slice(0, 12))}…` : 'no sha256 in the entry'}</span></div>
<dl class="vmore"><dt>sha256</dt><dd>${e.sha256 ? esc(e.sha256) : 'none: the install is not checked against a hash'}</dd><dt>Asks for</dt><dd>${e.capabilities.length ? e.capabilities.map(esc).join(' · ') : 'nothing'}</dd><dt>Source</dt><dd>${esc(e.source)}</dd></dl>
</div>
</div>
<aside class="aside" aria-label="Install and source">
<div class="box"><h3>Install</h3>
${cmd(installCmd(e))}
<div style="height:8px"></div>
${cmd(sourceCmd(e))}
<p class="note">By name, or straight from its source. Lands in <code>~/.orrery/extensions/${esc(e.id)}/</code>, or add <code>--to workspace</code>. You are asked about each grant first.</p></div>
<div class="box links"><h3>Source</h3>
${page && page.url ? `<a href="${esc(page.url)}" rel="noopener">${ico('package', 14)}${esc(page.label)}<span class="u">${esc(e.source.replace(/^(npm|crate|crates-io|github):/, '').replace(/^https:\/\//, ''))}</span></a>` : ''}
${repo ? `<a href="${esc(repo)}" rel="noopener">${ico('repo', 14)}Repository<span class="u">${esc(repo.replace(/^https:\/\/(www\.)?/, ''))}</span></a>` : ''}
<a href="${INDEX_PAGE}" rel="noopener">${ico('file', 14)}Entry<span class="u">extensions.json</span></a>
<a href="${esc(reportUrl(e))}" rel="noopener">${ico('alert', 14)}Report this extension<span class="u"></span></a>
</div>
</aside>
</div>`;
  }

  async function start() {
    main.setAttribute('aria-busy', 'true');
    if (!id) { main.setAttribute('aria-busy', 'false'); notFound(); return; }
    try {
      const { list } = await load();
      const e = list.find((x) => x.id === id);
      e ? draw(e) : notFound();
    } catch (err) {
      body.replaceChildren(failure(err, indexUrl(location), start));
      body.firstChild.style.marginTop = '28px';
    }
    main.setAttribute('aria-busy', 'false');
  }
  start();
}

export function boot(page) {
  fillIcons(document);
  (page === 'detail' ? detail : gallery)();
}
