// <ds-banner> — an inline message across a view, in a tone.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, svgIcon, TONE_ICON }) {
    ds.define('ds-banner', class extends Element {
      static attributes = ['tone', 'icon', 'flat', 'dismissible'];
      static styles = [...styles, ds.css('../design-system/components/banner.css')];
      render() {
        const t = this.a('tone', 'info');
        this.html('<div class="o-banner o-banner--' + esc(t) + (this.has('flat') ? ' o-banner--flat' : '') + '" role="' + (t === 'error' ? 'alert' : 'status') + '">' + svgIcon(this.a('icon') || TONE_ICON[t] || 'info', 'md') +
          '<div class="o-banner__body"><slot></slot></div><slot name="action"></slot>' +
          (this.has('dismissible') ? '<button class="o-btn o-btn--ghost o-btn--icon o-btn--sm" type="button" aria-label="Dismiss">' + svgIcon('x', 'sm') + '</button>' : '') + '</div>');
        const x = this.$('.o-banner > button');
        if (x) x.addEventListener('click', () => { if (emit(this, 'ds-close', {})) this.hidden = true; });
      }
    });
  }
});
