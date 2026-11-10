// <ds-menu-label> — a small caption above a menu group.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles }) {
    ds.define('ds-menu-label', class extends Element {
      static styles = [...styles, ds.css('../design-system/components/menu-label.css')];
      render() { this.html('<div class="o-menu__label"><slot></slot></div>'); }
    });
  }
});
