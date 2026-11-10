// design/landing/shared/store.js — the site's state, one signal per page, and how its parts draw.
// Components read it with ds.use('site'); the demo data is ds.use('site-data') (shared/data.js).
(self.DS = self.DS || []).push(function (ds) {
  // A page's state: one signal holding an object, updated with set({ … }). It resets on each load, like the page.
  const page = (initial) => {
    const s = ds.signal(initial);
    s.set = (patch) => { s.value = Object.assign({}, s.peek(), patch); };
    return s;
  };

  // The parts render into their own light DOM: each page's CSS (its <helmet>) styles the markup they draw, and a
  // shadow root would not see it. html`` escapes what it interpolates; text() and attr() follow what the canvas did
  // with a {{hole}}: no text for true, false or null, and an attribute left out when its value is.
  const ESC = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ESC[c]);
  const raw = (s) => ({ __site: s });
  const part = (v) => (v == null || v === false || v === true ? '' : Array.isArray(v) ? v.map(part).join('')
    : typeof v === 'object' && '__site' in v ? v.__site : esc(v));
  const html = (strings, ...vals) => raw(strings.reduce((o, s, i) => o + s + (i < vals.length ? part(vals[i]) : ''), ''));
  const BOOL = /^(checked|disabled|hidden|open|readonly|required|selected|multiple)$/;
  html.t = (v) => (typeof v === 'number' ? raw(String(v)) : part(v) === '' ? '' : raw(part(v)));
  html.a = (tag, name, v) => {
    if (v == null || typeof v === 'function') return '';
    if (typeof v === 'boolean') {
      if (tag.includes('-') || /^(data|aria)-/.test(name)) v = String(v);
      else if (BOOL.test(name)) return v ? raw(' ' + name + '=""') : '';
      else return '';
    }
    return raw(' ' + name + '="' + esc(v) + '"');
  };

  // Put a part's markup in place and wire its handlers: data-on-<event>="<index into fns>".
  const mount = (el, out) => {
    el.innerHTML = out.html.__site;
    el.querySelectorAll('*').forEach((n) => {
      for (const a of Array.from(n.attributes)) {
        if (a.name.startsWith('data-on-')) n.addEventListener(a.name.slice(8), (e) => { const f = out.fns[Number(a.value)]; if (f) f(e); });
      }
      if (n.localName === 'select' && n.dataset.select !== undefined) n.value = n.dataset.select;
    });
  };

  // The site's pages are sections of landing.dc.html. A part names a page by its old file; the link opens that page's
  // section, and on a phone section (phone="" on the part) the phone section where one exists (home, docs; the other
  // pages are fluid). An anchor (index.dc.html#install) opens the element itself, inside its section (ds-screens);
  // the phone sections' ids end in -p.
  const SECTION = { 'index.dc.html': 'home', '02-docs.page.dc.html': 'docs', '03-extensions.page.dc.html': 'extensions', '04-extension.page.dc.html': 'extension', '05-changelog.page.dc.html': 'changelog', '06-404.page.dc.html': 'not-found', '07-compare.page.dc.html': 'compare', '08-ade.page.dc.html': 'ade' };
  const PHONE = { home: 'home-phone', docs: 'docs-phone' };
  const link = (href, phone) => {
    const i = href.indexOf('#'), f = i < 0 ? href : href.slice(0, i), s = SECTION[f];
    if (!s) return href;
    const ph = phone && PHONE[s];
    return i < 0 ? '#' + (ph || s) : href.slice(i) + (ph ? '-p' : '');
  };

  const copy = (text) => { try { navigator.clipboard && navigator.clipboard.writeText(text).catch(() => {}); } catch (e) { /* no clipboard */ } };

  ds.provide('site', {
    home: page({ os: 'unix', level: 0 }),
    docs: page({ page: 'extend-first-extension', query: '', drawer: false, toc: false, spy: '' }),
    extensions: page({ q: '', kind: 'all', sort: 'updated', tag: 'all', view: 'list' }),
    extension: page({ view: 'found' }),
    changelog: page({ f: 'all' }),
    compare: page({ product: 'harness', group: 'all', rival: 1 }),
    ade: page({ mode: 'ide' }),
    html, mount, copy, link,
  });
});
