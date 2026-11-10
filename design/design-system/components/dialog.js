// <ds-dialog> — a modal dialog with a heading, a body and a footer slot.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ styles, esc, svgIcon, Overlay }) {
    ds.define('ds-dialog', class extends Overlay {
      static styles = [...styles, ds.css('../design-system/components/dialog.css')];
      static attributes = ['open', 'heading', 'size', 'sub', 'icon', 'tone', 'inline'];
      render() {
        if (!this.has('open')) { this.html(''); return; }
        const h = this.a('heading');
        const ico = this.has('icon') ? '<span class="o-dialog__ico' + (this.a('tone') === 'danger' ? ' o-dialog__ico--danger' : '') + '">' + svgIcon(this.a('icon'), 'sm') + '</span>' : '';
        this.html('<div class="o-scrim' + (this.local ? ' o-scrim--local' : '') + '" part="scrim"><div class="o-dialog o-dialog--' + esc(this.a('size', 'md')) + '" role="dialog" aria-modal="true" aria-label="' + esc(h) + '" tabindex="-1" part="dialog">' +
          '<div class="o-dialog__head">' + ico + '<slot name="head"><span style="flex:1;min-width:0;display:flex;flex-direction:column"><span class="o-dialog__title">' + esc(h) + '</span>' + (this.has('sub') ? '<span class="o-dialog__sub">' + esc(this.a('sub')) + '</span>' : '') + '</span></slot>' +
          '<button class="o-btn o-btn--ghost o-btn--icon o-btn--sm o-dialog__close" type="button" data-close aria-label="Close">' + svgIcon('x', 'sm') + '</button></div>' +
          '<div class="o-dialog__body"><slot></slot></div>' +
          '<div class="o-dialog__foot" data-slotbox><slot name="foot"></slot></div></div></div>');
        this.wire();
      }
    });
  }
});
