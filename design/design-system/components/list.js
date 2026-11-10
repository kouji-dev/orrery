// <ds-list> — a selectable list of ds-item rows.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, groupKeys }) {
    ds.define('ds-list', class extends Element {
      static attributes = ['boxed', 'rows', 'label', 'static'];
      static styles = [...styles, ds.css('../design-system/components/list.css')];
      mounted() {
        this.addEventListener('keydown', (e) => groupKeys(this, 'ds-item', e, false));
        this.addEventListener('click', (e) => {
          const it = e.target.closest('ds-item');
          if (!it || !this.contains(it) || it.hasAttribute('disabled')) return;
          if (!this.has('static')) this.querySelectorAll('ds-item').forEach((x) => x.toggleAttribute('selected', x === it));
          emit(this, 'ds-select', { value: it.getAttribute('value') || it.textContent.trim() });
        });
      }
      render() {
        this.html('<div class="o-list' + (this.has('boxed') ? ' o-list--boxed' : '') + (this.has('rows') ? ' o-list--rows' : '') + '" role="listbox"' + (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + '><slot></slot></div>');
      }
    });
  }
});
