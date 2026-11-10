// <ds-sheet> — a bottom sheet for phone layouts.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, esc, svgIcon, Overlay }) {
    ds.define('ds-sheet', class extends Overlay {
      static styles = [...styles, ds.css('../design-system/components/sheet.css')];
      static attributes = ['open', 'heading', 'inline'];
      render() {
        if (!this.has('open')) { this.html(''); return; }
        const h = this.a('heading');
        this.html('<div class="o-scrim o-scrim--sheet' + (this.local ? ' o-scrim--local' : '') + '" part="scrim"><div class="o-sheet" role="dialog" aria-modal="true" aria-label="' + esc(h) + '" tabindex="-1" part="sheet">' +
          '<div class="o-sheet__head"><slot name="head"><span class="o-sheet__title">' + esc(h) + '</span></slot>' +
          '<button class="o-btn o-btn--ghost o-btn--icon" style="width:var(--tap);height:var(--tap)" type="button" data-close aria-label="Close">' + svgIcon('x', 'md') + '</button></div>' +
          '<div class="o-sheet__body"><slot></slot></div><div class="o-sheet__foot" data-slotbox><slot name="foot"></slot></div></div></div>');
        this.wire();
      }
    });
  }
});
