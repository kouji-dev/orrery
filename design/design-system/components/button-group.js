// <ds-button-group> — a bordered strip of buttons with hairline dividers.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    /* ═══ ds-button-group ═══ bordered strip of buttons (usually ghost icon buttons), hairline dividers */
    ds.define('ds-button-group', class extends Element {
      static attributes = ['label'];
      static styles = [...styles, ds.css('../design-system/components/button-group.css')];
      render() { this.html('<div class="o-btn-group" role="group"' + (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + '><slot></slot></div>'); }
    });
  }
});
