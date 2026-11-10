// <ds-menu-item> — one menu row: icon, then text, then an optional shortcut.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, emit, svgIcon }) {
    ds.define('ds-menu-item', class extends Element {
      static attributes = ['icon', 'shortcut', 'danger', 'disabled', 'checked', 'value'];
      static focus = true;
      static styles = [...styles, ds.css('../design-system/components/menu-item.css')];
      render() {
        this.html('<button type="button" class="o-menu__item' + (this.has('danger') ? ' o-menu__item--danger' : '') + '" role="menuitem" style="width:100%"' + (this.has('disabled') ? ' disabled' : '') + (this.has('checked') ? ' aria-checked="true"' : '') + '>' +
          '<span class="o-icon" style="width:auto;height:auto;display:inline-flex">' + svgIcon(this.a('icon', 'chevron-right'), 'sm') + '</span><span style="flex:1;min-width:0"><slot></slot></span>' +
          (this.has('shortcut') ? '<span class="o-menu__key">' + esc(this.a('shortcut')) + '</span>' : '') + '</button>');
        if (!this.has('icon')) console.warn('[orr] ds-menu-item needs an icon (house rule: icon then text)', this);
        this.$('button').addEventListener('click', () => emit(this, 'ds-select', { value: this.a('value') || this.textContent.trim() }));
      }
    });
  }
});
