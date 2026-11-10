// <ds-pill> — a state as a dot and a label.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    ds.define('ds-pill', class extends Element {
      static attributes = ['state', 'nodot'];
      static styles = [...styles, ds.css('../design-system/components/pill.css')];
      render() {
        const st = this.a('state', 'idle');
        this.html('<span class="o-pill o-pill--' + esc(st) + (this.has('nodot') ? ' o-pill--nodot' : '') + '"><slot>' + esc(st) + '</slot></span>');
      }
    });
  }
});
