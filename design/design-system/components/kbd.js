// <ds-kbd> — keyboard keys, one cap per key ("Ctrl K" or "Ctrl+K").
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    /* ═══ ds-kbd ═══ "Ctrl K" or "Ctrl+K" → one cap per key */
    ds.define('ds-kbd', class extends Element {
      static attributes = ['size', 'inline'];
      static watchChildren = true;
      static styles = [...styles, ds.css('../design-system/components/kbd.css')];
      render() {
        const keys = this.textContent.trim().split(/\s+|\+(?=.)/).filter(Boolean);
        const inline = this.has('inline') || !!this.closest('button, a, ds-button, ds-menu-item, ds-cmd-item, ds-chip, ds-pill, ds-tab, ds-seg-opt, ds-item, .o-btn, .o-search-trigger, .o-menu__item, .o-palette__item, .o-input-wrap, .o-chip, .o-pill');
        this.html('<span class="o-kbd' + (inline ? ' o-kbd--inline' : this.a('size') === 'md' ? ' o-kbd--md' : '') + '">' + keys.map((k) => '<kbd class="o-kbd__key">' + esc(k) + '</kbd>').join('') + '</span>');
      }
    });
  }
});
