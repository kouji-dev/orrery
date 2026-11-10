// <ds-statusbar> — the app's bottom status bar.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles }) {
    /* ═══ ds-statusbar ═══ default slot left, `right` slot right */
    ds.define('ds-statusbar', class extends Element {
      static styles = [...styles, ds.css('../design-system/components/statusbar.css')];
      render() { this.html('<footer class="o-status" role="status"><slot></slot><span class="o-status__spacer"></span><slot name="right"></slot></footer>'); }
    });
  }
});
