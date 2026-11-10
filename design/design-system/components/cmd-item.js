// <ds-cmd-item> — one command inside ds-cmd-palette.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, svgIcon }) {
    ds.define('ds-cmd-item', class extends Element {
      static attributes = ['icon', 'group', 'sub', 'shortcut', 'active', 'value'];
      static styles = [...styles, ds.css('../design-system/components/cmd-item.css')];
      render() {
        const pal = this.parentElement && this.parentElement.closest('ds-cmd-palette');
        const on = this.has('active') || !!(pal && pal._activeEl === this);
        this.html('<button type="button" tabindex="-1" class="o-palette__item" role="option" aria-selected="' + on + '"' + (on ? ' data-active' : '') + '>' +
          (this.has('group') ? '<span class="o-palette__group">' + esc(this.a('group')) + '</span>' : '') + svgIcon(this.a('icon', 'chevron-right'), 'sm') +
          '<span class="o-palette__label"><slot></slot></span>' + (this.has('sub') ? '<span class="o-palette__sub">' + esc(this.a('sub')) + '</span>' : '') +
          (this.has('shortcut') ? '<span class="o-menu__key" style="padding-left:8px">' + esc(this.a('shortcut')) + '</span>' : '') + '</button>');
      }
    });
  }
});
