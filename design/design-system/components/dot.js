// <ds-dot> — an agent or machine state as a coloured dot, optionally pulsing.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    ds.define('ds-dot', class extends Element {
      static attributes = ['state', 'pulse', 'size'];
      static styles = [...styles, ds.css('../design-system/components/dot.css')];
      render() {
        const st = this.a('state', 'idle');
        this.html('<span class="o-dot o-dot--' + esc(st) + (this.has('pulse') ? ' o-dot--pulse' : '') + (this.a('size') === 'sm' ? ' o-dot--sm' : '') + '" role="img" aria-label="' + esc(st) + '"></span>');
      }
    });
  }
});
