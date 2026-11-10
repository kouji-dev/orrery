// <ds-spinner> — a small busy indicator.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    ds.define('ds-spinner', class extends Element {
      static attributes = ['size', 'label'];
      static styles = [...styles, ds.css('../design-system/components/spinner.css')];
      render() {
        const s = this.a('size', 'md');
        this.html('<span class="o-spin' + (s !== 'md' ? ' o-spin--' + esc(s) : '') + '" role="status" aria-label="' + esc(this.a('label', 'Loading')) + '"></span>');
      }
    });
  }
});
