// <ds-badge> — a count or a short label in a tone.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    ds.define('ds-badge', class extends Element {
      static attributes = ['tone', 'solid'];
      static styles = [...styles, ds.css('../design-system/components/badge.css')];
      render() {
        this.html('<span class="o-badge o-badge--' + esc(this.a('tone', 'neutral')) + (this.has('solid') ? ' o-badge--solid' : '') + '"><slot></slot></span>');
      }
    });
  }
});
