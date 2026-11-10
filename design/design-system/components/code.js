// <ds-code> — a read-only file view with line numbers, highlights and syntax colours.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'), X = ds.use('ds-syntax'); if (K && X && !done) { done = true; ds.untracked(() => define(K, X)); } });
  function define({ Element, styles, esc }, OrrSyntax) {
    /* ═══ ds-code ═══ read-only file view. Text child; `start` first line number; `highlight="3,5-7"`; `nonum`. */
    ds.define('ds-code', class extends Element {
      static attributes = ['lang', 'start', 'highlight', 'nonum', 'flat'];
      static watchChildren = true;
      static styles = [...styles, ds.css('../design-system/components/code.css')];
      render() {
        const pre = this.querySelector('pre, code');
        const txt = (pre ? pre.textContent : this.textContent).replace(/\r/g, '').replace(/^\n/, '').replace(/\n\s*$/, '');
        const start = parseInt(this.a('start', '1'), 10) || 1;
        const hl = new Set();
        this.a('highlight').split(',').forEach((p) => { const m = /^(\d+)(?:-(\d+))?$/.exec(p.trim()); if (m) for (let i = +m[1]; i <= +(m[2] || m[1]); i++) hl.add(i); });
        const nonum = this.has('nonum');
        const lg = OrrSyntax.lang(this.a('lang'));
        const synLines = lg ? OrrSyntax.tokenize(txt, lg).map(OrrSyntax.lineHtml) : txt.split('\n').map((l) => esc(l));
        const rows = txt.split('\n').map((l, i) => '<div class="o-code__line"' + (hl.has(start + i) ? ' data-current="1"' : '') + '>' + (nonum ? '' : '<span class="o-code__num">' + (start + i) + '</span>') + '<span style="padding-left:12px">' + (synLines[i] || ' ') + '</span></div>').join('');
        this.html('<div class="o-code' + (this.has('flat') ? ' o-code--flat' : '') + '" role="region" tabindex="0" aria-label="' + esc((this.a('lang') || 'code') + ' file') + '" data-lang="' + esc(this.a('lang')) + '">' + rows + '</div>');
      }
    });
  }
});
