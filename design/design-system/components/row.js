// <ds-row> — a setting row: label, hint, config key and its control.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc }) {
    ds.define('ds-row', class extends Element {
      static attributes = ['label', 'hint', 'config', 'wide', 'disabled'];
      static styles = [...styles, ds.css('../design-system/components/row.css')];
      render() {
        this.html('<div class="o-set-row' + (this.has('wide') ? ' o-set-row--wide' : '') + (this.has('disabled') ? ' o-set-row--dis' : '') + '"><div class="o-set-row__text">' +
          '<span class="o-set-row__label">' + esc(this.a('label')) + (this.has('config') ? '<span class="o-set-row__key">' + esc(this.a('config')) + '</span>' : '') + '</span>' +
          (this.has('hint') ? '<span class="o-set-row__hint">' + esc(this.a('hint')) + '</span>' : '') + '<slot name="hint"></slot></div><div class="o-set-row__ctl"><slot></slot></div></div>');
      }
    });
  }
});
