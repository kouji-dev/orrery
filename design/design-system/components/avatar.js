// <ds-avatar> — initials on a tone, for a person or an agent.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    ds.define('ds-avatar', class extends Element {
      static attributes = ['name', 'tone', 'size', 'square'];
      static styles = [...styles, ds.css('../design-system/components/avatar.css')];
      render() {
        const n = this.a('name', '?');
        const ini = n.split(/[\s._-]+/).filter(Boolean).slice(0, 2).map((p) => p[0]).join('') || '?';
        let tone = parseInt(this.a('tone'), 10);
        if (!(tone >= 1 && tone <= 7)) { let h = 0; for (const ch of n) h = (h * 31 + ch.charCodeAt(0)) >>> 0; tone = (h % 7) + 1; }
        const s = this.a('size');
        this.html('<span class="o-avatar o-avatar--' + tone + (s === 'sm' || s === 'lg' ? ' o-avatar--' + s : '') + (this.has('square') ? ' o-avatar--sq' : '') + '" role="img" aria-label="' + esc(n) + '">' + esc(ini) + '</span>');
      }
    });
  }
});
