// design/cloud-landing/shared/store.js — the Cloud site's state, one signal per page, and how its parts draw.
// Components read it with ds.use('cloudsite'); the demo data is ds.use('cloudsite-data') (shared/data.js).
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

  const copy = (text) => { try { navigator.clipboard && navigator.clipboard.writeText(text).catch(() => {}); } catch (e) { /* no clipboard */ } };

  ds.provide('cloudsite', {
    // the home page (desktop and phone): what is picked, open and typed; cmp null = the variant's default
    home: page({ os: 'unix', copied: false, step: 0, stepCopied: false, screen: 0, story: 0, level: 8, query: '', faq: 0, cmp: null,
      more: false, menu: false, wPlan: 'Small', wState: 'open', dState: 'open', tState: 'open' }),
    changelog: page({ tab: 'all' }),
    html, mount, copy,
  });
});
