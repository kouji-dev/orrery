// <ds-set-group> — a settings section: a micro-caps head over rows.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    /* ═══ ds-set-group ═══ settings section: micro-caps head + rows */
    ds.define('ds-set-group', class extends Element {
      static attributes = ['heading'];
      static styles = [...styles, ds.css('../design-system/components/set-group.css')];
      render() {
        this.html('<section class="o-set-group">' + (this.has('heading') ? '<h3 class="o-set-group__head">' + esc(this.a('heading')) + '</h3>' : '') + '<slot></slot></section>');
      }
    });
  }
});
