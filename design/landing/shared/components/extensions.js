// design/landing/shared/components/extensions.js — <site-extensions region="stats|list">: the extensions page, from
// site-data's extensions (the sample entries the built page draws). region="stats" is the count in the header;
// region="list" the search, sort, tag and kind filters, the cards and the empty, no-match and failed states.
// The filters and the state shown (list, loading, empty, failed) are site.extensions.
(self.DS = self.DS || []).push(function (ds) {
  const LABEL = (k) => ({ ui: 'UI' })[k] || k.replace(/-/g, ' ').replace(/^./, (c) => c.toUpperCase());
  const KINDS = ['client', 'provider', 'session-store', 'tools', 'commands', 'ui', 'agents'];
  const tagsOf = (e) => e.kw.filter((t) => t !== 'orrery-extension');

  class Extensions extends ds.Base {
    static styles = [ds.css('shared/components/extensions.css')];
    static attributes = ['region', 'phone'];
    constructor() { super(); this._copied = ds.signal(''); }

    vals(site, data) {
      const S = site.extensions.value, set = site.extensions.set, copied = this._copied.value;
      const copy = (key, text) => () => { site.copy(text); this._copied.value = key; clearTimeout(this._t); this._t = setTimeout(() => { this._copied.value = ''; }, 1500); };
      const v = { __phone: this.flag('phone') };
      const loaded = S.view === 'list';
      const EXT = loaded ? data.extensions : [];
      const words = (S.q || '').toLowerCase().split(/\s+/).filter(Boolean);
      let list = EXT.filter((e) => (S.kind === 'all' || e.kinds.includes(S.kind)) && (!S.tag || S.tag === 'all' || tagsOf(e).includes(S.tag)) &&
        words.every((w) => [e.id, e.n, e.d, e.a, ...e.kw].join(' ').toLowerCase().includes(w)));
      const when = (e) => (S.sort === 'added' ? e.added : e.updated || e.added) || '';
      if (S.sort === 'name') list = list.slice().sort((a, b) => a.n.replace(/^@[^/]+\//, '').localeCompare(b.n.replace(/^@[^/]+\//, '')));
      else list = list.slice().sort((a, b) => when(b).localeCompare(when(a)));
      v.cards = list.map((e) => ({
        n: e.n, tags: tagsOf(e).map((n) => ({ n })), hasT: tagsOf(e).length > 0, hasNpm: !!e.npm, cmdNpm: 'orrery install npm:' + e.npm,
        copiedN: copied === e.id + ':npm', notCopiedN: copied !== e.id + ':npm',
        copyClsN: copied === e.id + ':npm' ? 'o-btn o-btn--ghost o-btn--sm copied' : 'o-btn o-btn--ghost o-btn--sm o-btn--icon',
        copyN: copy(e.id + ':npm', 'orrery install npm:' + e.npm),
        kinds: e.kinds.map((k) => ({ n: LABEL(k) })), hasK: e.kinds.length > 0, builtin: !!e.builtin,
        when: e.updated ? 'updated ' + e.updated : e.added ? 'added ' + e.added : '', hasWhen: !!(e.updated || e.added),
        dl: e.dl, hasDl: !!e.dl, d: e.d, a: e.a, ver: e.ver,
        grants: e.g.map((n) => ({ n })), none: !e.g.length, cmd: 'orrery install ' + e.id,
        rep: 'https://github.com/kouji-dev/orrery-releases/issues/new?title=' + encodeURIComponent('Report: ' + e.id + ' ' + e.ver),
        copied: copied === e.id, notCopied: copied !== e.id,
        copyCls: copied === e.id ? 'o-btn o-btn--ghost o-btn--sm copied' : 'o-btn o-btn--ghost o-btn--sm o-btn--icon',
        copy: copy(e.id, 'orrery install ' + e.id),
      }));
      const kinds = KINDS.filter((k) => EXT.some((e) => e.kinds.includes(k)));
      v.hasChips = kinds.length > 0;
      v.chips = ['all', ...kinds].map((k) => ({ label: k === 'all' ? 'All' : LABEL(k), n: k === 'all' ? EXT.length : EXT.filter((e) => e.kinds.includes(k)).length, sel: S.kind === k ? 'true' : 'false', pick: () => set({ kind: k }) }));
      v.tag = S.tag || 'all';
      v.onTag = (e) => set({ tag: e.target.value });
      v.tagOpts = [...new Set(EXT.flatMap(tagsOf))].sort().map((t) => ({ v: t, n: EXT.filter((e) => tagsOf(e).includes(t)).length }));
      v.q = S.q || '';
      v.onQ = (e) => set({ q: e.target.value });
      v.sort = S.sort;
      v.onSort = (e) => set({ sort: e.target.value });
      v.loading = S.view === 'loading';
      v.failed = S.view === 'failed';
      v.emptyList = S.view === 'empty';
      v.noMatch = loaded && !list.length;
      v.pager = false; // the built page shows the pager from 13 entries; the sample has 4
      v.nExt = loaded || v.emptyList ? String(EXT.length) : '–';
      v.nAuth = loaded || v.emptyList ? String(new Set(EXT.map((e) => e.a)).size) : '–';
      v.countText = v.loading ? 'Loading extensions…' : v.failed ? 'The extension list did not load' : v.emptyList ? 'No extensions listed yet'
        : !list.length ? 'Showing 0 of ' + EXT.length + ' extensions'
        : 'Showing ' + list.length + ' of ' + list.length + ' extension' + (list.length === 1 ? '' : 's') + (list.length < EXT.length ? ' · ' + EXT.length + ' in all' : '');
      v.reset = () => set({ q: '', kind: 'all', tag: 'all' });
      v.retry = () => set({ view: 'list' });
      return v;
    }

    render() {
      const site = ds.use('site'), data = ds.use('site-data');
      if (!site || !data) return ds.html``;
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1, v = this.vals(site, data);
      this._out = { html: this.attr('region') === 'stats' ? h`<div class="stats"><div><b>${h.t(v.nExt)}</b>extensions</div><div><b>${h.t(v.nAuth)}</b>authors</div></div>` : h`<div class="tools"
><div class="sbox"><ds-icon name="search" size="sm"></ds-icon><input class="o-input" type="search" placeholder="Search extensions"${h.a("input", "value", v.q)} data-on-change="${on(v.onQ)}" aria-label="Search extensions"></div
><div class="right"
><select class="o-select"${h.a("select", "data-select", v.sort)} data-on-change="${on(v.onSort)}" aria-label="Sort"><option value="updated">Recently updated</option><option value="added">Recently added</option><option value="name">Name (A–Z)</option></select
><select class="o-select"${h.a("select", "data-select", v.tag)} data-on-change="${on(v.onTag)}" aria-label="Tag"><option value="all">All tags</option>${(v.tagOpts || []).map((o) => h`<option${h.a("option", "value", o?.v)}>#${h.t(o?.v)} (${h.t(o?.n)})</option>`)}</select
></div
></div>${v.hasChips ? h`<div class="chips" role="group" aria-label="Category">${(v.chips || []).map((k) => h`<button class="o-chip" type="button"${h.a("button", "aria-selected", k?.sel)} data-on-click="${on(k?.pick)}">${h.t(k?.label)}<span class="c">${h.t(k?.n)}</span></button>`)}</div>` : ''}<div class="rescount"><span>${h.t(v.countText)}</span>${!(v.__phone) ? h`<span class="r"><a href="https://github.com/kouji-dev/orrery-releases/blob/main/extensions.json">extensions.json · orrery-releases</a></span>` : ''}</div><div class="grid">${(v.cards || []).map((c) => h`<article class="card"
><div class="top"><a class="nm" href="${site.link('04-extension.page.dc.html', this.flag('phone'))}">${h.t(c?.n)}</a><span class="o-badge o-badge--neutral">Listed</span>${c?.builtin ? h`<span class="o-badge o-badge--add">Comes with Orrery</span>` : ''}</div
>${c?.hasK ? h`<div class="kinds" aria-label="Kinds">${(c?.kinds || []).map((k) => h`<span class="kind">${h.t(k?.n)}</span>`)}</div>` : ''}${c?.hasT ? h`<div class="tags" aria-label="Tags">${(c?.tags || []).map((t) => h`<span class="tag">#${h.t(t?.n)}</span>`)}</div>` : ''}<p class="desc"><span class="sample">Sample entry. </span>${h.t(c?.d)}</p
><div class="meta"><span class="by">${h.t(c?.a)}</span><span class="sep">·</span><span>${h.t(c?.ver)}</span>${c?.hasWhen ? h`<span class="sep">·</span><span>${h.t(c?.when)}</span>` : ''}${c?.hasDl ? h`<span class="sep">·</span><span>${h.t(c?.dl)} downloads</span>` : ''}</div
><div class="grs"><span class="lab">Asks for</span>${(c?.grants || []).map((g) => h`<span class="gr">${h.t(g?.n)}</span>`)}${c?.none ? h`<span class="gr none">nothing</span>` : ''}</div
><div class="cmd2"><div class="cmd" title="From the release"><span class="p">$</span><span class="t">${h.t(c?.cmd)}</span><button${h.a("button", "class", c?.copyCls)} type="button" aria-label="Copy" data-on-click="${on(c?.copy)}">${c?.copied ? h`<ds-icon name="check" size="xs"></ds-icon>Copied` : ''}${c?.notCopied ? h`<ds-icon name="copy" size="sm"></ds-icon>` : ''}</button></div>${c?.hasNpm ? h`<div class="cmd" title="From npm"><span class="p">$</span><span class="t">${h.t(c?.cmdNpm)}</span><button${h.a("button", "class", c?.copyClsN)} type="button" aria-label="Copy the npm command" data-on-click="${on(c?.copyN)}">${c?.copiedN ? h`<ds-icon name="check" size="xs"></ds-icon>Copied` : ''}${c?.notCopiedN ? h`<ds-icon name="copy" size="sm"></ds-icon>` : ''}</button></div>` : ''}</div
><div class="bot"><a href="${site.link('04-extension.page.dc.html', this.flag('phone'))}">Details<ds-icon name="arrow-right" size="xs"></ds-icon></a><a class="rep"${h.a("a", "href", c?.rep)}><ds-icon name="alert" size="xs"></ds-icon>Report</a></div
></article
>`)}${v.loading ? h`<div class="card skel" aria-hidden="true"></div><div class="card skel" aria-hidden="true"></div><div class="card skel" aria-hidden="true"></div>` : ''}${v.emptyList ? h`<div class="o-empty-s"><b>No extensions listed yet</b><p>The list is empty for now. Publish an extension, then open a pull request on <code>kouji-dev/orrery-releases</code> adding its entry to <code>extensions.json</code>. It shows here once a maintainer merges it.</p><div class="acts"><a class="o-btn o-btn--outline o-btn--sm" href="${site.link('02-docs.page.dc.html#p-extend-publish', this.flag('phone'))}">How to list one</a><a class="o-btn o-btn--ghost o-btn--sm" href="https://github.com/kouji-dev/orrery-releases/edit/main/extensions.json">Open a pull request</a></div></div>` : ''}${v.noMatch ? h`<div class="o-empty-s"><b>No extension matches</b><p>Nothing matches “${h.t(v.q)}” with these filters. Try another word, or clear the filters.</p><div class="acts"><button class="o-btn o-btn--outline o-btn--sm" type="button" data-on-click="${on(v.reset)}">Clear filters</button></div></div>` : ''}${v.failed ? h`<div class="o-empty-s" role="alert"><b>Could not load the extension list</b><p>The server answered 503. Check your connection and try again, or open the file itself: <a href="https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json">https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json</a></p><div class="acts"><button class="o-btn o-btn--outline o-btn--sm" type="button" data-on-click="${on(v.retry)}">Try again</button></div></div>` : ''}</div>${v.pager ? h`<nav class="pager" aria-label="Pages"><a class="pg" href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}"><ds-icon name="chevron-left" size="sm"></ds-icon></a><a class="pg on" href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}">1</a><a class="pg" href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}">2</a>${v.__phone ? h`<a class="pg hide" href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}">3</a>` : ''}${!(v.__phone) ? h`<a class="pg" href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}">3</a>` : ''}<span class="pg">…</span><a class="pg" href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}">[N]</a><a class="pg" href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}"><ds-icon name="chevron-right" size="sm"></ds-icon></a></nav>` : ''}`, fns };
      return ds.html`<slot></slot>`;
    }

    rendered() { if (this._out) ds.use('site').mount(this, this._out); }
    disconnectedCallback() { super.disconnectedCallback(); clearTimeout(this._t); }
  }
  ds.define('site-extensions', Extensions);
});
