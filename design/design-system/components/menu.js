// <ds-menu> — a menu of ds-menu-item rows, moved with the arrow keys.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, groupKeys }) {
    ds.define('ds-menu', class extends Element {
      static attributes = ['label'];
      static styles = [...styles, ds.css('../design-system/components/menu.css')];
      mounted() {
        this.addEventListener('keydown', (e) => groupKeys(this, 'ds-menu-item', e, false));
      }
      render() { this.html('<div class="o-menu" role="menu"' + (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + '><slot></slot></div>'); }
    });
  }
});
