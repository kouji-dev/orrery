// <ds-skeleton> — placeholder lines while content loads.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    ds.define('ds-skeleton', class extends Element {
      static attributes = ['lines', 'w', 'h', 'circle'];
      static styles = [...styles, ds.css('../design-system/components/skeleton.css')];
      render() {
        const n = Math.max(1, parseInt(this.a('lines', '1'), 10) || 1);
        const w = this.a('w'), h = this.a('h');
        const st = (w ? 'width:' + esc(w) + ';' : '') + (h ? 'height:' + esc(h) + ';' : '');
        let s = '<div role="status" aria-label="Loading">';
        for (let i = 0; i < n; i++) s += '<span class="o-skel o-skel--line' + (this.has('circle') ? ' o-skel--circle' : '') + '" style="' + st + '"></span>';
        this.html(s + '</div>');
      }
    });
  }
});
