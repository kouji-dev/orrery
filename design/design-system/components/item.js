// <ds-item> — one list row: icon, title, sub line and meta.
(self.DS = self.DS || []).push(function (ds) {
  let done = false;   // element.js (the shared base) loads in any order: define once it is provided
  ds.effect(() => { const K = ds.use('ds-kit'); if (K && !done) { done = true; ds.untracked(() => define(K)); } });
  function define({ Element, styles, esc, svgIcon }) {
    ds.define('ds-item', class extends Element {
      static attributes = ['selected', 'icon', 'meta', 'sub', 'disabled', 'value', 'size', 'bar'];
      static focus = true;
      static styles = [...styles, ds.css('../design-system/components/item.css')];
      render() {
        this.html('<button type="button" class="o-item' + (this.a('size') === 'tap' ? ' o-item--tap' : '') + (this.has('bar') || (this.parentElement && this.parentElement.closest('ds-list[bar]')) ? ' o-item--bar' : '') + '" role="option" aria-selected="' + this.has('selected') + '"' + (this.has('disabled') ? ' aria-disabled="true"' : '') + '>' +
          '<slot name="start">' + (this.has('icon') ? svgIcon(this.a('icon'), 'sm') : '') + '</slot>' +
          '<span class="o-item__text"><span class="o-item__title"><slot></slot></span>' + (this.has('sub') ? '<span class="o-item__sub">' + esc(this.a('sub')) + '</span>' : '') + '</span>' +
          (this.has('meta') ? '<span class="o-item__meta">' + esc(this.a('meta')) + '</span>' : '') + '<slot name="end"></slot></button>');
      }
    });
  }
});
