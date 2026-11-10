// design/landing/shared/components/extension.js — <site-extension>: one extension's page, from site-data's extension
// entries: what it is, the grants it asks for, its readme, versions and install commands. The entry and the state
// shown (found, builtin, loading, notfound, failed) are site.extension.view.
(self.DS = self.DS || []).push(function (ds) {
  const LABEL = (k) => ({ ui: 'UI' })[k] || k.replace(/-/g, ' ').replace(/^./, (c) => c.toUpperCase());

  class Extension extends ds.Base {
    static styles = [ds.css('shared/components/extension.css')];
    static attributes = ['phone'];
    constructor() { super(); this._copied = ds.signal(''); }

    vals(site, data) {
      const S = site.extension.value, set = site.extension.set, copied = this._copied.value;
      const v = { __phone: this.flag('phone') };
      const D = S.view === 'builtin' ? data.extension.builtin : data.extension.found;
      const COPY = { i1: 'orrery install ' + D.id, i2: D.npm ? 'orrery install npm:' + D.npm : '' };
      for (const k of Object.keys(COPY)) {
        v['copy_' + k] = () => { site.copy(COPY[k]); this._copied.value = k; clearTimeout(this._t); this._t = setTimeout(() => { this._copied.value = ''; }, 1500); };
        v['copied_' + k] = copied === k;
        v['notcopied_' + k] = copied !== k;
        v['copycls_' + k] = copied === k ? 'o-btn o-btn--ghost o-btn--sm copied' : 'o-btn o-btn--ghost o-btn--sm o-btn--icon';
      }
      v.found = S.view === 'found' || S.view === 'builtin';
      v.loading = S.view === 'loading';
      v.notFound = S.view === 'notfound';
      v.failed = S.view === 'failed';
      v.crumb = v.found ? D.n : v.notFound ? 'nope' : v.loading ? '…' : 'buildgraph';
      v.retry = () => set({ view: 'found' });
      v.d = {
        n: D.n, id: D.id, d: D.d, a: D.a, authorUrl: 'https://github.com/' + D.a, ver: D.ver,
        kinds: D.kinds.map((k) => ({ n: LABEL(k) })), builtin: !!D.builtin, notBuiltin: !D.builtin,
        dates: [D.updated && 'updated ' + D.updated, D.added && 'added ' + D.added].filter(Boolean).join(' · '),
        hasDl: !!D.dl, dl: D.dl, src: D.src, srcHref: D.srcHref, srcLabel: D.srcLabel, srcText: D.srcText,
        repo: D.repo, repoText: D.repoText, kw: D.kw.map((n) => ({ n })),
        caps: D.caps.map(([g, s]) => ({ g, s })), capsText: D.caps.map(([g, s]) => g + '(' + s + ')').join(' · '),
        shaShort: D.sha ? 'sha256 ' + D.sha.slice(0, 12) + '…' : 'no sha256 in the entry',
        shaFull: D.sha || 'none: the install is not checked against a hash',
        released: D.released, hasReleased: !!D.released,
        cmd1: COPY.i1, cmd2: COPY.i2, hasNpm: !!D.npm, npmNote: D.npm ? ', or from npm' : '',
        rep: 'https://github.com/kouji-dev/orrery-releases/issues/new?title=' + encodeURIComponent('Report: ' + D.id + ' ' + D.ver),
      };
      return v;
    }

    render() {
      const site = ds.use('site'), data = ds.use('site-data');
      if (!site || !data) return ds.html``;
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1, v = this.vals(site, data);
      this._out = { html: h`<div class="xcrumb"><a href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}">Extensions</a><span class="sep">/</span><span class="cur">${h.t(v.crumb)}</span></div>${v.__phone ? h`${v.found ? h`<section class="xhead"
><div class="ic"><ds-icon name="layers" size="lg"></ds-icon></div
><div style="min-width:0"
><div class="tt"><h1 class="h1">${h.t(v.d?.n)}</h1><span class="o-badge o-badge--neutral">Listed</span>${v.d?.builtin ? h`<span class="o-badge o-badge--add">Comes with Orrery</span>` : ''}${(v.d?.kinds || []).map((k) => h`<span class="kind">${h.t(k?.n)}</span>`)}</div
><p class="lede"><span class="sample">Sample entry.</span> ${h.t(v.d?.d)}</p
><div class="by"><span>by <b><a${h.a("a", "href", v.d?.authorUrl)}>${h.t(v.d?.a)}</a></b></span><span class="sep">·</span><span class="mono">${h.t(v.d?.ver)}</span><span class="sep">·</span><span>${h.t(v.d?.dates)}</span>${v.d?.hasDl ? h`<span class="sep">·</span><span>${h.t(v.d?.dl)} downloads</span>` : ''}<span class="sep">·</span><span class="mono" style="overflow-wrap:anywhere">${h.t(v.d?.src)}</span></div
></div
></section
><div class="xgrid"
><div class="xd"
><h2>What it asks for</h2
><p class="sub">This is what <code>${h.t(v.d?.cmd1)}</code> shows you before anything runs. You decide each line; denying one disables the tools that need it and the rest keep working.</p
><div class="tblx"><table class="o-table o-table--flush grants"
><thead><tr><th>Grant</th><th>Scope</th></tr></thead
><tbody>${(v.d?.caps || []).map((c) => h`<tr><td class="gk">${h.t(c?.g)}</td><td class="sc">${h.t(c?.s)}</td></tr>`)}</tbody
></table></div
><h2>About</h2
><div class="readme"><div class="rh"><ds-icon name="file" size="xs"></ds-icon>extensions.json · ${h.t(v.d?.id)}</div><div class="rb"
><p>The README, its tools and how to configure it are in <a class="lnk"${h.a("a", "href", v.d?.repo)}>its repository</a>.</p
><div class="tags">${(v.d?.kw || []).map((t) => h`<span class="gr">${h.t(t?.n)}</span>`)}</div
></div></div
><h2>Version</h2
><p class="sub">The version the list names, and its hash when the entry pins one.</p
><div class="vers"
><div class="vrow"><span class="v">${h.t(v.d?.ver)}</span><span><span class="o-badge o-badge--neutral">Listed</span> <span style="margin-left:6px">latest</span></span><span class="sha">${h.t(v.d?.shaShort)}</span></div
><dl class="vmore"><dt>sha256</dt><dd>${h.t(v.d?.shaFull)}</dd><dt>Asks for</dt><dd>${h.t(v.d?.capsText)}</dd><dt>Source</dt><dd>${h.t(v.d?.src)}</dd>${v.d?.hasReleased ? h`<dt>Released</dt><dd>${h.t(v.d?.released)}</dd>` : ''}</dl
></div
></div
><aside class="aside" aria-label="Install and source"
><div class="box"><h3>Install</h3
><div class="cmd"><span class="p">$</span><span class="t">${h.t(v.d?.cmd1)}</span><button${h.a("button", "class", v.copycls_i1)} type="button" aria-label="Copy" data-on-click="${on(v.copy_i1)}">${v.copied_i1 ? h`<ds-icon name="check" size="xs"></ds-icon>Copied` : ''}${v.notcopied_i1 ? h`<ds-icon name="copy" size="sm"></ds-icon>` : ''}</button></div
>${v.d?.hasNpm ? h`<div style="height:8px"></div><div class="cmd"><span class="p">$</span><span class="t">${h.t(v.d?.cmd2)}</span><button${h.a("button", "class", v.copycls_i2)} type="button" aria-label="Copy" data-on-click="${on(v.copy_i2)}">${v.copied_i2 ? h`<ds-icon name="check" size="xs"></ds-icon>Copied` : ''}${v.notcopied_i2 ? h`<ds-icon name="copy" size="sm"></ds-icon>` : ''}</button></div>` : ''}<p class="note">${v.d?.builtin ? h`Comes with Orrery: it ships in the archive and updates with Orrery. <code>orrery install ${h.t(v.d?.id)}</code> restores or reinstalls it.` : ''}${v.d?.notBuiltin ? h`By name${h.t(v.d?.npmNote)}. Lands in <code>~/.orrery/extensions/${h.t(v.d?.id)}/</code>, or add <code>--to workspace</code>. You are asked about each grant first.` : ''}</p></div
><div class="box links"><h3>Source</h3
><a${h.a("a", "href", v.d?.srcHref)}><ds-icon name="layers" size="sm"></ds-icon>${h.t(v.d?.srcLabel)}<span class="u">${h.t(v.d?.srcText)}</span></a
><a${h.a("a", "href", v.d?.repo)}><ds-icon name="repo" size="sm"></ds-icon>Repository<span class="u">${h.t(v.d?.repoText)}</span></a
><a href="https://github.com/kouji-dev/orrery-releases/blob/main/extensions.json"><ds-icon name="file" size="sm"></ds-icon>Entry<span class="u">extensions.json</span></a
><a${h.a("a", "href", v.d?.rep)}><ds-icon name="alert" size="sm"></ds-icon>Report this extension<span class="u"></span></a
></div
></aside
></div
>` : ''}${v.loading ? h`<div class="xhead"><div class="ic"><ds-icon name="layers" size="lg"></ds-icon></div><div><p class="lede">Loading the extension…</p></div></div>` : ''}` : ''}${!(v.__phone) ? h`${v.found ? h`<section class="xhead"
><div class="ic"><ds-icon name="layers" size="xl"></ds-icon></div
><div style="min-width:0"
><div class="tt"><h1 class="h1">${h.t(v.d?.n)}</h1><span class="o-badge o-badge--neutral">Listed</span>${v.d?.builtin ? h`<span class="o-badge o-badge--add">Comes with Orrery</span>` : ''}${(v.d?.kinds || []).map((k) => h`<span class="kind">${h.t(k?.n)}</span>`)}</div
><p class="lede"><span class="sample">Sample entry.</span> ${h.t(v.d?.d)}</p
><div class="by"><span>by <b><a${h.a("a", "href", v.d?.authorUrl)}>${h.t(v.d?.a)}</a></b></span><span class="sep">·</span><span class="mono">${h.t(v.d?.ver)}</span><span class="sep">·</span><span>${h.t(v.d?.dates)}</span>${v.d?.hasDl ? h`<span class="sep">·</span><span>${h.t(v.d?.dl)} downloads</span>` : ''}<span class="sep">·</span><span class="mono" style="overflow-wrap:anywhere">${h.t(v.d?.src)}</span></div
></div
></section
><div class="xgrid"
><div class="xd"
><h2>What it asks for</h2
><p class="sub">This is what <code>${h.t(v.d?.cmd1)}</code> shows you before anything runs. You decide each line; denying one disables the tools that need it and the rest keep working.</p
><div class="tblx"><table class="o-table o-table--flush grants"
><thead><tr><th>Grant</th><th>Scope</th></tr></thead
><tbody>${(v.d?.caps || []).map((c) => h`<tr><td class="gk">${h.t(c?.g)}</td><td class="sc">${h.t(c?.s)}</td></tr>`)}</tbody
></table></div
><h2>About</h2
><div class="readme"><div class="rh"><ds-icon name="file" size="xs"></ds-icon>extensions.json · ${h.t(v.d?.id)}</div><div class="rb"
><p>The README, its tools and how to configure it are in <a class="lnk"${h.a("a", "href", v.d?.repo)}>its repository</a>.</p
><div class="tags">${(v.d?.kw || []).map((t) => h`<span class="gr">${h.t(t?.n)}</span>`)}</div
></div></div
><h2>Version</h2
><p class="sub">The version the list names, and its hash when the entry pins one.</p
><div class="vers"
><div class="vrow"><span class="v">${h.t(v.d?.ver)}</span><span><span class="o-badge o-badge--neutral">Listed</span> <span style="margin-left:6px">latest</span></span><span class="sha">${h.t(v.d?.shaShort)}</span></div
><dl class="vmore"><dt>sha256</dt><dd>${h.t(v.d?.shaFull)}</dd><dt>Asks for</dt><dd>${h.t(v.d?.capsText)}</dd><dt>Source</dt><dd>${h.t(v.d?.src)}</dd>${v.d?.hasReleased ? h`<dt>Released</dt><dd>${h.t(v.d?.released)}</dd>` : ''}</dl
></div
></div
><aside class="aside" aria-label="Install and source"
><div class="box"><h3>Install</h3
><div class="cmd"><span class="p">$</span><span class="t">${h.t(v.d?.cmd1)}</span><button${h.a("button", "class", v.copycls_i1)} type="button" aria-label="Copy" data-on-click="${on(v.copy_i1)}">${v.copied_i1 ? h`<ds-icon name="check" size="xs"></ds-icon>Copied` : ''}${v.notcopied_i1 ? h`<ds-icon name="copy" size="sm"></ds-icon>` : ''}</button></div
>${v.d?.hasNpm ? h`<div style="height:8px"></div><div class="cmd"><span class="p">$</span><span class="t">${h.t(v.d?.cmd2)}</span><button${h.a("button", "class", v.copycls_i2)} type="button" aria-label="Copy" data-on-click="${on(v.copy_i2)}">${v.copied_i2 ? h`<ds-icon name="check" size="xs"></ds-icon>Copied` : ''}${v.notcopied_i2 ? h`<ds-icon name="copy" size="sm"></ds-icon>` : ''}</button></div>` : ''}<p class="note">${v.d?.builtin ? h`Comes with Orrery: it ships in the archive and updates with Orrery. <code>orrery install ${h.t(v.d?.id)}</code> restores or reinstalls it.` : ''}${v.d?.notBuiltin ? h`By name${h.t(v.d?.npmNote)}. Lands in <code>~/.orrery/extensions/${h.t(v.d?.id)}/</code>, or add <code>--to workspace</code>. You are asked about each grant first.` : ''}</p></div
><div class="box links"><h3>Source</h3
><a${h.a("a", "href", v.d?.srcHref)}><ds-icon name="layers" size="sm"></ds-icon>${h.t(v.d?.srcLabel)}<span class="u">${h.t(v.d?.srcText)}</span></a
><a${h.a("a", "href", v.d?.repo)}><ds-icon name="repo" size="sm"></ds-icon>Repository<span class="u">${h.t(v.d?.repoText)}</span></a
><a href="https://github.com/kouji-dev/orrery-releases/blob/main/extensions.json"><ds-icon name="file" size="sm"></ds-icon>Entry<span class="u">extensions.json</span></a
><a${h.a("a", "href", v.d?.rep)}><ds-icon name="alert" size="sm"></ds-icon>Report this extension<span class="u"></span></a
></div
></aside
></div
>` : ''}${v.loading ? h`<div class="xhead"><div class="ic"><ds-icon name="layers" size="xl"></ds-icon></div><div><p class="lede">Loading the extension…</p></div></div>` : ''}` : ''}${v.notFound ? h`<div class="o-empty-s" style="margin-top:28px"><b>No extension called “nope”</b><p>It is not in the list. It may have been renamed or removed, or the link has a typo. Browse the gallery instead.</p><div class="acts"><a class="o-btn o-btn--outline o-btn--sm" href="${site.link('03-extensions.page.dc.html', this.flag('phone'))}">All extensions</a></div></div>` : ''}${v.failed ? h`<div style="margin-top:28px"><div class="o-empty-s" role="alert"><b>Could not load the extension list</b><p>The server answered 503. Check your connection and try again, or open the file itself: <a href="https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json">https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json</a></p><div class="acts"><button class="o-btn o-btn--outline o-btn--sm" type="button" data-on-click="${on(v.retry)}">Try again</button></div></div></div>` : ''}`, fns };
      return ds.html`<slot></slot>`;
    }

    rendered() { if (this._out) ds.use('site').mount(this, this._out); }
    disconnectedCallback() { super.disconnectedCallback(); clearTimeout(this._t); }
  }
  ds.define('site-extension', Extension);
});
