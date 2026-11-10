// <ds-tabbar> — the phone's bottom tab bar.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, refreshKids, groupKeys }) {
    /* ═══ ds-tabbar / ds-tabbar-item ═══ phone bottom tab bar (PhoneApp). `value` on the bar selects by value and the bar
       keeps it in step on click (ds-change {value}); without `value`, each item's own `selected` attribute rules (drive it
       from a hole; onClick on items works as on any element). ← → move between items. */
    ds.define('ds-tabbar', class extends Element {
      static attributes = ['value', 'label'];
      static styles = [...styles, ds.css('../design-system/components/tabbar.css')];
      mounted() {
        this.addEventListener('click', (e) => {
          const it = e.target.closest('ds-tabbar-item');
          if (!it || !this.contains(it) || it.hasAttribute('disabled')) return;
          const v = it.getAttribute('value');
          if (this.has('value') && v != null && v !== this.a('value')) { this.setAttribute('value', v); emit(this, 'ds-change', { value: v }); }
        });
        this.addEventListener('keydown', (e) => groupKeys(this, 'ds-tabbar-item', e, true));
        this._mo2 = new MutationObserver(() => this.sync());
        this._mo2.observe(this, { childList: true });
      }
      unmounted() { if (this._mo2) this._mo2.disconnect(); }
      sync() {
        const kids = Array.from(this.querySelectorAll('ds-tabbar-item'));
        const box = this.$('.o-tabbar'); if (box) box.style.setProperty('--n', Math.max(1, kids.length));
        refreshKids(this, 'ds-tabbar-item');
      }
      render() {
        this.html('<nav class="o-tabbar" aria-label="' + esc(this.a('label', 'Sections')) + '"><slot></slot></nav>');
        this.sync();
      }
    });
  }
});
