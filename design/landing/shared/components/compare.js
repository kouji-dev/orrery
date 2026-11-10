// design/landing/shared/components/compare.js — <site-compare region="hero|lead|meta|table">: the compare page,
// from site-data's compare (the harness table and the ADE table). region="hero" is the product switch and the
// title; "lead" (inside the page's p.lead) and "meta" the text under it; "table" the group tabs (on a phone: the
// rival picker) and the feature table. site.compare holds the product, the group and, on a phone, the rival
// shown beside Orrery.
(self.DS = self.DS || []).push(function (ds) {
  const G = { y: '✓', p: '~', n: '–', '': '' };

  class Compare extends ds.Base {
    static styles = [ds.css('shared/components/compare.css')];
    static attributes = ['region', 'phone'];

    vals(site, data) {
      const s = site.compare.value, set = site.compare.set, PHONE = this.flag('phone');
      const P = data.compare[s.product];
      const TOOLS = P.TOOLS, GROUPS = P.GROUPS, LOGO = P.LOGO;
      const pick = (product) => () => set({ product, group: 'all', rival: 1 });
      const WINS = TOOLS.map((_, i) => GROUPS.reduce((n, g) => n + g.rows.filter((r) => r.w.includes(i)).length, 0));
      const cols = PHONE ? [0, s.rival] : TOOLS.map((_, i) => i);
      const cell = (c, i, w) => ({ m: c.m, g: G[c.m], t: c.t, cls: (i === 0 ? 'us' : '') + (w ? ' win' : '') });
      const shown = PHONE ? GROUPS : GROUPS.filter((g) => s.group === 'all' || g.id === s.group);
      return {
        __phone: PHONE,
        isHarness: s.product === 'harness', isAde: s.product === 'ade',
        pickHarness: pick('harness'), pickAde: pick('ade'),
        heroA: P.heroA, heroB: P.heroB, lead: P.lead, checked: P.checked,
        tblCls: 'tbl' + (cols.length === 6 ? ' tbl--6' : ''),
        tblLabel: (s.product === 'ade' ? 'ADE' : 'Harness') + ' feature comparison',
        groups: shown.map((g) => ({ name: g.name, rows: g.rows.map((r) => ({ f: r.f, c: cols.map((k, i) => cell(r.c[k], i, r.w.includes(k))) })) })),
        gtabs: [{ id: 'all', name: 'All' }].concat(GROUPS.map((g) => ({ id: g.id, name: g.name }))).map((t) => ({ name: t.name, sel: s.group === t.id, pick: () => set({ group: t.id }) })),
        rivals: TOOLS.slice(1).map((n, i) => ({ name: n, sel: s.rival === i + 1, pick: () => set({ rival: i + 1 }) })),
        rival: TOOLS[s.rival],
        heads: cols.map((k) => {
          const l = LOGO[TOOLS[k]];
          return { name: TOOLS[k], cls: k === 0 ? 'us' : '', us: k === 0, lpi: l === 'pi', lcodex: l === 'codex', lclaude: l === 'claude', lopencode: l === 'opencode', lcursor: l === 'cursor', gl: l && l.startsWith('gl:') ? l.slice(3) : '', wins: WINS[k] + ' best' };
        }),
      };
    }

    render() {
      const site = ds.use('site'), data = ds.use('site-data');
      if (!site || !data) return ds.html``;
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1, v = this.vals(site, data);
      const r = this.attr('region');
      this._out = { html: r === 'hero' ? h`<div class="cmp-switch"><div class="o-seg" role="radiogroup" aria-label="Compare which product"><button class="o-seg__opt" type="button" role="radio"${h.a("button", "aria-checked", v.isHarness)} data-on-click="${on(v.pickHarness)}"><ds-icon name="terminal" size="sm"></ds-icon>The harness</button><button class="o-seg__opt" type="button" role="radio"${h.a("button", "aria-checked", v.isAde)} data-on-click="${on(v.pickAde)}"><ds-icon name="columns" size="sm"></ds-icon>The ADE</button></div></div>
    <h1>${h.t(v.heroA)} <em>${h.t(v.heroB)}</em>.</h1>` : r === 'lead' ? h`${h.t(v.lead)}` : r === 'meta' ? h`<div class="cmp-meta"><span><ds-icon name="clock" size="sm"></ds-icon>${h.t(v.checked)}</span><span><ds-icon name="git-branch" size="sm"></ds-icon>Out of date? <a href="https://github.com/kouji-dev/orrery/issues">Open an issue</a></span></div>` : h`
    ${v.isAde ? h`<aside class="cmp-note"><ds-icon name="clock"></ds-icon><div><b>Conductor is closing.</b><p>Meta bought Conductor on 4 November 2026. Its Cloud goes read-only on 13 November and shuts down on 20 November. The Mac app starts winding down in early 2027, and Conductor deletes all user data when it closes. <a href="https://www.conductor.build/announcement">Export yours first</a>: Settings → Account → Export data. The ADE runs on macOS (Apple silicon), Windows and Linux.</p></div></aside>` : ''}
    <div class="cmp-bar">${v.__phone ? h`<div class="o-tabs" role="tablist" aria-label="Compare Orrery with">${(v.rivals || []).map((t) => h`<button class="o-tab" type="button" role="tab"${h.a("button", "aria-selected", t?.sel)} data-on-click="${on(t?.pick)}">${h.t(t?.name)}</button>`)}</div>` : ''}${!(v.__phone) ? h`<div class="o-tabs" role="tablist" aria-label="Filter features">${(v.gtabs || []).map((t) => h`<button class="o-tab" type="button" role="tab"${h.a("button", "aria-selected", t?.sel)} data-on-click="${on(t?.pick)}">${h.t(t?.name)}</button>`)}</div>` : ''}<div class="cmp-key" aria-label="Key"><span><span class="best" aria-hidden="true"></span>Best in the row</span><span><span class="mk mk-y" aria-hidden="true">✓</span>Yes</span><span><span class="mk mk-p" aria-hidden="true">~</span>Partly, or with a catch</span><span><span class="mk mk-n" aria-hidden="true">–</span>No</span></div></div>
    <div${h.a("div", "class", v.tblCls)} role="table"${h.a("div", "aria-label", v.tblLabel)}>
      <div class="tr th" role="row"><div class="feat" role="columnheader">Feature</div>${(v.heads || []).map((h_) => h`<div${h.a("div", "class", h_?.cls)} role="columnheader"><span class="wins">${h.t(h_?.wins)}</span><span class="hn">${h_?.us ? h`<ds-logo size="16"></ds-logo>` : ''}${h_?.lpi ? h`<svg class="hl hs" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" fill="currentColor" fill-rule="evenodd"><path clip-rule="evenodd" d="M1 1h16.5v11H12v5.5H6.5V23H1V1zm5.5 5.5V12H12V6.5H6.5z"></path><path d="M17.5 12H23v11h-5.5V12z"></path></svg>` : ''}${h_?.lcodex ? h`<svg class="hl hs" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><defs><linearGradient gradientUnits="userSpaceOnUse" id="cmp-codex-g" x1="12" x2="12" y1="3" y2="21"><stop offset="0" stop-color="#B1A7FF"></stop><stop offset=".5" stop-color="#7A9DFF"></stop><stop offset="1" stop-color="#3941FF"></stop></linearGradient></defs><path d="M19.503 0H4.496A4.496 4.496 0 000 4.496v15.007A4.496 4.496 0 004.496 24h15.007A4.496 4.496 0 0024 19.503V4.496A4.496 4.496 0 0019.503 0z" fill="#fff"></path><path d="M9.064 3.344a4.578 4.578 0 012.285-.312c1 .115 1.891.54 2.673 1.275.01.01.024.017.037.021a.09.09 0 00.043 0 4.55 4.55 0 013.046.275l.047.022.116.057a4.581 4.581 0 012.188 2.399c.209.51.313 1.041.315 1.595a4.24 4.24 0 01-.134 1.223.123.123 0 00.03.115c.594.607.988 1.33 1.183 2.17.289 1.425-.007 2.71-.887 3.854l-.136.166a4.548 4.548 0 01-2.201 1.388.123.123 0 00-.081.076c-.191.551-.383 1.023-.74 1.494-.9 1.187-2.222 1.846-3.711 1.838-1.187-.006-2.239-.44-3.157-1.302a.107.107 0 00-.105-.024c-.388.125-.78.143-1.204.138a4.441 4.441 0 01-1.945-.466 4.544 4.544 0 01-1.61-1.335c-.152-.202-.303-.392-.414-.617a5.81 5.81 0 01-.37-.961 4.582 4.582 0 01-.014-2.298.124.124 0 00.006-.056.085.085 0 00-.027-.048 4.467 4.467 0 01-1.034-1.651 3.896 3.896 0 01-.251-1.192 5.189 5.189 0 01.141-1.6c.337-1.112.982-1.985 1.933-2.618.212-.141.413-.251.601-.33.215-.089.43-.164.646-.227a.098.098 0 00.065-.066 4.51 4.51 0 01.829-1.615 4.535 4.535 0 011.837-1.388zm3.482 10.565a.637.637 0 000 1.272h3.636a.637.637 0 100-1.272h-3.636zM8.462 9.23a.637.637 0 00-1.106.631l1.272 2.224-1.266 2.136a.636.636 0 101.095.649l1.454-2.455a.636.636 0 00.005-.64L8.462 9.23z" fill="url(#cmp-codex-g)"></path></svg>` : ''}${h_?.lclaude ? h`<svg class="hl hs" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path clip-rule="evenodd" fill-rule="evenodd" fill="#D97757" d="M20.998 10.949H24v3.102h-3v3.028h-1.487V20H18v-2.921h-1.487V20H15v-2.921H9V20H7.488v-2.921H6V20H4.487v-2.921H3V14.05H0V10.95h3V5h17.998v5.949zM6 10.949h1.488V8.102H6v2.847zm10.51 0H18V8.102h-1.49v2.847z"></path></svg>` : ''}${h_?.lcursor ? h`<svg class="hl hs" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M11.503.131 1.891 5.678a.84.84 0 0 0-.42.726v11.188c0 .3.162.575.42.724l9.609 5.55a1 1 0 0 0 .998 0l9.61-5.55a.84.84 0 0 0 .42-.724V6.404a.84.84 0 0 0-.42-.726L12.497.131a1.01 1.01 0 0 0-.996 0M2.657 6.338h18.55c.263 0 .43.287.297.515L12.23 22.918c-.062.107-.229.064-.229-.06V12.335a.59.59 0 0 0-.295-.51l-9.11-5.257c-.109-.063-.064-.23.061-.23"></path></svg>` : ''}${h_?.gl ? h`<span class="hl hg" aria-hidden="true">${h.t(h_?.gl)}</span>` : ''}${h_?.lopencode ? h`<svg class="hl hs" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" fill="currentColor" fill-rule="evenodd"><path d="M16 6H8v12h8V6zm4 16H4V2h16v20z"></path></svg>` : ''}${h.t(h_?.name)}</span></div>`)}</div>
      ${(v.groups || []).map((grp) => h`
      <div class="tg" role="row"><span role="cell">${h.t(grp?.name)}</span></div>
      ${(grp?.rows || []).map((row) => h`<div class="tr" role="row"><div class="feat" role="rowheader">${h.t(row?.f)}</div>${(row?.c || []).map((c) => h`<div${h.a("div", "class", c?.cls)} role="cell"><div class="cell"><span${h.a("span", "class", `mk mk-${c?.m ?? ''}`)} aria-hidden="true">${h.t(c?.g)}</span><span>${h.t(c?.t)}</span></div></div>`)}</div>`)}
      `)}
    </div>
    ${v.isHarness ? h`<p class="cmp-src">Sources: <a href="https://pi.dev">Pi</a> · <a href="https://github.com/openai/codex">Codex CLI</a> · <a href="https://openai.com/index/introducing-the-codex-app/">Codex app</a> · <a href="https://github.com/anthropics/claude-code">Claude Code</a> · <a href="https://code.claude.com/docs/en/third-party-integrations">Claude Code deployment</a> · <a href="https://opencode.ai/docs/permissions/">OpenCode permissions</a> · <a href="https://mintlify.wiki/anomalyco/opencode/plugins">OpenCode plugins</a>. Orrery's row comes from its own repository. "Not yet" and "not published yet" mean it is planned, not shipped.</p>` : ''}
    ${v.isAde ? h`<p class="cmp-src">Sources: <a href="https://www.conductor.build/announcement">Conductor's announcement</a> · <a href="https://www.conductor.build/docs/faq">Conductor FAQ</a> · <a href="https://www.conductor.build/changelog">Conductor changelog</a> · <a href="https://cursor.com/pricing">Cursor pricing</a> · <a href="https://cursor.com/docs/agent/agents-window">Cursor Agents Window</a> · <a href="https://learn.chatgpt.com/docs/app">Codex app</a> · <a href="https://learn.chatgpt.com/docs/pricing">Codex pricing</a> · <a href="https://code.claude.com/docs/en/desktop">Claude Code desktop</a> · <a href="https://www.onorca.dev/">Orca</a> · <a href="https://github.com/stablyai/orca">Orca on GitHub</a>. The ADE's column comes from its own code. "Not in its docs" means we could not find it there, not that it can never exist; tell us if we missed it.</p>` : ''}
  `, fns };
      return ds.html`<slot></slot>`;
    }

    rendered() { if (this._out) ds.use('site').mount(this, this._out); }
  }
  ds.define('site-compare', Compare);
});
