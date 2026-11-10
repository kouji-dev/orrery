// <ds-toast> — a transient message in a tone, with an action slot.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, svgIcon, TONE_ICON }) {
    ds.define('ds-toast', class extends Element {
      static attributes = ['tone', 'heading', 'icon', 'persistent'];
      static styles = [...styles, ds.css('../design-system/components/toast.css')];
      render() {
        const t = this.a('tone', 'info');
        this.html('<div class="o-toast o-toast--' + esc(t) + '" role="' + (t === 'error' ? 'alert' : 'status') + '"><span class="o-toast__ico">' + svgIcon(this.a('icon') || TONE_ICON[t] || 'info', 'md') + '</span>' +
          '<div class="o-toast__body">' + (this.has('heading') ? '<span class="o-toast__title">' + esc(this.a('heading')) + '</span>' : '') + '<span><slot></slot></span></div>' +
          '<div class="o-toast__actions"><slot name="action"></slot>' + (this.has('persistent') ? '' : '<button class="o-btn o-btn--ghost o-btn--icon o-btn--sm" type="button" aria-label="Dismiss">' + svgIcon('x', 'sm') + '</button>') + '</div></div>');
        const x = this.$('.o-toast__actions > button');
        if (x) x.addEventListener('click', () => { if (emit(this, 'ds-close', {})) this.hidden = true; });
      }
    });
  }
});
